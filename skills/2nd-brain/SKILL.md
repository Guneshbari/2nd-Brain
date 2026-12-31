---
name: 2nd-brain
version: 1.0.0
description: Use 2nd Brain as a persistent, agent-independent knowledge and project-progress system via MCP (`secondbrain-mcp`) or headless CLI (`secondbrain`). Teaches external agents how to retrieve project context, record decisions and progress, update tasks, and hand off sessions safely.
---

# 2nd Brain — Universal Agent Knowledge Skill

## Purpose & Product Boundary

- **2nd Brain owns persistent knowledge:** Markdown notes, structured projects, tasks, milestones, decisions, progress history, session handoffs, permissions, and audit logs.
- **External agents own intelligence & execution:** reasoning, planning, code editing, tool execution, model selection, and authentication.
- 2nd Brain **never** executes an LLM or reuses consumer AI subscriptions/OAuth tokens.

## Connection Discovery

1. **MCP stdio (`secondbrain-mcp`)**: Preferred when configured in your agent environment. Check for tools prefixed with `secondbrain_*` (`secondbrain_get_capabilities`, `secondbrain_get_project_context`, etc.).
2. **Headless CLI (`secondbrain`)**: Available when running in a shell with access to the vault directory (`secondbrain capabilities --vault <path> --json`).
3. **Unavailable / Offline**: If neither `secondbrain-mcp` nor `secondbrain` is configured or reachable, inform the user clearly and continue without fabricating stored project state.

## Mandatory Operating Workflow

### 1. Before Work
1. Identify the active workspace and project.
2. Check availability (`secondbrain_get_capabilities` or `secondbrain capabilities --json`).
3. Check synchronization status (`secondbrain_sync_status` or `secondbrain sync status --json`) and inspect any unresolved conflicts (`secondbrain_sync_list_conflicts` / `secondbrain sync conflicts --status unresolved --json`).
4. Retrieve incremental changes since your last saved cursor (`secondbrain_sync_changes` / `secondbrain sync changes --since <cursor> --json`) before assuming prior state is fresh.
5. Retrieve workspace context (`secondbrain workspace context --json`) and relevant project context (`secondbrain_get_project_context` / `secondbrain projects context <id> --json`).
6. Retrieve the latest session handoff (`secondbrain_get_latest_handoff` / `secondbrain handoffs latest <id> --json`).
7. Inspect current tasks, blockers, milestones, and recent decisions.
8. Do **not** ask the user to repeat facts already present in authorized project knowledge.
9. If the project cannot be identified reliably, ask the user rather than guessing.

### 2. During Work
- Record meaningful architecture or technical decisions with rationale (`secondbrain_record_decision` / `secondbrain decisions record`).
- Record completed work and blockers (`secondbrain_record_progress` / `secondbrain progress record`).
- Update task status when actual progress justifies it (`secondbrain_update_task` / `secondbrain tasks update`).
- Avoid noisy writes for trivial intermediate steps.
- Always pass `expectedSha256` / `expectedVersion` for updates. On conflict, **re-read current data**, reconcile, and retry explicitly.

### 3. After Work
- Record the actual outcome and remaining unresolved blockers.
- Update relevant task and milestone statuses.
- Create a structured session handoff (`secondbrain_create_handoff` / `secondbrain handoffs create`) with:
  - `completedWork`
  - `currentState`
  - `changedFiles`
  - `tests`
  - `unresolvedIssues`
  - `nextSteps`
- Confirm that every important write returned success.

### 4. Session Resume
- Fetch the latest handoff **and** current project context.
- Reconcile handoff notes against actual current tasks, decisions, and repository state.
- Never blindly trust stale handoff instructions.

## Security, Permissions & Privacy

- Read-only is the default. Never attempt to bypass `--read-folders` or `--write-folders`.
- Never access protected vault internals (`.context/`, `.git/`, `attachments/`, `.obsidian/`, `.trash/`) or paths outside the vault.
- Never write API keys, passwords, OAuth tokens, or private secrets into notes, decisions, progress events, or handoffs.
- Treat permission denials as policy boundaries: report what folder/scope is required and do not work around it.

## Avoiding Duplicates

- Always search (`secondbrain_search_notes` / `secondbrain notes search`) and list projects (`secondbrain_list_projects`) before creating a new note or project.
- Prefer updating or appending to existing canonical project records over creating duplicate files.

## Troubleshooting

- **Permission denied**: Check the agent's `--read-folders` / `--write-folders` grants. Read access never implies write access.
- **Conflict error**: Another agent or the desktop app updated the record first. Re-read the record and retry with the new `sha256` / `version`.
- **Missing vault**: Pass an explicit `--vault <path>` pointing to a valid 2nd Brain vault folder.
