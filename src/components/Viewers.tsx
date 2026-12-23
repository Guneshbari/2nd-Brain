import React, { useEffect, useState } from "react";
import { ipc } from "../api/ipc";

export const GraphView: React.FC = () => {
  const [edges, setEdges] = useState<unknown[]>([]);

  useEffect(() => {
    ipc.graphEdges().then((res) => setEdges(Array.isArray(res) ? res : [])).catch(() => setEdges([]));
  }, []);

  return (
    <div style={{ padding: 20 }}>
      <h2 style={{ marginTop: 0 }}>Knowledge Graph</h2>
      <p style={{ opacity: 0.7, fontSize: 13 }}>Loaded {edges.length} link edges from vault index.</p>
      <pre style={{ fontSize: 12, overflow: "auto", maxHeight: 400 }}>
        {JSON.stringify(edges.slice(0, 50), null, 2)}
      </pre>
    </div>
  );
};

export const DocumentViewer: React.FC<{ path: string }> = ({ path }) => {
  const [extractedText, setExtractedText] = useState<string | null>(null);
  const ext = (path.split(".").pop() || "").toLowerCase();

  useEffect(() => {
    ipc.getFileText(path).then(setExtractedText).catch(() => setExtractedText(null));
  }, [path]);

  return (
    <div style={{ padding: 20 }}>
      <h2 style={{ marginTop: 0 }}>Viewer ({ext.toUpperCase()})</h2>
      <div style={{ fontSize: 12, opacity: 0.7, marginBottom: 12 }}>{path}</div>
      {ext === "mp3" || ext === "wav" || ext === "ogg" ? (
        <div>Audio preview placeholder for {path}</div>
      ) : (
        <pre style={{ whiteSpace: "pre-wrap", fontSize: 13 }}>
          {extractedText ?? "No extracted text cached yet for this attachment."}
        </pre>
      )}
    </div>
  );
};
