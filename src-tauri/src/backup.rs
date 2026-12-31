//! Stage 6.16 — WAL-Safe Full-Vault Backup, Manifest Verification & Safe Restore.
//!
//! Uses only existing dependencies (`rusqlite`, `zip`, `sha2`, `uuid`, `serde`).
//! Consistency model:
//! - SQLite database is snapshotted atomically with `VACUUM INTO '<staging>'`
//!   (never raw-copying WAL/SHM files).
//! - Callers in Tauri IPC hold the `AppState` mutex for the duration of backup
//!   creation, preventing concurrent in-app mutations (`consistencyModel`:
//!   `"sqlite_vacuum_snapshot_under_app_lock"`). External processes mutating
//!   vault files outside the app are outside this lock.
//! - Archives are built in a staging `.zip.part` file (Unix mode `0600`),
//!   flushed, and atomically renamed to `<timestamp>-<id>.zip`.

use crate::db::{Database, IntegrityReport};
use crate::workspace_core::{now_ms, sha256_bytes};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

pub const BACKUP_FORMAT_VERSION: u32 = 1;
pub const BACKUP_DIR_REL: &str = ".context/backups";
pub const MANIFEST_ENTRY: &str = "manifest.json";
pub const DB_SNAPSHOT_ENTRY: &str = ".context/index.sqlite";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFileEntry {
    pub rel_path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifest {
    pub format_version: u32,
    pub app_version: String,
    pub vault_id: String,
    pub vault_name: String,
    pub created_ms: i64,
    pub schema_version: i64,
    pub integrity_status: String,
    pub consistency_model: String,
    pub includes_remote_auth_config: bool,
    pub entries: Vec<BackupFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub filename: String,
    pub archive_path: String,
    pub size_bytes: u64,
    pub created_ms: i64,
    pub vault_id: String,
    pub vault_name: String,
    pub format_version: u32,
    pub schema_version: i64,
    pub integrity_status: String,
    pub file_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupVerificationReport {
    pub valid: bool,
    pub archive_path: String,
    pub format_version: Option<u32>,
    pub vault_id: Option<String>,
    pub vault_name: Option<String>,
    pub schema_version: Option<i64>,
    pub file_count: usize,
    pub db_integrity: Option<IntegrityReport>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRestoreResult {
    pub target_dir: String,
    pub vault_id: Option<String>,
    pub vault_name: Option<String>,
    pub restored_files: usize,
    pub db_integrity: IntegrityReport,
    pub replaced_existing: bool,
}

fn is_safe_archive_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.starts_with('/') || rel.starts_with('\\') || rel.contains('\0') {
        return false;
    }
    let normalized = rel.replace('\\', "/");
    if normalized.starts_with('/') {
        return false;
    }
    for comp in Path::new(&normalized).components() {
        match comp {
            Component::Normal(_) => {}
            _ => return false,
        }
    }
    true
}

fn should_exclude_rel(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    lower == ".context/index.sqlite"
        || lower == ".context/index.sqlite-wal"
        || lower == ".context/index.sqlite-shm"
        || lower == ".context/backups"
        || lower.starts_with(".context/backups/")
        || lower == ".git"
        || lower.starts_with(".git/")
}

fn open_private_file(path: &Path) -> Result<File, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("failed to create backup file {}: {e}", path.display()))
    }
    #[cfg(not(unix))]
    {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| format!("failed to create backup file {}: {e}", path.display()))
    }
}

pub fn backups_dir(vault_root: &Path) -> PathBuf {
    vault_root.join(BACKUP_DIR_REL)
}

/// Creates a consistent, WAL-safe full-vault ZIP backup inside `<vault_root>/.context/backups/`.
/// Uses `VACUUM INTO` for the SQLite snapshot, writes a `.zip.part` staging file with mode
/// `0600` (Unix), verifies the snapshot before archiving, and atomically renames on success.
pub fn create_backup(db: &Database, vault_root: &Path) -> Result<BackupSummary, String> {
    let backup_root = backups_dir(vault_root);
    std::fs::create_dir_all(&backup_root)
        .map_err(|e| format!("failed to create backups directory: {e}"))?;

    let created_ms = now_ms();
    let short_id = &Uuid::new_v4().simple().to_string()[..8];
    let filename = format!("backup-{created_ms}-{short_id}.zip");
    let final_path = backup_root.join(&filename);
    let part_path = backup_root.join(format!("{filename}.part"));
    let staging_db_path = backup_root.join(format!(".snapshot-{created_ms}-{short_id}.sqlite"));

    struct CleanupGuard {
        paths: Vec<PathBuf>,
        disarm: bool,
    }
    impl Drop for CleanupGuard {
        fn drop(&mut self) {
            if !self.disarm {
                for p in &self.paths {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
    }
    let mut guard = CleanupGuard {
        paths: vec![part_path.clone(), staging_db_path.clone()],
        disarm: false,
    };

    // 1. WAL-safe SQLite snapshot via `VACUUM INTO`.
    let escaped = staging_db_path.to_string_lossy().replace('\'', "''");
    db.conn()
        .execute_batch(&format!("VACUUM INTO '{escaped}';"))
        .map_err(|e| format!("SQLite VACUUM INTO snapshot failed: {e}"))?;

    // 2. Verify snapshot integrity before packing.
    let snap_db = Database::open_path(&staging_db_path)?;
    let snap_integrity = snap_db.verify_integrity();
    let schema_version = snap_db.user_version().unwrap_or(0);
    let vault_id = crate::knowledge_sync::ensure_sync_tables(&snap_db)
        .unwrap_or_else(|_| "unknown".to_string());
    drop(snap_db);

    if snap_integrity.status != "healthy" {
        return Err(format!(
            "backup aborted: SQLite snapshot integrity check reported \"{}\"",
            snap_integrity.status
        ));
    }

    let vault_name = vault_root
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Vault")
        .to_string();

    // 3. Collect deterministic sorted list of vault files (excluding WAL/SHM/backups/.git).
    let mut collected_files: Vec<(String, PathBuf)> = Vec::new();
    for entry in WalkDir::new(vault_root)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if entry.file_type().is_symlink() || !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(vault_root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str.is_empty() || should_exclude_rel(&rel_str) {
            continue;
        }
        collected_files.push((rel_str, entry.path().to_path_buf()));
    }
    collected_files.sort_by(|a, b| a.0.cmp(&b.0));

    // 4. Stream into `.zip.part` with restrictive Unix permissions.
    let out_file = open_private_file(&part_path)?;
    let mut zw = ZipWriter::new(out_file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut manifest_entries: Vec<BackupFileEntry> = Vec::new();

    // Add consistent SQLite snapshot first.
    let snap_bytes = std::fs::read(&staging_db_path)
        .map_err(|e| format!("failed to read SQLite snapshot: {e}"))?;
    let snap_sha = sha256_bytes(&snap_bytes);
    zw.start_file(DB_SNAPSHOT_ENTRY, opts)
        .map_err(|e| format!("zip write error: {e}"))?;
    zw.write_all(&snap_bytes)
        .map_err(|e| format!("zip write error: {e}"))?;
    manifest_entries.push(BackupFileEntry {
        rel_path: DB_SNAPSHOT_ENTRY.to_string(),
        size_bytes: snap_bytes.len() as u64,
        sha256: snap_sha,
    });

    for (rel_str, abs_path) in &collected_files {
        let bytes = std::fs::read(abs_path)
            .map_err(|e| format!("failed to read vault file \"{rel_str}\": {e}"))?;
        let sha = sha256_bytes(&bytes);
        zw.start_file(rel_str, opts)
            .map_err(|e| format!("zip write error for \"{rel_str}\": {e}"))?;
        zw.write_all(&bytes)
            .map_err(|e| format!("zip write error for \"{rel_str}\": {e}"))?;
        manifest_entries.push(BackupFileEntry {
            rel_path: rel_str.clone(),
            size_bytes: bytes.len() as u64,
            sha256: sha,
        });
    }

    manifest_entries.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    let manifest = BackupManifest {
        format_version: BACKUP_FORMAT_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        vault_id: vault_id.clone(),
        vault_name: vault_name.clone(),
        created_ms,
        schema_version,
        integrity_status: snap_integrity.status,
        consistency_model: "sqlite_vacuum_snapshot_under_app_lock".to_string(),
        includes_remote_auth_config: true,
        entries: manifest_entries,
    };
    let manifest_bytes =
        serde_json::to_vec_pretty(&manifest).map_err(|e| format!("manifest encode error: {e}"))?;
    zw.start_file(MANIFEST_ENTRY, opts)
        .map_err(|e| format!("zip write error for manifest.json: {e}"))?;
    zw.write_all(&manifest_bytes)
        .map_err(|e| format!("zip write error for manifest.json: {e}"))?;

    let mut finished = zw
        .finish()
        .map_err(|e| format!("failed to finalize zip archive: {e}"))?;
    finished
        .flush()
        .map_err(|e| format!("failed to flush zip archive: {e}"))?;
    finished
        .sync_all()
        .map_err(|e| format!("failed to sync zip archive: {e}"))?;
    drop(finished);

    // 5. Remove temporary SQLite snapshot and atomically rename `.zip.part` -> `.zip`.
    let _ = std::fs::remove_file(&staging_db_path);
    std::fs::rename(&part_path, &final_path)
        .map_err(|e| format!("failed to finalize backup archive: {e}"))?;
    guard.disarm = true;

    let size_bytes = std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
    Ok(BackupSummary {
        filename,
        archive_path: final_path.to_string_lossy().to_string(),
        size_bytes,
        created_ms,
        vault_id,
        vault_name,
        format_version: BACKUP_FORMAT_VERSION,
        schema_version,
        integrity_status: manifest.integrity_status,
        file_count: manifest.entries.len(),
    })
}

/// Lists valid backup archives inside `<vault_root>/.context/backups/`, newest first.
pub fn list_backups(vault_root: &Path) -> Result<Vec<BackupSummary>, String> {
    let dir = backups_dir(vault_root);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let rd = std::fs::read_dir(&dir).map_err(|e| format!("failed to read backups dir: {e}"))?;
    for entry in rd.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !name.ends_with(".zip") || !path.is_file() {
            continue;
        }
        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let summary = read_manifest_from_zip(&path)
            .map(|m| BackupSummary {
                filename: name.to_string(),
                archive_path: path.to_string_lossy().to_string(),
                size_bytes,
                created_ms: m.created_ms,
                vault_id: m.vault_id,
                vault_name: m.vault_name,
                format_version: m.format_version,
                schema_version: m.schema_version,
                integrity_status: m.integrity_status,
                file_count: m.entries.len(),
            })
            .unwrap_or(BackupSummary {
                filename: name.to_string(),
                archive_path: path.to_string_lossy().to_string(),
                size_bytes,
                created_ms: 0,
                vault_id: "unreadable".into(),
                vault_name: "Unreadable archive".into(),
                format_version: 0,
                schema_version: 0,
                integrity_status: "invalid".into(),
                file_count: 0,
            });
        out.push(summary);
    }
    out.sort_by(|a, b| {
        b.created_ms
            .cmp(&a.created_ms)
            .then_with(|| a.filename.cmp(&b.filename))
    });
    Ok(out)
}

fn read_manifest_from_zip(zip_path: &Path) -> Result<BackupManifest, String> {
    let f = File::open(zip_path).map_err(|e| format!("failed to open archive: {e}"))?;
    let mut archive = ZipArchive::new(f).map_err(|e| format!("invalid zip archive: {e}"))?;
    let mut mf = archive
        .by_name(MANIFEST_ENTRY)
        .map_err(|_| "archive is missing manifest.json".to_string())?;
    let mut raw = Vec::new();
    mf.read_to_end(&mut raw)
        .map_err(|e| format!("failed to read manifest.json: {e}"))?;
    serde_json::from_slice(&raw).map_err(|e| format!("malformed manifest.json: {e}"))
}

/// Read-only verification of a backup archive: checks readability, manifest schema/version,
/// duplicate/traversal/symlink entries, DB snapshot presence, SHA-256 checksums, sizes,
/// and SQLite integrity/foreign-key checks inside a disposable temp directory.
pub fn verify_backup(zip_path: &Path) -> BackupVerificationReport {
    let archive_path = zip_path.to_string_lossy().to_string();
    let mut errors = Vec::new();

    let f = match File::open(zip_path) {
        Ok(f) => f,
        Err(e) => {
            return BackupVerificationReport {
                valid: false,
                archive_path,
                format_version: None,
                vault_id: None,
                vault_name: None,
                schema_version: None,
                file_count: 0,
                db_integrity: None,
                errors: vec![format!("failed to open archive: {e}")],
            }
        }
    };
    let mut archive = match ZipArchive::new(f) {
        Ok(a) => a,
        Err(e) => {
            return BackupVerificationReport {
                valid: false,
                archive_path,
                format_version: None,
                vault_id: None,
                vault_name: None,
                schema_version: None,
                file_count: 0,
                db_integrity: None,
                errors: vec![format!("invalid zip archive: {e}")],
            }
        }
    };

    // Check archive entry names for duplicates, traversal, absolute paths, and symlinks.
    let mut seen_names = BTreeSet::new();
    for i in 0..archive.len() {
        match archive.by_index(i) {
            Ok(entry) => {
                let name = entry.name().to_string();
                if !is_safe_archive_rel_path(&name) {
                    errors.push(format!("unsafe archive entry path: \"{name}\""));
                }
                if !seen_names.insert(name.clone()) {
                    errors.push(format!("duplicate archive entry: \"{name}\""));
                }
                if entry.is_symlink() {
                    errors.push(format!(
                        "archive contains disallowed symlink entry: \"{name}\""
                    ));
                }
            }
            Err(e) => errors.push(format!("failed to inspect archive entry {i}: {e}")),
        }
    }

    let manifest = match read_manifest_from_zip(zip_path) {
        Ok(m) => m,
        Err(e) => {
            errors.push(e);
            return BackupVerificationReport {
                valid: false,
                archive_path,
                format_version: None,
                vault_id: None,
                vault_name: None,
                schema_version: None,
                file_count: 0,
                db_integrity: None,
                errors,
            };
        }
    };

    if manifest.format_version != BACKUP_FORMAT_VERSION {
        errors.push(format!(
            "unsupported backup format version {} (expected {BACKUP_FORMAT_VERSION})",
            manifest.format_version
        ));
    }

    let has_db_in_manifest = manifest
        .entries
        .iter()
        .any(|e| e.rel_path == DB_SNAPSHOT_ENTRY);
    if !has_db_in_manifest {
        errors.push(format!(
            "manifest is missing required database snapshot entry \"{DB_SNAPSHOT_ENTRY}\""
        ));
    }

    // Verify every manifest entry's presence, size, and SHA-256.
    for entry in &manifest.entries {
        if !is_safe_archive_rel_path(&entry.rel_path) {
            errors.push(format!(
                "unsafe manifest entry path: \"{}\"",
                entry.rel_path
            ));
            continue;
        }
        match archive.by_name(&entry.rel_path) {
            Ok(mut zf) => {
                let mut bytes = Vec::new();
                if let Err(e) = zf.read_to_end(&mut bytes) {
                    errors.push(format!(
                        "failed reading archive entry \"{}\": {e}",
                        entry.rel_path
                    ));
                    continue;
                }
                if bytes.len() as u64 != entry.size_bytes {
                    errors.push(format!(
                        "size mismatch for \"{}\": expected {}, got {}",
                        entry.rel_path,
                        entry.size_bytes,
                        bytes.len()
                    ));
                }
                let actual_sha = sha256_bytes(&bytes);
                if actual_sha != entry.sha256 {
                    errors.push(format!(
                        "SHA-256 mismatch for \"{}\": expected {}, got {}",
                        entry.rel_path, entry.sha256, actual_sha
                    ));
                }
            }
            Err(_) => errors.push(format!(
                "missing archive entry declared in manifest: \"{}\"",
                entry.rel_path
            )),
        }
    }

    // Validate SQLite snapshot inside a disposable temp directory.
    let mut db_integrity = None;
    if let Ok(mut db_entry) = archive.by_name(DB_SNAPSHOT_ENTRY) {
        let tmp_dir = std::env::temp_dir().join(format!("sb-verify-{}", Uuid::new_v4().simple()));
        if std::fs::create_dir_all(&tmp_dir).is_ok() {
            let tmp_db = tmp_dir.join("index.sqlite");
            let mut db_bytes = Vec::new();
            if db_entry.read_to_end(&mut db_bytes).is_ok()
                && std::fs::write(&tmp_db, db_bytes).is_ok()
            {
                match Database::open_path(&tmp_db) {
                    Ok(snap_db) => {
                        let rep = snap_db.verify_integrity();
                        if rep.status != "healthy" {
                            errors.push(format!(
                                "database integrity check failed with status \"{}\"",
                                rep.status
                            ));
                        }
                        db_integrity = Some(rep);
                    }
                    Err(e) => errors.push(format!("failed to open database snapshot: {e}")),
                }
            } else {
                errors.push("failed to extract database snapshot for validation".into());
            }
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
    } else {
        errors.push(format!(
            "archive is missing required database snapshot \"{DB_SNAPSHOT_ENTRY}\""
        ));
    }

    BackupVerificationReport {
        valid: errors.is_empty(),
        archive_path,
        format_version: Some(manifest.format_version),
        vault_id: Some(manifest.vault_id),
        vault_name: Some(manifest.vault_name),
        schema_version: Some(manifest.schema_version),
        file_count: manifest.entries.len(),
        db_integrity,
        errors,
    }
}

/// Safely restores a verified backup archive into `target_dir`.
/// - Verifies the entire archive BEFORE touching `target_dir`.
/// - Rejects symlinked targets and refuses to overwrite a non-empty target unless `approved == true`.
/// - Stages extraction in a sibling temp dir, validates the restored DB, and preserves any
///   replaced target inside a recoverable rollback directory if finalization fails.
pub fn restore_backup(
    zip_path: &Path,
    target_dir: &Path,
    approved: bool,
) -> Result<BackupRestoreResult, String> {
    if let Ok(meta) = std::fs::symlink_metadata(target_dir) {
        if meta.file_type().is_symlink() {
            return Err("refusing to restore into a symlinked destination directory".to_string());
        }
    }

    let verification = verify_backup(zip_path);
    if !verification.valid {
        return Err(format!(
            "backup verification failed: {}",
            verification.errors.join("; ")
        ));
    }

    let target_exists = target_dir.exists();
    let target_non_empty = target_exists
        && target_dir.is_dir()
        && std::fs::read_dir(target_dir)
            .map(|mut rd| rd.next().is_some())
            .unwrap_or(false);
    if target_non_empty && !approved {
        return Err(
            "approval required: target directory is not empty; pass approved=true to replace it"
                .to_string(),
        );
    }

    let parent = target_dir
        .parent()
        .ok_or_else(|| "target directory must have a parent directory".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("failed to create target parent directory: {e}"))?;

    let token = Uuid::new_v4().simple().to_string();
    let staging = parent.join(format!(".sb-restore-staging-{}", &token[..10]));
    let rollback = parent.join(format!(".sb-restore-rollback-{}", &token[..10]));
    std::fs::create_dir_all(&staging)
        .map_err(|e| format!("failed to create restore staging directory: {e}"))?;

    let manifest = read_manifest_from_zip(zip_path)?;
    let f = File::open(zip_path).map_err(|e| format!("failed to open archive: {e}"))?;
    let mut archive = ZipArchive::new(f).map_err(|e| format!("invalid zip archive: {e}"))?;

    for entry in &manifest.entries {
        if !is_safe_archive_rel_path(&entry.rel_path) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(format!("unsafe archive path: \"{}\"", entry.rel_path));
        }
        let dest = staging.join(&entry.rel_path);
        if let Some(p) = dest.parent() {
            if let Err(e) = std::fs::create_dir_all(p) {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(format!("failed to create directory during restore: {e}"));
            }
        }
        let mut zf = archive
            .by_name(&entry.rel_path)
            .map_err(|e| format!("failed reading \"{}\": {e}", entry.rel_path))?;
        let mut bytes = Vec::new();
        if let Err(e) = zf.read_to_end(&mut bytes) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(format!("failed extracting \"{}\": {e}", entry.rel_path));
        }
        if let Err(e) = std::fs::write(&dest, &bytes) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(format!("failed writing \"{}\": {e}", entry.rel_path));
        }
    }

    // Validate restored SQLite database inside staging before swapping.
    let staged_db = Database::open_vault(&staging)?;
    let db_integrity = staged_db.verify_integrity();
    drop(staged_db);
    if db_integrity.status != "healthy" {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!(
            "restored database failed integrity check: {}",
            db_integrity.status
        ));
    }

    let mut replaced_existing = false;
    if target_exists {
        std::fs::rename(target_dir, &rollback)
            .map_err(|e| format!("failed to move existing directory aside: {e}"))?;
        replaced_existing = true;
    }

    if let Err(e) = std::fs::rename(&staging, target_dir) {
        if replaced_existing {
            let _ = std::fs::rename(&rollback, target_dir);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("failed to finalize restore: {e}"));
    }

    if replaced_existing {
        let _ = std::fs::remove_dir_all(&rollback);
    }

    Ok(BackupRestoreResult {
        target_dir: target_dir.to_string_lossy().to_string(),
        vault_id: Some(manifest.vault_id),
        vault_name: Some(manifest.vault_name),
        restored_files: manifest.entries.len(),
        db_integrity,
        replaced_existing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn full_vault_backup_verify_and_safe_restore_round_trip() {
        let src = TempDir::new().unwrap();
        let mut db = Database::open_vault(src.path()).unwrap();
        let desktop = crate::ai_runtime::AgentPrincipal::desktop("s-616");
        {
            let mut svc = crate::knowledge_api::KnowledgeService::new(&mut db, src.path());
            svc.create_folder(&desktop, "Projects").unwrap();
            svc.create_note(&desktop, "Projects/plan.md", "# Stage 6.16 Plan")
                .unwrap();
        }
        let orig_vault_id = crate::knowledge_sync::ensure_sync_tables(&db).unwrap();

        let summary = create_backup(&db, src.path()).unwrap();
        assert_eq!(summary.format_version, BACKUP_FORMAT_VERSION);
        assert_eq!(summary.vault_id, orig_vault_id);
        assert_eq!(summary.integrity_status, "healthy");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&summary.archive_path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "backup archive must be owner-only (0600)");
        }

        let listed = list_backups(src.path()).unwrap();
        assert_eq!(listed.len(), 1);

        let verify = verify_backup(Path::new(&summary.archive_path));
        assert!(verify.valid, "errors: {:?}", verify.errors);
        assert_eq!(verify.db_integrity.unwrap().status, "healthy");

        // Restore into empty directory preserves note content and vault identity.
        let dst_parent = TempDir::new().unwrap();
        let dst = dst_parent.path().join("restored-vault");
        let res = restore_backup(Path::new(&summary.archive_path), &dst, false).unwrap();
        assert_eq!(res.vault_id.as_deref(), Some(orig_vault_id.as_str()));
        assert_eq!(
            std::fs::read_to_string(dst.join("Projects/plan.md")).unwrap(),
            "# Stage 6.16 Plan"
        );
        let restored_db = Database::open_vault(&dst).unwrap();
        let restored_vid = crate::knowledge_sync::ensure_sync_tables(&restored_db).unwrap();
        assert_eq!(restored_vid, orig_vault_id);

        // Refuses to overwrite non-empty target without approved=true.
        assert!(restore_backup(Path::new(&summary.archive_path), &dst, false).is_err());

        // Succeeds when explicitly approved.
        let res2 = restore_backup(Path::new(&summary.archive_path), &dst, true).unwrap();
        assert!(res2.replaced_existing);
    }

    #[test]
    fn verify_and_restore_reject_corrupt_traversal_and_missing_manifest() {
        let dir = TempDir::new().unwrap();

        // 1. Corrupt non-zip file.
        let bad = dir.path().join("bad.zip");
        std::fs::write(&bad, b"not a zip archive").unwrap();
        assert!(!verify_backup(&bad).valid);

        // 2. Valid zip missing manifest.json.
        let no_mf = dir.path().join("no_manifest.zip");
        {
            let f = File::create(&no_mf).unwrap();
            let mut zw = ZipWriter::new(f);
            zw.start_file("hello.md", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"hi").unwrap();
            zw.finish().unwrap();
        }
        let rep = verify_backup(&no_mf);
        assert!(!rep.valid);
        assert!(rep.errors.iter().any(|e| e.contains("manifest.json")));

        // 3. Zip containing path traversal entry.
        let trav = dir.path().join("traversal.zip");
        {
            let f = File::create(&trav).unwrap();
            let mut zw = ZipWriter::new(f);
            zw.start_file("../escape.md", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"evil").unwrap();
            zw.finish().unwrap();
        }
        let rep2 = verify_backup(&trav);
        assert!(!rep2.valid);
        assert!(rep2
            .errors
            .iter()
            .any(|e| e.contains("unsafe archive entry path")));
    }
}
