# Final Cross-Subsystem Acceptance Audit (Post-Stage 7.3.2)

**Repository:** `Guneshbari/2nd-Brain` (`branch: main`)  
**Baseline Commit:** `75649570b654f69cb7ef34d99fe64bb44ab0b12d`  
**Target Binary:** Agent Brain `0.1.127` (`desktop` `SHA-256: f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`)  
**Audit Scope:** Documentation-only reconciliation of all accepted Stages 1–7.3.2 against `main` HEAD. **Does not claim full 1:1 parity.**

---

## 1. Stage-by-Stage Reconciliation Against `main`

| Stage | Commit(s) | Subsystems | Review Status |
| --- | --- | --- | --- |
| Phase 3B / 3C.1 | `b528dc6` | React shell, `db.rs` (16 tables / 6 indexes / FTS5), `notefile.rs`, `index.rs`, `yjs.rs` | Baseline accepted |
| Stage 1 / 1.1 / 1.1.1 | `595b59a` → `9922aba` → `1b07a48` | `folder_safety.rs`, `trash.rs`, `watcher.rs`, `clipboard.rs`, native dialogs | Accepted |
| Stage 2 / 2.1 | `e051cc8` → `7e50ded` | `yjs.rs`, `yjsBinary.ts` (`G1`/`Gpe`/`Kpe`/`Tme`), `Editor.tsx` | Accepted (Editor Partial) |
| Stage 3 / 3.1 / 3.2 | `a6bdd93` → `3c6d2d7` → `6d4621a` | `extract.rs`, `attachments.rs`, OOXML/CSV/media viewers | Accepted (DOCX HTML Partial) |
| Stage 4 / 4.1 | `2a5505a` → `9787daa` | `nav_guard.rs`, `dashboard.rs`, `GraphView` (force/globe/flat/radial/ring) | Accepted |
| Stage 5.0–5.4 | `7f1c09f` → `b601626` | `agent_runner.rs`, `skills_sync.rs` (10 commands, discovery + transactional install/remove/export) | Accepted & Frozen |
| Stage 6.0–6.1.1 | `d74db19` → `20e59c8` → `aa2f83e` (`d193fb0` fix) | `oauth.rs` (loopback HTTP listener, cancellation, full-header read fix) | Accepted |
| Stage 6.2 | `0c96d85` | `keychain.rs` (`keyring v3.6.3`, logical namespace separation) | Accepted (with limitations) |
| Stage 6.3–6.3.2 | `47d33c2` → `9c9b1aa` → `6603c43` → `bf85fb9` | `sync_rules.rs` (config, types, sync rules, `.benaiosignore`, Linux `O_NOFOLLOW`) | Accepted |
| Stage 6.4 / 6.4.1 | `0d1075c` → `600e479` | `vault_lifecycle.rs` (unverified destructive ops isolated) | Accepted as isolation only |
| Stage 7.0–7.1 | `7575a0d` → `a7d4fb9` → `6ecfa49` | `external_io.rs` (`read_external_file`, `import_paths`, `export_path`) + CI (`7f89455`) | Accepted (with qualifications) |
| Stage 7.2 | `57b6bae` → `d193fb0` | `note_id_sync.rs` (`heal`, `rebind`, `swap`, `content_evidence`, `excluded_hashes`) | Accepted (with qualifications) |
| Stage 7.3–7.3.2 | `8bdf9ef` → `889914b` → `8013eed` → `7564957` | `sync_batches.rs` (5 commands, `G1` bootstrap, fail-closed `.benaiosignore`, chunked/bounded HTTP) | Accepted (gaps preserved) |

---

## 2. Programmatic IPC Registration & Coverage Audit

Verified directly against `src-tauri/src/lib.rs`, `src-tauri/src/commands.rs`, `src/api/ipc.ts`, and original `index-DmslMJJJ.js`:

| Metric | Count | Details |
| --- | --- | --- |
| Original `index-DmslMJJJ.js` `ue()` commands | **124** | Extracted from original bundle |
| Registered in `src-tauri/src/lib.rs` (`generate_handler!`) | **125** | Zero duplicates, zero stubs |
| Implemented `#[tauri::command]` in `src-tauri/src/commands.rs` | **125** | Exact 1:1 match with `lib.rs` |
| Strict frontend wrappers in `src/api/ipc.ts` | **124** | Exact 1:1 match with original JS |
| `Original - Registered` | **0** | No missing original IPC commands |
| `Frontend - Registered` | **0** | No unregistered frontend wrappers |
| `Registered - Original` / `Registered - Frontend` | **1** | `query_notes` (Phase 3C.1 extra backend command, not called by original JS) |

No `todo!`, `unimplemented!`, `TODO`, or `FIXME` markers remain in `src-tauri/src/`.

---

## 3. Consolidated Evidence & Gap Matrix

### Verified (Evidence-Backed Parity)
- SQLite schema DDL (16 tables, FTS5, 6 indexes), `notefile.rs` CRUD & frontmatter/links/tags.
- Binary Yjs wire formats (`G1`/`Gpe`/`Kpe`/`Tme`), `last_update_id`, bounds checking, `apply_bootstrap_batch` `G1` request framing.
- `folder_safety.rs` root/`$HOME` guards, `trash.rs` atomic recovery copy & `"recovery copy is not file"` error string.
- `watcher.rs` structured `files-changed` (`modified`/`removed`/`tree`), `index-ready`, `vault-opened`, `files-indexed`.
- `clipboard.rs` conditional `clear_if` retaining SHA-256 on OS clear failure.
- `nav_guard.rs` (`tauri::Url`) and `dashboard.rs` main-webview caller guard + `onLoad` `Channel<Value>`.
- `agent_runner.rs` separate Claude/Codex builders, Codex `>= 0.160.1` gate, single-run lock, Unix process-group kill.
- `skills_sync.rs` 25 MiB cap, `SKILL.md` check, symlink/traversal rejection, explicit install commit point & backup preservation.
- `oauth.rs` `127.0.0.1:0` loopback, `/cb?state=...`, cancellation on `listen()` replacement, full-header TCP read loop.
- `external_io.rs` raw binary `read_external_file` + `ExternalFileTooLarge` mapping.
- `sync_batches.rs` 64-file delete cap, `ifAtBaseOf` SHA guard, `allowExcluded` fail-closed wiring, `tree` (`Ut()`) attachment-path scope, SHA mismatch error format (`downloaded bytes hash to {actual}, expected {expected}`).

### Partial (Implemented, Incomplete Parity)
- **Cloud attachment HTTP transport (`sync_batches.rs`):** Original binary bundles `reqwest-0.13.4` + `rustls-0.23.46` + `hyper-1.10.1`. Reconstruction handles plain `http://` only (bounded reads, `Content-Length`, `Transfer-Encoding: chunked`). `https://`, redirects, and HTTP Range downloads are unsupported.
- **`apply_bootstrap_batch` return shape (`sync_batches.rs`):** Original frontend consumes per-entry `{ docId, status: "written" | "unchanged" | "rejected" }` (non-atomic per-entry apply). Reconstruction returns `{ applied: usize }`.
- **`.benaiosignore` matching (`sync_batches.rs`):** Fail-closed basic glob matcher; not proven equivalent to original `globset`.
- **`delete_vault` / `delete_departed_vault` / `reset_vault_local_copy` (`vault_lifecycle.rs`):** Unverified destructive operations isolated in `remove_vault_dir_unverified()` / `remove_context_dir_unverified()`.
- **`heal_note_id` vs `rebind_note_id` (`note_id_sync.rs`):** Shared helper; semantic equivalence of the two original handlers is unconfirmed.
- **`content_evidence` (`note_id_sync.rs`):** `files` filtering rules not fully established.
- **`import_paths` / `export_path` (`external_io.rs`):** Conflict/no-overwrite, export truncate/overwrite, and atomicity details remain partial.
- **`keychain.rs`:** Uses reserved key prefixes for logical separation in the same OS keyring service/account tuple; separate maps in memory.
- **`skills_sync.rs`:** Discovery return schemas and `ExportSkillFile` shape remain partial.
- **`agent_runner.rs`:** Env allowlist, `stream-json` unwrap, and auth probe remain partial; Claude flags `--permission-prompts` / `--setting-sources` / `--settings` values unrecovered.
- **`Editor.tsx`, `DocxView`, `GraphView`:** Custom CodeMirror decorations, DOCX HTML rendering, and WebGL shader visuals remain partial.
- **`oauth.rs`:** Incomplete-header edge case, timeout duration, mismatch abort vs continue, and dup-await message remain partial.

### Inferred / Strong Inference
- `64 KiB` backend `.benaiosignore` cap (`sync_rules.rs` — verified in JS `tve = 64 * 1024`).
- `.context/config.json` and `.context/types.json` exact relative paths (`sync_rules.rs`).
- `64 KiB` dashboard state limit (`dashboard.rs`).
- Reconstruction-only safety bound `MAX_HTTP_RESPONSE_BYTES = 64 MiB` (`sync_batches.rs` — **not** an original constant).

### Unknown
- Whether `delete_vault` / `delete_departed_vault` originally move to OS trash or permanently delete.
- Exact preserved-vs-removed file list inside `.context/` for `reset_vault_local_copy`.
- `vault_stats` full response schema.
- `materialize_notes_batch` native behavior when `indexOnly == false` (no content payload in IPC args).
- Exact SQLite `user_version` migration history steps.
- Legacy OLE document extraction format and backend `skipped_size` threshold.
- Keychain maximum value length.
- CodeMirror compaction debounce interval and custom decoration plugins.

---

## 4. Cross-Subsystem Risks & Separation of Concerns

### A. Functional Parity Gaps
1. **Cloud sync transport (`sync_batches.rs`):** Plain HTTP only blocks any real HTTPS cloud backend.
2. **Bootstrap return contract (`sync_batches.rs`):** `{ applied }` cannot drive the original frontend's per-entry `"written" | "unchanged" | "rejected"` retry/merge flow.
3. **Vault lifecycle (`vault_lifecycle.rs`):** Permanent `remove_dir_all` could cause unintended data loss if original uses OS trash.
4. **`materialize_notes_batch` (`indexOnly: false`) & `note_id_sync` aliases:** Unconfirmed native behavior in sync edge cases.

### B. Security Hardening Gaps
1. **Filesystem TOCTOU:** `symlink_metadata()` followed by `open()`/`rename()` across `skills_sync.rs`, `sync_rules.rs`, `sync_batches.rs`, `external_io.rs`, `note_id_sync.rs` is not descriptor-relative (`openat`/`renameat`).
2. **Target ancestry above `HOME`:** `skills_sync.rs` checks ancestry between `HOME` and target root, not above `HOME`.
3. **Keychain OS isolation:** `keychain.rs` relies on reserved key prefixes rather than distinct OS keyring service names.
4. **Epoch lock vs filesystem I/O:** `commands.rs` validates `expectedEpoch` under the `AppState` mutex and releases before filesystem I/O, allowing an in-flight operation to finish against a previously open vault during a concurrent vault switch.

### C. Platform Compatibility Gaps
1. **Non-Linux-`x86_64`/`aarch64` `O_NOFOLLOW`:** `sync_rules.rs` and `sync_batches.rs` apply `O_NOFOLLOW` + `ELOOP` mapping only on Linux `x86_64` and `aarch64`.
2. **Atomic file replacement:** `std::fs::rename` replacement guarantees are documented as Unix-only (Windows replace semantics unverified).
3. **Permission-denied test coverage:** `sync_batches.rs` tests invalid UTF-8 and symlinked `.benaiosignore`, but does not explicitly simulate `EACCES` permission-denied reads.

---

## 5. Prioritized Stage 8 Roadmap

| Priority | Workstream | Evidence Required Before Editing | Acceptance Criteria |
| --- | --- | --- | --- |
| **P0** | **Stage 8.1 — Attachment HTTPS/TLS Transport** | Reconcile `reqwest-0.13.4` / `rustls-0.23.46` config (redirects, timeouts, range headers) from original binary/decompilation | `upload_attachment` & `download_attachment` support HTTPS (TLS), redirects, bounded streaming, and Range requests; local TLS + HTTP fixture tests pass in CI |
| **P0** | **Stage 8.2 — Destructive Vault Lifecycle Parity** | Disassemble call sites for `delete_vault`, `delete_departed_vault`, `reset_vault_local_copy` in Ghidra to confirm trash vs permanent delete and `.context/` file list | Verified deletion mode and exact reset scope implemented, replacing `*_unverified()` wrappers with targeted safety tests |
| **P1** | **Stage 8.3 — `apply_bootstrap_batch` Per-Entry Status Contract** | Verify exact JSON field names (`docId`, `status`, `reason?`) expected by `rQ` / `pOe` in `index-DmslMJJJ.js` | Rust returns per-entry status array, `ipc.ts` wrapper & tests updated, partial-failure batch continues processing remaining entries |
| **P1** | **Stage 8.4 — `.benaiosignore` `globset` Parity & `EACCES` Test** | Confirm original crate (`globset` / `ignore`) and pattern semantics (negations `!`, anchoring, case sensitivity) | Replace basic matcher with `globset`-compatible matching; add `#[cfg(unix)]` permission-denied test (skipping gracefully if running as root) |
| **P2** | **Stage 8.5 — Remaining Sync Semantics** | Recover `materialize_notes_batch(indexOnly: false)`, `heal_note_id` vs `rebind_note_id`, `content_evidence` filtering | Evidence documented and behavior aligned; remove corresponding Partial labels |
| **P2** | **Stage 8.6 — Hardening & Portability Pass** | Audit descriptor-relative (`openat`) options, cross-platform `O_NOFOLLOW` (macOS / other Linux arches), OS keyring service separation | Reduced TOCTOU window, broader Unix `O_NOFOLLOW`, verified distinct OS keyring service names |
| **P3** | **Stage 8.7 — UI & Remaining Contract Polish** | Inspect `Editor`, `DocxView`, `GraphView` chunks and `vault_stats` call site | Recover `vault_stats` schema, DOCX HTML rendering, CodeMirror decorations, and GraphView shader visuals |

---

## 6. Current CI Verification Snapshot

- Commit `75649570b654f69cb7ef34d99fe64bb44ab0b12d` — GitHub Actions Run `51979936024` (**`success`**):
  - `IPC Registration Integrity`: `success` (4s)
  - `Frontend (Typecheck, Test, Build)`: `success` (26s)
  - `Rust Backend (Fmt, Clippy, Test, Build)`: `success` (1m27s; 77/77 Rust unit tests reported passing locally)
