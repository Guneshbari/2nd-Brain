# Stage 6.14 — Universal Knowledge System Architecture & Functional Completeness Audit

**Baseline commit:** `5e6d7ef92b26f376fefdba5cd85931e08d6a2935` (Stage 6.13, CI `52941523666`)  
**Audit type:** Evidence-only — no application source code was modified.

---

## Executive Summary

With Stages 6.6–6.13 complete, the core architecture (canonical MCP contract, REST/OpenAPI 3.1, CLI, Project Intelligence lifecycle, Setup/Optimizer/Operator sync integration, and TLS reverse-proxy validation) is cohesive and CI-verified. This audit identifies the **remaining real unification gaps** across the full system:

| Priority | Area | Finding | Classification |
|---|---|---|---|
| **P0** | Synchronization coverage | Desktop editor saves, desktop tree create/delete, attachment writes, trash restores, and `KnowledgeService::create_folder` do **not** emit `knowledge_change_log` events. | VERIFIED |
| **P1** | Agent Skills & docs drift | `SKILL.md` (all 3 copies) and `docs/{CLI,REST-API,MCP-HTTP,OPENAPI}.md` have not been updated for Stage 6.12/6.13 (45 canonical MCP tools, 38 OpenAPI paths). | VERIFIED |
| **P1** | Knowledge model / attachments | `attachments.rs` is desktop-IPC only (0 references in `remote_server.rs`, `mcp_contract.rs`, or `secondbrain.rs`). | VERIFIED |
| **P2** | Frontend task editing | `ipc.projectsUpdateTask` is wired in `src/api/ipc.ts` but not yet rendered as an edit UI in `ProjectIntelligenceView.tsx` (only status dropdown + 2-step delete exist). | VERIFIED |
| **P2** | Data integrity & backup | Schema migrations are split between `db.rs` (`PRAGMA user_version`) and additive `ALTER TABLE` checks in `projects.rs`; no unified vault backup/verify command exists yet. | VERIFIED |
| **P2** | Context retrieval | `context_engine.rs` uses a fixed 30-day `STALE_THRESHOLD_MS` and UTF-8 byte budgets without token estimates or caller-configurable staleness thresholds. | VERIFIED |

---

## 1. Synchronization & Mutation Coverage Audit

| Mutation path | File / Line | Emits `knowledge_change_log`? | Notes |
|---|---|:---:|---|
| `KnowledgeService::create_note` | `knowledge_api.rs:483` | YES | Rollback logs & reports secondary failures |
| `KnowledgeService::update_note` | `knowledge_api.rs:637` | YES | Rollback logs & reports secondary failures |
| `KnowledgeService::move_note` / `rename_note` | `knowledge_api.rs:760` | YES | Shared via `move_note` |
| `KnowledgeService::delete_note` | `knowledge_api.rs:829` | YES | Requires `approved == true` |
| `KnowledgeService::create_folder` | `knowledge_api.rs:705` | **NO** | Calls `create_dir_all` + `upsert_folder_chain` + `audit` only |
| `setup_wizard::apply_setup_plan` | `setup_wizard.rs:627` | YES | Migrated to `write_vault_file_and_record` in Stage 6.12 |
| `optimizer::apply_optimizer_fix` | `optimizer.rs:1057` | YES | Migrated to `write_vault_file_and_record` in Stage 6.12 |
| `operator_engine::run_operator_now` | `operator_engine.rs:986` | YES | Migrated to `write_vault_file_and_record` in Stage 6.12 |
| `projects.rs` (all mutations incl. 6.13) | `projects.rs` | YES | `create`, `update`, `status_change`, `delete`, `supersede` |
| Desktop `create_note` IPC | `commands.rs:405` | **NO** | Calls `index::create_note` directly |
| Desktop `delete_note` IPC | `commands.rs:465` | **NO** | Calls `index::delete_note` directly |
| Desktop editor save IPC | `commands.rs:521` | **NO** | Calls `atomic_write_bytes` directly |
| Attachment binary write | `commands.rs:1152` / `attachments.rs` | **NO** | `attachments.rs` has 0 `knowledge_sync` references |
| Trash recovery restore | `trash.rs` | **NO** | `trash.rs` has 0 `knowledge_sync` references |

**Implication:** External agents polling `/api/v1/sync/changes` or `secondbrain_sync_changes` have complete visibility into REST, MCP, CLI, Setup, Optimizer, Operator, and Project Intelligence mutations, but **miss** direct desktop editor/tree edits, attachment writes, trash restores, and folder creation.

---

## 2. Agent Interoperability & Documentation Drift

- **Canonical MCP contract:** `src-tauri/src/mcp_contract.rs` serves **45 identical tools** across both stdio and Streamable HTTP MCP with legacy alias resolution (`secondbrain_update_project`, `secondbrain_update_task`, `secondbrain_create_handoff`) and `relPath`/`path` compatibility.
- **Drift detected:**
  - `skills/2nd-brain/SKILL.md`, `.agents/skills/2nd-brain/SKILL.md`, and `.claude/skills/2nd-brain/SKILL.md` are identical to each other, but still reference only **11** `secondbrain_` tool names and omit Stage 6.12/6.13 additions.
  - `docs/CLI.md`, `docs/REST-API.md`, `docs/MCP-HTTP.md`, and `docs/OPENAPI.md` contain **0** mentions of the Stage 6.12/6.13 endpoints/commands.
- **Attachments gap:** `attachments.rs` has **0** references in `remote_server.rs`, `mcp_contract.rs`, and `secondbrain.rs`.

---

## 3. Data Integrity, Migrations & Backup/Restore

- `db.rs` tracks `PRAGMA user_version` for the 16 core tables.
- `projects.rs` performs independent idempotent `ALTER TABLE` column checks (added in Stage 6.13 for `status`, `superseded_by_id`, `supersedes_id` on `project_decisions`).
- No automated full-vault backup + integrity verification (`PRAGMA integrity_check` + checksum manifest) command exists in `db.rs`, `external_io.rs`, or `vault_lifecycle.rs`; recovery currently relies on per-note Trash copies and manual folder export.
- `index::index_vault` reconciles Markdown files ↔ SQLite index, but does **not** reconstruct missing historical `knowledge_change_log` entries (previously documented in Stage 6.10).

---

## 4. Context Retrieval & Frontend Completeness

- `context_engine.rs`:
  - Strong: UTF-8 `max_bytes` enforced against the complete serialized JSON response, `max_notes` cap, explicit `truncation` metadata, and `stale` flag.
  - Gap: `STALE_THRESHOLD_MS` is hard-coded to 30 days (`30 * 24 * 3_600_000`); no estimated-token field is included.
- `ProjectIntelligenceView.tsx`:
  - Present: project create/status/archive (2-step confirm), task create/status/delete (2-step confirm), milestone create/status transitions, decision create/supersede/links, handoff create/latest/history, project & workspace audit timelines.
  - Gap: `ipc.projectsUpdateTask` is defined in `src/api/ipc.ts` but has no inline edit form in `ProjectIntelligenceView.tsx`.

---

## 5. Recommended Next Stage (Stage 6.15)

Prioritize closing the verified P0/P1 gaps cleanly:

1. **6.15A — Close remaining sync-ledger blind spots:** Route desktop editor saves, desktop tree create/delete, trash restores, and `KnowledgeService::create_folder` through the shared `knowledge_sync` boundary (`write_vault_file_and_record` / `append_change`) with actor `desktop:user`.
2. **6.15B — Synchronize documentation & Agent Skills:** Update `docs/{CLI,REST-API,MCP-HTTP,OPENAPI}.md` and all 3 `SKILL.md` copies to reflect all 45 canonical MCP tools, 38 OpenAPI paths, and CLI commands.
3. **6.15C — Inline task editing UI + regression test:** Wire `ipc.projectsUpdateTask` into `ProjectIntelligenceView.tsx` with optimistic concurrency error display and a Vitest test.
4. **6.15D — Attachment read/list/stat metadata parity (optional scope):** Expose safe attachment metadata/listing across REST/MCP/CLI (keeping binary streaming scoped behind size caps).
