# Phase 3A — Complete Reconstruction Audit & File-by-File Plan

**Target:** Agent Brain `0.1.127` (`com.benaios.context`)  
**Phase Gate:** `3A` (`implementation_allowed: false` — awaiting approval before Phase `3B`)  
**Reconstruction Workspace:** `/home/gnx/Projects/agent-brain-reconstructed/`  
**Read-Only Reference & Evidence Workspace:** `/home/gnx/Projects/agent-brain-re/`

---

## 1. Evidence Artifact Inventory (Verified)

| Artifact | Location / Identifier | Role |
|---|---|---|
| Original AppImage | `/home/gnx/Downloads/BenAI-OS-linux.AppImage` (`SHA-256: 43774d507b7bdb76434d4c68530258f74052b40dc5aed3230a618ebba5db389e`) | Untouched source package |
| Extracted Binary | `/home/gnx/Projects/agent-brain-re/extracted/squashfs-root/usr/bin/desktop` (`SHA-256: f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`) | Read-only ELF target |
| Ghidra 12.2 Checkpoint | `/home/gnx/Projects/agent-brain-re/ghidra_checkpoints/.../program-4e26782f-8702-48f1-8882-3a0042b7cb3b.gzf` (`ev_55dde8d5...`) | `15,308` procedures, `7,600` strings |
| Ghidra Decompilations | `evidence/ghidra_decompiled_targets.json`, `evidence/pseudo_*.c` (`0x26346d0`, `0x26a12f0`, `0x27ae6d0`, `0x2616da0`, `0x21f6750`) | Native IPC, SQLite, Codex, OAuth |
| REA JS Analysis | `evidence/js_core_complete.json` (`ev_a10dcb22...`), `evidence/js_ipc_and_urls.txt` | 127 `ue()` IPC commands, cloud APIs |
| Runtime Captures | `evidence/runtime_capture.json` (`ev_0efc4df0...`), `evidence/runtime_capture2.json` (`ev_bf29dbc3...`) | D-Bus panic & WebKit helper CWD check |
| Prior Audit Reports | `AGENT-BRAIN-DEEP-REVERSE-ENGINEERING-REPORT.md`, `AGENT-BRAIN-NATIVE-RE-REPORT.md`, `AGENT-BRAIN-NATIVE-FUNCTION-MAP.md` | Baseline architecture & function map |

---

## 2. Frontend Asset Classification (389 Recovered Assets)

Source reference (read-only): `/home/gnx/Projects/agent-brain-re/frontend/`

| Category | Count | Key Files / Role | Reconstruction Strategy |
|---|---|---|---|
| **Core App JS** | 25 | `index-DmslMJJJ.js` (3.02 MB), `Editor-Cw8vL9CJ.js`, `AccountSettings-CXsNdgYG.js`, `AuthDialog-DN7TlCgd.js`, `DocxView-BbEsvYQR.js`, `XlsxView-BlSzIq_v.js`, `AudioView-BMLN4OsI.js`, `boot-guard.js`, `legacy-polyfills.js` | Reconstruct clean React + TypeScript components & typed Tauri IPC client (`src/api/ipc.ts`) matching the 127 `ue()` contracts and original layout/CSS. |
| **Viewers & CodeMirror** | 55 | `CodeView-C6Ek4S9f.js`, `CsvView-BNXAuqtg.js`, `DataTable-CaemzfUl.js`, `GraphView-DWrGiE1P.js`, `ShareDialog-QIHXy7_1.js`, CodeMirror language modes | Reconstruct via npm `@codemirror/*`, `react`, `yjs`, `marked`, `katex`, `mermaid` packages rather than maintaining minified bundles. |
| **Mermaid & Viz Chunks** | 52 | 34 Mermaid diagram chunks + 18 shared viz chunks (`dagre`, `cose-bilkent`, etc.) | Provided automatically by `mermaid` (`v11`) + `d3`/`dagre` Vite bundling. |
| **Dashboard Templates & Thumbnails** | 77 | 51 files in `dashboard-templates/` (`AdminLTE.html`, `DEPLOYMENTS.json`, licenses) + 26 `.webp` in `dashboard-thumbnails/` | Copy verbatim as static `public/` assets in the reconstructed frontend. |
| **Fonts, CSS, HTML, Icons** | 180 | 175 `.woff`/`.woff2` fonts, `style-DeXLjTe8.css`, `dashboard-template-spacing.css`, `index.html`, `benaios-icon.png`, `app-icon-CGIZ22zc.png` | Preserve CSS tokens, fonts, and icons verbatim so visual design is faithfully reproduced. |

---

## 3. Native Subsystem & Dependency Inventory

- **Recovered Rust Crates (155):** `tauri-2.12.7`, `tauri-runtime-wry-2.12.5`, `wry-0.57.4`, `tao-0.37.3`, `tauri-plugin-{deep-link,dialog,fs,log,opener,single-instance,updater}`, `tokio-1.52.3`, `rusqlite-0.32.1` (bundled SQLite + FTS5), `notify-8.2.0`, `keyring-3.6.3`, `reqwest-0.13.4` (`rustls`), `petgraph-0.8.3`, `zip-9.9.0`, `quick-xml-0.37.5`, `cfb-0.14.0`, `tree_magic_mini-3.2.2`, `trash-5.2.6`, `serde`, `serde_json`, `serde_yaml`, `regex`, `sha2` / `ring-0.17.14`, `arboard-3.6.1`, `rfd-0.16.0`.
- **Host Build Toolchain Status (Verified):**
  - Installed: `node`, `npm`, `pkg-config`, `webkit2gtk-4.1` (`2.54.3`), `gtk+-3.0` (`3.24.52`), `sqlite3` (`3.54.1`).
  - **BLOCKER (Missing):** `rustc` and `cargo` are **not installed** in `PATH` (`rustup` / Rust toolchain needed before Phase 3B/3C `cargo build`).

---

## 4. Missing Source Components & Unknowns

1. **Cloud Backend (`benai-os-production.up.railway.app` / `api.benaios.com`):** Server-side code for `/api/auth/*`, `/api/mcp`, `/api/billing/*`, `/api/orgs/*`, `/api/vaults/*`, `/api/blobs/*` is external and not in the AppImage. **Strategy:** Keep client API types/adapters cleanly isolated behind a configurable `serverUrl` + local stub/mock mode for offline testing.
2. **Exact `PRAGMA user_version` Integer Steps:** Inlined inside `FUN_026a12f0`; implement a clean, idempotent `user_version = 1` migration creating all 16 verified tables/indexes.
3. **Un-decompiled Functions:** `skills_install` (`0x260eb21`), `detect_agents` (`0x24fa9f2`), `word/document.xml` (`0x27db10b`), `path_escapes_vault` (`0x27c9670`) hit Ghidra instruction-overlap/varnode limits; reconstruct from verified error strings, schemas, and caller/callee graphs.

---

## 5. File-by-File Source Reconstruction Plan

### Phase 3B — Frontend & Tauri Shell
- `package.json`, `tsconfig.json`, `vite.config.ts`, `index.html`
- `src/api/ipc.ts` (typed wrappers for all 127 `ue()` commands + binary channel framing)
- `src/state/` (vault, editor/Yjs, auth, settings stores)
- `src/components/` (`VaultPicker`, `Editor`, `GraphView`, `DocxView`, `XlsxView`, `AudioView`, `CsvView`, `AuthDialog`, `AccountSettings`, `ShareDialog`, Dashboard `benaios-view://` host)
- `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`
- `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/state.rs`, `src-tauri/src/commands.rs`

### Phase 3C — Rust Backend Modules (`src-tauri/src/`)
- `db.rs` (SQLite WAL, `foreign_keys=ON`, `busy_timeout`, 16-table schema & migrations)
- `index.rs` & `notefile.rs` (`notes`, `notes_fts`, `note_file_identity`, `NoteQuery`, 4 MB cap, `links`, `tags`, `folders`, `yjs_*` persistence)
- `extract.rs` & `extract_worker.rs` (`files`, `files_fts`, `file_text` SHA-256 cache, `zip`+`quick-xml` OOXML, `cfb` OLE, text/code)
- `watcher.rs`, `attachments.rs`, `trash.rs`, `folder_safety.rs`, `nav_guard.rs`
- `agent_runner.rs` (Claude Code & Codex CLI detection, inline TOML sandbox, `stream-json` streaming, `cancel_agent`)
- `skills_sync.rs` (`.benaios-managed.json`, 25 MiB cap, atomic staging swap)
- `keychain.rs` (`keyring` + explicit mock warning), `oauth.rs` (`127.0.0.1:0` loopback + `state` check), `dashboard.rs` (`benaios-view://` + `/__benaios/sdk.js`), `sync_rules.rs`, `error.rs`

### Phase 3D — Full Reproduction & Acceptance Testing
- Rust unit/integration tests (isolated temp vaults, SQLite FTS5, `NoteQuery`, path traversal, symlink rejection, mock CLI agent streaming, OAuth state validation).
- Frontend Vitest component/IPC tests + `cargo tauri build` reproducible Linux packaging.
