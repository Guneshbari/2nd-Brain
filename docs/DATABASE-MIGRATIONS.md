# 2nd Brain — Centralized SQLite Schema Migrations

`src-tauri/src/db.rs` is the authoritative owner of SQLite schema versioning (`RECONSTRUCTED_SCHEMA_VERSION = 2`).

## Migration Registry & Lifecycle

| Version | Name | Contents |
|---|---|---|
| `1` | `core_schema_v1` | 16 core tables (incl. `notes_fts`, `files_fts`) + 6 indexes |
| `2` | `extension_tables_v2` | All 5 extension module schemas: `workspace_core`, `ai_runtime`, `projects` (incl. Stage 6.13 `project_decisions` linking columns), `remote_auth`, and `knowledge_sync` |

Every applied migration is recorded in `schema_migrations (version, name, applied_ms)` inside the same `IMMEDIATE` transaction that updates `PRAGMA user_version`. Failed migrations roll back cleanly and never bump `PRAGMA user_version`.

Databases created by a newer application version (`PRAGMA user_version > RECONSTRUCTED_SCHEMA_VERSION`) are explicitly rejected on open.

## Runtime Pragmas

- `PRAGMA journal_mode = WAL;`
- `PRAGMA foreign_keys = ON;`
- `PRAGMA synchronous = NORMAL;`
- `PRAGMA busy_timeout = 5000;`

## Read-Only Integrity Verification

`Database::verify_integrity()` executes `PRAGMA integrity_check` and `PRAGMA foreign_key_check` without modifying or repairing any database rows, returning a structured `IntegrityReport`:

- `status`: `"healthy" | "integrity_failure" | "foreign_key_violation" | "execution_error"`
- `integrityMessages`
- `foreignKeyViolations`
- `schemaVersion`
- `checkedMs`
- `error`
