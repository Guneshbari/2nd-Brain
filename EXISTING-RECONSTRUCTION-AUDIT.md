# Existing Reconstruction Audit (Stage A)

**Repository:** `/home/gnx/Projects/agent-brain-reconstructed/` (`origin/main` @ `b528dc6a3cda044518534dc6dcb3a18bde1697a4`)  
**Total Reconstructed Codebase:** `3,955` lines (`src/` + `src-tauri/src/`)  
**Toolchain Verified:** `rea 7.2.0`, `ghidra 12.2`, `java` (OpenJDK 27), `readelf`, `objdump`, `nm`, `file`, `strings`, `hexdump`, `sqlite3`, `node`, `npm`, `rustc 1.100.1`, `cargo 1.100.1`, `gdb` *(missing: `xxd`, `binwalk`, `strace`, `ltrace`, `tcpdump`, `tshark`, `unsquashfs`, `7z`)*.

## 1. File-by-File Audit of Existing Reconstruction

| File | Lines | Classification | Notes |
|---|---|---|---|
| `src/api/ipc.ts` | 296 | **Implemented but compatibility not fully verified** | Types all 124 real frontend `ue()` commands; Yjs commands still use JSON instead of verified `G1`/`Gpe`/`Kpe` binary frames. |
| `src/state/appStore.tsx` | 204 | **Partially implemented** | Manages vault, tree, active note, search, agents, serverUrl, theme, dialogs; lacks Yjs `Y.Doc` sync lifecycle, dashboard leases, and cloud auth session. |
| `src/App.tsx` | 177 | **Partially implemented** | Core navigation shell (`editor`, `search`, `graph`, `dashboard`, `agents`, `skills`, `viewer`) + sidebar tree. |
| `src/components/VaultPicker.tsx` | 80 | **Partially implemented** | Open/create/recent vault flows; lacks departed/remote vault management. |
| `src/components/Editor.tsx` | 53 | **Partially implemented** | Plain `<textarea>` editor calling `writeNote`; lacks CodeMirror 6, Yjs CRDT binding, Mermaid/KaTeX rendering, and embedded dashboard mode. |
| `src/components/SearchView.tsx` | 46 | **Partially implemented** | Calls `search_notes`; lacks `NoteQuery` UI filters, tag/property facets, and `files_fts` attachment results. |
| `src/components/Viewers.tsx` | 43 | **Stubbed or placeholder** | `GraphView` prints raw JSON edges (no Cytoscape/dagre/cose-bilkent canvas); `DocumentViewer` prints raw `get_file_text` (no DOCX/XLSX/CSV/Video/Code rendering). |
| `src/components/AgentRunnerPanel.tsx` | 93 | **Partially implemented** | Wired to `detect_agents`, `run_agent` (`Channel`), `cancel_agent`; backend `run_agent`/`cancel_agent` are stubs. |
| `src/components/Dialogs.tsx` | 103 | **Stubbed or placeholder** | Minimal modals for Auth, Account Settings, Vault Settings, Share; original `VaultSettingsDialog` alone is `386 KB` (Access groups, tokens, MCP, Activity, Agents, Skills). |
| `src-tauri/src/db.rs` | 387 | **Reconstructed and verified** | All 16 tables, 6 indexes, WAL, `foreign_keys=ON`, `synchronous=NORMAL`, `busy_timeout=5000`, `unicode61 remove_diacritics 2`, 0 undeclared FKs. *(Original `user_version` steps remain Unknown.)* |
| `src-tauri/src/notefile.rs` | 307 | **Reconstructed and verified** | `validate_rel_path`, `atomic_write_bytes`, SHA-256, YAML frontmatter, `#tags`, `[[wikilinks]]`/`[label](url)`, 4 MB indexing-only cap. |
| `src-tauri/src/index.rs` | 928 | **Implemented but compatibility not fully verified** | Full CRUD, `doc_id` continuity, FTS5 `bm25()` + `'…'` snippet, `NoteQuery`, backlinks, graph edges, deferred links. Needs `files_fts` and `watcher` integration. |
| `src-tauri/src/yjs.rs` | 373 | **Partially implemented** | DB persistence (`yjs_updates`, `yjs_snapshot`, `yjs_disk_base`, `note_ui_state`, `prune_yjs_docs` empty-set guard) + `encode_yjs_state_frame` (`Gpe`+`Tme` codec). Not yet wired to binary IPC in `commands.rs`/`ipc.ts`. |
| `src-tauri/src/commands.rs` | 722 | **Partially implemented** | **50** implemented commands, **9** explicit stubs (`pick_vault`, `pick_vaults_root`, `get_file_text`, `skills_targets`, `run_agent`, `cancel_agent`, `google_oauth_*`), **66** frontend wrappers unregistered. |
| `src-tauri/src/lib.rs`, `state.rs`, `main.rs` | 143 | **Reconstructed and verified** | Tauri 2 shell, 6 plugins (D-Bus-guarded `single-instance`), `AppState` with epoch tracking. |

## 2. Discrepancies Found Between Docs & Code
- `IPC-CONTRACT-MATRIX.md` accurately lists **50** implemented commands, **9** stubs, and **66** unregistered frontend wrappers (earlier Phase 3C.1 prose said `51`).
- `VideoView-CsswxL6P.js`, `CodeView-C6Ek4S9f.js`, `CsvView-BNXAuqtg.js`, and `DataTable-CaemzfUl.js` exist in the original bundle and were not yet split out as distinct components in `src/components/Viewers.tsx`.
