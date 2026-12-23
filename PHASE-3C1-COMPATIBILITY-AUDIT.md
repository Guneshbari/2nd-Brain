# Phase 3C.1 — Compatibility Audit

**Baseline Reviewed:** `1237c32d8605ed32ed993661b075fafaba623856`  
**Methodology:** Evidence-first comparison against [PHASE-3C1-ORIGINAL-BEHAVIOUR-SPECIFICATION.md](file:///home/gnx/Projects/agent-brain-reconstructed/PHASE-3C1-ORIGINAL-BEHAVIOUR-SPECIFICATION.md).

## 1. Verified Compatibility Gaps & Corrections Applied
1. **`search_notes` snippet ellipsis (`src-tauri/src/index.rs`):** Changed `'...'` → `'…'` (`U+2026`) to match `.rodata` SQL at `0x1bab7c6`.
2. **`rename_path` IPC contract (`src-tauri/src/commands.rs`):** Added optional `allow_excluded_target` and `defer_links` parameters matching `index-DmslMJJJ.js` (`ue("rename_path", ...)`).
3. **Real schema verification test (`src-tauri/src/db.rs`):** Replaced synthetic `fk_parent`/`fk_child` test with direct verification of all 6 indexes, FTS5 `unicode61 remove_diacritics 2` tokenizer, and zero undeclared SQL `FOREIGN KEY` clauses on `links`/`note_tags`/`yjs_updates`.
4. **Yjs binary codec (`src-tauri/src/yjs.rs`):** Added `encode_yjs_state_frame` implementing the verified `Gpe` + 9-byte `Tme` wire layout from `index-DmslMJJJ.js` with unit test coverage.
5. **Documentation restoration (`.gitignore` + Git history `698d682`):** Removed broad ignore patterns (`*-REPORT.md`, `PHASE-*.md`, `IPC-CONTRACT-MATRIX.md`, `RECONSTRUCTION-TRACEABILITY.md`) and restored all Phase 3A/3B reports.

## 2. Behaviours Preserved (Not Defects)
- **4 MB note-size cap:** Verified at `0x1cae41a` as an **indexing-only** cap (`indexing title only, skipping body + links`). `write_note` intentionally remains unrestricted.
- **No SQL `FOREIGN KEY` clauses on `links`/`note_tags`/`yjs_updates`:** Matches recovered DDL verbatim.

## 3. Remaining Unknowns
- Exact `PRAGMA user_version` integer migration steps inside `FUN_026a12f0`.
- Exact `busy_timeout` millisecond value in the original binary.
- Exact `write_note` behaviour when `expectedSha` is supplied for a non-existent file.
- Full `G1`/`Gpe`/`Kpe` binary IPC wiring between `src/api/ipc.ts` and `commands.rs` (currently JSON on the wire while codec is ready in `yjs.rs`).

## 4. Deferred Improvements — Post-Reconstruction
- Write-boundary size limits (only if product requirements later call for them).
- Advisory cross-process file locking for external out-of-process vault editors.
- Optional SQL `FOREIGN KEY` constraints beyond the original schema.
- Parent-directory `fsync` after atomic renames.
