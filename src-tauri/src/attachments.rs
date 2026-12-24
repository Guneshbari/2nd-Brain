use crate::db::Database;
use crate::notefile::{atomic_write_bytes, sha256_hex, validate_rel_path};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteBinaryMeta {
    pub rel_path: String,
    pub expected_epoch: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileStat {
    pub size: u64,
    pub mtime_ms: i64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BinaryEntry {
    pub path: String,
    pub size: u64,
    pub mtime_ms: i64,
    pub sha256: String,
}

fn file_mtime_ns(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

/// Returns the SHA-256 of `abs_path`, reusing `attachment_hashes` when `(size, mtime_ns)` match.
pub fn cached_sha256(db: &Database, rel_path: &str, abs_path: &Path) -> Result<FileStat, String> {
    let meta = std::fs::metadata(abs_path).map_err(|e| format!("failed to stat file: {e}"))?;
    let size = meta.len();
    let mtime_ns = file_mtime_ns(&meta);
    let mtime_ms = mtime_ns / 1_000_000;

    let cached: Option<(i64, i64, String)> = db
        .conn()
        .query_row(
            "SELECT size, mtime_ns, sha256 FROM attachment_hashes WHERE path = ?1",
            [rel_path],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    if let Some((c_size, c_mtime, c_sha)) = cached {
        if c_size == size as i64 && c_mtime == mtime_ns {
            return Ok(FileStat {
                size,
                mtime_ms,
                sha256: c_sha,
            });
        }
    }

    let bytes = std::fs::read(abs_path).map_err(|e| format!("failed to read file: {e}"))?;
    let sha = sha256_hex(&bytes);
    db.conn()
        .execute(
            "INSERT INTO attachment_hashes (path, size, mtime_ns, sha256) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(path) DO UPDATE SET size=excluded.size, mtime_ns=excluded.mtime_ns, sha256=excluded.sha256",
            params![rel_path, size as i64, mtime_ns, &sha],
        )
        .map_err(|e| format!("[attachments] hash cache write failed: {e}"))?;

    Ok(FileStat {
        size,
        mtime_ms,
        sha256: sha,
    })
}

pub fn binary_exists(vault_root: &Path, rel_path: &str) -> Result<bool, String> {
    Ok(validate_rel_path(vault_root, rel_path)?.is_file())
}

pub fn file_stat(
    db: &Database,
    vault_root: &Path,
    rel_path: &str,
) -> Result<Option<FileStat>, String> {
    let abs = validate_rel_path(vault_root, rel_path)?;
    if !abs.is_file() {
        return Ok(None);
    }
    cached_sha256(db, rel_path, &abs).map(Some)
}

pub fn read_binary_file(vault_root: &Path, rel_path: &str) -> Result<Vec<u8>, String> {
    let abs = validate_rel_path(vault_root, rel_path)?;
    std::fs::read(&abs).map_err(|e| format!("failed to read binary file: {e}"))
}

pub fn write_binary_file(
    db: &Database,
    vault_root: &Path,
    rel_path: &str,
    bytes: &[u8],
) -> Result<FileStat, String> {
    let abs = validate_rel_path(vault_root, rel_path)?;
    atomic_write_bytes(&abs, bytes)?;
    cached_sha256(db, rel_path, &abs)
}

pub fn list_binaries(db: &Database, vault_root: &Path) -> Result<Vec<BinaryEntry>, String> {
    let mut out = Vec::new();
    for entry in WalkDir::new(vault_root)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(vault_root) else {
            continue;
        };
        if rel.components().any(|c| c.as_os_str() == ".context") {
            continue;
        }
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str.ends_with(".md") || rel_str.ends_with(".mdx") {
            continue;
        }
        let stat = cached_sha256(db, &rel_str, entry.path())?;
        out.push(BinaryEntry {
            path: rel_str,
            size: stat.size,
            mtime_ms: stat.mtime_ms,
            sha256: stat.sha256,
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn binary_write_read_stat_list_and_hash_cache() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();

        let payload = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a];
        let stat = write_binary_file(&db, tmp.path(), "attachments/pic.png", &payload).unwrap();
        assert_eq!(stat.size, payload.len() as u64);
        assert!(binary_exists(tmp.path(), "attachments/pic.png").unwrap());
        assert_eq!(
            read_binary_file(tmp.path(), "attachments/pic.png").unwrap(),
            payload
        );
        assert_eq!(
            file_stat(&db, tmp.path(), "attachments/pic.png").unwrap(),
            Some(stat.clone())
        );
        assert!(file_stat(&db, tmp.path(), "attachments/missing.png")
            .unwrap()
            .is_none());

        let bins = list_binaries(&db, tmp.path()).unwrap();
        assert_eq!(bins.len(), 1);
        assert_eq!(bins[0].sha256, stat.sha256);

        // Traversal rejected.
        assert!(write_binary_file(&db, tmp.path(), "../evil.png", &payload).is_err());
    }
}
