import React, { useEffect, useRef, useState } from "react";
import { Calendar, FileText, Link2, Maximize2, Minimize2, Plus, Save, Tag } from "lucide-react";
import * as Y from "yjs";
import { Annotation, ChangeSpec, EditorState, RangeSetBuilder } from "@codemirror/state";
import {
  Decoration,
  DecorationSet,
  drawSelection,
  EditorView,
  keymap,
  ViewPlugin,
  ViewUpdate,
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

const ySyncOrigin = Annotation.define<symbol>();

const wikilinkDeco = Decoration.mark({ class: "cm-wikilink" });
const headingDeco = Decoration.mark({ class: "cm-md-heading" });
const boldDeco = Decoration.mark({ class: "cm-md-bold" });
const italicDeco = Decoration.mark({ class: "cm-md-italic" });
const strikeDeco = Decoration.mark({ class: "cm-md-strike" });
const codeDeco = Decoration.mark({ class: "cm-md-code" });
const quoteDeco = Decoration.mark({ class: "cm-md-quote" });
const mdLinkDeco = Decoration.mark({ class: "cm-md-link" });
const taskDeco = Decoration.mark({ class: "cm-md-task" });

function buildPreviewDecorations(view: EditorView): DecorationSet {
  const ranges: Array<{ from: number; to: number; deco: Decoration }> = [];
  for (const { from, to } of view.visibleRanges) {
    const text = view.state.doc.sliceString(from, to);
    const addMatches = (regex: RegExp, deco: Decoration) => {
      regex.lastIndex = 0;
      let m: RegExpExecArray | null;
      while ((m = regex.exec(text)) !== null) {
        if (m[0].length === 0) break;
        ranges.push({ from: from + m.index, to: from + m.index + m[0].length, deco });
      }
    };
    addMatches(/^\s{0,3}#{1,6}\s+.+$/gm, headingDeco);
    addMatches(/^\s{0,3}>\s+.+$/gm, quoteDeco);
    addMatches(/^\s*[-*+]\s+\[[ xX]\]/gm, taskDeco);
    addMatches(/\[\[[^\]]+\]\]/g, wikilinkDeco);
    addMatches(/\[[^\]\n]+\]\([^)\n]+\)/g, mdLinkDeco);
    addMatches(/\*\*[^*\n]+\*\*/g, boldDeco);
    addMatches(/~~[^~\n]+~~/g, strikeDeco);
    addMatches(/`[^`\n]+`/g, codeDeco);
    addMatches(/(^|[^*])\*[^*\n]+\*(?!\*)/g, italicDeco);
  }
  ranges.sort((a, b) => a.from - b.from || a.to - b.to);
  const builder = new RangeSetBuilder<Decoration>();
  for (const r of ranges) {
    builder.add(r.from, r.to, r.deco);
  }
  return builder.finish();
}

const markdownPreviewPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = buildPreviewDecorations(view);
    }
    update(update: ViewUpdate) {
      if (update.docChanged || update.viewportChanged) {
        this.decorations = buildPreviewDecorations(update.view);
      }
    }
  },
  { decorations: (v) => v.decorations }
);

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
          markdownPreviewPlugin,
          syntaxHighlighting(defaultHighlightStyle, { fallback: true }),
          EditorView.lineWrapping,
          keymap.of([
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
            if (!update.docChanged) return;
            const fromYSync = update.transactions.some(
              (tr) => tr.annotation(ySyncOrigin) === localToken
            );
            if (fromYSync) return;
            const next = update.state.doc.toString();
            setDirty(true);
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
        <div className="sb-empty-icon">
          <FileText size={20} />
        </div>
        <div style={{ fontSize: 15.5, fontWeight: 600, color: "var(--sb-text)" }}>
          No note selected
        </div>
        <div style={{ fontSize: 13, maxWidth: 320, lineHeight: 1.5 }}>
          Choose a document from the sidebar, create a new note, or press Ctrl+K to jump anywhere.
        </div>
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
          <button type="button" className="sb-chip" title="Add tags">
            <Tag size={12} /> Add tags
          </button>
          <button type="button" className="sb-chip" title="Add property">
            <Plus size={12} /> Add property
          </button>
          <button type="button" className="sb-chip" title="Add date">
            <Calendar size={12} /> Add date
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

        <div ref={hostRef} className="sb-cm-host" style={{ flex: 1, minHeight: 320 }} />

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
