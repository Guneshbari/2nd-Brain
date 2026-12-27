# Final Native Parity Matrix — 2nd-Brain (Agent Brain 0.1.127)

## 1. Newly Closed Comparator Evidence (Final Pass)

Disassembly of the two `vault_stats` sorting functions referenced in Stage 8.4:

| Function | Array | Element Size | Primary Sort | Tie-Break | Limit | Status |
|---|---|---|---|---|---|---|
| `0x2273b00` (`0x2273b73..0x2273bd0`) | `largestNotes`, `largestFiles` | `0x28` (40 B) | **`bytes` DESC** (`cmp curr, prev; jge` keeps) | **`path` ASC** (`memcmp` at `0x2273ba4`) | **`10`** (`0x26c5501`, `0x26c5551`) | **VERIFIED** |
| `0x2273910` (`0x2273993..0x22739f0`) | `heaviestHistory` | `0x40` (64 B) | **`bytes` DESC** (`cmp curr, prev; jge` keeps) | **`doc_id` ASC** (`memcmp` at `0x22739c4`) | **`10`** (`0x26c560e`) | **VERIFIED** |

Both match `src-tauri/src/vault_lifecycle.rs` (`truncate_top_files_provisional` and `truncate_top_history_provisional`) exactly.

## 2. Subsystem-by-Subsystem Native Parity Matrix

| Subsystem | Original Evidence | Reconstructed Behavior | Automated Tests | Status | Risk / Impact |
|---|---|---|---|---|---|
| SQLite Schema & Migrations | 16 tables + 6 indexes DDL | `db.rs` initializes all 16 tables + 6 indexes transactionally | `db::tests` (4/4) | **VERIFIED** | Low (exact `user_version` step ints unrecovered) |
| Note CRUD, Links, Tags, FTS5 | `notes`, `links`, `tags`, `notes_fts`, UTF-8 byte offsets | `index.rs`, `notefile.rs` (4 MB cap, UTF-8-preserving code/link span stripping) | `index::tests`, `notefile::tests` | **VERIFIED** | Low |
| Binary Yjs IPC & Editor | `G1`/`Kpe` framing, `Y.UndoManager`, CodeMirror 6 | `yjs.rs`, `yjsBinary.ts`, `Editor.tsx` | `yjs::tests`, `yjsBinary.test.ts`, `editor.test.tsx` | **PARTIAL** | Low (custom CM6 decorations & compaction debounce unknown) |
| Watcher & Trash Recovery | `notify`, `modified`/`removed`/`tree`, atomic trash copies | `watcher.rs`, `trash.rs`, `clipboard.rs` | `watcher::tests`, `trash::tests`, `clipboard::tests` | **PARTIAL** | Low |
| File Intelligence & Viewers | OOXML ZIP/XML, 10 MB/5 MB limits, Blob media | `extract.rs`, `attachments.rs`, `Viewers.tsx`, `xlsxPreview.ts` | `extract::tests`, `attachments::tests`, `viewers.test.tsx`, `xlsxPreview.test.ts` | **PARTIAL** | Low (legacy OLE & full DOCX HTML rendering open) |
| Graph & Dashboards | Force/globe/flat/radial/ring layouts, `colorMode`, 64 KB state cap | `dashboard.rs`, `GraphView` in `Viewers.tsx` | `dashboard::tests`, `graphView.test.tsx` | **VERIFIED** | Low |
| Agent Runtime | Claude/Codex CLI, Codex `>= 0.160.1`, `setpgid` cancel | `agent_runner.rs` | `agent_runner::tests` (4/4) | **PARTIAL** | Medium (env filtering & unrecovered Claude flags) |
| Skills Sync | Discovery, frontmatter, tx commit-point swap, ZIP export | `skills_sync.rs` | `skills_sync::tests` (10/10) | **PARTIAL** | Low (cross-platform rename / `ExportSkillFile` open) |
| OAuth Loopback | Loopback listener, cancellation, finishing HTML | `oauth.rs` | `oauth::tests` (4/4) | **PARTIAL** | Low |
| Keychain & Secrets | `keyring = 3.6.3`, error prefixes, `vk:`/`benaios.keys:` | `keychain.rs` | `keychain::tests` (2/2) | **PARTIAL** | Low |
| Sync Rules & `.benaiosignore` | `O_NOFOLLOW` Linux x86_64/aarch64, fail-closed | `sync_rules.rs`, `sync_batches.rs` | `sync_rules::tests`, `sync_batches::tests` | **PARTIAL** | Medium (non-Linux `O_NOFOLLOW`, basic matcher vs `globset`) |
| Attachment HTTPS/TLS | `reqwest 0.13.4` + `rustls` (`ring`), 64 KiB `0600` snapshot | `sync_batches.rs` | 8 HTTP/HTTPS tests | **VERIFIED** (transport) / **PARTIAL** (policy) | Low |
| `delete_vault` | `trash =5.2.6`, 3×300 ms, exact 108-byte error, no `remove_dir_all` | `vault_lifecycle.rs` + async `spawn_blocking` | 3 targeted tests | **VERIFIED** (indirect vtable noted) | Low |
| `delete_departed_vault` | `vault-mismatch` + `src/commands.rs:891` unsynced-item log | `remove_vault_dir_unverified()` isolated | Org-match & symlink tests | **UNKNOWN** (retention) | **High** (destructive path; keep isolated until decompiled) |
| `reset_vault_local_copy` | `"delete the vault's sync data"` + `.context` | `remove_context_dir_unverified()` isolated | Preserves user notes & `.benaiosignore` | **UNKNOWN** (`.context/` scope) | **Medium** (keep isolated) |
| `vault_stats` | Nested JSON, SQL (`links`, `history`, `index.files`, `extractedTextBytes`), `activity` (`12`w/`371`d), `top-N = 10`, comparators `0x2273b00`/`0x2273910` | `vault_lifecycle.rs` (`Option<Vec<String>>` in `commands.rs`) | 4 comprehensive tests + E2E | **PARTIAL** | Low (4 isolated unknowns: `attachments`, empty `liveDocs`, `index.bytes`, `notes.empty`/`.benaiosignore`) |
| E2E Temp-Vault Workflow | Full note/search/Yjs/attachment/import/export/stats/reset/delete flow | `src-tauri/tests/e2e_workflow.rs` | 1/1 passing | **VERIFIED** | Low |
