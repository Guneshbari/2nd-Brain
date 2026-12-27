# Stage 8.3 — Native `vault_stats` Implementation Report

**Repository:** `Guneshbari/2nd-Brain` (`main`)
**Baseline Commit:** `cfdbcb7081fb08bd8e5ea1f3357dabfc6277d2a2` (Stage 8.2.5 accepted)
**Note:** Full `vault_stats` parity is **not** claimed while the four unresolved unknowns remain isolated in provisional helpers.

## 1. Files Changed

- [`src-tauri/src/vault_lifecycle.rs`](src-tauri/src/vault_lifecycle.rs) — implemented the recovered nested `vault_stats` schema, SQL queries, exact `activity` bucket calculations, 4 isolated provisional helpers, and targeted unit tests.
- [`src-tauri/src/commands.rs`](src-tauri/src/commands.rs) — updated `commands::vault_stats` to accept `live_docs: Option<Vec<String>>` (fixing the stale `Option<u64>` placeholder so it matches the existing frontend `src/api/ipc.ts` wrapper `liveDocs: unknown[] = []` and native binary contract) and pass `current_vault.path` alongside `db`. Epoch validation (`check_epoch`) and IPC command name/registration are preserved unchanged.
- [`src-tauri/tests/e2e_workflow.rs`](src-tauri/tests/e2e_workflow.rs) — updated the single `vault_stats` call site to pass `root` and `Some(&[])`, asserting `computedAt`, `activity.weeks.len() == 12`, and `activity.days.len() == 371`.
- [`STAGE-8.3-VAULT-STATS-IMPLEMENTATION-REPORT.md`](STAGE-8.3-VAULT-STATS-IMPLEMENTATION-REPORT.md) — this report.

## 2. Recovered Behavior Implemented

Top-level JSON response matches the Stage 8.2.1–8.2.5 native `serde::Serialize` layout (no placeholder fields retained):

- `computedAt` (ms since Unix epoch)
- `notes`: `{ count, bytes, empty, folders }`
- `attachments`: `{ count, bytes }`
- `otherFiles`: `{ count, bytes }`
- `tags`
- `links`
- `brokenLinks`
- `index`: `{ bytes, files, extractedTextBytes }`
- `history`: `{ docs, updates, bytes, orphanDocs, orphanBytes }`
- `largestNotes`: `[{ path, bytes, mtime }]`
- `largestFiles`: `[{ path, bytes, mtime }]`
- `heaviestHistory`: `[{ docId, path, updates, bytes }]`
- `activity`: `{ modifiedLast7d, modifiedLast30d, weeks: [12 ints], days: [371 ints] }`

All non-negative count/byte outputs use safe `u64` JSON integers (declared Rust integer type in the original binary remains provisional).

## 3. SQL Queries & Mappings

- **`links` / `brokenLinks`** (`.rodata 0x1ba9b08`, **Verified**):
  `SELECT COUNT(dst_note_id), COUNT(*) - COUNT(dst_note_id) FROM links`
- **`tags`** (**Partial**):
  `SELECT COUNT(DISTINCT tag_id) FROM note_tags`
- **`index.files`** (`.rodata 0x1bab58d`, **Verified**):
  `SELECT COUNT(*) FROM files`
- **`index.extractedTextBytes`** (`.rodata 0x1bab595`, **Verified**):
  `SELECT COALESCE(SUM(length(CAST(body AS BLOB))), 0) FROM file_text`
- **`history` & `heaviestHistory`** (`.rodata 0x1bab337`, **Verified**):
  Exact `UNION ALL` over `yjs_updates` and `yjs_snapshot` grouped by `doc_id`, mapped to `docs`, `updates`, `bytes`, `orphanDocs`, `orphanBytes`, and `heaviestHistory[].path` joined from `SELECT id, path FROM notes` (`null` if missing).
- SQLite errors propagate as `Err(String)`; nothing silently substitutes `0`.

## 4. Activity Calculation Details (**Verified**)

Implemented in `record_activity()` using exact Stage 8.2.5 instruction-level rules (`0x26c44b8..0x26c49c2`):
- `modifiedLast7d`: `(now_ms - mtime_ms) < 604_800_000`
- `modifiedLast30d`: `(now_ms - mtime_ms) < 2_592_000_000`
- `weeks`: length `12`, oldest→newest; `weeks_ago = max(0, now_ms - mtime_ms) / 604_800_000`; if `< 12`, increment `weeks[11 - weeks_ago]`
- `days`: length `371` (`53 × 7`), window `32_054_400_000` ms, oldest→newest:
  - `todayStartMs: Some(t)`: if `mtime_ms >= t` → `days[370] += 1`; else if `t - mtime_ms < 32_054_400_000` → `days[370 - (t - mtime_ms) / 86_400_000] += 1`
  - `todayStartMs: None`: `days_ago = max(0, now_ms - mtime_ms) / 86_400_000`; if `< 371`, increment `days[370 - days_ago]`

## 5. Four Remaining Unknowns & Isolated Provisional Policies

| # | Unknown | Helper | Provisional Policy |
|---|---|---|---|
| 1 | Top-N truncation limit & sort keys for `largestNotes`, `largestFiles`, `heaviestHistory` | `PROVISIONAL_TOP_N = 10`, `truncate_top_files_provisional`, `truncate_top_history_provisional` | Sort descending by `bytes` (tie-break by `path`/`doc_id` ascending), truncate to 10. |
| 2 | `attachments` vs `otherFiles` classification | `is_attachment_file_provisional(ext)` | Common image/audio/video/document/archive extensions count as `attachments`; other non-`.md` files count as `otherFiles`. |
| 3 | Empty or missing `liveDocs` orphan semantics | `is_orphan_doc_provisional(doc_id, live_set)` | Returns `false` when `liveDocs` is `None` or empty (prevents falsely marking all CRDT docs as orphans). Non-empty set flags `!set.contains(doc_id)`. |
| 4 | Exact source of `index.bytes` | `compute_index_bytes_provisional(db)` | Uses SQLite DB file size on disk (`metadata(db.path()).len()`, `0` only if `NotFound`). Alternative candidate (`files_fts` BLOB sum) remains unconfirmed. |

None of these provisional policies are claimed to be native-equivalent.

## 6. Local Verification Results

- `cargo fmt --check`: passed
- `cargo clippy --all-targets -- -D warnings`: passed
- `cargo test --lib vault_lifecycle`: **9 passed; 0 failed**
  - `vault_stats_empty_vault_has_exact_recovered_schema`
  - `vault_stats_populates_links_history_orphans_utf8_and_binary_sizes`
  - `vault_stats_activity_boundaries_and_both_today_start_paths`
  - `provisional_helpers_are_deterministic_and_isolated`
  - plus all 5 existing lifecycle & trash tests
- `cargo test --test e2e_workflow`: **1 passed; 0 failed**
- `cargo build`: passed
- `npx tsc --noEmit`: passed
- `npm test -- --run`: **8 test files, 25 tests passed**
- `npm run build`: passed

## 7. Deviations & Classifications

- **Verified:** Top-level & nested JSON structure, `links`/`brokenLinks` SQL, `history` `UNION ALL` SQL, `index.files` SQL, `index.extractedTextBytes` SQL, `activity` thresholds/bucket lengths/both `todayStartMs` paths.
- **Partial:** `tags` (`COUNT(DISTINCT tag_id)`), filesystem walk exclusions (`.context` and symlinks excluded; exact original walk filter not separately re-audited here), declared Rust integer type (`u64` chosen for non-negative counts).
- **Unknown:** The four provisional helpers listed in Section 5.
- **Deviation fixed for contract correctness:** `commands::vault_stats` `live_docs` changed from placeholder `Option<u64>` to `Option<Vec<String>>` to match `src/api/ipc.ts` and the recovered native contract.

## 8. Destructive Lifecycle Confirmation

- `delete_vault`: **not modified** (remains accepted Stage 8.2.3 OS Trash implementation).
- `delete_departed_vault`: **not modified** (remains isolated).
- `reset_vault_local_copy`: **not modified** (remains isolated).
