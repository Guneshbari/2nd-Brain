# 2nd Brain — Headless Universal MCP Server (`secondbrain-mcp`)

`secondbrain-mcp` exposes your local 2nd Brain vault to compatible external AI agents (Antigravity, Claude, Codex, Gemini CLI, and any MCP stdio client) without launching the desktop UI.

## Security Model

- **Zero model execution:** `secondbrain-mcp` never calls any LLM provider or reads API keys.
- **Explicit vault root required:** `--vault <path>` is mandatory.
- **Read-only by default:** Omit `--write-folders` for read-only access.
- **Scoped writes:** Pass `--write-folders Daily,Projects` to authorize writes only inside those folders.
- **Audit attribution:** Every tool call logs `mcp-stdio:<agent-id>` and `session=<id>` in `workspace_audit_log`.
- **Optimistic concurrency:** Updates support `expectedSha256` / `expectedVersion` to reject stale overwrites.

## Build

```bash
cargo build --manifest-path src-tauri/Cargo.toml --bin secondbrain-mcp --release
```

## Generic MCP stdio Configuration

```json
{
  "mcpServers": {
    "secondbrain": {
      "command": "/path/to/secondbrain-mcp",
      "args": [
        "--vault", "/path/to/your/vault",
        "--agent-id", "claude",
        "--write-folders", "Projects,Daily"
      ]
    }
  }
}
```

## Exposed Tools (16)

- `secondbrain_get_capabilities`
- `secondbrain_search_notes`, `secondbrain_read_note`, `secondbrain_create_note`, `secondbrain_update_note`, `secondbrain_append_note`
- `secondbrain_list_projects`, `secondbrain_get_project`, `secondbrain_get_project_context`, `secondbrain_update_project`
- `secondbrain_list_tasks`, `secondbrain_update_task`
- `secondbrain_record_decision`, `secondbrain_record_progress`
- `secondbrain_create_handoff`, `secondbrain_get_latest_handoff`

## Resources (`secondbrain://`)

- `secondbrain://vault/info`
- `secondbrain://projects`
- `secondbrain://notes/<rel_path>`
- `secondbrain://projects/<id>/context`

## Prompts (instructions only)

- `project_kickoff`, `resume_work`, `implementation_handoff`, `project_review`, `knowledge_maintenance`
