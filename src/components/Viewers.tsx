import React, { useEffect, useState } from "react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";
import { parseXlsxSheets, type ParsedSheet } from "../utils/xlsxPreview";

// Document & media viewer limits for 2nd Brain:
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
    case "png":
      return "image/png";
    case "jpg":
    case "jpeg":
      return "image/jpeg";
    case "gif":
      return "image/gif";
    case "webp":
      return "image/webp";
    case "svg":
      return "image/svg+xml";
    case "bmp":
      return "image/bmp";
    case "ico":
      return "image/x-icon";
    case "avif":
      return "image/avif";
    case "pdf":
      return "application/pdf";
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

export const FileFallback: React.FC<{ path: string; reason: string }> = ({ path, reason }) => (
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
  const [page, setPage] = useState(0);
  const [pageSize, setPageSize] = useState(250);
  const [query, setQuery] = useState("");

  useEffect(() => {
    setPage(0);
  }, [rows, pageSize, query]);

  const actualRows = totalRows ?? rows.length;
  const actualCols = totalCols ?? (rows[0]?.length ?? 0);
  const header = rows[0] ?? [];
  const allBody = rows.slice(1);
  const trimmedQuery = query.trim().toLowerCase();
  const filteredBody = trimmedQuery
    ? allBody.filter((row) => row.some((cell) => (cell ?? "").toLowerCase().includes(trimmedQuery)))
    : allBody;
  const totalPages = Math.max(1, Math.ceil(filteredBody.length / pageSize));
  const safePage = Math.min(page, totalPages - 1);
  const pageStart = safePage * pageSize;
  const body = filteredBody.slice(pageStart, pageStart + pageSize);

  const isExternallyTruncatedCols = actualCols > header.length;
  const shownCols = isExternallyTruncatedCols ? Math.min(actualCols, DATA_TABLE_MAX_COLS) : actualCols;

  const footerParts: string[] = [];
  if (actualRows > rows.length) {
    footerParts.push(
      `Showing the first ${rows.length.toLocaleString()} of ${actualRows.toLocaleString()} rows`
    );
  } else if (trimmedQuery) {
    footerParts.push(
      `${filteredBody.length.toLocaleString()} matching of ${allBody.length.toLocaleString()} data rows`
    );
  } else {
    footerParts.push(`${actualRows.toLocaleString()} ${actualRows === 1 ? "row" : "rows"}`);
  }
  if (actualCols > shownCols) {
    footerParts.push(
      `first ${shownCols.toLocaleString()} of ${actualCols.toLocaleString()} columns`
    );
  } else if (actualCols > 0) {
    footerParts.push(`${actualCols.toLocaleString()} cols`);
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
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 8,
          padding: "8px 12px",
          borderBottom: "1px solid var(--sb-border)",
          flexWrap: "wrap",
        }}
      >
        <input
          type="search"
          className="sb-input"
          style={{ width: 220, height: 30, fontSize: 12.5, padding: "0 10px" }}
          placeholder="Filter rows…"
          aria-label="Filter spreadsheet rows"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <select
          className="sb-font-select"
          style={{ width: "auto", height: 30, fontSize: 12.5, padding: "0 8px" }}
          aria-label="Rows per page"
          value={pageSize}
          onChange={(e) => setPageSize(Number(e.target.value))}
        >
          {[100, 250, 500, 1000].map((n) => (
            <option key={n} value={n}>
              {n} rows / page
            </option>
          ))}
        </select>
        {totalPages > 1 && (
          <div style={{ display: "flex", alignItems: "center", gap: 6, marginLeft: "auto", fontSize: 12.5 }}>
            <button
              type="button"
              className="sb-btn"
              style={{ height: 28, padding: "0 10px", fontSize: 12 }}
              disabled={safePage === 0}
              onClick={() => setPage((p) => Math.max(0, p - 1))}
            >
              Prev
            </button>
            <span style={{ opacity: 0.8 }}>
              Page {safePage + 1} / {totalPages}
            </span>
            <button
              type="button"
              className="sb-btn"
              style={{ height: 28, padding: "0 10px", fontSize: 12 }}
              disabled={safePage >= totalPages - 1}
              onClick={() => setPage((p) => Math.min(totalPages - 1, p + 1))}
            >
              Next
            </button>
          </div>
        )}
      </div>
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
                    borderBottom: "1px solid var(--sb-border-strong)",
                    fontWeight: 600,
                    whiteSpace: "nowrap",
                  }}
                >
                  {cell}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {body.map((row, ri) => (
              <tr key={pageStart + ri}>
                <td className="file-table-gutter">{pageStart + ri + 2}</td>
                {Array.from({ length: Math.min(Math.max(header.length, row.length), shownCols) }, (_, ci) => (
                  <td
                    key={ci}
                    style={{
                      padding: "5px 8px",
                      borderBottom: "1px solid var(--sb-divider)",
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
          maxRows: Number.MAX_SAFE_INTEGER,
          maxCols: Number.MAX_SAFE_INTEGER,
        })
      : null
  );
  const [fileSize, setFileSize] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (text !== undefined) {
      setError(null);
      setFileSize(text.length);
      setParsed(
        parseCsv(text, {
          delimiter: /\.tsv$/i.test(path) ? "\t" : ",",
          maxRows: Number.MAX_SAFE_INTEGER,
          maxCols: Number.MAX_SAFE_INTEGER,
        })
      );
      return;
    }
    let cancelled = false;
    setParsed(null);
    setError(null);
    setFileSize(null);
    (async () => {
      try {
        const stat = (await ipc.fileStat(path, epoch)) as { size?: number } | null;
        if (cancelled) return;
        if (stat && typeof stat.size === "number") {
          setFileSize(stat.size);
        }
        const bytes = await ipc.readBinaryFile(path, epoch);
        if (cancelled) return;
        const decoded = new TextDecoder("utf-8").decode(bytes);
        setParsed(
          parseCsv(decoded, {
            delimiter: /\.tsv$/i.test(path) ? "\t" : ",",
            maxRows: Number.MAX_SAFE_INTEGER,
            maxCols: Number.MAX_SAFE_INTEGER,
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
  if (!parsed) {
    return (
      <div className="editor-empty" style={{ padding: 24 }}>
        {fileSize ? `Loading spreadsheet (${formatBytes(fileSize)})…` : "Loading…"}
      </div>
    );
  }
  return (
    <div className="file-preview file-preview-csv" data-viewer="csv" style={{ height: "100%" }}>
      <DataTable
        rows={parsed.rows}
        totalRows={parsed.totalRows}
        totalCols={parsed.totalCols}
        note={fileSize !== null ? formatBytes(fileSize) : undefined}
      />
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
        setSheets(parseXlsxSheets(bytes, Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER));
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
        <div className="file-sheet-tabs" style={{ display: "flex", gap: 6, padding: "8px 12px", borderBottom: "1px solid var(--sb-border)" }}>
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

export { GraphView } from "./GraphView";
export type { GraphColorMode, GraphShape as GraphLayoutMode } from "./GraphView";

const HtmlDashboardView: React.FC<{ path: string }> = ({ path }) => {
  const { vault } = useAppState();
  const [html, setHtml] = useState<string>("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setError(null);
    ipc
      .readNote(path, vault?.epoch ?? null)
      .then((content) => {
        if (!cancelled) setHtml(typeof content === "string" ? content : "");
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      });
    return () => {
      cancelled = true;
    };
  }, [path, vault?.epoch]);

  if (error) {
    return (
      <div style={{ padding: 24, color: "var(--sb-danger)" }}>
        Failed to load HTML dashboard: {error}
      </div>
    );
  }
  return (
    <div style={{ width: "100%", height: "100%", display: "flex", flexDirection: "column" }}>
      <iframe
        title={path}
        srcDoc={html}
        sandbox="allow-scripts"
        style={{ width: "100%", flex: 1, border: 0, background: "#ffffff" }}
      />
    </div>
  );
};

export const ImageView: React.FC<{ path: string; src?: string }> = ({ path, src }) => {
  const media = useLocalMediaUrl(path, src);
  const [zoom, setZoom] = useState(1);
  const [checker, setChecker] = useState(true);
  const [dims, setDims] = useState<{ w: number; h: number } | null>(null);

  useEffect(() => {
    setZoom(1);
    setDims(null);
  }, [path]);

  if (media.kind === "error") return <FileFallback path={path} reason={media.reason} />;
  if (media.kind === "loading") {
    return <div className="editor-empty" style={{ padding: 24 }}>Loading image…</div>;
  }

  return (
    <div
      className="file-preview file-preview-image"
      data-viewer="image"
      style={{ display: "flex", flexDirection: "column", height: "100%" }}
    >
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 8,
          padding: "8px 14px",
          borderBottom: "1px solid var(--sb-border)",
          fontSize: 12.5,
          flexWrap: "wrap",
        }}
      >
        <span style={{ fontWeight: 600 }}>{path.split("/").pop() || path}</span>
        {dims && (
          <span style={{ opacity: 0.7 }}>
            {dims.w} × {dims.h} px
          </span>
        )}
        <div style={{ display: "flex", alignItems: "center", gap: 6, marginLeft: "auto" }}>
          <button
            type="button"
            className="sb-btn"
            style={{ height: 28, padding: "0 10px", fontSize: 12 }}
            onClick={() => setChecker((c) => !c)}
          >
            {checker ? "Solid BG" : "Grid BG"}
          </button>
          <button
            type="button"
            className="sb-btn"
            style={{ height: 28, padding: "0 10px", fontSize: 12 }}
            onClick={() => setZoom((z) => Math.max(0.25, Math.round((z - 0.25) * 100) / 100))}
          >
            −
          </button>
          <span style={{ minWidth: 44, textAlign: "center" }}>{Math.round(zoom * 100)}%</span>
          <button
            type="button"
            className="sb-btn"
            style={{ height: 28, padding: "0 10px", fontSize: 12 }}
            onClick={() => setZoom((z) => Math.min(4, Math.round((z + 0.25) * 100) / 100))}
          >
            +
          </button>
          <button
            type="button"
            className="sb-btn"
            style={{ height: 28, padding: "0 10px", fontSize: 12 }}
            onClick={() => setZoom(1)}
          >
            Reset
          </button>
        </div>
      </div>
      <div
        style={{
          flex: 1,
          overflow: "auto",
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          padding: 24,
          background: checker
            ? "repeating-conic-gradient(rgba(128,128,128,0.12) 0% 25%, transparent 0% 50%) 50% / 20px 20px"
            : "var(--sb-main)",
        }}
      >
        <img
          src={media.src}
          alt={path.split("/").pop() || path}
          onLoad={(e) =>
            setDims({ w: e.currentTarget.naturalWidth, h: e.currentTarget.naturalHeight })
          }
          style={{
            maxWidth: zoom === 1 ? "100%" : "none",
            maxHeight: zoom === 1 ? "100%" : "none",
            transform: zoom === 1 ? undefined : `scale(${zoom})`,
            transformOrigin: "center center",
            objectFit: "contain",
            borderRadius: 6,
          }}
        />
      </div>
    </div>
  );
};

export const PdfView: React.FC<{ path: string; src?: string }> = ({ path, src }) => {
  const media = useLocalMediaUrl(path, src);

  if (media.kind === "error") return <FileFallback path={path} reason={media.reason} />;
  if (media.kind === "loading") {
    return <div className="editor-empty" style={{ padding: 24 }}>Loading PDF…</div>;
  }

  return (
    <div
      className="file-preview file-preview-pdf"
      data-viewer="pdf"
      style={{ display: "flex", flexDirection: "column", height: "100%" }}
    >
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 8,
          padding: "8px 14px",
          borderBottom: "1px solid var(--sb-border)",
          fontSize: 12.5,
        }}
      >
        <span style={{ fontWeight: 600 }}>{path.split("/").pop() || path}</span>
        <span style={{ opacity: 0.7 }}>PDF Document</span>
        <a
          href={media.src}
          target="_blank"
          rel="noreferrer"
          className="sb-btn"
          style={{ height: 28, padding: "0 10px", fontSize: 12, marginLeft: "auto", textDecoration: "none" }}
        >
          Open in new window
        </a>
      </div>
      <iframe
        title={path}
        src={media.src}
        style={{ width: "100%", flex: 1, border: 0, background: "#ffffff" }}
      />
    </div>
  );
};

export const DocumentViewer: React.FC<{ path?: string }> = ({ path }) => {
  const { activeFile } = useAppState();
  const targetPath = path ?? activeFile?.path ?? null;

  if (!targetPath) return <div style={{ padding: 24, opacity: 0.7 }}>No document selected.</div>;

  const lower = targetPath.toLowerCase();
  if (lower.endsWith(".html") || lower.endsWith(".htm")) {
    return <HtmlDashboardView path={targetPath} />;
  }
  if (lower.endsWith(".pdf")) {
    return <PdfView path={targetPath} />;
  }
  if (/\.(png|jpe?g|gif|webp|svg|bmp|ico|avif)$/.test(lower)) {
    return <ImageView path={targetPath} />;
  }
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
