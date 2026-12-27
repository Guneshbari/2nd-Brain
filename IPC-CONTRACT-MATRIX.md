# IPC Contract Matrix (Evidence-First Reconciliation)

- **Original `js_ipc_and_urls.txt` regex matches:** 127 (3 are Cytoscape UI events: `cxttapstart`, `grab`, `grabon` → **124** real frontend Tauri IPC commands)
- **Frontend `src/api/ipc.ts` wrappers:** 124
- **Registered in `src-tauri/src/lib.rs`:** 125 (125 implemented, 0 stubs)
- **Frontend wrappers invoking unregistered commands:** 35

| Original command | Original args (evidence) | Current wrapper | Current Rust handler | Registered | Status | Return confidence |
|---|---|---|---|---|---|---|
| `append_yjs_update` | `G1({docId, expectedEpoch}, update)` | Yes | Implemented | Yes | Reconstructed (Stage 2 binary `G1`) | Verified |
| `apply_bootstrap_batch` | `G1` binary frame (`expectedEpoch`, `entries`, `[content, snapshot, stateVector]`) | Yes | Implemented | Yes | Reconstructed (Stage 7.3.1) | Verified (`HL` wire format, per-entry non-atomic semantics) / Partial (returns `{applied}` vs original per-entry `{docId,status}` array) |
| `binary_exists` | `{relPath:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 3) | Verified |
| `cancel_agent` | `{runId:t}` | Yes | Implemented | Yes | Reconstructed (Stage 5.1) | Verified |
| `clear_last_vault` | `` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `clear_yjs_doc` | `{docId:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `clipboard_clear_if` | `{expectedSha256:t}` | Yes | Implemented | Yes | Reconstructed (Stage 1.1) | Verified |
| `clipboard_write` | `{text:t,html:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 1.1) | Partial (JS ignores return) |
| `content_evidence` | `{docIds:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 7.2) | Verified (`{ bases: [[docId, sha256]], files: [[path, sha256]] }`) |
| `create_folder` | `{parent:t,name:e,expectedEpoch:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `create_note` | `{parent:t,name:e,expectedEpoch:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `create_vault` | `{parent:t,name:e}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `cxttapstart` | Cytoscape UI event (not IPC) | No | N/A | No | Non-IPC | N/A |
| `dashboard_mount_view` | `{path:t,epoch:e}` | Yes | Implemented | Yes | Reconstructed (Stage 4) | Verified |
| `dashboard_unmount_view` | `{lease:F,epoch:e}` | Yes | Implemented | Yes | Reconstructed (Stage 4) | Verified |
| `delete_departed_vault` | `{path:t,organizationId:e}` | Yes | Implemented | Yes | Reconstructed (Stage 6.4) | Verified (args, numeric return) / Strong inference (stamp guard) / Unknown (trash vs delete) |
| `delete_file` | `{path:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `delete_files_batch` | `{items:t,expectedEpoch:e!=null?e:null,allowExcluded:bool}` | Yes | Implemented | Yes | Reconstructed (Stage 7.3.1) | Verified (args, 64-file cap, `ifAtBaseOf`, `allowExcluded` wired) / Partial (basic `.benaiosignore` matcher vs original `globset`) |
| `delete_folder_if_empty` | `{path:t,expectedEpoch:e!=null?e:null,allowExcluded:(s=n` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `delete_path` | `{path:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `delete_trash_copy` | `{stamp:t,relPath:e,expectedEpoch:n!=null?n:null}` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `delete_vault` | `{path:t}` | Yes | Implemented | Yes | Reconstructed (Stage 6.4) | Verified (args, root safety) / Unknown (trash vs permanent delete) |
| `detect_agents` | `` | Yes | Implemented | Yes | Reconstructed (Stage 5.1, version probe) | Verified |
| `download_attachment` | `{url,relPath,headers,expectedSha256,tree,expectedEpoch}` | Yes | Implemented | Yes | Reconstructed (Stage 8.1.1) | Verified (HTTPS/HTTP via `reqwest 0.13.4` + `rustls`/`ring`/`rustls-platform-verifier`, `tree` `Ut()` scope, SHA mismatch format, chunked/redirect/streaming) / Unknown (original redirect/timeout/retry/size-cap opts) |
| `ensure_folder` | `{path:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `excluded_hashes` | `{paths:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 7.2) | Verified (`[{ path, sha256 }]`) |
| `export_path` | `{rel:t,dest:e,expectedEpoch:n!=null?n:null}` | Yes | Implemented | Yes | Reconstructed (Stage 7.1) | Verified (args) / Partial (return/conflict semantics) |
| `file_stat` | `{relPath:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 3) | Verified |
| `flush_deferred_links` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `folder_exists` | `{path:t}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `get_backlinks` | `{noteId:t}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `get_disk_base` | `{docId:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `get_file_text` | `{path:t}` | Yes | Implemented | Yes | Reconstructed (Stage 3) | Verified |
| `get_last_vault` | `` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `get_note_meta` | `{path:t}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `get_note_ui_state` | `{docId:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `get_recent_vaults` | `` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `get_server_url` | `` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `get_sync_rules` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (Stage 6.3) | Verified (args/path/JSON `Value`) |
| `get_vault_config` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (Stage 6.3) | Verified (args/raw `Option<String>`) / Strong inference (`.context/config.json`) |
| `get_vault_types` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (Stage 6.3) | Verified (args/raw `Option<String>`) / Strong inference (`.context/types.json`) |
| `get_vaults_root` | `` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `google_oauth_await` | `` | Yes | Implemented | Yes | Reconstructed (Stage 6.1) | Verified (code/`state`/error) / Partial (timeout & dup-await edge cases) |
| `google_oauth_listen` | `` | Yes | Implemented | Yes | Reconstructed (Stage 6.1) | Verified (`{ port, state }`, `127.0.0.1:0`) |
| `google_oauth_return_to_app` | `` | Yes | Implemented | Yes | Reconstructed (Stage 6.1) | Verified (focus + log strings) |
| `grab` | Cytoscape UI event (not IPC) | No | N/A | No | Non-IPC | N/A |
| `grabon` | Cytoscape UI event (not IPC) | No | N/A | No | Non-IPC | N/A |
| `graph_edges` | `` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `graph_edges_for` | `{noteIds:t}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `heal_note_id` | `{path:t,docId:e,expectedEpoch:n!=null?n:null}` | Yes | Implemented | Yes | Reconstructed (Stage 7.2) | Verified (args) / Strong inference (tx update order) |
| `import_paths` | `{dest:t,sources:e,expectedEpoch:n!=null?n:null}` | Yes | Implemented | Yes | Reconstructed (Stage 7.1) | Verified (args, `imported[]`) / Partial (`skipped[]` & no-overwrite policy) |
| `keychain_delete` | `{serviceKey:t}` | Yes | Implemented | Yes | Reconstructed (Stage 6.2) | Verified (args/error prefix) / Partial (service tuple) |
| `keychain_get` | `{serviceKey:t}` | Yes | Implemented | Yes | Reconstructed (Stage 6.2) | Verified (args/error prefix) / Partial (service tuple) |
| `keychain_set` | `{serviceKey:t,value:e}` | Yes | Implemented | Yes | Reconstructed (Stage 6.2) | Verified (args/error prefix) / Partial (service tuple) |
| `launched_in_background` | `` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `list_binaries` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (Stage 3) | Verified |
| `list_children` | `{path:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `list_disk_drift` | `{entries:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `list_file_rows` | `` | Yes | Implemented | Yes | Reconstructed (Stage 3) | Verified |
| `list_note_titles` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `list_property_keys` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `list_property_values` | `{key:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `list_tags` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `list_trash_copies` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `list_tree` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `list_vaults_root_dirs` | `` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `list_yjs_state_vectors` | `{expectedEpoch:t!=null?t:null}` → binary `Kpe` | Yes | Implemented | Yes | Reconstructed (Stage 2 binary `Kpe`) | Verified |
| `load_yjs_state` | `{docId:t,expectedEpoch:e!=null?e:null}` → binary `Gpe`+`Tme` | Yes | Implemented | Yes | Reconstructed (Stage 2 binary `Gpe`+`Tme`) | Verified |
| `materialize_notes_batch` | `{items:t,expectedEpoch:e!=null?e:null,indexOnly:bool}` | Yes | Implemented | Yes | Reconstructed (Stage 7.3.1) | Verified (args, `indexOnly: true` re-index existing) / Partial (`indexOnly: false` native behavior without content payload Unknown) |
| `mount_dashboard_link` | `{url:t,bounds:e,onLoad:Channel}` | Yes | Implemented | Yes | Reconstructed (Stage 4.1, `nav_guard` + main-webview guard + `Channel`) | Partial |
| `note_exists` | `{path:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `open_vault` | `{path:t}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `open_vault_in_root` | `{path:t,create:(n=e==null?void 0:e.create)!=null?n:!1}` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `peek_vault_stamp` | `{path:t}` | Yes | Implemented | Yes | Reconstructed (Stage 6.4) | Verified (`organizationId`, `serverVaultId`) |
| `pick_files` | `` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `pick_folder` | `` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `pick_vault` | `` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `pick_vaults_root` | `` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `prune_yjs_docs` | `{live:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `query_notes` | `(no args / .rodata)` | No | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `read_binary_file` | `{relPath:t,expectedEpoch:e!=null?e:null}` → binary `Response` | Yes | Implemented | Yes | Reconstructed (Stage 3) | Verified |
| `read_external_file` | `{path:t,maxBytes:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 7.1) | Verified (`ArrayBuffer` → `Uint8Array`, `ExternalFileTooLarge`) |
| `read_note` | `{path:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `read_rules_file` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (Stage 6.3) | Verified (args/path/errors) / Strong inference (64 KB cap from JS `tve`) |
| `read_trash_copy` | `{stamp:t,relPath:e,expectedEpoch:n!=null?n:null}` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `rebind_note_id` | `{path:t,docId:e,expectedEpoch:n!=null?n:null}` | Yes | Implemented | Yes | Reconstructed (Stage 7.2) | Verified (args) / Strong inference (tx update order) |
| `remove_recent_vault` | `{path:t}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `rename_path` | `{from:t,to:e,expectedEpoch:n!=null?n:null,allowExcluded` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `reset_vault_local_copy` | `{path:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 6.4) | Verified (args, epoch guard) / Partial (exact preserved file list) |
| `reset_vaults_root` | `` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `resolve_wikilink` | `{name:t}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `run_agent` | `{request:t,onEvent:Channel<AgentEvent>}` | Yes | Implemented | Yes | Reconstructed (Stage 5.1) | Verified (contract) / Partial (stream-json unwrap) |
| `save_file` | `{defaultName:t}` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `save_text_file` | `{path:t,contents:e}` | Yes | Implemented | Yes | Reconstructed (Stage 1) | Verified |
| `save_yjs_snapshot` | `G1({docId, expectedEpoch, snapshotLen, upTo}, snapshot, stateVector)` | Yes | Implemented | Yes | Reconstructed (Stage 2 binary `G1`) | Verified |
| `save_yjs_state_vectors` | `G1({expectedEpoch, entries}, ...stateVectors)` | Yes | Implemented | Yes | Reconstructed (Stage 2 binary `G1`) | Verified |
| `search_notes` | `{query:t}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `set_background_relaunch` | `{background:!t}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `set_disk_base` | `{docId:t,sha256:e,expectedEpoch:n!=null?n:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `set_note_ui_state` | `{docId:t,uiState:e,expectedEpoch:n!=null?n:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `set_server_url` | `{url:t}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `set_sync_rules` | `{doc:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 6.3) | Verified (args/path/JSON `Value`) |
| `set_vault_config` | `{content:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 6.3) | Verified (args/raw string) / Strong inference (`.context/config.json`) |
| `set_vault_types` | `{content:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 6.3) | Verified (args/raw string) / Strong inference (`.context/types.json`) |
| `skills_export_zip` | `{dest:t,name:e,files:n}` | Yes | Implemented | Yes | Reconstructed (Stage 5.3) | Verified (path/ext errors) / Partial (`files` entry shape) |
| `skills_install` | `{target:t,name:e,marker:n,files:s,force:i,replaceUnmanaged:r}` | Yes | Implemented | Yes | Reconstructed (Stage 5.3) | Verified (marker/files/status/detail) |
| `skills_list_device_skill_files` | `{path:t}` | Yes | Implemented | Yes | Reconstructed (Stage 5.2) | Partial |
| `skills_read_device_skill_file` | `{path:t,relPath:e}` | Yes | Implemented | Yes | Reconstructed (Stage 5.2) | Partial |
| `skills_read_folder` | `{path:t}` | Yes | Implemented | Yes | Reconstructed (Stage 5.2) | Partial |
| `skills_read_zip` | `{path:t}` | Yes | Implemented | Yes | Reconstructed (Stage 5.2) | Partial |
| `skills_remove` | `{target:t,name:e,owner:n,mode:s}` | Yes | Implemented | Yes | Reconstructed (Stage 5.3) | Verified (owner/mode/status) |
| `skills_scan` | `{target:t}` | Yes | Implemented | Yes | Reconstructed (Stage 5.2) | Partial |
| `skills_scan_device` | `` | Yes | Implemented | Yes | Reconstructed (Stage 5.2) | Partial |
| `skills_targets` | `` | Yes | Implemented | Yes | Reconstructed (Stage 5.2) | Verified (`target`) / Partial |
| `swap_note_ids` | `{entries:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 7.2) | Verified (`entries: [{ docId, path }]`) / Strong inference (2-pass tx swap) |
| `unmount_dashboard_link` | `{label:t}` | Yes | Implemented | Yes | Reconstructed (Stage 4) | Verified |
| `update_dashboard_link` | `{label:t,bounds:e,visible:n}` | Yes | Implemented | Yes | Reconstructed (Stage 4) | Verified |
| `upload_attachment` | `{relPath,url,method,headers,range,expectedSha256,expectedSize,expectedEpoch}` | Yes | Implemented | Yes | Reconstructed (Stage 8.1.1) | Verified (HTTPS/HTTP via `reqwest 0.13.4` + `rustls`/`ring`, range/size/empty/method/sha guards, incremental streaming upload check) / Unknown (original redirect/timeout/retry opts) |
| `vault_root_state` | `{expectedEpoch:t!=null?t:null}` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `vault_secret_delete` | `{key:t}` | Yes | Implemented | Yes | Reconstructed (Stage 6.2) | Verified (args/key prefix rule) / Partial (service tuple) |
| `vault_secret_get` | `{key:t}` | Yes | Implemented | Yes | Reconstructed (Stage 6.2) | Verified (args/key prefix rule) / Partial (service tuple) |
| `vault_secret_set` | `{key:t,value:e}` | Yes | Implemented | Yes | Reconstructed (Stage 6.2) | Verified (args/key prefix rule) / Unknown (max value length) |
| `vault_stats` | `{liveDocs:t,todayStartMs:null,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 6.4) | Verified (args) / Unknown (exact response schema) |
| `write_binary_file` | `G1({relPath, expectedEpoch}, bytes)` | Yes | Implemented | Yes | Reconstructed (Stage 3 binary `G1`) | Verified |
| `write_note` | `{path:t,content:e,expectedEpoch:n!=null?n:null,docId:s!` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `write_note_if_missing` | `{path:t,content:e,expectedEpoch:n!=null?n:null,docId:s!` | Yes | Implemented | Yes | Reconstructed (verified/partial) | Partial |
| `write_rules_file` | `{text:t,expectedEpoch:e!=null?e:null}` | Yes | Implemented | Yes | Reconstructed (Stage 6.3) | Verified (args/path/errors) / Strong inference (64 KB cap from JS `tve`) |
| `write_tree_binary` | `G1({relPath, expectedEpoch}, bytes)` | Yes | Implemented | Yes | Reconstructed (Stage 3 binary `G1`) | Verified |
