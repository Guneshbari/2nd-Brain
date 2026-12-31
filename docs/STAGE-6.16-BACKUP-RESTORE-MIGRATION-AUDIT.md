# Stage 6.16 — Database Migration, Backup & Recovery Architecture Audit

**Baseline commit:** `8e3afea4634f679f47ff6a8d8f8b2a06090117c3` (Stage 6.15, CI `52946017232`)  
**Audit type:** Evidence-only — no application source code was modified.

---

## Executive Summary

Before implementing Stage 6.16 full-vault backup, restore, integrity verification, and centralized migrations, this audit maps every SQLite table, migration path, WAL behavior, and existing recovery/archive utility in `src-tauri/src/`.

### Key Verified Findings

1. **Fragmented Schema Management:** Only the 16 core tables in `db.rs` are governed by `PRAGMA user_version = 1`. The remaining 17 tables across 5 extension modules are created lazily with `CREATE TABLE IF NOT EXISTS` and ad hoc `ALTER TABLE` checks outside `db.rs` version tracking.
2. **WAL Mode Snapshot Risk:** `db.rs` opens `.context/index.sqlite` with `PRAGMA journal_mode = WAL;`. Naive file copying of `index.sqlite` risks missing WAL frames or capturing torn pages. Consistent backups MUST use SQLite's native **`VACUUM INTO '<snapshot_path>'`** (or checkpoint + online backup API).
3. **No Integrity Validation Helpers:** `PRAGMA integrity_check` and `PRAGMA foreign_key_check` are not called anywhere in `src-tauri/src/`.
4. **No Full-Vault Backup/Restore:** Recovery currently relies on per-note Trash copies (`trash.rs`) and manual path export (`external_io.rs`).
5. **Zero New Dependencies Required:** `src-tauri/Cargo.toml` already bundles `rusqlite` (0.32), `zip` (2, deflate), and `sha2` (0.10).

---

## 1. Complete SQLite Table & Migration Map

| Module | Tables | Count | Currently Versioned? |
|---|---|:---:|:---:|
| `src-tauri/src/db.rs` | `notes`, `note_file_identity`, `notes_fts` (virtual), `tags`, `note_tags`, `links`, `folders`, `index_flags`, `yjs_updates`, `yjs_snapshot`, `yjs_disk_base`, `note_ui_state`, `files`, `file_text`, `attachment_hashes`, plus `files_fts` (virtual, schema v1) | 16 | YES (`PRAGMA user_version = 1`) |
| `src-tauri/src/workspace_core.rs` | `workspace_audit_log`, `optimizer_runs`, `operators`, `operator_runs` | 4 | **NO** (`CREATE TABLE IF NOT EXISTS`) |
| `src-tauri/src/ai_runtime.rs` | `agent_runs`, `agent_tool_calls` | 2 | **NO** |
| `src-tauri/src/projects.rs` | `projects`, `project_tasks`, `project_milestones`, `project_decisions` (+ 3 `ALTER TABLE` columns: `status`, `superseded_by_id`, `supersedes_id`), `project_progress_events`, `project_handoffs` | 6 | **NO** |
| `src-tauri/src/remote_auth.rs` | `remote_access_config`, `agent_credentials` | 2 | **NO** |
| `src-tauri/src/knowledge_sync.rs` | `knowledge_sync_meta`, `knowledge_change_log`, `knowledge_sync_conflicts` | 3 | **NO** |

### SQLite Runtime Pragmas (`src-tauri/src/db.rs:33-36`)
- `PRAGMA journal_mode = WAL;`
- `PRAGMA foreign_keys = ON;`
- `PRAGMA synchronous = NORMAL;`
- `PRAGMA busy_timeout = 5000;`

---

## 2. Existing Recovery & Archive Utilities

- `src-tauri/src/trash.rs`: per-note timestamped Trash recovery copies (`save_trash_copy`, `list_trash_copies`, `read_trash_copy`, `delete_trash_copy`, `restore_trash_copy`, `empty_trash`, `run_vault_health_checks`).
- `src-tauri/src/external_io.rs`: manual `read_external_file`, `import_paths`, `export_path`.
- `src-tauri/src/vault_lifecycle.rs`: `peek_vault_stamp`, `delete_vault` (OS Trash with 3x retry), `delete_departed_vault`, `reset_vault_local_copy`, `vault_stats`.
- `src-tauri/Cargo.toml`: already includes `zip = { version = "2", default-features = false, features = ["deflate"] }` and `sha2 = "0.10"`.

---

## 3. Recommended Stage 6.16 Implementation Architecture

Keep all changes additive, backward-compatible, and zero-new-dependency:

1. **Centralized Versioned Migrations (`db.rs`):**
   - Bump `RECONSTRUCTED_SCHEMA_VERSION` to `2` (or add an additive `schema_migrations` registry inside `db.rs`).
   - Run all module table initializers (`workspace_core`, `ai_runtime`, `projects`, `remote_auth`, `knowledge_sync`) inside `Database::migrate()` using transactional `Immediate` behavior.
   - Keep `ensure_*` helpers safe/idempotent for legacy callers.
   - Add `Database::verify_integrity()` running `PRAGMA integrity_check;` and `PRAGMA foreign_key_check;`.
2. **Consistent Full-Vault Backup (`src-tauri/src/backup.rs`):**
   - Snapshot `.context/index.sqlite` atomically via SQLite `VACUUM INTO '<staging_sqlite>'` (WAL-safe, consistent point-in-time image).
   - Write all non-excluded vault files (Markdown, attachments, configs, excluding `.context/index.sqlite*` WAL/SHM files and `.context/backups/`) plus the clean DB snapshot into a sibling temporary `.zip.part` archive (mode `0600` on Unix).
   - Record `manifest.json` inside the archive containing: format version, vault name, timestamp, schema version, DB integrity check result, and per-file SHA-256 checksums + byte sizes.
   - Atomically rename `.zip.part` → `<timestamp>.zip` so interrupted backups never leave corrupt archives.
3. **Backup Verification & Safe Restore (`src-tauri/src/backup.rs`):**
   - `verify_backup(zip_path)`: rejects path traversal (`../`, symlinks, absolute paths), verifies `manifest.json`, checks every entry's SHA-256 & byte size, extracts SQLite snapshot to temp file, and runs `PRAGMA integrity_check` + `PRAGMA foreign_key_check`.
   - `restore_backup(zip_path, target_dir)`: verifies archive FIRST before touching target, extracts into a fresh or explicitly approved target directory, rejects symlinked destinations, never silently overwrites existing user vaults without explicit confirmation.
4. **Desktop IPC & Frontend UI:**
   - Expose `backup_create`, `backup_list`, `backup_verify`, `backup_restore`, `db_verify_integrity` via Tauri IPC + typed `src/api/ipc.ts`.
   - Add a **Backups & Integrity** panel in Preferences / Vault Settings showing integrity status, backup creation, archive list with sizes/timestamps, verification results, error states, and safe restore confirmation.
