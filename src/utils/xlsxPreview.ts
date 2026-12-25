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

function normalizeTargetPath(target: string): string {
  const trimmed = target.replace(/^\/+/, "");
  if (trimmed.toLowerCase().startsWith("xl/")) return trimmed;
  return `xl/${trimmed.replace(/^\.\//, "")}`;
}

/**
 * Pure-frontend OOXML workbook parser using `fflate` + `DOMParser`
 * (zero extra IPC commands; reads raw bytes from `read_binary_file`).
 * Resolves sheet order and targets through `xl/_rels/workbook.xml.rels`
 * before falling back to sorted `xl/worksheets/sheet*.xml` paths.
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

  // Build rId -> Target map from xl/_rels/workbook.xml.rels
  const relTargets = new Map<string, string>();
  if (files["xl/_rels/workbook.xml.rels"]) {
    const relsDoc = parseXml(strFromU8(files["xl/_rels/workbook.xml.rels"]));
    for (const rel of Array.from(relsDoc.getElementsByTagName("Relationship"))) {
      const id = rel.getAttribute("Id");
      const target = rel.getAttribute("Target");
      if (id && target) {
        relTargets.set(id, normalizeTargetPath(target));
      }
    }
  }

  const resolvedSheets: Array<{ name: string; path: string }> = [];
  if (files["xl/workbook.xml"]) {
    const wb = parseXml(strFromU8(files["xl/workbook.xml"]));
    const sheetEls = Array.from(wb.getElementsByTagName("sheet"));
    sheetEls.forEach((el, idx) => {
      const name = el.getAttribute("name") || `Sheet ${idx + 1}`;
      const rId =
        el.getAttribute("r:id") ||
        el.getAttributeNS("http://schemas.openxmlformats.org/officeDocument/2006/relationships", "id");
      const target = rId ? relTargets.get(rId) : undefined;
      if (target && files[target]) {
        resolvedSheets.push({ name, path: target });
      }
    });
  }

  // Fallback when workbook.xml or workbook.xml.rels is absent/incomplete.
  if (resolvedSheets.length === 0) {
    const fallbackNames = files["xl/workbook.xml"]
      ? Array.from(parseXml(strFromU8(files["xl/workbook.xml"])).getElementsByTagName("sheet")).map(
          (s, i) => s.getAttribute("name") || `Sheet ${i + 1}`
        )
      : [];
    const fallbackPaths = Object.keys(files)
      .filter((k) => /^xl\/worksheets\/sheet\d+\.xml$/i.test(k))
      .sort((a, b) => {
        const na = Number(a.match(/sheet(\d+)\.xml/i)?.[1] ?? 0);
        const nb = Number(b.match(/sheet(\d+)\.xml/i)?.[1] ?? 0);
        return na - nb;
      });
    fallbackPaths.forEach((p, idx) => {
      resolvedSheets.push({ name: fallbackNames[idx] ?? `Sheet ${idx + 1}`, path: p });
    });
  }

  return resolvedSheets.map(({ name, path }) => {
    const doc = parseXml(strFromU8(files[path]));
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
      name,
      rows: allRows.slice(0, maxRows).map((r) => r.slice(0, maxCols)),
      totalRows: allRows.length,
      totalCols,
    };
  });
}
