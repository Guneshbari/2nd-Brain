import React, { useEffect, useRef, useState } from "react";
import { Save } from "lucide-react";
import * as Y from "yjs";
import { EditorState } from "@codemirror/state";
import {
  drawSelection,
  EditorView,
  highlightActiveLine,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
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
  while (prevEnd > start && nextEnd > start && prev.charCodeAt(prevEnd - 1) === next.charCodeAt(nextEnd - 1)) {
    prevEnd--;
    nextEnd--;
  }
  if (prevEnd > start) yText.delete(start, prevEnd - start);
  if (nextEnd > start) yText.insert(start, next.slice(start, nextEnd));
}

export const Editor: React.FC = () => {
  const { vault, activeFile, noteContent, saveCurrentNote } = useAppState();
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<EditorView | null>(null);
  const ydocRef = useRef<Y.Doc | null>(null);
  const undoMgrRef = useRef<Y.UndoManager | null>(null);
  const lastUpdateIdRef = useRef<number | null>(null);
  const [dirty, setDirty] = useState(false);

  const docId = activeFile?.id ?? activeFile?.path ?? null;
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
    if (!hostRef.current || !activeFile || !docId) return;

    let cancelled = false;
    const ydoc = new Y.Doc();
    const yText = ydoc.getText("content");
    const undoMgr = new Y.UndoManager(yText, { trackedOrigins: new Set(["cm-local"]) });
    ydocRef.current = ydoc;
    undoMgrRef.current = undoMgr;
    lastUpdateIdRef.current = null;

    let suppressYUpdate = true;
    const onYUpdate = (update: Uint8Array, origin: unknown) => {
      if (suppressYUpdate || origin !== "cm-local") return;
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
          history(),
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
                  const next = yText.toString();
                  viewRef.current?.dispatch({
                    changes: { from: 0, to: viewRef.current.state.doc.length, insert: next },
                  });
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
                  const next = yText.toString();
                  viewRef.current?.dispatch({
                    changes: { from: 0, to: viewRef.current.state.doc.length, insert: next },
                  });
                  return true;
                }
                return false;
              },
            },
            ...defaultKeymap,
            ...historyKeymap,
            ...searchKeymap,
            indentWithTab,
          ]),
          EditorView.updateListener.of((update) => {
            if (!update.docChanged) return;
            const next = update.state.doc.toString();
            setDirty(true);
            ydoc.transact(() => applyTextDiff(yText, next), "cm-local");
          }),
          EditorView.theme({
            "&": { height: "100%", fontSize: "14px", backgroundColor: "transparent" },
            ".cm-scroller": { overflow: "auto", fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace" },
            ".cm-content": { padding: "16px 20px" },
          }),
        ],
      });

      viewRef.current = new EditorView({ state, parent: hostRef.current });
      suppressYUpdate = false;
      setDirty(false);
    };

    (async () => {
      let initial = noteContent;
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
          ydoc.transact(() => yText.insert(0, noteContent), "init");
        }
      } catch {
        ydoc.transact(() => yText.insert(0, noteContent), "init");
      }
      mountEditor(initial);
    })();

    return () => {
      cancelled = true;
      ydoc.off("update", onYUpdate);
      undoMgr.destroy();
      ydoc.destroy();
      viewRef.current?.destroy();
      viewRef.current = null;
      ydocRef.current = null;
      undoMgrRef.current = null;
    };
  }, [activeFile?.path, docId, epoch, noteContent]);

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
