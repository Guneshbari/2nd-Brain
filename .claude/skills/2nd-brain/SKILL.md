---
name: 2nd-brain
description: Universal persistent knowledge and project-intelligence infrastructure for external AI agents via MCP (stdio or Streamable HTTP), REST/OpenAPI 3.1, or the headless CLI.
---

# 2nd Brain — Universal External Agent Skill

**Core principle:** *2nd Brain owns persistent knowledge. External agents own reasoning, planning, and execution.*

2nd Brain does **not** execute LLMs or autonomous agents. Interact with it through whichever supported transport your environment provides:
- **MCP (stdio):** `secondbrain-mcp --vault <path> --agent-id <id> --read-folders <csv> --write-folders <csv>`
- **MCP (Streamable HTTP `2025-03-26`):** `POST /mcp` with `Authorization: Bearer sb_<secret>` and `MCP-Protocol-Version: 2025-03-26`
- **REST/OpenAPI 3.1:** `http://127.0.0.1:47821/api/v1` (live spec at `/api/v1/openapi.json`)
- **Headless CLI:** `secondbrain --vault <path> --agent-id <id> --json <command>`

## Standard 10-Step Knowledge Workflow

1. **Discover capabilities:** Call `secondbrain_get_capabilities` (or `secondbrain capabilities`) to confirm version, `modelExecution: false`, and supported guarantees.
2. **Inspect permissions & vault info:** Call `secondbrain_get_vault_info` / `secondbrain_list_folders` (CLI: `secondbrain permissions`, `secondbrain workspace info`). Respect independent read and write folder scopes.
3. **Retrieve bounded context:** Call `secondbrain_get_project_context` with `maxBytes` and `maxNotes` (CLI: `secondbrain projects context <id> --max-bytes <N>`). Check `truncation` and `stale` flags before reasoning.
4. **Search and read notes:** Use `secondbrain_search_notes`, `secondbrain_list_notes`, `secondbrain_read_note`, `secondbrain_get_note_metadata`, `secondbrain_get_backlinks`, `secondbrain_get_graph_context`, and `secondbrain_list_tags`. Note tools accept canonical `relPath` or alias `path`.
5. **Manage folders & notes safely:** Use `secondbrain_create_folder`, `secondbrain_create_note`, `secondbrain_update_note`, `secondbrain_append_note`, `secondbrain_move_note`, `secondbrain_rename_note`. Always pass `expectedSha256` on updates/appends to prevent lost updates.
6. **Manage projects, tasks, milestones & decisions:**
   - Projects: `secondbrain_list_projects`, `secondbrain_create_project`, `secondbrain_get_project`, `secondbrain_update_project_status`, `secondbrain_archive_project`
   - Tasks: `secondbrain_list_tasks`, `secondbrain_create_task`, `secondbrain_update_task_status`, `secondbrain_update_task_details`, `secondbrain_delete_task`
   - Milestones: `secondbrain_list_milestones`, `secondbrain_create_milestone`, `secondbrain_update_milestone_status`
   - Decisions: `secondbrain_list_decisions`, `secondbrain_record_decision`, `secondbrain_supersede_decision`
   - Activity: `secondbrain_record_progress`, `secondbrain_list_project_activity`
7. **Maintain session handoffs:** Read continuity via `secondbrain_get_latest_handoff` / `secondbrain_list_handoffs` and persist completion state with `secondbrain_create_session_handoff`.
8. **Synchronize incrementally:** Poll `secondbrain_sync_status` and `secondbrain_sync_changes` using the returned monotonic `nextCursor` (`v1:<vault_id>:<seq>`). All canonical desktop, REST, MCP, CLI, Setup, Optimizer, Operator, and Project Intelligence mutations are recorded here.
9. **Detect & resolve conflicts explicitly:** On `409 Conflict` (exit code `4`), inspect `secondbrain_sync_list_conflicts` / `secondbrain_sync_get_conflict`, never silently overwrite newer state, and resolve explicitly with `secondbrain_sync_resolve_conflict` (`accept_canonical | reapplied | replaced | dismissed`).
10. **Audit, provenance & destructive safeguards:** Review `secondbrain_get_audit_history` when verifying provenance. Destructive deletions (`secondbrain_delete_note`, `secondbrain_delete_task`, CLI `--approved`) **require explicit confirmation (`approved: true`)**.

## Legacy Tool Aliases (Backwards Compatible)

- `secondbrain_update_project` → `secondbrain_update_project_status`
- `secondbrain_update_task` → `secondbrain_update_task_status`
- `secondbrain_create_handoff` → `secondbrain_create_session_handoff`
