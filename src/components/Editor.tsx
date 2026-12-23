import React, { useEffect, useState } from "react";
import { Save } from "lucide-react";
import { useAppState } from "../state/appStore";

export const Editor: React.FC = () => {
  const { activeFile, noteContent, saveCurrentNote } = useAppState();
  const [draft, setDraft] = useState(noteContent);

  useEffect(() => {
    setDraft(noteContent);
  }, [noteContent, activeFile?.path]);

  if (!activeFile) {
    return (
      <div style={{ padding: 32, opacity: 0.7 }}>
        Select a note from the sidebar or use Search to open a document.
      </div>
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", padding: "10px 16px", borderBottom: "1px solid var(--benai-line, #e2e2e2)" }}>
        <span style={{ fontWeight: 600 }}>{activeFile.path}</span>
        <button
          type="button"
          className="btn-primary"
          onClick={() => saveCurrentNote(draft)}
          style={{ display: "flex", alignItems: "center", gap: 6 }}
        >
          <Save size={14} /> Save
        </button>
      </div>
      <textarea
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        spellCheck={false}
        style={{
          flex: 1,
          width: "100%",
          border: "none",
          outline: "none",
          padding: 20,
          resize: "none",
          fontFamily: "monospace",
          fontSize: 14,
          background: "transparent",
          color: "inherit",
        }}
      />
    </div>
  );
};
