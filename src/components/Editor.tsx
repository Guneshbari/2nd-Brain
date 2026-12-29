import React, { useEffect, useRef, useState } from "react";
import { Calendar, Link2, Maximize2, Minimize2, Plus, Save, Tag, X } from "lucide-react";
import * as Y from "yjs";
import { Annotation, ChangeSpec, EditorState } from "@codemirror/state";
import {
  drawSelection,
  EditorView,
  keymap,
} from "@codemirror/view";
import { defaultKeymap, indentWithTab } from "@codemirror/commands";
import { markdown } from "@codemirror/lang-markdown";
import {
  bracketMatching,
  defaultHighlightStyle,
  syntaxHighlighting,
} from "@codemirror/language";
import { highlightSelectionMatches, searchKeymap } from "@codemirror/search";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";
import { searchEmojis, type EmojiEntry } from "../lib/emoji";
import {
  handleMarkdownEnter,
  livePreviewPlugin,
  toggleTaskCheckboxOnLine,
  wrapSelection,
} from "../lib/markdownLivePreview";
import {
  parseFrontmatter,
  removeFrontmatterProperty,
  removeFrontmatterTag,
  todayIsoDate,
  upsertFrontmatterProperty,
  upsertFrontmatterTag,
  type ParsedFrontmatter,
} from "../lib/frontmatter";

const ySyncOrigin = Annotation.define<symbol>();

function applyTextDiff(yText: Y.Text, next: string) {
  const prev = yText.toString();
  if (prev === next) return;
  let start = 0;
  const minLen = Math.min(prev.length, next.length);
  while (start < minLen && prev.charCodeAt(start) === next.charCodeAt(start)) {
    start++;
  }
  let prevEnd = prev.length;
  let nextEnd = next.length;
  while (
    prevEnd > start &&
    nextEnd > start &&
    prev.charCodeAt(prevEnd - 1) === next.charCodeAt(nextEnd - 1)
  ) {
    prevEnd--;
    nextEnd--;
  }
  if (prevEnd > start) yText.delete(start, prevEnd - start);
  if (nextEnd > start) yText.insert(start, next.slice(start, nextEnd));
}

function noteTitleFromPath(relPath: string): string {
  const base = relPath.split(/[\\/]/).pop() || relPath;
  return base.replace(/\.(md|markdown)$/i, "");
}

/**
 * CodeMirror 6 + Yjs editor aligned with verified `Editor-Cw8vL9CJ.js` lifecycle:
 * - No CodeMirror `history()` extension; undo/redo is driven exclusively by `Y.UndoManager`.
 * - Bidirectional `yText.observe` applies non-local Yjs deltas back into CodeMirror
 *   annotated with `ySyncOrigin` to prevent echo loops.
 * - Remounts only when `activeFile.path`, `docId`, or `epoch` changes (never on
 *   `noteContent` updates such as post-save refreshes).
 */
interface EditorProps {
  focusMode?: boolean;
  onToggleFocusMode?: () => void;
}

export const Editor: React.FC<EditorProps> = ({ focusMode = false, onToggleFocusMode }) => {
  const { vault, activeFile, noteContent, saveCurrentNote, selectFile, tree } = useAppState();
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<EditorView | null>(null);
  const ydocRef = useRef<Y.Doc | null>(null);
  const undoMgrRef = useRef<Y.UndoManager | null>(null);
  const lastUpdateIdRef = useRef<number | null>(null);
  const initialContentRef = useRef<string>(noteContent);
  const [dirty, setDirty] = useState(false);
  const [backlinks, setBacklinks] = useState<Array<{ id?: string; path?: string; title?: string }>>([]);
  const [showBacklinks, setShowBacklinks] = useState(false);
  const [stats, setStats] = useState({ words: 0, chars: 0 });
  const [frontmatter, setFrontmatter] = useState<ParsedFrontmatter>(() =>
    parseFrontmatter(noteContent)
  );
  const [metaPopover, setMetaPopover] = useState<"tags" | "property" | "date" | null>(null);
  const [tagDraft, setTagDraft] = useState("");
  const [propKeyDraft, setPropKeyDraft] = useState("");
  const [propValDraft, setPropValDraft] = useState("");
  const [dateDraft, setDateDraft] = useState(todayIsoDate);
  const [suggestedTags, setSuggestedTags] = useState<string[]>([]);
  const [suggestedKeys, setSuggestedKeys] = useState<string[]>([]);
  const [emojiMenu, setEmojiMenu] = useState<{
    from: number;
    to: number;
    items: EmojiEntry[];
    activeIdx: number;
    top: number;
    left: number;
  } | null>(null);
  const emojiMenuRef = useRef<typeof emojiMenu>(null);
  emojiMenuRef.current = emojiMenu;
  const treeRef = useRef(tree);
  treeRef.current = tree;
  const selectFileRef = useRef(selectFile);
  selectFileRef.current = selectFile;

  const insertEmoji = (entry: EmojiEntry) => {
    const view = viewRef.current;
    const menu = emojiMenuRef.current;
    if (!view || !menu) return;
    view.dispatch({
      changes: { from: menu.from, to: menu.to, insert: `${entry.emoji} ` },
      selection: { anchor: menu.from + entry.emoji.length + 1 },
    });
    setEmojiMenu(null);
    view.focus();
  };

  const applyDocTransform = (transform: (doc: string) => string) => {
    const view = viewRef.current;
    if (!view) return;
    const prev = view.state.doc.toString();
    const next = transform(prev);
    if (next === prev) return;
    view.dispatch({
      changes: { from: 0, to: prev.length, insert: next },
    });
    setFrontmatter(parseFrontmatter(next));
    view.focus();
  };

  // Keep latest noteContent available at mount time without triggering remounts on change.
  initialContentRef.current = noteContent;

  const docId = activeFile?.id ?? activeFile?.path ?? null;
  const activePath = activeFile?.path ?? null;
  const epoch = vault?.epoch ?? null;

  useEffect(() => {
    setShowBacklinks(false);
    if (!activeFile?.id) {
      setBacklinks([]);
      return;
    }
    let cancelled = false;
    ipc
      .getBacklinks(activeFile.id)
      .then((rows) => {
        if (!cancelled && Array.isArray(rows)) {
          setBacklinks(rows as Array<{ id?: string; path?: string; title?: string }>);
        }
      })
      .catch(() => {
        if (!cancelled) setBacklinks([]);
      });
    return () => {
      cancelled = true;
    };
  }, [activeFile?.id]);

  useEffect(() => {
    if (metaPopover === "tags") {
      ipc
        .listTags(epoch)
        .then((rows) => setSuggestedTags(Array.isArray(rows) ? rows.slice(0, 12) : []))
        .catch(() => setSuggestedTags([]));
    } else if (metaPopover === "property") {
      ipc
        .listPropertyKeys(epoch)
        .then((rows) => setSuggestedKeys(Array.isArray(rows) ? rows.slice(0, 12) : []))
        .catch(() => setSuggestedKeys([]));
    }
  }, [metaPopover, epoch]);

  const persistSnapshot = async () => {
    const view = viewRef.current;
    const ydoc = ydocRef.current;
    if (!view || !activeFile) return;
    const text = view.state.doc.toString();
    await saveCurrentNote(text);
    setDirty(false);
    if (ydoc && docId) {
      try {
        const snapshot = Y.encodeStateAsUpdate(ydoc);
        const stateVector = Y.encodeStateVector(ydoc);
        await ipc.saveYjsSnapshot(docId, snapshot, stateVector, epoch, lastUpdateIdRef.current);
      } catch {
        // Non-fatal when running outside a Tauri vault session.
      }
    }
  };

  useEffect(() => {
    if (!hostRef.current || !activePath || !docId) return;

    let cancelled = false;
    const localToken = Symbol("cm-local");
    const ydoc = new Y.Doc();
    const yText = ydoc.getText("content");
    const undoMgr = new Y.UndoManager(yText, { trackedOrigins: new Set([localToken]) });
    ydocRef.current = ydoc;
    undoMgrRef.current = undoMgr;
    lastUpdateIdRef.current = null;

    let suppressYUpdate = true;

    const onYTextChange = (event: Y.YTextEvent, transaction: Y.Transaction) => {
      if (transaction.origin === localToken) return;
      const view = viewRef.current;
      if (!view) return;
      const changes: ChangeSpec[] = [];
      let index = 0;
      for (const op of event.delta) {
        if (op.insert != null && typeof op.insert === "string") {
          changes.push({ from: index, to: index, insert: op.insert });
        } else if (op.delete != null) {
          changes.push({ from: index, to: index + op.delete, insert: "" });
          index += op.delete;
        } else if (op.retain != null) {
          index += op.retain;
        }
      }
      if (changes.length > 0) {
        view.dispatch({ changes, annotations: ySyncOrigin.of(localToken) });
      }
    };
    yText.observe(onYTextChange);

    const onYUpdate = (update: Uint8Array, origin: unknown) => {
      if (suppressYUpdate || origin !== localToken) return;
      ipc.appendYjsUpdate(docId, update, epoch).catch(() => {
        // Ignore when persistence IPC is unavailable (e.g. unit tests / preview).
      });
    };
    ydoc.on("update", onYUpdate);

    const mountEditor = (initialText: string) => {
      if (cancelled || !hostRef.current) return;
      viewRef.current?.destroy();

      const state = EditorState.create({
        doc: initialText,
        extensions: [
          drawSelection(),
          bracketMatching(),
          highlightSelectionMatches(),
          markdown(),
          livePreviewPlugin,
          syntaxHighlighting(defaultHighlightStyle, { fallback: true }),
          EditorView.lineWrapping,
          EditorView.domEventHandlers({
            click(event) {
              const target = event.target as HTMLElement | null;
              const wikiEl = target?.closest("[data-wikilink]") as HTMLElement | null;
              if (wikiEl && !(event.altKey || event.metaKey)) {
                const name = wikiEl.getAttribute("data-wikilink")?.trim().toLowerCase();
                if (name) {
                  const found = (treeRef.current ?? []).find((t) => {
                    if (t.isDir) return false;
                    const base = noteTitleFromPath(t.path).toLowerCase();
                    const fullNoExt = t.path.replace(/\.(md|markdown)$/i, "").toLowerCase();
                    return base === name || fullNoExt === name || t.path.toLowerCase() === name;
                  });
                  if (found) {
                    event.preventDefault();
                    void selectFileRef.current(found);
                    return true;
                  }
                }
              }
              const linkEl = target?.closest("[data-href]") as HTMLElement | null;
              if (linkEl) {
                const href = linkEl.getAttribute("data-href");
                if (href && /^https?:\/\//i.test(href)) {
                  event.preventDefault();
                  window.open(href, "_blank", "noopener,noreferrer");
                  return true;
                }
              }
              return false;
            },
          }),
          keymap.of([
            {
              key: "ArrowDown",
              run: () => {
                const menu = emojiMenuRef.current;
                if (!menu) return false;
                setEmojiMenu({
                  ...menu,
                  activeIdx: (menu.activeIdx + 1) % menu.items.length,
                });
                return true;
              },
            },
            {
              key: "ArrowUp",
              run: () => {
                const menu = emojiMenuRef.current;
                if (!menu) return false;
                setEmojiMenu({
                  ...menu,
                  activeIdx: (menu.activeIdx - 1 + menu.items.length) % menu.items.length,
                });
                return true;
              },
            },
            {
              key: "Escape",
              run: () => {
                if (!emojiMenuRef.current) return false;
                setEmojiMenu(null);
                return true;
              },
            },
            {
              key: "Tab",
              run: () => {
                const menu = emojiMenuRef.current;
                if (!menu) return false;
                insertEmoji(menu.items[menu.activeIdx]);
                return true;
              },
            },
            {
              key: "Enter",
              run: (view) => {
                const menu = emojiMenuRef.current;
                if (menu) {
                  insertEmoji(menu.items[menu.activeIdx]);
                  return true;
                }
                return handleMarkdownEnter(view);
              },
            },
            {
              key: "Mod-b",
              run: (view) => wrapSelection(view, "**"),
            },
            {
              key: "Mod-i",
              run: (view) => wrapSelection(view, "*"),
            },
            {
              key: "Mod-Shift-x",
              run: (view) => toggleTaskCheckboxOnLine(view),
            },
            {
              key: "Mod-s",
              run: () => {
                void persistSnapshot();
                return true;
              },
            },
            {
              key: "Mod-z",
              run: () => {
                if (undoMgr.canUndo()) {
                  undoMgr.undo();
                  return true;
                }
                return false;
              },
            },
            {
              key: "Mod-Shift-z",
              run: () => {
                if (undoMgr.canRedo()) {
                  undoMgr.redo();
                  return true;
                }
                return false;
              },
            },
            {
              key: "Mod-y",
              run: () => {
                if (undoMgr.canRedo()) {
                  undoMgr.redo();
                  return true;
                }
                return false;
              },
            },
            ...defaultKeymap,
            ...searchKeymap,
            indentWithTab,
          ]),
          EditorView.updateListener.of((update) => {
            if (update.docChanged || update.selectionSet) {
              const sel = update.state.selection.main;
              if (sel.empty) {
                const line = update.state.doc.lineAt(sel.head);
                const before = line.text.slice(0, sel.head - line.from);
                const emojiMatch = /(?:^|\s):([a-z0-9_+-]{1,24})$/i.exec(before);
                if (emojiMatch) {
                  const query = emojiMatch[1];
                  const items = searchEmojis(query, 8);
                  if (items.length > 0 && hostRef.current) {
                    const hostRect = hostRef.current.getBoundingClientRect();
                    const coords = update.view.coordsAtPos(sel.head);
                    const from = sel.head - query.length - 1;
                    setEmojiMenu({
                      from,
                      to: sel.head,
                      items,
                      activeIdx: 0,
                      top: coords ? Math.max(0, coords.bottom - hostRect.top + 6) : 32,
                      left: coords ? Math.max(0, coords.left - hostRect.left) : 0,
                    });
                  } else {
                    setEmojiMenu(null);
                  }
                } else {
                  setEmojiMenu(null);
                }
              } else {
                setEmojiMenu(null);
              }
            }
            if (!update.docChanged) return;
            const fromYSync = update.transactions.some(
              (tr) => tr.annotation(ySyncOrigin) === localToken
            );
            if (fromYSync) return;
            const next = update.state.doc.toString();
            setDirty(true);
            setFrontmatter(parseFrontmatter(next));
            const trimmed = next.trim();
            setStats({
              words: trimmed ? trimmed.split(/\s+/).length : 0,
              chars: next.length,
            });
            ydoc.transact(() => applyTextDiff(yText, next), localToken);
          }),
          EditorView.theme({
            "&": { backgroundColor: "transparent" },
            ".cm-scroller": { overflow: "visible" },
          }),
        ],
      });

      viewRef.current = new EditorView({ state, parent: hostRef.current });
      suppressYUpdate = false;
      setDirty(false);
      setFrontmatter(parseFrontmatter(initialText));
      setMetaPopover(null);
      const trimmed = initialText.trim();
      setStats({
        words: trimmed ? trimmed.split(/\s+/).length : 0,
        chars: initialText.length,
      });
    };

    (async () => {
      let initial = initialContentRef.current;
      try {
        const persisted = await ipc.loadYjsState(docId, epoch);
        if (cancelled) return;
        const frames = [
          ...(persisted.snapshot ? [persisted.snapshot] : []),
          ...persisted.updates,
        ];
        if (frames.length > 0) {
          for (const frame of frames) {
            Y.applyUpdate(ydoc, frame, "persistence");
          }
          lastUpdateIdRef.current = persisted.lastUpdateId ?? null;
          initial = yText.toString();
        } else {
          ydoc.transact(() => yText.insert(0, initialContentRef.current), "init");
        }
      } catch {
        ydoc.transact(() => yText.insert(0, initialContentRef.current), "init");
      }
      mountEditor(initial);
    })();

    return () => {
      cancelled = true;
      yText.unobserve(onYTextChange);
      ydoc.off("update", onYUpdate);
      undoMgr.destroy();
      ydoc.destroy();
      viewRef.current?.destroy();
      viewRef.current = null;
      ydocRef.current = null;
      undoMgrRef.current = null;
    };
    // Intentionally excludes `noteContent` so post-save refreshes never remount the editor.
  }, [activePath, docId, epoch]);

  if (!activeFile) {
    return (
      <div className="sb-empty-state">
        <p style={{ margin: 0, fontSize: 14, color: "var(--sb-muted)" }}>
          Select a note, or press ⌘N to create one.
        </p>
      </div>
    );
  }

  const folderParts = activeFile.path.split(/[\\/]/).slice(0, -1);

  return (
    <div className={`sb-editor-wrap${focusMode ? " focus" : ""}`}>
      <div className="sb-editor-inner">
        {folderParts.length > 0 && (
          <div className="sb-breadcrumbs">{folderParts.join(" / ")}</div>
        )}

        <h1 className="sb-note-title">
          {noteTitleFromPath(activeFile.path)}
          {dirty ? <span className="sb-dirty-dot" title="Unsaved changes" /> : null}
        </h1>

        <div className="sb-chip-row">
          <button
            type="button"
            className={`sb-chip${metaPopover === "tags" ? " active" : ""}`}
            title="Add tags"
            onClick={() => {
              setTagDraft("");
              setMetaPopover((p) => (p === "tags" ? null : "tags"));
            }}
          >
            <Tag size={12} /> Add tags
          </button>
          <button
            type="button"
            className={`sb-chip${metaPopover === "property" ? " active" : ""}`}
            title="Add property"
            onClick={() => {
              setPropKeyDraft("");
              setPropValDraft("");
              setMetaPopover((p) => (p === "property" ? null : "property"));
            }}
          >
            <Plus size={12} /> Add property
          </button>
          <button
            type="button"
            className={`sb-chip${metaPopover === "date" ? " active" : ""}`}
            title="Add date"
            onClick={() => {
              setDateDraft(frontmatter.date || todayIsoDate());
              setMetaPopover((p) => (p === "date" ? null : "date"));
            }}
          >
            <Calendar size={12} /> {frontmatter.date || "Add date"}
          </button>
          <span className="sb-chip-spacer" />
          {onToggleFocusMode && (
            <button
              type="button"
              className="sb-chip"
              onClick={onToggleFocusMode}
              title={focusMode ? "Exit Focus Mode" : "Focus Mode"}
            >
              {focusMode ? <Minimize2 size={12} /> : <Maximize2 size={12} />}
              {focusMode ? "Exit focus" : "Focus"}
            </button>
          )}
          <button
            type="button"
            className="sb-chip save"
            onClick={() => void persistSnapshot()}
            title="Save (Ctrl+S)"
          >
            <Save size={12} /> Save
          </button>
        </div>

        {metaPopover === "tags" && (
          <form
            className="sb-meta-popover"
            onSubmit={(e) => {
              e.preventDefault();
              applyDocTransform((doc) => upsertFrontmatterTag(doc, tagDraft));
              setTagDraft("");
              setMetaPopover(null);
            }}
          >
            <input
              className="sb-input"
              placeholder="Add tag(s), e.g. research, ideas"
              aria-label="Tag name"
              value={tagDraft}
              onChange={(e) => setTagDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") setMetaPopover(null);
              }}
              autoFocus
            />
            <button type="submit" className="sb-btn sb-btn-primary">
              Add
            </button>
            <button
              type="button"
              className="sb-icon-btn sb-dialog-close"
              aria-label="Close"
              onClick={() => setMetaPopover(null)}
            >
              <X size={14} />
            </button>
            {suggestedTags.length > 0 && (
              <div className="sb-meta-suggestions">
                {suggestedTags
                  .filter((t) => !frontmatter.tags.includes(t.replace(/^#/, "")))
                  .slice(0, 8)
                  .map((t) => {
                    const clean = t.replace(/^#/, "");
                    return (
                      <button
                        key={clean}
                        type="button"
                        className="sb-meta-suggest-chip"
                        onClick={() => {
                          applyDocTransform((doc) => upsertFrontmatterTag(doc, clean));
                          setMetaPopover(null);
                        }}
                      >
                        #{clean}
                      </button>
                    );
                  })}
              </div>
            )}
          </form>
        )}

        {metaPopover === "property" && (
          <form
            className="sb-meta-popover"
            onSubmit={(e) => {
              e.preventDefault();
              if (!propKeyDraft.trim()) return;
              applyDocTransform((doc) =>
                upsertFrontmatterProperty(doc, propKeyDraft, propValDraft)
              );
              setPropKeyDraft("");
              setPropValDraft("");
              setMetaPopover(null);
            }}
          >
            <input
              className="sb-input"
              placeholder="Property name"
              aria-label="Property name"
              value={propKeyDraft}
              onChange={(e) => setPropKeyDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") setMetaPopover(null);
              }}
              autoFocus
            />
            <input
              className="sb-input"
              placeholder="Value"
              aria-label="Property value"
              value={propValDraft}
              onChange={(e) => setPropValDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") setMetaPopover(null);
              }}
            />
            <button type="submit" className="sb-btn sb-btn-primary">
              Add
            </button>
            <button
              type="button"
              className="sb-icon-btn sb-dialog-close"
              aria-label="Close"
              onClick={() => setMetaPopover(null)}
            >
              <X size={14} />
            </button>
            {suggestedKeys.length > 0 && (
              <div className="sb-meta-suggestions">
                {suggestedKeys.slice(0, 8).map((k) => (
                  <button
                    key={k}
                    type="button"
                    className="sb-meta-suggest-chip"
                    onClick={() => setPropKeyDraft(k)}
                  >
                    {k}
                  </button>
                ))}
              </div>
            )}
          </form>
        )}

        {metaPopover === "date" && (
          <form
            className="sb-meta-popover"
            onSubmit={(e) => {
              e.preventDefault();
              if (!dateDraft.trim()) return;
              applyDocTransform((doc) => upsertFrontmatterProperty(doc, "date", dateDraft));
              setMetaPopover(null);
            }}
          >
            <input
              type="date"
              className="sb-input"
              aria-label="Note date"
              value={dateDraft}
              onChange={(e) => setDateDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") setMetaPopover(null);
              }}
              autoFocus
            />
            <button type="submit" className="sb-btn sb-btn-primary">
              Set date
            </button>
            {frontmatter.date && (
              <button
                type="button"
                className="sb-btn"
                onClick={() => {
                  applyDocTransform((doc) => removeFrontmatterProperty(doc, "date"));
                  setMetaPopover(null);
                }}
              >
                Clear
              </button>
            )}
            <button
              type="button"
              className="sb-icon-btn sb-dialog-close"
              aria-label="Close"
              onClick={() => setMetaPopover(null)}
            >
              <X size={14} />
            </button>
          </form>
        )}

        {(frontmatter.tags.length > 0 || frontmatter.properties.length > 0) && (
          <div className="sb-meta-chips">
            {frontmatter.tags.map((tag) => (
              <span key={`tag-${tag}`} className="sb-meta-chip is-tag">
                <span>#{tag}</span>
                <button
                  type="button"
                  className="sb-meta-chip-remove"
                  aria-label={`Remove tag ${tag}`}
                  onClick={() => applyDocTransform((doc) => removeFrontmatterTag(doc, tag))}
                >
                  <X size={11} />
                </button>
              </span>
            ))}
            {frontmatter.properties.map((prop) => (
              <span key={`prop-${prop.key}`} className="sb-meta-chip">
                <strong>{prop.key}:</strong> <span>{prop.value}</span>
                <button
                  type="button"
                  className="sb-meta-chip-remove"
                  aria-label={`Remove property ${prop.key}`}
                  onClick={() =>
                    applyDocTransform((doc) => removeFrontmatterProperty(doc, prop.key))
                  }
                >
                  <X size={11} />
                </button>
              </span>
            ))}
          </div>
        )}

        <div
          ref={hostRef}
          className="sb-cm-host"
          style={{ flex: 1, minHeight: 320, position: "relative" }}
        >
          {emojiMenu && (
            <div
              className="sb-emoji-popover"
              role="listbox"
              aria-label="Emoji suggestions"
              style={{ top: emojiMenu.top, left: emojiMenu.left }}
            >
              {emojiMenu.items.map((item, idx) => (
                <button
                  key={item.shortcode}
                  type="button"
                  role="option"
                  aria-selected={idx === emojiMenu.activeIdx}
                  className={`sb-emoji-option${idx === emojiMenu.activeIdx ? " active" : ""}`}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    insertEmoji(item);
                  }}
                >
                  <span className="sb-emoji-glyph">{item.emoji}</span>
                  <span>:{item.shortcode}:</span>
                </button>
              ))}
            </div>
          )}
        </div>

        <div className="sb-editor-meta-footer">
          <span>{dirty ? "Unsaved changes" : "Saved"}</span>
          <span>
            {stats.words} {stats.words === 1 ? "word" : "words"} · {stats.chars} chars
          </span>
        </div>
      </div>

      <button
        type="button"
        className="sb-backlinks-pill"
        onClick={() => setShowBacklinks((s) => !s)}
      >
        <Link2 size={13} />
        {backlinks.length} backlink{backlinks.length === 1 ? "" : "s"}
      </button>

      {showBacklinks && (
        <div className="sb-backlinks-popover">
          <div className="sb-section-label" style={{ padding: "4px 8px 6px" }}>
            Backlinks
          </div>
          {backlinks.length === 0 ? (
            <div style={{ fontSize: 12.5, color: "var(--sb-muted)", padding: "6px 8px" }}>
              No notes link here yet.
            </div>
          ) : (
            backlinks.map((bl, idx) => (
              <button
                key={bl.path || bl.id || idx}
                type="button"
                className="sb-tree-row"
                onClick={() => {
                  const found = (tree ?? []).find((t) => t.path === bl.path);
                  if (found) void selectFile(found);
                  setShowBacklinks(false);
                }}
              >
                {bl.title || (bl.path ? noteTitleFromPath(bl.path) : "Untitled")}
              </button>
            ))
          )}
        </div>
      )}
    </div>
  );
};
