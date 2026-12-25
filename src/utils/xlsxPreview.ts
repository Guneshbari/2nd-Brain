import { unzipSync, strFromU8 } from "fflate";

export interface ParsedSheet {
  name: string;
  rows: string[][];
  totalRows: number;
  totalCols: number;
}

function colIndexFromRef(cellRef: string): number {
  const letters = cellRef.replace(/[^A-Za-z]/g, "").toUpperCase();
  let idx = 0;
  for (let i = 0; i < letters.length; i++) {
    idx = idx * 26 + (letters.charCodeAt(i) - 64);
  }
  return Math.max(0, idx - 1);
}

function parseXml(xml: string): Document {
  return new DOMParser().parseFromString(xml, "application/xml");
}

/**
 * Pure-frontend OOXML workbook parser using `fflate` + `DOMParser`
 * (zero extra IPC commands; reads the raw bytes from `read_binary_file`).
 */
export function parseXlsxSheets(
  bytes: Uint8Array,
  maxRows = 2000,
  maxCols = 200
): ParsedSheet[] {
  const files = unzipSync(bytes);

  const sharedStrings: string[] = [];
  if (files["xl/sharedStrings.xml"]) {
    const doc = parseXml(strFromU8(files["xl/sharedStrings.xml"]));
    const sis = Array.from(doc.getElementsByTagName("si"));
    for (const si of sis) {
      const ts = Array.from(si.getElementsByTagName("t"));
      sharedStrings.push(ts.map((t) => t.textContent ?? "").join(""));
    }
  }

  let sheetNames: string[] = [];
  if (files["xl/workbook.xml"]) {
    const wb = parseXml(strFromU8(files["xl/workbook.xml"]));
    sheetNames = Array.from(wb.getElementsByTagName("sheet")).map(
      (s, i) => s.getAttribute("name") || `Sheet ${i + 1}`
    );
  }

  const sheetPaths = Object.keys(files)
    .filter((k) => /^xl\/worksheets\/sheet\d+\.xml$/i.test(k))
    .sort((a, b) => {
      const na = Number(a.match(/sheet(\d+)\.xml/i)?.[1] ?? 0);
      const nb = Number(b.match(/sheet(\d+)\.xml/i)?.[1] ?? 0);
      return na - nb;
    });

  return sheetPaths.map((sheetPath, idx) => {
    const doc = parseXml(strFromU8(files[sheetPath]));
    const rowEls = Array.from(doc.getElementsByTagName("row"));
    const allRows: string[][] = [];
    let totalCols = 0;

    for (const rowEl of rowEls) {
      const cells = Array.from(rowEl.getElementsByTagName("c"));
      const row: string[] = [];
      for (const cell of cells) {
        const ref = cell.getAttribute("r") ?? "";
        const colIdx = ref ? colIndexFromRef(ref) : row.length;
        const type = cell.getAttribute("t");
        let val = "";
        if (type === "s") {
          const v = cell.getElementsByTagName("v")[0]?.textContent ?? "";
          val = sharedStrings[Number(v)] ?? "";
        } else if (type === "inlineStr") {
          val = Array.from(cell.getElementsByTagName("t"))
            .map((t) => t.textContent ?? "")
            .join("");
        } else {
          val = cell.getElementsByTagName("v")[0]?.textContent ?? "";
        }
        row[colIdx] = val;
      }
      const normalized = Array.from(row, (v) => v ?? "");
      if (normalized.length > totalCols) totalCols = normalized.length;
      allRows.push(normalized);
    }

    return {
      name: sheetNames[idx] ?? `Sheet ${idx + 1}`,
      rows: allRows.slice(0, maxRows).map((r) => r.slice(0, maxCols)),
      totalRows: allRows.length,
      totalCols,
    };
  });
}
