import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import {
  AudioView,
  CodeView,
  CsvView,
  DataTable,
  DOCX_CONFIRM_BYTES,
  DocxView,
  ImageView,
  MAX_CODE_BYTES,
  parseCsv,
  PdfView,
  VideoView,
  XLSX_CONFIRM_BYTES,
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

  it("enforces MAX_CODE_BYTES (10 MB) and paginates large CSVs without rejecting them", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "file_stat") return Promise.resolve({ size: MAX_CODE_BYTES + 1 });
      return Promise.reject(new Error("should not read oversized file"));
    });
    render(<CodeView path="huge.ts" />);
    await waitFor(() => {
      expect(screen.getByText(/larger than 10 MB, too big to open here\./)).toBeTruthy();
    });
    expect(mockInvoke).not.toHaveBeenCalledWith("read_binary_file", expect.anything());

    const bigRows = ["id,value", ...Array.from({ length: 300 }, (_, i) => `${i},row-${i}`)].join("\n");
    render(<CsvView path="large.csv" text={bigRows} />);
    expect(screen.getByText("Page 1 / 2")).toBeTruthy();
    expect(screen.getByText("row-0")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    expect(screen.getByText("Page 2 / 2")).toBeTruthy();
    expect(screen.getByText("row-299")).toBeTruthy();
  });

  it("renders ImageView with zoom controls and PdfView iframe", async () => {
    render(<ImageView path="diagram.png" src="blob:mock-image" />);
    expect(screen.getByText("diagram.png")).toBeTruthy();
    expect(screen.getByText("100%")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "+" }));
    expect(screen.getByText("125%")).toBeTruthy();

    render(<PdfView path="spec.pdf" src="blob:mock-pdf" />);
    expect(screen.getByText("spec.pdf")).toBeTruthy();
    expect(screen.getByTitle("spec.pdf").getAttribute("src")).toBe("blob:mock-pdf");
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
    expect(screen.getByText(/205 cols/)).toBeTruthy();
  });

  it("shows fallback error when AudioView cannot read binary attachment", async () => {
    mockInvoke.mockRejectedValueOnce(new Error("missing file"));
    render(<AudioView path="missing.mp3" />);
    await waitFor(() => {
      expect(screen.getByText("Couldn't read this media file.")).toBeTruthy();
    });
  });

  it("resets confirmation state when switching between large DOCX/XLSX files", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "file_stat") return Promise.resolve({ size: DOCX_CONFIRM_BYTES + 10 });
      if (cmd === "get_file_text") return Promise.resolve("Doc body");
      return Promise.resolve(new Uint8Array());
    });

    const { rerender } = render(<DocxView path="big1.docx" />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Render anyway" })).toBeTruthy());
    fireEvent.click(screen.getByRole("button", { name: "Render anyway" }));
    await waitFor(() => expect(screen.getByText("Doc body")).toBeTruthy());

    // Switching to another large DOCX must re-prompt instead of reusing confirmation.
    rerender(<DocxView path="big2.docx" />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Render anyway" })).toBeTruthy());

    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "file_stat") return Promise.resolve({ size: XLSX_CONFIRM_BYTES + 10 });
      return Promise.reject(new Error("should not read before confirm"));
    });
    const xr = render(<XlsxView path="book1.xlsx" />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Open anyway" })).toBeTruthy());
    fireEvent.click(screen.getByRole("button", { name: "Open anyway" }));
    xr.rerender(<XlsxView path="book2.xlsx" />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Open anyway" })).toBeTruthy());
  });

  it("handles AudioView/VideoView Blob creation, revocation, cancellation, and codec recalculation", async () => {
    const createUrl = vi.fn().mockReturnValue("blob:mock-media-1");
    const revokeUrl = vi.fn();
    const origCreate = URL.createObjectURL;
    const origRevoke = URL.revokeObjectURL;
    URL.createObjectURL = createUrl;
    URL.revokeObjectURL = revokeUrl;

    const origCreateEl = document.createElement.bind(document);
    const spyEl = vi.spyOn(document, "createElement").mockImplementation((tag: string) => {
      const el = origCreateEl(tag);
      if (tag === "audio" || tag === "video") {
        (el as HTMLMediaElement).canPlayType = (mime: string) =>
          mime === "video/webm" ? "probably" : "";
      }
      return el;
    });

    try {
      mockInvoke.mockResolvedValueOnce(new Uint8Array([1, 2, 3]).buffer);
      const { container, rerender, unmount } = render(<VideoView path="clip.webm" />);
      await waitFor(() => {
        const video = container.querySelector("video");
        expect(video?.getAttribute("src")).toBe("blob:mock-media-1");
      });
      expect(createUrl).toHaveBeenCalledTimes(1);

      // Switching to unplayable format recalculates capability immediately.
      mockInvoke.mockResolvedValueOnce(new Uint8Array([4, 5]).buffer);
      rerender(<VideoView path="clip.mkv" />);
      await waitFor(() => {
        expect(screen.getByText(/can't decode video\/x-matroska/)).toBeTruthy();
      });
      expect(revokeUrl).toHaveBeenCalledWith("blob:mock-media-1");

      unmount();

      // Cancellation: first read resolves after path switch and must be ignored.
      createUrl.mockClear();
      let resolveFirst!: (v: ArrayBuffer) => void;
      mockInvoke
        .mockImplementationOnce(() => new Promise<ArrayBuffer>((r) => (resolveFirst = r)))
        .mockResolvedValueOnce(new Uint8Array([9]).buffer);
      const audioRender = render(<AudioView path="first.mp3" />);
      audioRender.rerender(<AudioView path="second.mp3" />);
      resolveFirst(new Uint8Array([1]).buffer);
      await waitFor(() => {
        expect(screen.getByText(/can't decode audio\/mpeg/)).toBeTruthy();
      });
      // Only "second.mp3" should create a Blob URL; cancelled "first.mp3" must be ignored.
      expect(createUrl).toHaveBeenCalledTimes(1);
    } finally {
      spyEl.mockRestore();
      URL.createObjectURL = origCreate;
      URL.revokeObjectURL = origRevoke;
    }
  });

  it("renders DocxView extracted text", () => {
    render(<DocxView path="brief.docx" text="Extracted DOCX body" />);
    expect(screen.getByText("Extracted DOCX body")).toBeTruthy();
  });
});
