# Stage 6.11 — Universal Knowledge Infrastructure Functional Completeness & Architecture Audit

**Baseline commit:** `a1ffeab2a83a1b9f91770c96b9c4879f477dfe52`  
**Audit scope:** Evidence-only repository-wide capability & architecture audit across `KnowledgeService`, `projects`, `context_engine`, `knowledge_sync`, `setup_wizard`, `optimizer`, `operator_engine`, REST/OpenAPI, HTTP MCP, stdio MCP, CLI, and React frontend.

No application source code was modified in this checkpoint.

---

## Executive Summary

The core transport, security, and synchronization foundation (Stages 6.6–6.10) is sound. However, the capability audit identifies **five concrete, high-value gaps** that should be addressed before adding new protocols or external integrations:

1. **P0 — MCP tool-name divergence between stdio and HTTP transports** (`secondbrain-mcp.rs` vs `remote_server.rs`): 3 of the 21 advertised tools have different names across transports, plus `inputSchema` still advertises `path` (stdio) vs `relPath` (HTTP).
2. **P1 — Setup, Optimizer & Operators bypass `KnowledgeService` and `knowledge_sync`**: mutations written by `setup_wizard.rs`, `optimizer.rs`, and `operator_engine.rs` call `atomic_write_bytes` and `log_audit` directly without appending to `knowledge_change_log`, making them invisible to external agents polling `/api/v1/sync/changes` or `secondbrain_sync_changes`.
3. **P1 — Unexposed `KnowledgeService` & `projects` operations across external transports**: several already-implemented backend operations (including `create_folder`, `move_note`, `rename_note`, `delete_note`, `get_backlinks`, `get_graph_context`, `get_note_metadata`, and `archive_project`) are missing from REST, MCP, and/or CLI.
4. **P2 — Project Intelligence lifecycle gaps**: `projects.rs` lacks task edit/delete, milestone status updates, decision superseding/linking, and handoff history listing (only `get_latest_handoff` exists).
5. **P2 — Context-budget & discovery asymmetry**: `maxBytes` is exposed in stdio MCP and CLI, but missing from HTTP MCP (`remote_server.rs`). `list_folders`, `list_tags`, and `get_audit_history` are exposed in REST, but missing from stdio MCP, HTTP MCP, and CLI.

---

## 1. Cross-Transport Capability Parity Matrix

Legend: `YES` = exposed, `NO` = not exposed, `PARTIAL` = exposed with divergent name or reduced schema.

### A. Core Knowledge (`src-tauri/src/knowledge_api.rs`)

| Operation | `KnowledgeService` | REST (`/api/v1`) | HTTP MCP | stdio MCP | CLI (`secondbrain`) |
|---|:---:|:---:|:---:|:---:|:---:|
| `get_capabilities` | YES | `GET /health` (partial) | YES | YES | YES |
| `get_vault_info` | YES | `GET /workspace/context` | NO | NO | YES (`workspace info`) |
| `list_folders` | YES | YES | NO | NO | NO |
| `list_notes` | YES | YES | NO | NO | YES |
| `search_notes` | YES | YES | YES | YES | YES |
| `read_note` | YES | YES | PARTIAL (`relPath`/`path`) | YES (`path`) | YES |
| `create_note` | YES | YES | PARTIAL (`relPath`/`path`) | YES (`path`) | YES |
| `update_note` | YES | YES | PARTIAL (`relPath`/`path`) | YES (`path`) | YES |
| `append_note` | YES | YES | PARTIAL (`relPath`/`path`) | YES (`path`) | YES |
| `create_folder` | YES | NO | NO | NO | NO |
| `move_note` | YES | NO | NO | NO | NO |
| `rename_note` | YES | NO | NO | NO | NO |
| `delete_note` | YES | NO | NO | NO | NO |
| `get_note_metadata` | YES | NO | NO | NO | NO |
| `list_tags` | YES | YES | NO | NO | NO |
| `get_backlinks` | YES | NO | NO | NO | NO |
| `get_graph_context` | YES | NO | NO | NO | NO |
| `get_audit_history` | YES | YES | NO | NO | NO |

### B. Project Intelligence (`src-tauri/src/projects.rs` & `context_engine.rs`)

| Operation | `projects.rs` | REST (`/api/v1`) | HTTP MCP | stdio MCP | CLI |
|---|:---:|:---:|:---:|:---:|:---:|
| `create_project` | YES | YES | NO | NO | NO |
| `get_project` | YES | YES | YES | YES | YES |
| `list_projects` | YES | YES | YES | YES | YES |
| `get_project_context` | YES | YES | YES (no `maxBytes`) | YES (`maxBytes`) | YES (`--max-bytes`) |
| `update_project_status` | YES | YES | YES (`..._update_project_status`) | PARTIAL (`..._update_project`) | NO |
| `archive_project` | YES | NO | NO | NO | NO |
| `create_task` | YES | YES | NO | NO | NO |
| `list_project_tasks` | YES | YES | YES | YES | YES |
| `update_task_status` | YES | YES | YES (`..._update_task_status`) | PARTIAL (`..._update_task`) | YES |
| `create_milestone` | YES | YES | NO | NO | NO |
| `list_milestones` | YES | YES | NO | NO | NO |
| `record_decision` | YES | YES | YES | YES | YES |
| `list_decisions` | YES | YES | NO | NO | NO |
| `record_progress` | YES | YES | YES | YES | YES |
| `list_project_activity` | YES | YES | NO | NO | NO |
| `create_session_handoff` | YES | YES | YES (`..._create_session_handoff`) | PARTIAL (`..._create_handoff`) | YES |
| `get_latest_handoff` | YES | YES | YES | YES | YES |

### C. Universal Synchronization (`src-tauri/src/knowledge_sync.rs`)

| Operation | Backend | REST | HTTP MCP | stdio MCP | CLI |
|---|:---:|:---:|:---:|:---:|:---:|
| `sync_status` | YES | YES | YES | YES | YES |
| `sync_changes` | YES | YES | YES | YES | YES |
| `list_conflicts` | YES | YES | YES | YES | YES |
| `get_conflict` | YES | YES | YES | YES | YES |
| `resolve_conflict` | YES | YES | YES | YES | YES |

---

## 2. Verified MCP Naming & Schema Divergence

| Capability | stdio MCP (`secondbrain-mcp.rs`) | HTTP MCP (`remote_server.rs`) | Impact |
|---|---|---|---|
| Update project status | `secondbrain_update_project` | `secondbrain_update_project_status` | **Breaking** when switching transports |
| Update task status | `secondbrain_update_task` | `secondbrain_update_task_status` | **Breaking** when switching transports |
| Create handoff | `secondbrain_create_handoff` | `secondbrain_create_session_handoff` | **Breaking** when switching transports |
| Note path arg (`inputSchema`) | `path` | `relPath` (accepts `path` alias since 6.10) | Schema mismatch for strict SDK clients |
| `get_project_context` budget | `maxBytes` supported | `maxBytes` omitted | Unconfigurable context budget over HTTP MCP |

---

## 3. Setup, Optimizer & Operator Integration (`VERIFIED` Gap)

A repository-wide search for `knowledge_sync`, `append_change`, and `KnowledgeService` across `src-tauri/src/` returns **0 references** in:
- `src-tauri/src/setup_wizard.rs` (calls `atomic_write_bytes` + `workspace_core::log_audit`)
- `src-tauri/src/optimizer.rs` (calls `atomic_write_bytes` + `workspace_core::log_audit`)
- `src-tauri/src/operator_engine.rs` (calls `atomic_write_bytes` + `workspace_core::log_audit`)

**Consequence:** All three desktop subsystems enforce audit logging locally, but their note/folder creations and edits do **not** emit `knowledge_change_log` events. External agents synchronizing via monotonic cursors will miss those changes until they perform a full note listing/read.

---

## 4. Context Engine & Staleness Assessment

`src-tauri/src/context_engine.rs` already implements strong bounded-context primitives:
- Enforces `max_bytes` (clamped `512..262_144`, default `32_768`) against the **complete serialized JSON payload**.
- Enforces `max_notes` (clamped `1..50`, default `12`).
- Reports `truncation: { truncated, maxBytes, omittedNotes, omittedSections, omittedRecords }`.
- Flags individual items with `stale` based on `STALE_THRESHOLD_MS`.

**Remaining gaps:**
- HTTP MCP does not expose `maxBytes` / `maxNotes` arguments to callers.
- No token-estimate field or section-priority hint is returned for agents that budget by tokens rather than UTF-8 bytes.

---

## 5. Identity, Permissions, Provenance & Audit Consistency

- **Strong:** All external transports (`REST`, `HTTP MCP`, `stdio MCP`, `CLI`) delegate to `KnowledgeService` / `projects` / `knowledge_sync` with an `AgentPrincipal` carrying independent `read_folders` and `write_folders`, session attribution, and audit logging.
- **Gap:** `setup_wizard`, `optimizer`, and `operator_engine` write outside `KnowledgeService` (missing change-ledger provenance).
- **Gap:** Desktop IPC exposes `projects_*` (18 refs in `src/api/ipc.ts`), `sync_*` (7), `remote_*` (9), `setup_*` (4), `optimizer_*` (4), and `operator_*` (6), but has no frontend UI for conflict editing/diff preview beyond `SyncPanel.tsx` resolve actions, and no UI for viewing/restoring `move_note`/`rename_note` ledger history.

---

## 6. Recommended Next Stage (Stage 6.12)

Focus Stage 6.12 on **closing parity and unifying the knowledge model** before adding new protocols:

1. **Unify MCP tool names & schemas** (canonical names + backwards-compatible aliases across stdio and HTTP MCP, plus `maxBytes`/`maxNotes` on HTTP MCP).
2. **Route Setup, Optimizer & Operator mutations through `knowledge_sync::append_change`** (with deterministic actor/transport labels) so external agents observe every vault mutation.
3. **Expose existing `KnowledgeService` & `projects` operations consistently across REST, MCP, and CLI**: `list_folders`, `list_tags`, `get_note_metadata`, `get_backlinks`, `get_graph_context`, `create_folder`, `move_note`, `rename_note`, `delete_note`, `list_milestones`, `list_decisions`, `list_project_activity`, `create_project`, `create_task`, `create_milestone`, and `archive_project`.
4. **Expand `projects.rs` lifecycle** with task editing, milestone status updates, decision superseding, and handoff history listing (optional follow-up sub-stage if kept focused).
