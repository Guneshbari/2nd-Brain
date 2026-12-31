# 2nd Brain — MCP Streamable HTTP & Canonical Contract

2nd Brain exposes **45 canonical MCP tools** generated from a single shared contract (`src-tauri/src/mcp_contract.rs`) across BOTH:
- **stdio MCP:** `secondbrain-mcp --vault <path> --agent-id <id> --read-folders <csv> --write-folders <csv>`
- **Streamable HTTP MCP:** `POST /mcp` and `DELETE /mcp` (protocol revision `2025-03-26`)

## Streamable HTTP Protocol Rules

- Send `Authorization: Bearer sb_<secret>` on every request.
- Send `MCP-Protocol-Version: 2025-03-26` (validated by server; unsupported values are rejected).
- `initialize` returns `Mcp-Session-Id` bound to the issuing credential (1-hour inactivity TTL).
- Subsequent requests include `Mcp-Session-Id` and `MCP-Protocol-Version: 2025-03-26`.
- `DELETE /mcp` terminates the session; reusing a deleted session returns `404`.
- CORS preflight (`OPTIONS`) permits `Authorization, Content-Type, Mcp-Session-Id, MCP-Protocol-Version`.

## Canonical Tools (45)

### Discovery, Folders, Notes, Graph & Audit
- `secondbrain_get_capabilities`, `secondbrain_get_vault_info`, `secondbrain_get_audit_history`
- `secondbrain_list_folders`, `secondbrain_create_folder`, `secondbrain_list_tags`
- `secondbrain_list_notes`, `secondbrain_search_notes`, `secondbrain_read_note`, `secondbrain_get_note_metadata`
- `secondbrain_create_note`, `secondbrain_update_note`, `secondbrain_append_note`
- `secondbrain_move_note`, `secondbrain_rename_note`, `secondbrain_delete_note` (requires `approved: true`)
- `secondbrain_get_backlinks`, `secondbrain_get_graph_context`

Note tools accept canonical `relPath` or legacy alias `path`.

### Project Intelligence Lifecycle
- `secondbrain_list_projects`, `secondbrain_create_project`, `secondbrain_get_project`
- `secondbrain_get_project_context` (supports `maxBytes` and `maxNotes` on both transports)
- `secondbrain_update_project_status`, `secondbrain_archive_project`
- `secondbrain_list_tasks`, `secondbrain_create_task`, `secondbrain_update_task_status`, `secondbrain_update_task_details`, `secondbrain_delete_task` (requires `approved: true`)
- `secondbrain_list_milestones`, `secondbrain_create_milestone`, `secondbrain_update_milestone_status`
- `secondbrain_record_decision`, `secondbrain_list_decisions`, `secondbrain_supersede_decision`
- `secondbrain_record_progress`, `secondbrain_list_project_activity`
- `secondbrain_create_session_handoff`, `secondbrain_get_latest_handoff`, `secondbrain_list_handoffs`

### Universal Synchronization & Conflicts
- `secondbrain_sync_status`, `secondbrain_sync_changes`
- `secondbrain_sync_list_conflicts`, `secondbrain_sync_get_conflict`, `secondbrain_sync_resolve_conflict`

## Backwards-Compatible Legacy Aliases

- `secondbrain_update_project` → `secondbrain_update_project_status`
- `secondbrain_update_task` → `secondbrain_update_task_status`
- `secondbrain_create_handoff` → `secondbrain_create_session_handoff`
