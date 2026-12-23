# IPC Contract Matrix (Phase 3B)

All 117 Tauri `invoke` commands recovered from `/home/gnx/Projects/agent-brain-re/frontend/assets/index-DmslMJJJ.js` (`ipc_signatures.txt`) are typed in [src/api/ipc.ts](file:///home/gnx/Projects/agent-brain-reconstructed/src/api/ipc.ts).

## Status Legend
- **Implemented (3B):** Implemented in `src-tauri/src/commands.rs` and wired to `src/api/ipc.ts`.
- **Stubbed (3C):** Typed in `src/api/ipc.ts`; registered as explicit Phase 3C stub in `commands.rs` or pending Phase 3C registration.

| Group | Commands (Recovered Argument Keys) | Status | Return Type Confidence |
|---|---|---|---|
| **Server & OAuth (5)** | `get_server_url()`, `set_server_url({url})`, `google_oauth_listen()`, `google_oauth_await()`, `google_oauth_return_to_app()` | `get/set_server_url` **Implemented (3B)**; OAuth **Stubbed (3C)** | `get_server_url`: `string \| null` (**Verified**); OAuth: `unknown` (**Incomplete**) |
| **Vault Lifecycle (16)** | `get_vaults_root()`, `reset_vaults_root()`, `list_vaults_root_dirs()`, `vault_root_state({expectedEpoch})`, `get_last_vault()`, `clear_last_vault()`, `get_recent_vaults()`, `remove_recent_vault({path})`, `pick_vault()`, `pick_vaults_root()`, `open_vault({path})`, `create_vault({parent, name})`, `open_vault_in_root`, `delete_vault`, `delete_departed_vault`, `reset_vault_local_copy`, `peek_vault_stamp`, `vault_stats`, `get/set_vault_config`, `get/set_vault_types` | Root/Recent/Last **Implemented (3B)**; Vault DB ops **Stubbed (3C)** | `VaultSummary` (**Partial**, `epoch`/`path`/`name` verified; extra fields `unknown`) |
| **App & Agents (5)** | `launched_in_background()`, `set_background_relaunch({background})`, `detect_agents()`, `run_agent({request, onEvent})`, `cancel_agent({runId})` | `launched_in_background`, `set_background_relaunch`, `detect_agents` **Implemented (3B)**; `run/cancel_agent` **Stubbed (3C)** | `AgentInfo[]` (**Partial**); stream events `unknown` (**Incomplete**) |
| **Notes & Files (34)** | `list_tree({expectedEpoch})`, `read_note({path, expectedEpoch})`, `write_note({path, content, expectedEpoch, docId, expectedSha})`, `create_note`, `rename_path`, `delete_path`, `get_file_text({path})`, `read_binary_file`, `write_binary_file`, `import_paths`, `export_path`, `list_trash_copies`, etc. | **Stubbed / Deferred (3C)** | `read_note`: `string` (**Verified**); others `unknown` (**Incomplete**) |
| **Search & Graph (10)** | `search_notes({query})`, `graph_edges()`, `graph_edges_for({noteIds})`, `get_backlinks({noteId})`, `resolve_wikilink({name})`, `list_tags`, `list_property_keys`, `list_property_values`, `content_evidence`, `flush_deferred_links` | **Stubbed / Deferred (3C)** | `NoteSearchResult[]` (**Partial**, `id`/`path`/`title`/`snip`/`score` verified from SQL) |
| **Yjs & Sync (18)** | `load_yjs_state`, `append_yjs_update`, `save_yjs_snapshot`, `list_disk_drift`, `set_disk_base`, `get_disk_base`, `apply_bootstrap_batch`, `materialize_notes_batch`, `get/set_sync_rules`, etc. | **Deferred (3C)** | `unknown` (**Incomplete**) |
| **Skills, Secrets & Dashboards (29)** | `skills_targets`, `skills_scan`, `skills_install`, `skills_remove`, `keychain_get/set/delete`, `vault_secret_get/set/delete`, `dashboard_mount_view`, `mount_dashboard_link`, `clipboard_write`, etc. | `skills_targets` **Stubbed (3B)**; others **Deferred (3C)** | `unknown` (**Incomplete**) |
