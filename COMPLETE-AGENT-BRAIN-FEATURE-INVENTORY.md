# Complete Agent Brain 0.1.127 Feature Inventory (Stage B)

**Sources:** `/home/gnx/Projects/agent-brain-re/` (`desktop` `.rodata`, 17 `desktop_lib` modules, 62 app JS chunks, `sqlite_ddl.txt`, `ipc_signatures.txt`, Ghidra `ev_55dde8d5...`, runtime captures `ev_0efc4df0...`, `ev_bf29dbc3...`).

| # | Subsystem / Area | Original Evidence | Runtime Locality | Key Original Capabilities |
|---|---|---|---|---|
| 1 | App startup & lifecycle | `AppRun`, `tauri-2.12.7`, `relaunch.rs`, `ev_0efc4df0...` | Local | Single-instance (D-Bus), `--background` relaunch, updater (`minisign-verify`), `benaios://` deep link. |
| 2 | Frontend shell & navigation | `index.html`, `style-DeXLjTe8.css`, `index-DmslMJJJ.js` | Local | Light/dark `cbk-theme`, sidebar tree, tabs, command palette, `VaultPicker`. |
| 3 | Vault management | `folder_safety.rs`, `open_vault`, `create_vault`, `delete_departed_vault` | Local + Cloud | `.context/` marker, blocks `/` and `$HOME`, `vault_epoch`, recent vaults, root dir picker. |
| 4 | Notes & editor | `Editor-Cw8vL9CJ.js` (51 KB), `notefile.rs` | Local | CodeMirror 6 + Yjs collaborative binding + Mermaid + KaTeX + `diff-match-patch` + `write_note`. |
| 5 | Database & migrations | `FUN_026a12f0`, `sqlite_ddl.txt` | Local | 16 tables, 6 indexes, WAL, FK=ON, `synchronous=NORMAL`, `PRAGMA user_version`. |
| 6 | Indexing & FTS5 search | `index.rs`, `0x1bab7c6`, `0x1cae41a` | Local | `notes_fts` & `files_fts` (`unicode61 remove_diacritics 2`), BM25, `'…'` snippet, 4 MB indexing-only cap. |
| 7 | Metadata, tags & links | `tags`, `note_tags`, `links`, `list_property_*`, `resolve_wikilink` | Local | YAML frontmatter JSON (`json_each`), `#tags`, `[[wikilinks]]`, `[label](url)`, backlinks. |
| 8 | Graph visualization | `GraphView-DWrGiE1P.js` (70 KB), `cytoscape.esm`, `dagre`, `cose-bilkent` | Local | Force/flat/globe layouts, degree sizing, color mode, folder filter, search filter. |
| 9 | Yjs persistence | `yjs_updates`, `yjs_snapshot`, `yjs_disk_base`, `G1`/`Gpe`/`Kpe`/`Tme` | Local + Cloud Sync | Binary IPC framing, append-only updates, snapshots, drift detection, orphan pruning. |
| 10 | Filesystem watcher & safety | `watcher.rs` (`notify-8.2.0`), `FUN_027c9670` (31 callers) | Local | `inotify` watch emitting `files-changed`/`index-ready`; rejects `..`, absolute paths, symlinks. |
| 11 | File extraction | `extract.rs`, `extract_worker.rs`, `zip`, `quick-xml`, `cfb` | Local | OOXML (`docx`/`xlsx`/`pptx`), OLE (`cfb`), text/code into `file_text` (SHA-256) + `files_fts`. |
| 12 | Attachments & viewers | `attachments.rs`, `DocxView`, `XlsxView`, `AudioView`, `VideoView`, `CsvView`, `CodeView` | Local + Cloud Blob | `attachment_hashes` cache, dedicated media/doc/table viewers. |
| 13 | Trash & vault checks | `trash.rs`, `.context/trash/` | Local | Safe trash (blocks dirs, `.context`, symlinks); checks: `stale-index`, `broken-links`, `linked-paths`, `heavy-history`, `illegal-names`. |
| 14 | Clipboard & dialogs | `clipboard.rs`, `tauri-plugin-dialog`, `rfd` | Local | `clipboard_write`, `clipboard_clear_if({expectedSha256})`, `pick_files`/`pick_folder`/`save_file`. |
| 15 | Dashboards & templates | `dashboard.rs`, `dashboard_remote.rs`, `51` templates, `26` thumbnails | Local + Remote | `benaios-view://`, `/__benaios/sdk.js` (`window.benaios`), 64 KB state limit, remote provider links. |
| 16 | Agent runner | `agent_runner.rs`, `FUN_027ae6d0`, `0x285575a` | Local CLI | Detects/spawns Claude Code & Codex (`>= 0.160.1`), strict sandbox flags, `stream-json`, single-run lock, `cancel_agent`. |
| 17 | Skills sync | `skills_sync.rs`, `0x260eb21` | Local + Cloud Manifest | `SKILL.md` (25 MiB max), `.benaios-managed.json` atomic swap across `.claude`/`.codex`/`.agents`/`.cursor`/`.gemini`/`copilot`. |
| 18 | OAuth & Account | `oauth.rs` (`0x2616da0`, `0x21f6750`), `AuthDialog`, `AccountSettings` | Local + Cloud | `127.0.0.1:0` loopback + `state` check; Email/Google/Microsoft auth, billing/seats, cloud `/api/*`. |
| 19 | Keychain & secrets | `keychain.rs` (`0x2418595`), `keyring-3.6.3` | Local OS | `benaios.keys:` / `vk:` prefixes; `dbus-secret-service` with in-memory mock fallback. |
| 20 | Sync rules & cloud sync | `sync_rules.rs`, `.context/sync-rules.json`, `.benaiosignore`, `/api/vaults/*` | Local + Cloud | Batch limit `inbound removal batch exceeds 64 files`, `excluded_hashes`, `apply_bootstrap_batch`, `materialize_notes_batch`. |
| 21 | Vault Settings & Sharing | `VaultSettingsDialog-C14rhuUq.js` (386 KB), `ShareDialog` (2.6 KB) | Mostly Cloud | Access groups, access tokens, `/api/mcp` tokens, activity logs, member invites, sharing. |
