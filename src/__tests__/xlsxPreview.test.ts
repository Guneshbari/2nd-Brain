import { describe, expect, it } from "vitest";
import { strToU8, zipSync } from "fflate";
import { parseXlsxSheets } from "../utils/xlsxPreview";

describe("parseXlsxSheets OOXML relationship compatibility", () => {
  it("resolves sheet order via xl/_rels/workbook.xml.rels, sparse cells, shared/inline strings, and empty sheets", () => {
    const zip = zipSync({
      "xl/workbook.xml": strToU8(
        `<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
                   xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
           <sheets>
             <sheet name="Executive" sheetId="2" r:id="rId2"/>
             <sheet name="Empty" sheetId="3" r:id="rId3"/>
             <sheet name="Raw" sheetId="1" r:id="rId1"/>
           </sheets>
         </workbook>`
      ),
      "xl/_rels/workbook.xml.rels": strToU8(
        `<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
           <Relationship Id="rId1" Target="/xl/worksheets/sheet1.xml"/>
           <Relationship Id="rId2" Target="worksheets/sheet2.xml"/>
           <Relationship Id="rId3" Target="./worksheets/sheet3.xml"/>
         </Relationships>`
      ),
      "xl/sharedStrings.xml": strToU8(
        `<sst><si><t>Revenue</t></si><si><t>Q4</t></si></sst>`
      ),
      "xl/worksheets/sheet2.xml": strToU8(
        `<worksheet><sheetData>
           <row r="1">
             <c r="A1" t="s"><v>0</v></c>
             <c r="C1" t="inlineStr"><is><t>Inline Note</t></is></c>
           </row>
           <row r="2">
             <c r="B2"><v>4200</v></c>
             <c r="D2" t="s"><v>1</v></c>
           </row>
         </sheetData></worksheet>`
      ),
      "xl/worksheets/sheet3.xml": strToU8(`<worksheet><sheetData/></worksheet>`),
      "xl/worksheets/sheet1.xml": strToU8(
        `<worksheet><sheetData><row r="1"><c r="A1"><v>99</v></c></row></sheetData></worksheet>`
      ),
    });

    const sheets = parseXlsxSheets(zip);
    expect(sheets.map((s) => s.name)).toEqual(["Executive", "Empty", "Raw"]);

    // Sparse cells in Executive
    expect(sheets[0].totalRows).toBe(2);
    expect(sheets[0].totalCols).toBe(4);
    expect(sheets[0].rows[0]).toEqual(["Revenue", "", "Inline Note"]);
    expect(sheets[0].rows[1]).toEqual(["", "4200", "", "Q4"]);

    // Empty sheet
    expect(sheets[1].rows).toEqual([]);
    expect(sheets[1].totalRows).toBe(0);

    // Raw sheet moved last by workbook.xml order
    expect(sheets[2].rows).toEqual([["99"]]);
  });

  it("falls back to sorted worksheet filenames when rels file is absent", () => {
    const zip = zipSync({
      "xl/worksheets/sheet2.xml": strToU8(
        `<worksheet><sheetData><row r="1"><c r="A1"><v>2</v></c></row></sheetData></worksheet>`
      ),
      "xl/worksheets/sheet1.xml": strToU8(
        `<worksheet><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>`
      ),
    });

    const sheets = parseXlsxSheets(zip);
    expect(sheets.length).toBe(2);
    expect(sheets[0].rows).toEqual([["1"]]);
    expect(sheets[1].rows).toEqual([["2"]]);
  });
});
