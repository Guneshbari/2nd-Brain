# Stage 6 — External-Agent-First Knowledge Infrastructure Architecture

## Core Principle

**2nd Brain owns persistent knowledge.**
**External AI agents** (Antigravity, Claude, Codex, Gemini CLI, and any MCP-compatible client) own reasoning, planning, code editing, model selection, and authentication.

## Implemented vs Planned Roadmap

| Stage | Scope | Status |
| --- | --- | --- |
| **6.2.1** | Remove embedded LLM provider execution; retain external-agent security primitives in `ai_runtime.rs` | Implemented (`94c0377`) |
| **6.3.1** | Shared transport-independent Knowledge API (`src-tauri/src/knowledge_api.rs`) | Implemented (`867879a`) |
| **6.3.2** | Structured Project Intelligence & Progress Tracking (`src-tauri/src/projects.rs`) | Implemented (`38de6dd`) |
| **6.3.3** | Deterministic Project & Workspace Context Retrieval (`src-tauri/src/context_engine.rs`) | Implemented (`c32da8a`) |
| **6.4** | Headless Universal MCP stdio server (`src-tauri/src/bin/secondbrain-mcp.rs`) | Implemented (`05f5bf5`) |
| **6.4.1** | Independent read/write scopes, JSON-RPC 2.0 hardening, canonical `project.json` recovery, full serialized context budget | Implemented (`7b4e37a`) |
| **6.5** | Portable `2nd-brain` Agent Skill, standalone headless `secondbrain` CLI, interoperability tests | Implemented |
| **6.6** | Dedicated Project Intelligence dashboard & agent activity timeline | Planned |
| **6.7** | Deeper Setup / Optimizer / Operator workflow integration with Project Intelligence | Planned |
| **6.8** | REST/OpenAPI server, authenticated Streamable HTTP MCP, and credential revocation | Planned |

## Canonical Persistence Model

- **Human-readable Markdown:** `Projects/<slug>/README.md` (frontmatter + goals + stack + repos).
- **Portable structured snapshot:** `Projects/<slug>/project.json` (project metadata, tasks, milestones, decisions, progress events, session handoffs).
- **Derived SQLite index:** `.context/index.sqlite` — fully reconstructible from `Projects/*/project.json` via `projects::reconcile_projects_from_disk`.

## Independent Read & Write Scopes

- `AgentPrincipal` stores independent `read_folders` and `write_folders`.
- Reading a folder **never** implies write permission.
- Both `secondbrain-mcp` and `secondbrain` CLI enforce that `--write-folders` is a subset of explicit `--read-folders`.
- Protected paths (`.context/`, `.git/`, `attachments/`, `.obsidian/`, `.trash/`) are always denied.

## MCP vs Internal Services

- **Exposed via MCP (`secondbrain-mcp`, 16 tools):** capabilities, note search/read/create/update/append, project list/get/context/update, task list/update, decision record, progress record, handoff create/latest.
- **Internal only (not exposed via MCP):** destructive vault deletion, trash recovery management, OS keychain access, Setup/Optimizer/Operator administration.
