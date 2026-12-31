# 2nd Brain — Full-Vault Backup, Verification & Safe Restore

## Overview

`src-tauri/src/backup.rs` provides WAL-safe full-vault ZIP backups stored under `<vault_root>/.context/backups/`, using only existing dependencies (`rusqlite`, `zip`, `sha2`, `uuid`).

## Inclusion & Exclusion Policy

- **Included:** Markdown notes, attachments/binary files, `.trash/`, project snapshots, vault configuration, remote-access configuration (`includesRemoteAuthConfig: true`), and a consistent SQLite snapshot at `.context/index.sqlite`.
- **Excluded:** Live `.context/index.sqlite-wal` and `.context/index.sqlite-shm` files, `.context/backups/` (prevents recursion), `.git/`, and symlink entries.

Archives are created with Unix owner-only permissions (`0600`) because they include vault notes and remote-access credential hashes.

## Consistency Model

- **SQLite snapshot:** Taken atomically with SQLite `VACUUM INTO '<staging>'`, then verified with `PRAGMA integrity_check` and `PRAGMA foreign_key_check` before archiving.
- **Vault-wide coordination:** Desktop IPC holds the `AppState` mutex during backup creation (`consistencyModel: "sqlite_vacuum_snapshot_under_app_lock"`). External processes modifying vault files outside the app are outside this lock.
- **Atomic finalization:** Archives are written to `<filename>.zip.part`, flushed, `sync_all()`ed, and atomically renamed to `<filename>.zip`. Failed runs clean up temporary staging files automatically.

## Manifest Format (`manifest.json`)

- `formatVersion` (`1`)
- `appVersion`
- `vaultId` (preserved across restore)
- `vaultName`
- `createdMs`
- `schemaVersion`
- `integrityStatus`
- `consistencyModel`
- `includesRemoteAuthConfig`
- `entries`: sorted array of `{ relPath, sizeBytes, sha256 }`

> Note: `manifest.json` does not claim an embedded self-checksum. External verification checks archive structure, manifest schema/version, entry checksums/sizes, and SQLite integrity.

## Verification & Safe Restore

- `verify_backup(zip_path)` is strictly read-only: rejects corrupt archives, missing/unsupported manifests, duplicate entries, absolute paths, `..` traversal, symlinks, missing DB snapshot, size/SHA-256 mismatches, and SQLite integrity/foreign-key violations.
- `restore_backup(zip_path, target_dir, approved)` verifies the archive FIRST, rejects symlinked destinations, refuses to overwrite non-empty targets without `approved = true`, extracts to a sibling staging directory, validates the restored SQLite database, and preserves any replaced target in a rollback sibling directory until rename succeeds.
- Restoring preserves `vault_id` so project references and synchronization cursors remain coherent.
