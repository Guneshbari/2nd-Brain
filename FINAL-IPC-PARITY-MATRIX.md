# Final IPC Parity Matrix — 2nd-Brain (Agent Brain 0.1.127)

**Automated Registration Audit (Verified):**
- Frontend `src/api/ipc.ts` commands: **124**
- Backend `src-tauri/src/lib.rs` `generate_handler!` commands: **125**
- Missing in backend (called by frontend, unregistered in Rust): **0**
- Extra in backend (not in original frontend `ue()` list): **1** (`query_notes`)
- Stub handlers: **0**

## Priority Contract Verification

| Command | Frontend Wrapper | Backend Handler | Contract Status | Remaining Qualification |
|---|---|---|---|---|
| `delete_vault` | `deleteVault(path)` | `async commands::delete_vault` (`spawn_blocking`) | **VERIFIED** | OS Trash `trash =5.2.6`, 3×300 ms retry, exact 108-byte error, no `remove_dir_all` fallback. Indirect vtable pointer not statically dereferenced. |
| `delete_departed_vault` | `deleteDepartedVault(path, organizationId)` | `commands::delete_departed_vault` | **PARTIAL** | `src/commands.rs:891` logs `membership ended: kept {} item(s) that never synced in {}`; exact predicate & return-count meaning remain **UNKNOWN**. |
| `reset_vault_local_copy` | `resetVaultLocalCopy(path, expectedEpoch)` | `commands::reset_vault_local_copy` | **PARTIAL** | Removes `.context/` while preserving user files; exact preserved-vs-removed entries inside `.context/` remain **UNKNOWN**. |
| `peek_vault_stamp` | `peekVaultStamp(path)` | `commands::peek_vault_stamp` | **VERIFIED** | Reads `organizationId`/`serverVaultId`, rejects symlinks/non-dirs. |
| `vault_stats` | `vaultStats(liveDocs, todayStartMs, expectedEpoch)` | `commands::vault_stats` (`Option<Vec<String>>`) | **PARTIAL** | Nested schema, SQL (`links`, `brokenLinks`, `history`, `index.files`, `index.extractedTextBytes`), `activity` (`12` wk / `371` d, both `todayStartMs` paths), `top-N = 10`, and comparators (`0x2273b00` `bytes DESC, path ASC`; `0x2273910` `bytes DESC, doc_id ASC`) **VERIFIED**. 4 unknowns remain isolated (`attachments` vs `otherFiles`, empty `liveDocs`, `index.bytes` source, `notes.empty`/`.benaiosignore`). |
| `apply_bootstrap_batch` | Binary `G1` frame | `commands::apply_bootstrap_batch` (`InvokeBody::Raw`) | **PARTIAL** | Binary wire format & header validation **VERIFIED**. Current return `{ applied }` vs original per-entry `{ docId, status }` remains **UNKNOWN**. |
| `materialize_notes_batch` | `materializeNotesBatch(items, indexOnly, expectedEpoch)` | `commands::materialize_notes_batch` | **PARTIAL** | `indexOnly: true` **VERIFIED** and regression-tested; full `indexOnly: false` conflict semantics remain **UNKNOWN**. |
| `upload_attachment` / `download_attachment` | Binary/JSON | `commands::upload_attachment` / `download_attachment` | **PARTIAL** | HTTPS/TLS via `reqwest =0.13.4` + `rustls` (`ring`), bounded 64 KiB `0600` temp snapshot streaming, post-send mutation check **VERIFIED** (Stage 8.1.1 accepted). Redirect/timeout/retry/proxy/resume policy details remain **UNKNOWN**. |
| `google_oauth_*` (3) | `googleOauthListen` / `Await` / `Cancel` | `commands::google_oauth_*` | **PARTIAL** | Loopback listener + in-flight cancellation (`Arc::ptr_eq`) **VERIFIED**. Original RNG/timeout/mismatch details remain **UNKNOWN**. |
| `skills_*` | All skill discovery/parse/sync/export wrappers | `commands::skills_*` | **PARTIAL** | Transaction commit-point rollback & `HOME` ancestry checks **VERIFIED**. Exact `ExportSkillFile` schema & cross-platform rename atomicity remain **PARTIAL/UNKNOWN**. |
| `agent_*` | Agent detect/run/cancel wrappers | `commands::agent_*` | **PARTIAL** | Codex `>= 0.160.1`, process-group cancel, single-run lock **VERIFIED**. Env filtering & unrecovered Claude flags remain **UNKNOWN**. |
| All other 109 commands | Matched 1:1 in `src/api/ipc.ts` | Registered in `src-tauri/src/lib.rs` | **VERIFIED** (wiring) | Detailed per-command historical provenance remains in `IPC-CONTRACT-MATRIX.md`. |
