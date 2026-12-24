import React, { useEffect, useState } from "react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";

// Verified constants from recovered viewer chunks:
// DataTable-CaemzfUl.js: MAX_ROWS = 2000, MAX_COLS = 200
// CodeView-C6Ek4S9f.js / XlsxView-BlSzIq_v.js: 10 * 1024 * 1024 (10 MB)
export const DATA_TABLE_MAX_ROWS = 2000;
export const DATA_TABLE_MAX_COLS = 200;
export const VIEWER_MAX_BYTES = 10 * 1024 * 1024;

export const DataTable: React.FC<{
  rows: string[][];
  totalRows?: number;
  totalCols?: number;
  note?: string;
}> = ({ rows, totalRows, totalCols, note }) => {
  const actualRows = totalRows ?? rows.length;
  const actualCols = totalCols ?? (rows[0]?.length ?? 0);
  const shownCols = Math.min(actualCols, DATA_TABLE_MAX_COLS);
  const header = rows[0] ?? [];
  const body = rows.slice(1, DATA_TABLE_MAX_ROWS + 1);
  const notes: string[] = [];
  if (actualRows > rows.length) {
    notes.push(`Showing the first ${rows.length.toLocaleString()} of ${actualRows.toLocaleString()} rows`);
  }
  if (actualCols > shownCols) {
    notes.push(`Showing the first ${shownCols.toLocaleString()} of ${actualCols.toLocaleString()} columns`);
  }
  if (note) notes.push(note);

  return (
    <div style={{ overflow: "auto", height: "100%", padding: 12 }}>
      {notes.length > 0 && (
        <div style={{ fontSize: 12, opacity: 0.75, marginBottom: 8 }}>{notes.join(" · ")}</div>
      )}
      <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 13 }}>
        <thead>
          <tr>
            {header.slice(0, shownCols).map((cell, i) => (
              <th
                key={i}
                style={{
                  textAlign: "left",
                  padding: "6px 8px",
                  borderBottom: "1px solid var(--benai-line, #e2e2e2)",
                  fontWeight: 600,
                }}
              >
                {cell}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {body.map((row, ri) => (
            <tr key={ri}>
              {row.slice(0, shownCols).map((cell, ci) => (
                <td
                  key={ci}
                  style={{
                    padding: "5px 8px",
                    borderBottom: "1px solid var(--benai-line, #eee)",
                  }}
                >
                  {cell}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
};

export const CsvView: React.FC<{ path: string; text: string }> = ({ path, text }) => {
  const delimiter = /\.tsv$/i.test(path) ? "\t" : ",";
  const allRows = text
    .split(/\r?\n/)
    .filter((line) => line.length > 0)
    .map((line) => line.split(delimiter));
  const capped = allRows.slice(0, DATA_TABLE_MAX_ROWS + 1);
  return <DataTable rows={capped} totalRows={allRows.length} totalCols={allRows[0]?.length ?? 0} />;
};

export const CodeView: React.FC<{ path: string; text: string }> = ({ path, text }) => (
  <div style={{ padding: 16, height: "100%", overflow: "auto" }}>
    <div style={{ fontSize: 12, opacity: 0.7, marginBottom: 8 }}>{path}</div>
    <pre style={{ margin: 0, fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace", fontSize: 13 }}>
      {text}
    </pre>
  </div>
);

export const AudioView: React.FC<{ path: string; src?: string }> = ({ path, src }) => (
  <div style={{ padding: 24 }}>
    <h3 style={{ marginBottom: 12 }}>{path}</h3>
    {src ? <audio controls src={src} style={{ width: "100%" }} /> : <div>Audio preview unavailable without media source URL.</div>}
  </div>
);

export const VideoView: React.FC<{ path: string; src?: string }> = ({ path, src }) => (
  <div style={{ padding: 24 }}>
    <h3 style={{ marginBottom: 12 }}>{path}</h3>
    {src ? <video controls src={src} style={{ maxWidth: "100%", maxHeight: "70vh" }} /> : <div>Video preview unavailable without media source URL.</div>}
  </div>
);

export const DocxView: React.FC<{ path: string; text: string | null }> = ({ path, text }) => (
  <div style={{ padding: 24, overflow: "auto", height: "100%" }}>
    <h3 style={{ marginBottom: 12 }}>{path}</h3>
    <pre style={{ whiteSpace: "pre-wrap", fontFamily: "inherit" }}>
      {text ?? "No extracted DOCX text available yet."}
    </pre>
  </div>
);

export const XlsxView: React.FC<{ path: string; text: string | null }> = ({ path, text }) => (
  <div style={{ padding: 24, overflow: "auto", height: "100%" }}>
    <h3 style={{ marginBottom: 12 }}>{path}</h3>
    <pre style={{ whiteSpace: "pre-wrap", fontFamily: "ui-monospace, monospace", fontSize: 13 }}>
      {text ?? "No extracted XLSX text available yet."}
    </pre>
  </div>
);

export const GraphView: React.FC = () => {
  const [edges, setEdges] = useState<unknown[]>([]);

  useEffect(() => {
    ipc.graphEdges().then(setEdges).catch(() => setEdges([]));
  }, []);

  return (
    <div style={{ padding: 24 }}>
      <h2 style={{ fontSize: 18, marginBottom: 12 }}>Knowledge Graph</h2>
      <p style={{ opacity: 0.7, marginBottom: 16 }}>
        {edges.length} indexed edge(s). Cytoscape/dagre canvas reconstruction pending Stage 4.
      </p>
      <pre style={{ fontSize: 12, opacity: 0.85, overflow: "auto", maxHeight: 400 }}>
        {JSON.stringify(edges.slice(0, 50), null, 2)}
      </pre>
    </div>
  );
};

export const DocumentViewer: React.FC<{ path?: string }> = ({ path }) => {
  const { activeFile } = useAppState();
  const targetPath = path ?? activeFile?.path ?? null;
  const [text, setText] = useState<string | null>(null);

  useEffect(() => {
    if (!targetPath) {
      setText(null);
      return;
    }
    ipc.getFileText(targetPath).then(setText).catch(() => setText(null));
  }, [targetPath]);

  if (!targetPath) return <div style={{ padding: 24, opacity: 0.7 }}>No document selected.</div>;

  const lower = targetPath.toLowerCase();
  if (lower.endsWith(".csv") || lower.endsWith(".tsv")) {
    return <CsvView path={targetPath} text={text ?? ""} />;
  }
  if (lower.endsWith(".docx")) {
    return <DocxView path={targetPath} text={text} />;
  }
  if (lower.endsWith(".xlsx")) {
    return <XlsxView path={targetPath} text={text} />;
  }
  if (/\.(mp3|wav|m4a|ogg|aac|flac)$/.test(lower)) {
    return <AudioView path={targetPath} />;
  }
  if (/\.(mp4|m4v|mov|webm|mkv)$/.test(lower)) {
    return <VideoView path={targetPath} />;
  }
  return <CodeView path={targetPath} text={text ?? "No extracted text available."} />;
};
