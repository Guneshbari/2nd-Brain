import React, { useEffect, useRef, useState } from "react";
import { Save } from "lucide-react";
import * as Y from "yjs";
import { Annotation, ChangeSpec, EditorState } from "@codemirror/state";
import {
  drawSelection,
  EditorView,
  highlightActiveLine,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import { defaultKeymap, indentWithTab } from "@codemirror/commands";
import { markdown } from "@codemirror/lang-markdown";
import {
  bracketMatching,
  defaultHighlightStyle,
  foldGutter,
  syntaxHighlighting,
} from "@codemirror/language";
import { highlightSelectionMatches, searchKeymap } from "@codemirror/search";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";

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

/**
 * CodeMirror 6 + Yjs editor aligned with verified `Editor-Cw8vL9CJ.js` lifecycle:
 * - No CodeMirror `history()` extension; undo/redo is driven exclusively by `Y.UndoManager`.
 * - Bidirectional `yText.observe` applies non-local Yjs deltas back into CodeMirror
 *   annotated with `ySyncOrigin` to prevent echo loops.
 * - Remounts only when `activeFile.path`, `docId`, or `epoch` changes (never on
 *   `noteContent` updates such as post-save refreshes).
 */
export const Editor: React.FC = () => {
  const { vault, activeFile, noteContent, saveCurrentNote } = useAppState();
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<EditorView | null>(null);
  const ydocRef = useRef<Y.Doc | null>(null);
  const undoMgrRef = useRef<Y.UndoManager | null>(null);
  const lastUpdateIdRef = useRef<number | null>(null);
  const initialContentRef = useRef<string>(noteContent);
  const [dirty, setDirty] = useState(false);

  // Keep latest noteContent available at mount time without triggering remounts on change.
  initialContentRef.current = noteContent;

  const docId = activeFile?.id ?? activeFile?.path ?? null;
  const activePath = activeFile?.path ?? null;
  const epoch = vault?.epoch ?? null;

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
          lineNumbers(),
          foldGutter(),
          drawSelection(),
          highlightActiveLine(),
          bracketMatching(),
          highlightSelectionMatches(),
          markdown(),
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
            ydoc.transact(() => applyTextDiff(yText, next), localToken);
          }),
          EditorView.theme({
            "&": { height: "100%", fontSize: "14px", backgroundColor: "transparent" },
            ".cm-scroller": {
              overflow: "auto",
              fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
            },
            ".cm-content": { padding: "16px 20px" },
          }),
        ],
      });

      viewRef.current = new EditorView({ state, parent: hostRef.current });
      suppressYUpdate = false;
      setDirty(false);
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
      <div style={{ padding: 32, opacity: 0.7 }}>
        Select a note from the sidebar or use Search to open a document.
      </div>
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          padding: "10px 16px",
          borderBottom: "1px solid var(--benai-line, #e2e2e2)",
        }}
      >
        <span style={{ fontWeight: 600 }}>
          {activeFile.path}
          {dirty ? " •" : ""}
        </span>
        <button
          type="button"
          className="btn-primary"
          onClick={() => void persistSnapshot()}
          style={{ display: "flex", alignItems: "center", gap: 6 }}
        >
          <Save size={14} /> Save
        </button>
      </div>
      <div ref={hostRef} style={{ flex: 1, minHeight: 0, overflow: "hidden" }} />
    </div>
  );
};
