import React, { useEffect, useState } from "react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";
import { parseXlsxSheets, type ParsedSheet } from "../utils/xlsxPreview";

// Verified constants from recovered Agent Brain 0.1.127 viewer chunks:
export const DATA_TABLE_MAX_ROWS = 2000; // DataTable-CaemzfUl.js
export const DATA_TABLE_MAX_COLS = 200; // DataTable-CaemzfUl.js
export const MAX_CODE_BYTES = 10 * 1024 * 1024; // CodeView-C6Ek4S9f.js
export const MAX_CSV_BYTES = 5 * 1024 * 1024; // CsvView-BNXAuqtg.js
export const DOCX_CONFIRM_BYTES = 10 * 1024 * 1024; // DocxView-BbEsvYQR.js
export const XLSX_CONFIRM_BYTES = 10 * 1024 * 1024; // XlsxView-BlSzIq_v.js

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function mimeForPath(path: string): string {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  switch (ext) {
    case "mp3":
      return "audio/mpeg";
    case "wav":
      return "audio/wav";
    case "m4a":
      return "audio/mp4";
    case "ogg":
      return "audio/ogg";
    case "aac":
      return "audio/aac";
    case "flac":
      return "audio/flac";
    case "mp4":
    case "m4v":
      return "video/mp4";
    case "mov":
      return "video/quicktime";
    case "webm":
      return "video/webm";
    case "mkv":
      return "video/x-matroska";
    default:
      return "application/octet-stream";
  }
}

export function engineCanPlay(kind: "audio" | "video", mime: string): boolean {
  if (typeof document === "undefined") return true;
  try {
    const el = document.createElement(kind);
    if (typeof el.canPlayType !== "function") return true;
    return el.canPlayType(mime) !== "";
  } catch {
    return true;
  }
}

export interface ParsedCsv {
  rows: string[][];
  totalRows: number;
  totalCols: number;
  truncated: boolean;
}

/**
 * Exact port of CSV/TSV parser `W` from `CsvView-BNXAuqtg.js`:
 * - Strips UTF-8 BOM
 * - Supports quoted fields, `""` escaped quotes, embedded delimiters/newlines
 * - Handles `\r\n`, `\r`, and `\n` line endings
 */
export function parseCsv(
  raw: string,
  options: { delimiter?: string; maxRows?: number; maxCols?: number } = {}
): ParsedCsv {
  const delimiter = options.delimiter ?? ",";
  const maxRows = options.maxRows ?? Infinity;
  const maxCols = options.maxCols ?? Infinity;
  const text = raw.charCodeAt(0) === 0xfeff ? raw.slice(1) : raw;

  const rows: string[][] = [];
  let totalRows = 0;
  let totalCols = 0;
  let colTruncated = false;
  let currentRow: string[] = [];
  let colIdx = 0;
  let field = "";
  let rowHasContent = false;
  let atFieldStart = true;

  const canPushRow = () => rows.length < maxRows;
  const pushField = () => {
    colIdx += 1;
    if (colIdx <= maxCols) {
      if (canPushRow()) currentRow.push(field);
    } else {
      colTruncated = true;
    }
    field = "";
    atFieldStart = true;
  };
  const pushRow = () => {
    pushField();
    totalRows += 1;
    if (colIdx > totalCols) totalCols = colIdx;
    if (canPushRow()) rows.push(currentRow);
    currentRow = [];
    colIdx = 0;
    rowHasContent = false;
  };

  let i = 0;
  const len = text.length;
  while (i < len) {
    const ch = text[i];
    if (ch === '"' && atFieldStart) {
      rowHasContent = true;
      i += 1;
      let start = i;
      for (;;) {
        const quote = text.indexOf('"', i);
        if (quote === -1) {
          field += text.slice(start);
          i = len;
          break;
        }
        if (text[quote + 1] === '"') {
          field += text.slice(start, quote + 1);
          i = quote + 2;
          start = i;
          continue;
        }
        field += text.slice(start, quote);
        i = quote + 1;
        break;
      }
      atFieldStart = false;
      continue;
    }
    if (text.startsWith(delimiter, i)) {
      rowHasContent = true;
      pushField();
      i += delimiter.length;
      continue;
    }
    if (ch === "\n" || ch === "\r") {
      pushRow();
      i += ch === "\r" && text[i + 1] === "\n" ? 2 : 1;
      continue;
    }
    let j = i;
    while (j < len) {
      const c = text[j];
      if (c === "\n" || c === "\r" || text.startsWith(delimiter, j)) break;
      j += 1;
    }
    field += text.slice(i, j);
    rowHasContent = true;
    atFieldStart = false;
    i = j;
  }

  if (rowHasContent || field !== "" || colIdx > 0) {
    pushRow();
  }

  return { rows, totalRows, totalCols, truncated: colTruncated || totalRows > rows.length };
}

const FileFallback: React.FC<{ path: string; reason: string }> = ({ path, reason }) => (
  <div className="file-preview-fallback" style={{ padding: 24 }}>
    <h3 style={{ marginBottom: 8 }}>{path}</h3>
    <p style={{ opacity: 0.8 }}>{reason}</p>
  </div>
);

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
  const footerParts: string[] = [];

  if (actualRows > rows.length) {
    footerParts.push(
      `Showing the first ${rows.length.toLocaleString()} of ${actualRows.toLocaleString()} rows`
    );
  } else {
    footerParts.push(`${actualRows.toLocaleString()} ${actualRows === 1 ? "row" : "rows"}`);
  }
  if (actualCols > shownCols) {
    footerParts.push(
      `first ${shownCols.toLocaleString()} of ${actualCols.toLocaleString()} columns`
    );
  }
  if (note) footerParts.push(note);

  if (rows.length === 0) {
    return (
      <div className="file-table-wrap" style={{ padding: 16 }}>
        <p className="file-table-empty">This file has no rows.</p>
      </div>
    );
  }

  return (
    <div className="file-table-wrap" style={{ display: "flex", flexDirection: "column", height: "100%" }}>
      <div className="file-table-scroll" style={{ overflow: "auto", flex: 1 }}>
        <table className="file-table" style={{ width: "100%", borderCollapse: "collapse", fontSize: 13 }}>
          <thead>
            <tr>
              <th className="file-table-gutter" scope="col">#</th>
              {header.slice(0, shownCols).map((cell, i) => (
                <th
                  key={i}
                  scope="col"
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
                <td className="file-table-gutter">{ri + 2}</td>
                {Array.from({ length: Math.min(Math.max(header.length, row.length), shownCols) }, (_, ci) => (
                  <td
                    key={ci}
                    style={{
                      padding: "5px 8px",
                      borderBottom: "1px solid var(--benai-line, #eee)",
                    }}
                  >
                    {row[ci] ?? ""}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="file-table-footer" style={{ fontSize: 12, opacity: 0.75, padding: "6px 12px" }}>
        {footerParts.join(" · ")}
      </div>
    </div>
  );
};

export const CsvView: React.FC<{ path: string; text?: string }> = ({ path, text }) => {
  const { vault } = useAppState();
  const epoch = vault?.epoch ?? null;
  const [parsed, setParsed] = useState<ParsedCsv | null>(() =>
    text !== undefined
      ? parseCsv(text, {
          delimiter: /\.tsv$/i.test(path) ? "\t" : ",",
          maxRows: DATA_TABLE_MAX_ROWS,
          maxCols: DATA_TABLE_MAX_COLS,
        })
      : null
  );
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (text !== undefined) {
      setError(null);
      setParsed(
        parseCsv(text, {
          delimiter: /\.tsv$/i.test(path) ? "\t" : ",",
          maxRows: DATA_TABLE_MAX_ROWS,
          maxCols: DATA_TABLE_MAX_COLS,
        })
      );
      return;
    }
    let cancelled = false;
    setParsed(null);
    setError(null);
    (async () => {
      try {
        const stat = (await ipc.fileStat(path, epoch)) as { size?: number } | null;
        if (cancelled) return;
        if (stat && typeof stat.size === "number" && stat.size > MAX_CSV_BYTES) {
          setError(
            `This file is larger than ${Math.round(MAX_CSV_BYTES / (1024 * 1024))} MB, too big to open as a table here.`
          );
          return;
        }
        const bytes = await ipc.readBinaryFile(path, epoch);
        if (cancelled) return;
        const decoded = new TextDecoder("utf-8").decode(bytes);
        setParsed(
          parseCsv(decoded, {
            delimiter: /\.tsv$/i.test(path) ? "\t" : ",",
            maxRows: DATA_TABLE_MAX_ROWS,
            maxCols: DATA_TABLE_MAX_COLS,
          })
        );
      } catch {
        if (!cancelled) setError("Couldn't read this file.");
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [path, text, epoch]);

  if (error) return <FileFallback path={path} reason={error} />;
  if (!parsed) return <div className="editor-empty" style={{ padding: 24 }}>Loading…</div>;
  return (
    <div className="file-preview file-preview-csv" data-viewer="csv" style={{ height: "100%" }}>
      <DataTable rows={parsed.rows} totalRows={parsed.totalRows} totalCols={parsed.totalCols} />
    </div>
  );
};

export const CodeView: React.FC<{ path: string; text?: string }> = ({ path, text }) => {
  const { vault } = useAppState();
  const epoch = vault?.epoch ?? null;
  const [content, setContent] = useState<string | null>(text ?? null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (text !== undefined) {
      if (text.length > MAX_CODE_BYTES) {
        setError(
          `This file is larger than ${Math.round(MAX_CODE_BYTES / (1024 * 1024))} MB, too big to open here.`
        );
        setContent(null);
      } else {
        setError(null);
        setContent(text);
      }
      return;
    }
    let cancelled = false;
    setContent(null);
    setError(null);
    (async () => {
      try {
        const stat = (await ipc.fileStat(path, epoch)) as { size?: number } | null;
        if (cancelled) return;
        if (stat && typeof stat.size === "number" && stat.size > MAX_CODE_BYTES) {
          setError(
            `This file is larger than ${Math.round(MAX_CODE_BYTES / (1024 * 1024))} MB, too big to open here.`
          );
          return;
        }
        const bytes = await ipc.readBinaryFile(path, epoch);
        if (cancelled) return;
        setContent(new TextDecoder("utf-8").decode(bytes));
      } catch {
        if (!cancelled) setError("Couldn't read this file.");
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [path, text, epoch]);

  if (error) return <FileFallback path={path} reason={error} />;
  if (content === null) return <div className="editor-empty" style={{ padding: 24 }}>Loading…</div>;
  return (
    <div className="file-preview file-preview-code" data-viewer="code" style={{ padding: 16, height: "100%", overflow: "auto" }}>
      <div style={{ fontSize: 12, opacity: 0.7, marginBottom: 8 }}>{path}</div>
      <pre style={{ margin: 0, fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace", fontSize: 13 }}>
        {content}
      </pre>
    </div>
  );
};

function useLocalMediaUrl(path: string, explicitSrc?: string) {
  const { vault } = useAppState();
  const epoch = vault?.epoch ?? null;
  const [state, setState] = useState<
    { kind: "loading" } | { kind: "ready"; src: string } | { kind: "error"; reason: string }
  >(() => (explicitSrc ? { kind: "ready", src: explicitSrc } : { kind: "loading" }));

  useEffect(() => {
    if (explicitSrc) {
      setState({ kind: "ready", src: explicitSrc });
      return;
    }
    let cancelled = false;
    let objectUrl: string | null = null;
    setState({ kind: "loading" });
    (async () => {
      try {
        const bytes = await ipc.readBinaryFile(path, epoch);
        if (cancelled) return;
        const mime = mimeForPath(path);
        const copy = new Uint8Array(bytes.byteLength);
        copy.set(bytes);
        objectUrl = URL.createObjectURL(new Blob([copy], { type: mime }));
        setState({ kind: "ready", src: objectUrl });
      } catch {
        if (!cancelled) setState({ kind: "error", reason: "Couldn't read this media file." });
      }
    })();
    return () => {
      cancelled = true;
      if (objectUrl && typeof URL.revokeObjectURL === "function") {
        URL.revokeObjectURL(objectUrl);
      }
    };
  }, [path, explicitSrc, epoch]);

  return state;
}

export const AudioView: React.FC<{ path: string; src?: string }> = ({ path, src }) => {
  const mime = mimeForPath(path);
  const [cantDecode, setCantDecode] = useState(() => !engineCanPlay("audio", mime));
  const media = useLocalMediaUrl(path, src);
  const name = path.split("/").pop() ?? path;

  useEffect(() => {
    setCantDecode(!engineCanPlay("audio", mime));
  }, [path, mime]);

  if (media.kind === "error") return <FileFallback path={path} reason={media.reason} />;
  if (cantDecode) {
    return (
      <FileFallback
        path={path}
        reason={`This system's browser engine can't decode ${mime}. Open it in another player.`}
      />
    );
  }
  return (
    <div className="file-preview file-preview-audio" data-viewer="audio" style={{ padding: 24 }}>
      <div className="file-audio-name" title={path} style={{ fontWeight: 600, marginBottom: 12 }}>
        {name}
      </div>
      {media.kind === "loading" ? (
        <div className="editor-empty">Loading…</div>
      ) : (
        <audio
          className="file-preview-media"
          src={media.src}
          controls
          preload="metadata"
          onError={() => setCantDecode(true)}
          style={{ width: "100%" }}
        />
      )}
    </div>
  );
};

export const VideoView: React.FC<{ path: string; src?: string }> = ({ path, src }) => {
  const mime = mimeForPath(path);
  const [cantDecode, setCantDecode] = useState(() => !engineCanPlay("video", mime));
  const media = useLocalMediaUrl(path, src);

  useEffect(() => {
    setCantDecode(!engineCanPlay("video", mime));
  }, [path, mime]);

  if (media.kind === "error") return <FileFallback path={path} reason={media.reason} />;
  if (cantDecode) {
    return (
      <FileFallback
        path={path}
        reason={`This system's browser engine can't decode ${mime}. Open it in another player.`}
      />
    );
  }
  return (
    <div className="file-preview file-preview-video" data-viewer="video" style={{ padding: 24 }}>
      <h3 style={{ marginBottom: 12 }}>{path}</h3>
      {media.kind === "loading" ? (
        <div className="editor-empty">Loading…</div>
      ) : (
        <video
          className="file-preview-media"
          src={media.src}
          controls
          preload="metadata"
          onError={() => setCantDecode(true)}
          style={{ maxWidth: "100%", maxHeight: "70vh" }}
        />
      )}
    </div>
  );
};

export const DocxView: React.FC<{ path: string; text?: string | null }> = ({ path, text }) => {
  const { vault } = useAppState();
  const epoch = vault?.epoch ?? null;
  const [body, setBody] = useState<string | null>(text ?? null);
  const [confirmSize, setConfirmSize] = useState<number | null>(null);
  const [confirmedPath, setConfirmedPath] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const confirmed = confirmedPath === path;

  useEffect(() => {
    if (text !== undefined) {
      setBody(text);
      setConfirmSize(null);
      setError(null);
      return;
    }
    let cancelled = false;
    setBody(null);
    setConfirmSize(null);
    setError(null);
    (async () => {
      try {
        const stat = (await ipc.fileStat(path, epoch)) as { size?: number } | null;
        if (cancelled) return;
        if (stat && typeof stat.size === "number" && stat.size > DOCX_CONFIRM_BYTES && !confirmed) {
          setConfirmSize(stat.size);
          return;
        }
        const extracted = await ipc.getFileText(path);
        if (!cancelled) setBody(extracted);
      } catch {
        if (!cancelled) setError("Couldn't read this document.");
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [path, text, epoch, confirmed]);

  if (error) return <FileFallback path={path} reason={error} />;
  if (confirmSize !== null) {
    return (
      <div className="file-ask" style={{ padding: 24 }}>
        <p>This document is {formatBytes(confirmSize)}. Rendering it may take a few seconds.</p>
        <button type="button" className="btn-primary" onClick={() => setConfirmedPath(path)}>
          Render anyway
        </button>
      </div>
    );
  }
  return (
    <div className="file-preview file-preview-docx" data-viewer="docx" style={{ padding: 24, overflow: "auto", height: "100%" }}>
      <h3 style={{ marginBottom: 12 }}>{path}</h3>
      <pre style={{ whiteSpace: "pre-wrap", fontFamily: "inherit" }}>
        {body ?? "No extracted DOCX text available yet."}
      </pre>
    </div>
  );
};

export const XlsxView: React.FC<{ path: string; text?: string | null; sheets?: ParsedSheet[] }> = ({
  path,
  text,
  sheets: initialSheets,
}) => {
  const { vault } = useAppState();
  const epoch = vault?.epoch ?? null;
  const [sheets, setSheets] = useState<ParsedSheet[] | null>(initialSheets ?? null);
  const [activeSheet, setActiveSheet] = useState(0);
  const [confirmSize, setConfirmSize] = useState<number | null>(null);
  const [confirmedPath, setConfirmedPath] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const confirmed = confirmedPath === path;

  useEffect(() => {
    if (initialSheets) {
      setSheets(initialSheets);
      setActiveSheet(0);
      setConfirmSize(null);
      setError(null);
      return;
    }
    if (text !== undefined) {
      setSheets(null);
      setConfirmSize(null);
      setError(null);
      return;
    }
    let cancelled = false;
    setSheets(null);
    setActiveSheet(0);
    setConfirmSize(null);
    setError(null);
    (async () => {
      try {
        const stat = (await ipc.fileStat(path, epoch)) as { size?: number } | null;
        if (cancelled) return;
        if (stat && typeof stat.size === "number" && stat.size > XLSX_CONFIRM_BYTES && !confirmed) {
          setConfirmSize(stat.size);
          return;
        }
        const bytes = await ipc.readBinaryFile(path, epoch);
        if (cancelled) return;
        setSheets(parseXlsxSheets(bytes, DATA_TABLE_MAX_ROWS, DATA_TABLE_MAX_COLS));
      } catch {
        if (!cancelled) setError("Couldn't read this workbook.");
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [path, text, initialSheets, epoch, confirmed]);

  if (error) return <FileFallback path={path} reason={error} />;
  if (confirmSize !== null) {
    return (
      <div className="file-ask" style={{ padding: 24 }}>
        <p>This workbook is {formatBytes(confirmSize)}. Reading it may take a few seconds.</p>
        <button type="button" className="btn-primary" onClick={() => setConfirmedPath(path)}>
          Open anyway
        </button>
      </div>
    );
  }
  if (text !== undefined && !sheets) {
    return (
      <div className="file-preview file-preview-xlsx" data-viewer="xlsx" style={{ padding: 24, overflow: "auto", height: "100%" }}>
        <h3 style={{ marginBottom: 12 }}>{path}</h3>
        <pre style={{ whiteSpace: "pre-wrap", fontFamily: "ui-monospace, monospace", fontSize: 13 }}>
          {text ?? "No extracted XLSX text available yet."}
        </pre>
      </div>
    );
  }
  if (sheets === null) return <div className="editor-empty" style={{ padding: 24 }}>Loading…</div>;
  const current = sheets[activeSheet] ?? null;
  if (!current) return <div className="editor-empty" style={{ padding: 24 }}>This workbook has no sheets.</div>;

  return (
    <div className="file-preview file-preview-xlsx" data-viewer="xlsx" style={{ display: "flex", flexDirection: "column", height: "100%" }}>
      {sheets.length > 1 && (
        <div className="file-sheet-tabs" style={{ display: "flex", gap: 6, padding: "8px 12px", borderBottom: "1px solid var(--benai-line, #e2e2e2)" }}>
          {sheets.map((s, idx) => (
            <button
              key={s.name + idx}
              type="button"
              className={idx === activeSheet ? "active" : ""}
              onClick={() => setActiveSheet(idx)}
            >
              {s.name}
            </button>
          ))}
        </div>
      )}
      <div style={{ flex: 1, minHeight: 0 }}>
        <DataTable rows={current.rows} totalRows={current.totalRows} totalCols={current.totalCols} />
      </div>
    </div>
  );
};

type GraphEdgeRow = {
  src?: string;
  dst?: string;
  srcPath?: string;
  dstPath?: string;
  src_path?: string;
  dst_path?: string;
  source?: string;
  target?: string;
};

type NoteTitleRow = {
  id?: string;
  path?: string;
  title?: string;
};

export type GraphLayoutMode = "force" | "globe" | "flat" | "radial" | "ring";
export type GraphColorMode = "folder" | "degree" | "uniform";

const FOLDER_PALETTE = [
  "#2563eb",
  "#059669",
  "#d97706",
  "#7c3aed",
  "#dc2626",
  "#0891b2",
  "#db2777",
  "#4f46e5",
];

function folderColor(path: string): string {
  const idx = path.lastIndexOf("/");
  const folder = idx === -1 ? "" : path.slice(0, idx);
  let hash = 0;
  for (let i = 0; i < folder.length; i++) {
    hash = (hash * 31 + folder.charCodeAt(i)) | 0;
  }
  return FOLDER_PALETTE[Math.abs(hash) % FOLDER_PALETTE.length];
}

function degreeColor(deg: number, maxDeg: number): string {
  const t = maxDeg > 0 ? deg / maxDeg : 0;
  const lightness = Math.round(68 - t * 32);
  return `hsl(217, 78%, ${lightness}%)`;
}

function computeForceLayout(
  nodes: string[],
  edges: Array<{ src: string; dst: string }>,
  width: number,
  height: number
): Map<string, { x: number; y: number; depth: number }> {
  const count = nodes.length;
  const pos = nodes.map((_, i) => {
    const angle = (i / Math.max(count, 1)) * Math.PI * 2;
    const rad = Math.min(width, height) * 0.32;
    return { x: width / 2 + Math.cos(angle) * rad, y: height / 2 + Math.sin(angle) * rad, vx: 0, vy: 0 };
  });
  const indexById = new Map(nodes.map((n, i) => [n, i]));

  const repulsion = 3600;
  const springLen = 110;
  const springK = 0.04;
  const gravity = 0.02;
  const damping = 0.82;

  for (let iter = 0; iter < 60; iter++) {
    for (let i = 0; i < count; i++) {
      for (let j = i + 1; j < count; j++) {
        const dx = pos[j].x - pos[i].x;
        const dy = pos[j].y - pos[i].y;
        const distSq = dx * dx + dy * dy + 16;
        const dist = Math.sqrt(distSq);
        const f = repulsion / distSq;
        const fx = (dx / dist) * f;
        const fy = (dy / dist) * f;
        pos[i].vx -= fx;
        pos[i].vy -= fy;
        pos[j].vx += fx;
        pos[j].vy += fy;
      }
    }
    for (const e of edges) {
      const ai = indexById.get(e.src);
      const bi = indexById.get(e.dst);
      if (ai === undefined || bi === undefined) continue;
      const dx = pos[bi].x - pos[ai].x;
      const dy = pos[bi].y - pos[ai].y;
      const dist = Math.sqrt(dx * dx + dy * dy) || 1;
      const f = (dist - springLen) * springK;
      const fx = (dx / dist) * f;
      const fy = (dy / dist) * f;
      pos[ai].vx += fx;
      pos[ai].vy += fy;
      pos[bi].vx -= fx;
      pos[bi].vy -= fy;
    }
    for (let i = 0; i < count; i++) {
      pos[i].vx = (pos[i].vx + (width / 2 - pos[i].x) * gravity) * damping;
      pos[i].vy = (pos[i].vy + (height / 2 - pos[i].y) * gravity) * damping;
      pos[i].x = Math.max(40, Math.min(width - 40, pos[i].x + pos[i].vx));
      pos[i].y = Math.max(40, Math.min(height - 40, pos[i].y + pos[i].vy));
    }
  }

  const out = new Map<string, { x: number; y: number; depth: number }>();
  nodes.forEach((n, i) => out.set(n, { x: pos[i].x, y: pos[i].y, depth: 1 }));
  return out;
}

function computeGlobeLayout(
  nodes: string[],
  width: number,
  height: number
): Map<string, { x: number; y: number; depth: number }> {
  const out = new Map<string, { x: number; y: number; depth: number }>();
  const n = Math.max(nodes.length, 1);
  const goldenAngle = Math.PI * (3 - Math.sqrt(5));
  const radius = Math.min(width, height) * 0.36;
  const cx = width / 2;
  const cy = height / 2;

  nodes.forEach((node, i) => {
    const y = n === 1 ? 0 : 1 - (i / (n - 1)) * 2;
    const r = Math.sqrt(Math.max(0, 1 - y * y));
    const theta = goldenAngle * i;
    const x = Math.cos(theta) * r;
    const z = Math.sin(theta) * r;
    // Slight tilt for clear 3D orthographic sphere silhouette.
    const tilt = 0.35;
    const yt = y * Math.cos(tilt) - z * Math.sin(tilt);
    const zt = y * Math.sin(tilt) + z * Math.cos(tilt);
    out.set(node, {
      x: cx + x * radius,
      y: cy - yt * radius,
      depth: 0.45 + 0.55 * ((zt + 1) / 2),
    });
  });
  return out;
}

export const GraphView: React.FC = () => {
  const { vault, selectFile } = useAppState();
  const epoch = vault?.epoch ?? null;
  const [edges, setEdges] = useState<GraphEdgeRow[]>([]);
  const [notePaths, setNotePaths] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [layout, setLayout] = useState<GraphLayoutMode>("force");
  const [colorMode, setColorMode] = useState<GraphColorMode>("folder");
  const [search, setSearch] = useState("");
  const [folder, setFolder] = useState("");
  const [showLabels, setShowLabels] = useState(true);
  const [showOrphans, setShowOrphans] = useState(true);

  useEffect(() => {
    let cancelled = false;
    setError(null);
    Promise.all([
      ipc.graphEdges(),
      ipc.listNoteTitles(epoch).catch(() => [] as unknown[]),
    ])
      .then(([edgeRows, titleRows]) => {
        if (cancelled) return;
        setEdges(Array.isArray(edgeRows) ? (edgeRows as GraphEdgeRow[]) : []);
        const paths = Array.isArray(titleRows)
          ? (titleRows as NoteTitleRow[])
              .map((r) => r.path ?? "")
              .filter((p) => p.length > 0)
          : [];
        setNotePaths(paths);
      })
      .catch(() => {
        if (!cancelled) setError("Couldn't load graph edges.");
      });
    return () => {
      cancelled = true;
    };
  }, [epoch]);

  const normalizedEdges = edges
    .map((e) => ({
      src: e.srcPath ?? e.src_path ?? e.source ?? e.src ?? "",
      dst: e.dstPath ?? e.dst_path ?? e.target ?? e.dst ?? "",
    }))
    .filter((e) => e.src && e.dst);

  const degreeMap = new Map<string, number>();
  for (const p of notePaths) {
    degreeMap.set(p, degreeMap.get(p) ?? 0);
  }
  for (const e of normalizedEdges) {
    degreeMap.set(e.src, (degreeMap.get(e.src) ?? 0) + 1);
    degreeMap.set(e.dst, (degreeMap.get(e.dst) ?? 0) + 1);
  }

  const allNodes = Array.from(degreeMap.keys()).sort();
  const maxDegree = allNodes.reduce((m, p) => Math.max(m, degreeMap.get(p) ?? 0), 0);
  const folders = Array.from(
    new Set(
      allNodes.map((p) => {
        const idx = p.lastIndexOf("/");
        return idx === -1 ? "" : p.slice(0, idx);
      })
    )
  ).sort();

  const q = search.trim().toLowerCase();
  const visibleNodes = allNodes.filter((p) => {
    if (folder && !p.startsWith(`${folder}/`)) return false;
    if (q && !p.toLowerCase().includes(q)) return false;
    if (!showOrphans && (degreeMap.get(p) ?? 0) === 0) return false;
    return true;
  });
  const visibleSet = new Set(visibleNodes);
  const visibleEdges = normalizedEdges.filter((e) => visibleSet.has(e.src) && visibleSet.has(e.dst));

  const width = 760;
  const height = 460;
  let positions: Map<string, { x: number; y: number; depth: number }>;
  if (layout === "force") {
    positions = computeForceLayout(visibleNodes, visibleEdges, width, height);
  } else if (layout === "globe") {
    positions = computeGlobeLayout(visibleNodes, width, height);
  } else {
    positions = new Map();
    const count = Math.max(visibleNodes.length, 1);
    const ordered =
      layout === "radial"
        ? [...visibleNodes].sort((a, b) => (degreeMap.get(b) ?? 0) - (degreeMap.get(a) ?? 0))
        : visibleNodes;
    ordered.forEach((node, i) => {
      if (layout === "flat") {
        const cols = Math.ceil(Math.sqrt(count));
        const row = Math.floor(i / cols);
        const col = i % cols;
        positions.set(node, {
          x: 80 + (cols > 1 ? (col / (cols - 1)) * (width - 160) : (width - 160) / 2),
          y: 60 + row * 72,
          depth: 1,
        });
      } else if (layout === "radial") {
        const deg = degreeMap.get(node) ?? 0;
        const rad = Math.max(40, 195 - (maxDegree > 0 ? (deg / maxDegree) * 145 : 0));
        const angle = (i / count) * Math.PI * 2;
        positions.set(node, {
          x: width / 2 + Math.cos(angle) * rad,
          y: height / 2 + Math.sin(angle) * (rad * 0.78),
          depth: 1,
        });
      } else {
        const angle = (i / count) * Math.PI * 2;
        positions.set(node, {
          x: width / 2 + Math.cos(angle) * 185,
          y: height / 2 + Math.sin(angle) * 155,
          depth: 1,
        });
      }
    });
  }

  const nodeColor = (node: string): string => {
    if (colorMode === "folder") return folderColor(node);
    if (colorMode === "degree") return degreeColor(degreeMap.get(node) ?? 0, maxDegree);
    return "var(--accent, #2563eb)";
  };

  if (error) return <FileFallback path="Knowledge Graph" reason={error} />;

  return (
    <div data-viewer="graph" data-layout={layout} data-color-mode={colorMode} style={{ display: "flex", flexDirection: "column", height: "100%", padding: 16, gap: 12 }}>
      <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 8 }}>
        <h2 style={{ fontSize: 18, margin: 0, marginRight: 8 }}>Knowledge Graph</h2>
        <input
          type="search"
          aria-label="Filter graph notes"
          placeholder="Filter notes…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          style={{ padding: "4px 8px" }}
        />
        <select aria-label="Filter by folder" value={folder} onChange={(e) => setFolder(e.target.value)}>
          <option value="">All folders</option>
          {folders.filter(Boolean).map((f) => (
            <option key={f} value={f}>{f}</option>
          ))}
        </select>
        <select aria-label="Graph layout" value={layout} onChange={(e) => setLayout(e.target.value as GraphLayoutMode)}>
          <option value="force">Force</option>
          <option value="globe">Globe</option>
          <option value="flat">Flat</option>
          <option value="radial">Radial</option>
          <option value="ring">Ring</option>
        </select>
        <select aria-label="Color mode" value={colorMode} onChange={(e) => setColorMode(e.target.value as GraphColorMode)}>
          <option value="folder">Folder</option>
          <option value="degree">Degree</option>
          <option value="uniform">Uniform</option>
        </select>
        <label style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 13 }}>
          <input type="checkbox" checked={showLabels} onChange={(e) => setShowLabels(e.target.checked)} /> Labels
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 13 }}>
          <input type="checkbox" checked={showOrphans} onChange={(e) => setShowOrphans(e.target.checked)} /> Orphans
        </label>
        <span style={{ marginLeft: "auto", fontSize: 12, opacity: 0.75 }}>
          {visibleNodes.length} node(s) · {visibleEdges.length} edge(s)
        </span>
      </div>

      {visibleNodes.length === 0 ? (
        <div className="editor-empty" style={{ padding: 24, opacity: 0.75 }}>
          No notes or links match the current filters.
        </div>
      ) : (
        <svg viewBox={`0 0 ${width} ${height}`} style={{ width: "100%", flex: 1, minHeight: 320, border: "1px solid var(--benai-line, #e2e2e2)", borderRadius: 8 }}>
          {layout === "globe" && (
            <circle cx={width / 2} cy={height / 2} r={Math.min(width, height) * 0.36} fill="none" stroke="var(--benai-line, #e2e2e2)" strokeDasharray="4 4" />
          )}
          {visibleEdges.map((edge, idx) => {
            const a = positions.get(edge.src);
            const b = positions.get(edge.dst);
            if (!a || !b) return null;
            return <line key={idx} x1={a.x} y1={a.y} x2={b.x} y2={b.y} stroke="#999" strokeOpacity={Math.min(a.depth, b.depth) * 0.55} strokeWidth={1.2} />;
          })}
          {visibleNodes.map((node) => {
            const p = positions.get(node)!;
            const deg = degreeMap.get(node) ?? 0;
            const r = Math.min(18, (6 + deg * 2) * (0.75 + 0.25 * p.depth));
            const label = node.split("/").pop() ?? node;
            return (
              <g
                key={node}
                data-node={node}
                opacity={p.depth}
                style={{ cursor: "pointer" }}
                onClick={() => void selectFile?.({ path: node, name: label, isDir: false })}
              >
                <circle cx={p.x} cy={p.y} r={r} fill={nodeColor(node)} />
                {showLabels && (
                  <text x={p.x} y={p.y + r + 12} textAnchor="middle" fontSize={11} fill="currentColor">
                    {label}
                  </text>
                )}
              </g>
            );
          })}
        </svg>
      )}
    </div>
  );
};

export const DocumentViewer: React.FC<{ path?: string }> = ({ path }) => {
  const { activeFile } = useAppState();
  const targetPath = path ?? activeFile?.path ?? null;

  if (!targetPath) return <div style={{ padding: 24, opacity: 0.7 }}>No document selected.</div>;

  const lower = targetPath.toLowerCase();
  if (lower.endsWith(".csv") || lower.endsWith(".tsv")) {
    return <CsvView path={targetPath} />;
  }
  if (lower.endsWith(".docx")) {
    return <DocxView path={targetPath} />;
  }
  if (lower.endsWith(".xlsx")) {
    return <XlsxView path={targetPath} />;
  }
  if (/\.(mp3|wav|m4a|ogg|aac|flac)$/.test(lower)) {
    return <AudioView path={targetPath} />;
  }
  if (/\.(mp4|m4v|mov|webm|mkv)$/.test(lower)) {
    return <VideoView path={targetPath} />;
  }
  return <CodeView path={targetPath} />;
};
