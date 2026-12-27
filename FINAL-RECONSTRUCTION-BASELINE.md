# Final Reconstruction Baseline — 2nd-Brain (Agent Brain 0.1.127)

**Repository:** `Guneshbari/2nd-Brain` (`main`)
**Baseline Commit:** `afad6cefe5a58bb822a349c96e09fa3bd33bcd40` (Stage 8.4)
**Working Tree:** Clean (no uncommitted changes at baseline)
**Reference ELF (Read-Only):** `/home/gnx/Projects/agent-brain-re/extracted/squashfs-root/usr/bin/desktop`
- `SHA-256`: `f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`

## 1. Subsystem Inventory (`src-tauri/src/` — 25 Rust modules)

| Module | Subsystem | Status |
|---|---|---|
| `db.rs` | SQLite WAL + 16 tables + 6 indexes + migrations | Implemented & Verified |
| `index.rs`, `notefile.rs` | Note CRUD, FTS5 search, UTF-8-safe link/tag parsing | Implemented & Verified |
| `yjs.rs` | Binary `G1`/`Kpe` framing, snapshots, updates, drift | Implemented & Verified |
| `watcher.rs` | `notify` watcher (`modified`, `removed`, `tree`), `index-ready` | Implemented & Partial |
| `trash.rs`, `clipboard.rs` | Vault trash recovery copies + `clipboard_clear_if` | Implemented & Verified |
| `attachments.rs`, `extract.rs` | Binary attachment store, OOXML extraction, SHA-256 cache | Implemented & Partial |
| `dashboard.rs` | Dashboard mount/unmount, 64 KB state cap, webview guard | Implemented & Verified |
| `agent_runner.rs` | Claude/Codex CLI runner, version gate, process-group cancel | Implemented & Partial |
| `skills_sync.rs` | Discovery, parsing, transactional install/remove, ZIP export | Implemented & Partial |
| `oauth.rs` | Google OAuth loopback listener, cancellation, timeout | Implemented & Verified |
| `keychain.rs` | OS keyring (`keyring = 3.6.3`) & vault-secret CRUD | Implemented & Partial |
| `sync_rules.rs` | Vault config, types, `.benaiosignore` (`O_NOFOLLOW` Linux) | Implemented & Partial |
| `sync_batches.rs` | Bootstrap G1 batch, delete batch, HTTPS/TLS (`reqwest 0.13.4` + `ring`) | Implemented & Partial |
| `external_io.rs`, `note_id_sync.rs` | External read/import/export, note-ID heal/rebind/swap | Implemented & Partial |
| `vault_lifecycle.rs` | `peek_vault_stamp`, `delete_vault` (OS Trash 3×300 ms), `delete_departed_vault`, `reset_vault_local_copy`, `vault_stats` | Implemented & Partial |
| `folder_safety.rs`, `nav_guard.rs` | Root/$HOME deletion guards, HTTPS navigation allowlist | Implemented & Verified |
| `commands.rs`, `lib.rs`, `state.rs`, `main.rs` | Tauri 2 shell, `AppState`, 125 registered IPC commands | Implemented & Verified |

## 2. Frontend Inventory (`src/`)

- `src/App.tsx`, `src/main.tsx`, `src/state/appStore.tsx`
- `src/api/ipc.ts` (124 command wrappers), `src/api/yjsBinary.ts`
- `src/components/`: `Editor.tsx`, `Viewers.tsx`, `SearchView.tsx`, `VaultPicker.tsx`, `AgentRunnerPanel.tsx`, `Dialogs.tsx`
- `src/utils/xlsxPreview.ts`, `src/styles/original.css`, `src/styles/shell.css`
- 8 Vitest suites (`src/__tests__/`): 25/25 passing.

## 3. Baseline Code Hygiene Check

- `git grep` found **zero** `TODO`, `FIXME`, `unimplemented!`, or `todo!` markers in `src/` or `src-tauri/src/`.
- All `placeholder` matches in `src/` are legitimate HTML input placeholder attributes.
- 49 `#[cfg(...)]` platform-conditional annotations across `src-tauri/src/*.rs`.
- Tauri CSP configured strictly in `src-tauri/tauri.conf.json` (`object-src 'none'; base-uri 'self'; form-action 'none'`).
- Rebranded identity for side-by-side comparison: **`2nd Brain`** (`com.secondbrain.desktop`, scheme `secondbrain`).
