# Complete Reconstruction Roadmap (Stages D–F)

Dependency-ordered stages to reach a complete 1:1 source reconstruction of **Agent Brain `0.1.127`** from current baseline `b528dc6`:

## Stage 1 — Local Core Parity (`watcher`, `folder_safety`, `trash`, `clipboard`, dialogs)
- **Depends on:** Existing Phase 3C.1 (`db.rs`, `notefile.rs`, `index.rs`).
- **Modules:** `src-tauri/src/watcher.rs` (`notify`), `folder_safety.rs` (block `/`, `$HOME`), `trash.rs` (`.context/trash/`), `clipboard.rs` (`clipboard_write`/`clipboard_clear_if`), native `tauri-plugin-dialog` handlers (`pick_vault`, `pick_files`, `pick_folder`, `save_file`).
- **Acceptance:** Live file edits re-index automatically; trash preserves recovery copies and rejects symlinks/dirs.

## Stage 2 — Binary Yjs IPC Protocol & CodeMirror 6 Editor
- **Depends on:** Existing `yjs.rs` (`encode_yjs_state_frame`).
- **Modules:** Wire `G1`/`Gpe`/`Kpe`/`Tme` binary framing across `src/api/ipc.ts` & `src-tauri/src/commands.rs`; add `save_yjs_state_vectors`; upgrade `src/components/Editor.tsx` to CodeMirror 6 + `yjs` + Mermaid + KaTeX.
- **Acceptance:** Binary round-trip tests match original `G1`/`Gpe`/`Kpe`/`Tme` layouts byte-for-byte.

## Stage 3 — File Intelligence, Attachments & Document Viewers
- **Depends on:** Stage 1 (`watcher.rs`), existing `db.rs` (`files`, `files_fts`, `file_text`, `attachment_hashes`).
- **Modules:** `src-tauri/src/extract.rs`, `extract_worker.rs` (`zip`+`quick-xml` OOXML, `cfb` OLE, text/code), `attachments.rs`; frontend `DocxView`, `XlsxView`, `CsvView`, `CodeView`, `AudioView`, `VideoView`, `DataTable`.
- **Acceptance:** Unchanged binary attachments hit `file_text` SHA-256 cache; `files_fts` returns BM25 snippets.

## Stage 4 — Local Knowledge Graph UI & Dashboards (`benaios-view://`)
- **Depends on:** Existing `index.rs` (`graph_edges`, `get_backlinks`, `NoteQuery`).
- **Modules:** `src-tauri/src/dashboard.rs`, `nav_guard.rs`, `/__benaios/sdk.js` (`window.benaios` + 64 KB state limit); upgrade `GraphView.tsx` to `cytoscape` + `dagre` + `cose-bilkent`.
- **Acceptance:** Sandboxed local dashboards query notes/graph via `window.benaios` without escaping vault.

## Stage 5 — Agent Runtime & Skills Synchronization
- **Depends on:** Stage 1 (`folder_safety.rs`), existing `AppState` epoch guard.
- **Modules:** `src-tauri/src/agent_runner.rs` (reconstructing `FUN_027ae6d0` Claude/Codex headless sandboxes, `stream-json`, `cancel_agent`) and `src-tauri/src/skills_sync.rs` (`SKILL.md`, 25 MiB cap, `.benaios-managed.json` atomic swap).
- **Acceptance:** Mock CLI integration tests verify env isolation, streaming, cancellation, and atomic skill install/remove.

## Stage 6 — OAuth, Keychain, Sync Rules & Configurable Cloud Client
- **Depends on:** `src-tauri/src/commands.rs`, `AuthDialog`, `AccountSettings`, `VaultSettingsDialog`, `ShareDialog`.
- **Modules:** `src-tauri/src/oauth.rs` (`127.0.0.1:0` + `state` check), `keychain.rs` (`keyring` + explicit mock warning), `sync_rules.rs` (`.benaiosignore`, `sync-rules.json`, 64-file batch cap), and typed offline-testable client for `/api/*` + remote `/api/mcp`.
- **Acceptance:** Loopback OAuth validates `state`; sync rules exclude matching paths; cloud endpoints run against local mock server in tests.
