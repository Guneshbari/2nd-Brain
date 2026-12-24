import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import { CsvView, DataTable, DocxView, XlsxView } from "../components/Viewers";

describe("Stage 3 Document Viewers", () => {
  it("renders CSV and TSV via DataTable with verified delimiter rules", () => {
    const { rerender } = render(<CsvView path="sales.csv" text={"name,amount\nWidget,42"} />);
    expect(screen.getByText("name")).toBeTruthy();
    expect(screen.getByText("Widget")).toBeTruthy();
    expect(screen.getByText("42")).toBeTruthy();

    rerender(<CsvView path="sales.tsv" text={"colA\tcolB\n10\t20"} />);
    expect(screen.getByText("colA")).toBeTruthy();
    expect(screen.getByText("20")).toBeTruthy();
  });

  it("caps displayed columns and notes truncation in DataTable", () => {
    const wide = Array.from({ length: 205 }, (_, i) => `c${i}`);
    render(<DataTable rows={[wide]} totalRows={2500} totalCols={205} />);
    expect(screen.getByText(/Showing the first 1 of 2,500 rows/)).toBeTruthy();
    expect(screen.getByText(/Showing the first 200 of 205 columns/)).toBeTruthy();
  });

  it("renders DocxView and XlsxView extracted text", () => {
    render(<DocxView path="brief.docx" text="Extracted DOCX body" />);
    expect(screen.getByText("Extracted DOCX body")).toBeTruthy();

    render(<XlsxView path="sheet.xlsx" text="Revenue 4200" />);
    expect(screen.getByText("Revenue 4200")).toBeTruthy();
  });
});
