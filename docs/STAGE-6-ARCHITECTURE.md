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
| **6.5** | Portable `2nd-brain` Agent Skill, standalone headless `secondbrain` CLI, interoperability tests | Implemented (`436d9eb`) |
| **6.5.1** | Independent project write-scope enforcement and strict CLI flag validation | Implemented (`b9a6d1b`) |
| **6.6** | Dedicated Project Intelligence dashboard & agent activity timeline | Implemented (`ac1da65`) |
| **6.6.1** | Snapshot persistence savepoints, project-scoped audit isolation, normalized actor/transport attribution, backend-derived KPI aggregates | Implemented (`dd55769`) |
| **6.7** | Complete native Setup, Optimizer & Operator UX integration (recovery, conflict preview, approval gates, audit delta, external-agent handoff specs) | Implemented (`c05f278`) |
| **6.8** | REST/OpenAPI server, authenticated Streamable HTTP MCP, scoped credentials, rate limiting, and desktop Remote Access administration UI | Implemented (`1af6596`) |
| **6.8.1** | MCP `2025-03-26`, credential-bound sessions, strict HTTP/1.1 framing, start/stop persistence rollback | Implemented (`444ee51`) |
| **6.9** | Universal Agent Context & Knowledge Synchronization (append-only ledger, monotonic cursors, persistent conflicts, MCP/REST/CLI/UI) | Implemented |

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

## Stage 6.6 — Desktop Project Intelligence Dashboard

- **View:** `src/components/ProjectIntelligenceView.tsx` (accessible via the Vault dropdown menu and Command Palette).
- **Thin Tauri IPC wrappers (17 commands in `src-tauri/src/commands.rs`, registered in `src-tauri/src/lib.rs`):**
  - Read: `projects_list`, `projects_get`, `projects_workspace_context`, `projects_get_context`, `projects_list_tasks`, `projects_list_milestones`, `projects_list_decisions`, `projects_list_activity`, `projects_get_latest_handoff`.
  - Write (using `AgentPrincipal::desktop("desktop-ui")`, epoch-guarded, synced to `project.json`): `projects_create`, `projects_update_status`, `projects_create_task`, `projects_update_task_status`, `projects_create_milestone`, `projects_record_decision`, `projects_record_progress`, `projects_create_handoff`.
- **Activity Timeline:** merges `project_progress_events` (from `projects_get_context.recentActivity`) with `workspace_audit_log` (from `workspace_list_audit_log`), sorted newest-first and filterable by `all`, `desktop`, `external`, `mcp`, `cli`, `progress`, and `audit`.
- **Refresh Strategy:** manual Refresh button, window `focus` event refresh, and lightweight 30-second polling to pick up external MCP/CLI updates (no background push daemon).

## Stage 6.6.1 — Persistence, Isolation & Metric Hardening

- Snapshot writes in `create_project`, `update_project_status`, and desktop mutation wrappers use SQLite `SAVEPOINT` rollback (`run_mutation_with_snapshot`) so snapshot failures propagate instead of returning misleading success.
- Project-scoped audit retrieval (`projects_list_audit_log` / `list_audit_log_for_folder`) isolates each project's timeline by canonical folder path; workspace-wide audit entries remain separate in **Workspace Activity**.
- `classify_actor` normalizes `transport` and `agent_id` across `desktop`, `mcp`, `cli`, `operator`, and `unknown` without fabricating identities for historical rows.
- `WorkspaceContextResponse` provides backend-derived `openTasksTotal` and `blockedTasksTotal` across all accessible projects in a single deduplicated pass.

## Stage 6.7 — Native Setup, Optimizer & Operator UX

- **Setup (`SetupWizardModal.tsx` / `setup_wizard.rs`):** resumable 5-step wizard across `professional` and `business` modes + presets; surfaces load/save errors, interrupted-setup recovery banner with **Start over**, folder preview list, per-file action badges (`create`/`overwrite`/`skip`), explicit conflict warnings, Trash-backed overwrite opt-in, and detailed completion summary.
- **Optimizer (`OptimizerView.tsx` / `optimizer.rs`):** 10-framework deterministic audit (`F1–F6, G7, F8, F9, F10`) with explicit empty/loading/error states, latest-vs-previous score & severity delta banner, clickable **Open file** links, distinct badges (`Auto-safe · approval required`, `Manual recommendation`, `Completed remediation`), and two-step inline **Approve & apply fix → Confirm & apply** gating.
- **Operator (`OperatorsView.tsx` / `operator_engine.rs`):** deterministic local workflows (app-open scheduling only — no OS daemon, zero embedded LLM execution) displaying `lastRunMs`/`lastStatus`/`nextRunMs`, cron expressions, failure reasons in execution history, duplicate-click `busy` guards, explicit error banners, and **Handoff spec** preview with clipboard copy for external agents.

## Stage 6.8 — Universal Remote Interoperability

- **Auth & Config (`src-tauri/src/remote_auth.rs`):** disabled-by-default config in SQLite (`remote_access_config`) + hashed scoped credentials (`agent_credentials`, SHA-256 only, one-time CSPRNG secret, expiration, immediate revocation, rotation, independent read/write scopes, fixed-window rate limiter).
- **REST/OpenAPI & MCP Streamable HTTP (`src-tauri/src/remote_server.rs`):** zero-new-dep `tokio::net::TcpListener` HTTP/1.1 server serving `/api/v1/*`, `/api/v1/openapi.json` (OpenAPI 3.1.0), and authenticated `POST /mcp` (same 16 tools over the same `KnowledgeService`, `projects`, and `context_engine`).
- **Desktop UI (`src/components/RemoteAccessView.tsx`):** server config/start/stop with explicit non-loopback confirmation & TLS/reverse-proxy warning, credential lifecycle management with one-time secret display, copyable Claude/Codex/Gemini/generic/REST snippets, and filterable security-event monitoring.
- **IPC (9 commands):** `remote_get_status`, `remote_save_config`, `remote_start_server`, `remote_stop_server`, `remote_list_credentials`, `remote_create_credential`, `remote_revoke_credential`, `remote_rotate_credential`, `remote_list_security_events`.

## Stage 6.9 — Universal Agent Context & Knowledge Synchronization

- **Service (`src-tauri/src/knowledge_sync.rs`):** durable append-only `knowledge_change_log`, persistent `knowledge_sync_conflicts`, vault-scoped monotonic cursors (`v1:<vault_id>:<seq>`), high-watermark pagination, and permission-filtered reads. See `docs/UNIVERSAL-SYNCHRONIZATION.md`.
- **Wired mutations:** every create/update/move/delete in `knowledge_api.rs` and every project/task/milestone/decision/progress/handoff mutation in `projects.rs` records a ledger entry; stale SHA-256 or version checks persist a conflict record.
- **Transports:** 5 new MCP tools (21 total across stdio & HTTP), 5 new REST/OpenAPI endpoints (`/api/v1/sync/*`), 5 new CLI commands (`sync status|changes|conflicts|conflict|resolve`), and 5 new Tauri IPC commands (`sync_*`).
- **Desktop UI:** `src/components/SyncPanel.tsx` integrated into Project Intelligence with high-watermark KPIs, transport-filtered change ledger, and two-step conflict resolution confirmation.
