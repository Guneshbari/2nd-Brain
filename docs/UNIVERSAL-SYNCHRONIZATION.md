# Stage 6.9 — Universal Agent Context and Knowledge Synchronization

## Architecture

2nd Brain stores a single durable, append-only change ledger (`knowledge_change_log`) and persistent conflict tracker (`knowledge_sync_conflicts`) inside the existing `.context/index.sqlite`.

Every canonical mutation across **Desktop IPC**, **MCP stdio**, **MCP Streamable HTTP**, **REST `/api/v1`**, and **CLI** routes through `KnowledgeService` (`knowledge_api.rs`) and `projects.rs`, writing change records and stale-edit conflicts automatically.

## Schema

- `knowledge_sync_meta` — persistent `vault_id` and `sync_version` (`1`).
- `knowledge_change_log` — monotonic `seq`, `change_id`, `entity_type`, `entity_id`, `operation`, `rel_path`, `project_id`, `prev_rev`, `new_rev`, `actor`, `transport`, `agent_id`, `session_id`, `ts_ms`, `source_ref`, `summary`. Full note contents are **never** duplicated in the ledger.
- `knowledge_sync_conflicts` — `conflict_id`, `entity_type`, `entity_id`, `rel_path`, `project_id`, `agent_id`, `session_id`, `transport`, `expected_rev`, `actual_rev`, `category`, `detected_ms`, `status` (`unresolved` | `resolved` | `dismissed`), `resolved_by`, `resolved_ms`, `resolution_strategy`, `related_change_seq`, `detail`.

## Cursor & High-Watermark Semantics

- Cursor format: `v1:<vault_id>:<seq>` (or `"0"` / omitted for baseline).
- Uses monotonic `seq` ordering (never timestamps), so equal timestamps never skip events.
- Rejects malformed, negative, cross-vault, unsupported-version, and future (`> high_watermark`) cursors.
- `highWatermark` is captured at page evaluation time and may be passed back for stable multi-page pagination.
- Every returned record is filtered by `principal.effective_read_folders()`. Inaccessible records and tombstones never leak IDs, paths, or summaries, and scanning advances safely without permanently skipping authorized changes.

## Conflict Lifecycle

When an update fails optimistic concurrency (SHA-256 or version mismatch):
1. The stale mutation is rejected and canonical data is preserved.
2. A `knowledge_sync_conflicts` row is persisted.
3. Resolution requires **write permission** (`effective_write_folders()`) and an explicit strategy (`accept_canonical`, `reapplied`, `replaced`, or `dismissed`), optionally checked against `expectedActualRev`.
4. Resolving records a `resolve` change event and audit entry. No automatic semantic merging occurs.

## Interfaces

- **MCP (stdio & Streamable HTTP, 21 tools total):** `secondbrain_sync_status`, `secondbrain_sync_changes`, `secondbrain_sync_list_conflicts`, `secondbrain_sync_get_conflict`, `secondbrain_sync_resolve_conflict`.
- **REST `/api/v1` (OpenAPI 3.1):** `GET /sync/status`, `GET /sync/changes`, `GET /sync/conflicts`, `GET /sync/conflicts/{conflictId}`, `POST /sync/conflicts/{conflictId}/resolve`.
- **CLI:** `sync status`, `sync changes [--since <cursor>] [--limit <n>]`, `sync conflicts [--status <s>]`, `sync conflict <id>`, `sync resolve <id> --strategy <s> [--expected-actual-rev <rev>]`.
- **Desktop UI:** **Synchronization & Conflict Center** (`SyncPanel.tsx`) inside **Project Intelligence**.

## Limitations

- Zero embedded LLM execution and zero cloud sync dependency.
- Real external client interoperability verification remains distinct from in-repository automated tests.
