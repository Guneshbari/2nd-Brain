# Stage 3 — File Intelligence, Attachments & Document Viewers Audit

**Baseline:** `7e50dedbeb84596dadc3f7122e60d76188fdf5ec` (Stage 2.1 approved)  
**Sources:** `/home/gnx/Projects/agent-brain-re/` (`desktop` `.rodata`, `sqlite_ddl.txt`, `index-DmslMJJJ.js`, `ipc_signatures.txt`, and the 7 viewer chunks).

## 1. Original Evidence Summary

| Subsystem | Verified Evidence | Classification |
|---|---|---|
| `files.text_status` | `.rodata` `0x1bad576`: `pending \| ok \| skipped_size \| unsupported \| error` | **Verified** |
| `files.kind` | `.rodata` `0x1bb2367`: `audio`, `presentation`, `spreadsheet`, `office-doc`, `archive` (plus text/code/image/video/pdf) | **Verified** |
| OOXML extraction | `.rodata` `0x1bb2378` & `0xfa280`: `word/document.xml`, `xl/sharedStrings.xml`, `xl/worksheets/sheet*.xml`, `ppt/slides/slide*.xml` | **Verified** |
| `file_text` cache | `file_text(sha256 PRIMARY KEY, chars, body, created_at)`; orphan prune log `[extract] pruned <n> orphaned cached texts` (`0xd8266`) | **Verified** |
| `attachment_hashes` | `attachment_hashes(path PRIMARY KEY, size, mtime_ns, sha256)`; avoids re-reading unchanged binaries | **Verified** |
| Binary IPC contracts | `index-DmslMJJJ.js`: `read_binary_file` returns raw `ArrayBuffer`; `write_binary_file` & `write_tree_binary` send **`G1({ relPath, expectedEpoch }, bytes)`** | **Verified** |
| `DataTable` limits | `DataTable-CaemzfUl.js`: `MAX_ROWS = 2000`, `MAX_COLS = 200`, empty state `"This file has no rows."`, `#` gutter | **Verified** |
| `CodeView` limit | `CodeView-C6Ek4S9f.js`: `MAX_CODE_BYTES = 10 * 1024 * 1024` checked via `file_stat` before read | **Verified** |
| `CsvView` parser & limit | `CsvView-BNXAuqtg.js`: `MAX_CSV_BYTES = 5 * 1024 * 1024`; exact `W` parser (BOM strip, quoted fields, `""` escapes, embedded newlines, `/\.tsv$/i` → `"\t"`) | **Verified** |
| `DocxView` / `XlsxView` | `DocxView-BbEsvYQR.js` & `XlsxView-BlSzIq_v.js`: `10 MB` confirmation prompts keyed per `path` (`confirmedPath === path`); `XlsxView` resolves sheet order via `xl/_rels/workbook.xml.rels` with fallback to sorted filenames, renders multi-sheet tabs + `DataTable` | **Verified** (limits/rels/table) / **Partial** (DOCX renders extracted text, not `mammoth` HTML) |
| `AudioView` / `VideoView` | `AudioView-BMLN4OsI.js` & `VideoView-CsswxL6P.js`: `engineCanPlay` recalculated on `path`/`mime` change, local binary `read_binary_file` → `Blob` URL with `revokeObjectURL` cleanup, in-flight cancellation, and fallback error | **Verified** |
| `skipped_size` handling | `src-tauri/src/extract.rs::index_file_with_limit` avoids reading oversized files into memory when a caller passes an explicit cap; default `index_file` passes `None` (no invented threshold) | **Verified** (mechanism) / **Unknown** (original cap value) |
| OLE (`cfb`) legacy formats | Mentioned in binary crate inventory; exact `.doc`/`.xls`/`.ppt` stream parsing not fully recovered | **Unknown** (deferred, not invented) |
| Cloud attachment upload/download | `upload_attachment` / `download_attachment` require cloud `/api/*` | **Deferred to Stage 6** |

## 2. IPC Contract Comparison

| Command | Original Contract | Pre-Stage-3 Status | Stage 3 Status |
|---|---|---|---|
| `get_file_text` | `{ path }` → `string \| null` | Stub (`Err`) | **Implemented** (reads `file_text` joined by `files.text_sha`) |
| `list_file_rows` | `()` → `FileRow[]` | Unregistered | **Implemented** |
| `list_binaries` | `{ expectedEpoch }` → `BinaryEntry[]` | Unregistered | **Implemented** (uses `attachment_hashes` cache) |
| `binary_exists` | `{ relPath, expectedEpoch }` → `bool` | Unregistered | **Implemented** |
| `file_stat` | `{ relPath, expectedEpoch }` → `{ size, mtimeMs, sha256 } \| null` | Unregistered | **Implemented** |
| `read_binary_file` | `{ relPath, expectedEpoch }` → binary `Response` | Unregistered | **Implemented** |
| `write_binary_file` | `G1({ relPath, expectedEpoch }, bytes)` → `void` | Unregistered | **Implemented** |
| `write_tree_binary` | `G1({ relPath, expectedEpoch }, bytes)` → `void` | Unregistered | **Implemented** |

## 3. Preserved Unknowns
- All 5 Stage 1.1.1 unknowns remain in `STAGE-1.1-COMPATIBILITY-AUDIT.md`.
- Stage 2.1 CodeMirror decoration plugins & compaction debounce remain in `STAGE-2-YJS-PROTOCOL-AND-EDITOR-AUDIT.md`.
- Exact extraction byte limit for `text_status = "skipped_size"` in `src/extract.rs` is not recovered (**Unknown**; we do not claim the 10 MB viewer constant is the backend indexing cap).
- Exact legacy binary OLE (`.doc`/`.xls`/`.ppt`) extraction streams remain **Unknown**; unsupported formats record `text_status = "unsupported"`.
- **Stage 3.2 Compatibility Limitation (`src/utils/xlsxPreview.ts`):** Relationship-based fallback runs only when `resolvedSheets.length === 0`. If a workbook has partial valid relationships (e.g., 2 of 3 sheets resolve), the unresolvable sheet is not recovered by fallback. Documented as a narrow edge-case limitation.
