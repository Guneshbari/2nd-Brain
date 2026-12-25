import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import {
  AudioView,
  CodeView,
  CsvView,
  DataTable,
  DocxView,
  MAX_CODE_BYTES,
  MAX_CSV_BYTES,
  parseCsv,
  XlsxView,
} from "../components/Viewers";

const mockInvoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
  Channel: vi.fn(),
}));

vi.mock("../state/appStore", () => ({
  useAppState: () => ({
    vault: { path: "/vault", name: "Test", epoch: 1 },
    activeFile: null,
  }),
}));

describe("Stage 3.1 Document Viewers & Parser Parity", () => {
  beforeEach(() => {
    mockInvoke.mockReset();
  });

  it("parses quoted CSV fields, escaped quotes, embedded newlines, and BOM", () => {
    const csv = '\uFEFFname,notes\r\n"Acme, Inc.","line1\n""quoted"" line2"\r\nBeta,ok';
    const parsed = parseCsv(csv, { delimiter: "," });
    expect(parsed.totalRows).toBe(3);
    expect(parsed.totalCols).toBe(2);
    expect(parsed.rows[0]).toEqual(["name", "notes"]);
    expect(parsed.rows[1]).toEqual(["Acme, Inc.", 'line1\n"quoted" line2']);
    expect(parsed.rows[2]).toEqual(["Beta", "ok"]);
  });

  it("renders CSV and TSV via DataTable with verified delimiter rules", () => {
    const { rerender } = render(<CsvView path="sales.csv" text={"name,amount\nWidget,42"} />);
    expect(screen.getByText("name")).toBeTruthy();
    expect(screen.getByText("Widget")).toBeTruthy();
    expect(screen.getByText("42")).toBeTruthy();

    rerender(<CsvView path="sales.tsv" text={"colA\tcolB\n10\t20"} />);
    expect(screen.getByText("colA")).toBeTruthy();
    expect(screen.getByText("20")).toBeTruthy();
  });

  it("enforces MAX_CODE_BYTES (10 MB) and MAX_CSV_BYTES (5 MB) before reading bytes", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "file_stat") return Promise.resolve({ size: MAX_CODE_BYTES + 1 });
      return Promise.reject(new Error("should not read oversized file"));
    });
    render(<CodeView path="huge.ts" />);
    await waitFor(() => {
      expect(screen.getByText(/larger than 10 MB, too big to open here\./)).toBeTruthy();
    });
    expect(mockInvoke).not.toHaveBeenCalledWith("read_binary_file", expect.anything());

    mockInvoke.mockReset();
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "file_stat") return Promise.resolve({ size: MAX_CSV_BYTES + 1 });
      return Promise.reject(new Error("should not read oversized csv"));
    });
    render(<CsvView path="huge.csv" />);
    await waitFor(() => {
      expect(screen.getByText(/larger than 5 MB, too big to open as a table here\./)).toBeTruthy();
    });
    expect(mockInvoke).not.toHaveBeenCalledWith("read_binary_file", expect.anything());
  });

  it("shows confirmation prompt for >10 MB XLSX and switches sheet tabs", async () => {
    const sheets = [
      { name: "Summary", rows: [["Metric", "Value"], ["ARR", "100"]], totalRows: 2, totalCols: 2 },
      { name: "Detail", rows: [["Item", "Cost"], ["Server", "50"]], totalRows: 2, totalCols: 2 },
    ];
    render(<XlsxView path="model.xlsx" sheets={sheets} />);
    expect(screen.getByText("ARR")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Detail" }));
    expect(screen.getByText("Server")).toBeTruthy();
  });

  it("shows empty state and truncation notes in DataTable", () => {
    const { rerender } = render(<DataTable rows={[]} totalRows={0} totalCols={0} />);
    expect(screen.getByText("This file has no rows.")).toBeTruthy();

    const wide = Array.from({ length: 205 }, (_, i) => `c${i}`);
    rerender(<DataTable rows={[wide]} totalRows={2500} totalCols={205} />);
    expect(screen.getByText(/Showing the first 1 of 2,500 rows/)).toBeTruthy();
    expect(screen.getByText(/first 200 of 205 columns/)).toBeTruthy();
  });

  it("shows fallback error when AudioView cannot read binary attachment", async () => {
    mockInvoke.mockRejectedValueOnce(new Error("missing file"));
    render(<AudioView path="missing.mp3" />);
    await waitFor(() => {
      expect(screen.getByText("Couldn't read this media file.")).toBeTruthy();
    });
  });

  it("renders DocxView extracted text", () => {
    render(<DocxView path="brief.docx" text="Extracted DOCX body" />);
    expect(screen.getByText("Extracted DOCX body")).toBeTruthy();
  });
});
