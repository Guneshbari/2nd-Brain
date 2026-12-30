use crate::db::Database;
use crate::notefile::{atomic_write_bytes, validate_rel_path};
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrashCopy {
    pub stamp: String,
    pub rel_path: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VaultHealthIssue {
    pub kind: String,
    pub path: Option<String>,
    pub detail: String,
}

fn trash_root(vault_root: &Path) -> PathBuf {
    vault_root.join(".context").join("trash")
}

fn ensure_safe_trash_dir(vault_root: &Path, create: bool) -> Result<Option<PathBuf>, String> {
    let context_dir = vault_root.join(".context");
    if let Ok(meta) = std::fs::symlink_metadata(&context_dir) {
        if meta.file_type().is_symlink() {
            return Err("refusing a trash directory behind a symlink".to_string());
        }
    }

    let dir = trash_root(vault_root);
    match std::fs::symlink_metadata(&dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err("refusing a trash directory behind a symlink".to_string());
            }
            if !meta.is_dir() {
                return Err(".context/trash is not a directory".to_string());
            }
            Ok(Some(dir))
        }
        Err(_) => {
            if create {
                std::fs::create_dir_all(&dir)
                    .map_err(|e| format!("failed to create .context/trash: {e}"))?;
                Ok(Some(dir))
            } else {
                Ok(None)
            }
        }
    }
}

fn validate_stamp(stamp: &str) -> Result<(), String> {
    if stamp.is_empty()
        || stamp.contains('/')
        || stamp.contains('\\')
        || stamp.contains("..")
        || stamp.contains('\0')
    {
        return Err("invalid trash stamp".to_string());
    }
    Ok(())
}

fn validate_trash_rel(rel_path: &str) -> Result<PathBuf, String> {
    if rel_path.is_empty() || rel_path.contains('\0') || rel_path.contains('\\') {
        return Err("invalid recovery copy path".to_string());
    }
    let p = Path::new(rel_path);
    if p.is_absolute() {
        return Err("invalid recovery copy path".to_string());
    }
    for comp in p.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir => return Err("path traversal ('..') is not allowed".to_string()),
            _ => return Err("invalid recovery copy path".to_string()),
        }
    }
    Ok(p.to_path_buf())
}

fn resolve_copy_path(vault_root: &Path, stamp: &str, rel_path: &str) -> Result<PathBuf, String> {
    validate_stamp(stamp)?;
    let rel = validate_trash_rel(rel_path)?;
    let dir = ensure_safe_trash_dir(vault_root, false)?
        .ok_or_else(|| "recovery copy not found".to_string())?;
    let canon_dir = std::fs::canonicalize(&dir)
        .map_err(|e| format!("failed to canonicalize trash directory: {e}"))?;
    let stamp_dir = dir.join(stamp);
    if let Ok(meta) = std::fs::symlink_metadata(&stamp_dir) {
        if meta.file_type().is_symlink() {
            return Err("refusing a recovery copy behind a symlink".to_string());
        }
    }

    let mut cur = stamp_dir;
    for comp in rel.components() {
        if let Component::Normal(seg) = comp {
            cur.push(seg);
            if let Ok(meta) = std::fs::symlink_metadata(&cur) {
                if meta.file_type().is_symlink() {
                    return Err("refusing a recovery copy behind a symlink".to_string());
                }
            }
        }
    }

    let meta = match std::fs::symlink_metadata(&cur) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err("recovery copy not found".to_string());
        }
        Err(e) => return Err(format!("failed to inspect recovery copy: {e}")),
    };
    if meta.file_type().is_symlink() {
        return Err("refusing a recovery copy behind a symlink".to_string());
    }
    if !meta.is_file() {
        return Err("recovery copy is not a file".to_string());
    }
    let canon_cur = std::fs::canonicalize(&cur)
        .map_err(|e| format!("failed to canonicalize recovery copy: {e}"))?;
    if !canon_cur.starts_with(&canon_dir) {
        return Err("recovery copy escapes the trash".to_string());
    }
    Ok(cur)
}

/// Saves a recovery copy of an existing vault file under `.context/trash/<stamp>/<rel_path>`.
/// Avoids overwriting an existing copy when two deletes happen within the same millisecond.
pub fn save_trash_copy(vault_root: &Path, rel_path: &str, src: &Path) -> Result<TrashCopy, String> {
    let rel = validate_trash_rel(rel_path)?;
    let src_meta = std::fs::symlink_metadata(src)
        .map_err(|e| format!("failed to inspect file before trashing: {e}"))?;
    if src_meta.file_type().is_symlink() {
        return Err("refusing a recovery copy behind a symlink".to_string());
    }
    if !src_meta.is_file() {
        return Err("recovery copy is not a file".to_string());
    }

    let dir = ensure_safe_trash_dir(vault_root, true)?
        .ok_or_else(|| ".context/trash is not a directory".to_string())?;
    let base_stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .to_string();

    let mut suffix = 0u64;
    let (stamp, dst, mut dst_file) = loop {
        let candidate_stamp = if suffix == 0 {
            base_stamp.clone()
        } else {
            format!("{base_stamp}-{suffix}")
        };
        let candidate_dst = dir.join(&candidate_stamp).join(&rel);
        if let Some(parent) = candidate_dst.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create trash copy directory: {e}"))?;
        }
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate_dst)
        {
            Ok(f) => break (candidate_stamp, candidate_dst, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                suffix += 1;
            }
            Err(e) => return Err(format!("failed to copy to trash: {e}")),
        }
    };

    let mut src_file =
        std::fs::File::open(src).map_err(|e| format!("failed to copy to trash: {e}"))?;
    let bytes = match io::copy(&mut src_file, &mut dst_file) {
        Ok(n) => n,
        Err(e) => {
            let _ = std::fs::remove_file(&dst);
            return Err(format!("failed to copy to trash: {e}"));
        }
    };
    Ok(TrashCopy {
        stamp,
        rel_path: rel.to_string_lossy().replace('\\', "/"),
        size: bytes,
    })
}

pub fn list_trash_copies(vault_root: &Path) -> Result<Vec<TrashCopy>, String> {
    let Some(dir) = ensure_safe_trash_dir(vault_root, false)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let entries =
        std::fs::read_dir(&dir).map_err(|e| format!("failed to read trash directory: {e}"))?;
    for entry in entries.flatten() {
        let stamp_path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&stamp_path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        let stamp = entry.file_name().to_string_lossy().to_string();
        for item in WalkDir::new(&stamp_path)
            .follow_links(false)
            .into_iter()
            .flatten()
        {
            if !item.file_type().is_file() {
                continue;
            }
            if let Ok(rel) = item.path().strip_prefix(&stamp_path) {
                let size = item.metadata().map(|m| m.len()).unwrap_or(0);
                out.push(TrashCopy {
                    stamp: stamp.clone(),
                    rel_path: rel.to_string_lossy().replace('\\', "/"),
                    size,
                });
            }
        }
    }
    out.sort_by(|a, b| {
        b.stamp
            .cmp(&a.stamp)
            .then_with(|| a.rel_path.cmp(&b.rel_path))
    });
    Ok(out)
}

pub fn read_trash_copy(vault_root: &Path, stamp: &str, rel_path: &str) -> Result<String, String> {
    let path = resolve_copy_path(vault_root, stamp, rel_path)?;
    let bytes = std::fs::read(&path).map_err(|e| format!("failed to read trash copy: {e}"))?;
    String::from_utf8(bytes).map_err(|_| "recovery copy is not text".to_string())
}

pub fn delete_trash_copy(vault_root: &Path, stamp: &str, rel_path: &str) -> Result<(), String> {
    let path = resolve_copy_path(vault_root, stamp, rel_path)?;
    std::fs::remove_file(&path).map_err(|e| format!("failed to delete trash copy: {e}"))?;
    if let Some(dir) = ensure_safe_trash_dir(vault_root, false)? {
        let stamp_dir = dir.join(stamp);
        // Best-effort prune of empty parent directories inside stamp folder.
        let mut cur = path.parent().map(Path::to_path_buf);
        while let Some(p) = cur {
            if p == dir {
                break;
            }
            if std::fs::remove_dir(&p).is_err() {
                break;
            }
            if p == stamp_dir {
                break;
            }
            cur = p.parent().map(Path::to_path_buf);
        }
    }
    Ok(())
}

/// Computes a non-conflicting vault-relative path for restoring a trashed file.
/// Uses the original path when free; otherwise appends ` (restored)` or ` (restored N)`.
fn choose_restore_rel_path(vault_root: &Path, rel_path: &str) -> Result<(String, PathBuf), String> {
    let normalized = validate_trash_rel(rel_path)?
        .to_string_lossy()
        .replace('\\', "/");
    let orig_abs = validate_rel_path(vault_root, &normalized)?;
    if !orig_abs.exists() {
        return Ok((normalized, orig_abs));
    }

    let p = Path::new(&normalized);
    let parent = p
        .parent()
        .map(|d| d.to_string_lossy().replace('\\', "/"))
        .filter(|s| !s.is_empty() && s != ".");
    let stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("note");
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");

    let mut attempt = 1u64;
    loop {
        let suffix = if attempt == 1 {
            " (restored)".to_string()
        } else {
            format!(" (restored {attempt})")
        };
        let file_name = if ext.is_empty() {
            format!("{stem}{suffix}")
        } else {
            format!("{stem}{suffix}.{ext}")
        };
        let candidate_rel = match &parent {
            Some(dir) => format!("{dir}/{file_name}"),
            None => file_name,
        };
        let candidate_abs = validate_rel_path(vault_root, &candidate_rel)?;
        if !candidate_abs.exists() {
            return Ok((candidate_rel, candidate_abs));
        }
        attempt += 1;
    }
}

/// Restores a recovery copy from `.context/trash/<stamp>/<rel_path>` back into the vault,
/// refusing symlink escapes and never overwriting an existing file.
/// Returns the restored vault-relative path.
pub fn restore_trash_copy(
    vault_root: &Path,
    stamp: &str,
    rel_path: &str,
) -> Result<String, String> {
    let src = resolve_copy_path(vault_root, stamp, rel_path)?;
    let (dest_rel, dest_abs) = choose_restore_rel_path(vault_root, rel_path)?;
    let bytes = std::fs::read(&src).map_err(|e| format!("failed to read trash copy: {e}"))?;
    atomic_write_bytes(&dest_abs, &bytes)
        .map_err(|e| format!("failed to restore trash copy: {e}"))?;
    delete_trash_copy(vault_root, stamp, rel_path)?;
    Ok(dest_rel)
}

pub fn empty_trash(vault_root: &Path) -> Result<(), String> {
    let dir = trash_root(vault_root);
    match std::fs::symlink_metadata(&dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err("refusing to empty a trash directory that is a symlink".to_string());
            }
            if !meta.is_dir() {
                return Err(".context/trash is not a directory".to_string());
            }
            std::fs::remove_dir_all(&dir).map_err(|e| format!("failed to empty trash: {e}"))
        }
        Err(_) => Ok(()),
    }
}

/// Runs the 5 verified vault health check categories found in `.rodata`:
/// `stale-index`, `broken-links`, `linked-paths`, `heavy-history`, `illegal-names`.
pub fn run_vault_health_checks(
    db: &Database,
    vault_root: &Path,
) -> Result<Vec<VaultHealthIssue>, String> {
    let mut issues = Vec::new();
    let conn = db.conn();

    // 1. stale-index: indexed note path missing on disk.
    {
        let mut stmt = conn
            .prepare("SELECT path FROM notes")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        for path in rows.flatten() {
            if !vault_root.join(&path).is_file() {
                issues.push(VaultHealthIssue {
                    kind: "stale-index".to_string(),
                    path: Some(path),
                    detail: "indexed note no longer exists on disk".to_string(),
                });
            }
        }
    }

    // 2. broken-links: unresolved links recorded in `links`.
    {
        let mut stmt = conn
            .prepare("SELECT COALESCE(dst_path_raw, '') FROM links WHERE dst_note_id IS NULL")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        for target in rows.flatten() {
            issues.push(VaultHealthIssue {
                kind: "broken-links".to_string(),
                path: None,
                detail: format!("unresolved link target: {target}"),
            });
        }
    }

    // 3. heavy-history: docs with > 200 uncompacted yjs_updates rows.
    {
        let mut stmt = conn
            .prepare(
                "SELECT doc_id, COUNT(*) AS cnt FROM yjs_updates GROUP BY doc_id HAVING cnt > 200",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|e| e.to_string())?;
        for (doc_id, count) in rows.flatten() {
            issues.push(VaultHealthIssue {
                kind: "heavy-history".to_string(),
                path: Some(doc_id),
                detail: format!("{count} uncompacted Yjs updates"),
            });
        }
    }

    // 4. linked-paths (symlinks) & 5. illegal-names (trailing space or control chars).
    for entry in WalkDir::new(vault_root)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        let p = entry.path();
        if p == vault_root {
            continue;
        }
        let Ok(rel) = p.strip_prefix(vault_root) else {
            continue;
        };
        if rel.components().any(|c| c.as_os_str() == ".context") {
            continue;
        }
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if entry.file_type().is_symlink() {
            issues.push(VaultHealthIssue {
                kind: "linked-paths".to_string(),
                path: Some(rel_str.clone()),
                detail: "symbolic link detected inside vault".to_string(),
            });
        }
        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
            if name.ends_with(' ') || name.chars().any(|c| c.is_control()) {
                issues.push(VaultHealthIssue {
                    kind: "illegal-names".to_string(),
                    path: Some(rel_str),
                    detail: "ends with a space or contains a control character".to_string(),
                });
            }
        }
    }

    Ok(issues)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index;
    use tempfile::TempDir;

    #[test]
    fn trash_copy_lifecycle() {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("note.md");
        std::fs::write(&src, "# Hello Trash").unwrap();

        let saved = save_trash_copy(tmp.path(), "note.md", &src).unwrap();
        assert_eq!(saved.rel_path, "note.md");
        assert!(saved.size > 0);

        let list = list_trash_copies(tmp.path()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].stamp, saved.stamp);

        let body = read_trash_copy(tmp.path(), &saved.stamp, &saved.rel_path).unwrap();
        assert_eq!(body, "# Hello Trash");

        delete_trash_copy(tmp.path(), &saved.stamp, &saved.rel_path).unwrap();
        assert!(list_trash_copies(tmp.path()).unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinked_trash_dir() {
        let tmp = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".context")).unwrap();
        std::os::unix::fs::symlink(outside.path(), tmp.path().join(".context/trash")).unwrap();

        assert_eq!(
            list_trash_copies(tmp.path()).unwrap_err(),
            "refusing a trash directory behind a symlink"
        );
        assert_eq!(
            empty_trash(tmp.path()).unwrap_err(),
            "refusing to empty a trash directory that is a symlink"
        );
    }

    #[test]
    fn health_checks_detect_stale_broken_and_illegal() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let note = tmp.path().join("bad.md");
        std::fs::write(&note, "see [[Missing Note]]").unwrap();
        index::index_vault(&mut db, tmp.path()).unwrap();
        std::fs::remove_file(&note).unwrap();
        std::fs::write(tmp.path().join("trailing .md"), "ok").unwrap();
        std::fs::write(tmp.path().join("space "), "ok").unwrap();

        let issues = run_vault_health_checks(&db, tmp.path()).unwrap();
        assert!(issues.iter().any(|i| i.kind == "stale-index"));
        assert!(issues.iter().any(|i| i.kind == "broken-links"));
        assert!(issues.iter().any(|i| i.kind == "illegal-names"));
    }

    #[test]
    fn read_trash_copy_distinguishes_missing_traversal_and_binary() {
        let tmp = TempDir::new().unwrap();
        assert_eq!(
            read_trash_copy(tmp.path(), "123", "missing.md").unwrap_err(),
            "recovery copy not found"
        );
        assert_eq!(
            read_trash_copy(tmp.path(), "123", "../escape.md").unwrap_err(),
            "path traversal ('..') is not allowed"
        );

        let bin = tmp.path().join("image.bin");
        std::fs::write(&bin, [0xff, 0xfe, 0x00, 0x01]).unwrap();
        let saved = save_trash_copy(tmp.path(), "image.bin", &bin).unwrap();
        assert_eq!(
            read_trash_copy(tmp.path(), &saved.stamp, &saved.rel_path).unwrap_err(),
            "recovery copy is not text"
        );
    }

    #[test]
    fn save_trash_copy_avoids_same_ms_collision() {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("dup.md");
        std::fs::write(&src, "first").unwrap();
        let first = save_trash_copy(tmp.path(), "dup.md", &src).unwrap();
        std::fs::write(&src, "second").unwrap();
        let second = save_trash_copy(tmp.path(), "dup.md", &src).unwrap();
        assert_ne!(first.stamp, second.stamp);
        assert_eq!(
            read_trash_copy(tmp.path(), &first.stamp, "dup.md").unwrap(),
            "first"
        );
        assert_eq!(
            read_trash_copy(tmp.path(), &second.stamp, "dup.md").unwrap(),
            "second"
        );
    }

    #[test]
    fn save_trash_copy_is_race_safe_under_concurrent_same_ms_writes() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        let tmp = Arc::new(TempDir::new().unwrap());
        let src = tmp.path().join("concurrent.md");
        std::fs::write(&src, "shared content").unwrap();
        let src = Arc::new(src);
        let barrier = Arc::new(Barrier::new(8));

        let handles: Vec<_> = (0..8)
            .map(|_| {
                let t = Arc::clone(&tmp);
                let s = Arc::clone(&src);
                let b = Arc::clone(&barrier);
                thread::spawn(move || {
                    b.wait();
                    save_trash_copy(t.path(), "concurrent.md", &s).unwrap()
                })
            })
            .collect();

        let copies: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        let stamps: std::collections::HashSet<_> = copies.iter().map(|c| &c.stamp).collect();
        assert_eq!(stamps.len(), 8);
        for c in &copies {
            assert_eq!(
                read_trash_copy(tmp.path(), &c.stamp, "concurrent.md").unwrap(),
                "shared content"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn refuses_nested_symlinked_recovery_copy() {
        let tmp = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let secret = outside.path().join("secret.md");
        std::fs::write(&secret, "secret").unwrap();
        let nested = tmp.path().join(".context/trash/999/sub");
        std::fs::create_dir_all(&nested).unwrap();
        std::os::unix::fs::symlink(&secret, nested.join("linked.md")).unwrap();

        assert_eq!(
            read_trash_copy(tmp.path(), "999", "sub/linked.md").unwrap_err(),
            "refusing a recovery copy behind a symlink"
        );
    }

    #[test]
    fn restore_trash_copy_restores_file_and_prunes_empty_stamp() {
        let tmp = TempDir::new().unwrap();
        let orig = tmp.path().join("Projects/Plan.md");
        std::fs::create_dir_all(orig.parent().unwrap()).unwrap();
        std::fs::write(&orig, "# Original Plan").unwrap();

        let saved = save_trash_copy(tmp.path(), "Projects/Plan.md", &orig).unwrap();
        std::fs::remove_file(&orig).unwrap();
        std::fs::remove_dir(orig.parent().unwrap()).unwrap();

        let restored = restore_trash_copy(tmp.path(), &saved.stamp, &saved.rel_path).unwrap();
        assert_eq!(restored, "Projects/Plan.md");
        assert_eq!(std::fs::read_to_string(&orig).unwrap(), "# Original Plan");
        assert!(list_trash_copies(tmp.path()).unwrap().is_empty());
        assert!(!tmp
            .path()
            .join(".context/trash")
            .join(&saved.stamp)
            .exists());
    }

    #[test]
    fn restore_trash_copy_avoids_overwriting_existing_file() {
        let tmp = TempDir::new().unwrap();
        let orig = tmp.path().join("note.md");
        std::fs::write(&orig, "v1").unwrap();
        let copy1 = save_trash_copy(tmp.path(), "note.md", &orig).unwrap();
        std::fs::write(&orig, "v2").unwrap();
        let copy2 = save_trash_copy(tmp.path(), "note.md", &orig).unwrap();
        std::fs::write(&orig, "current").unwrap();

        let r1 = restore_trash_copy(tmp.path(), &copy1.stamp, &copy1.rel_path).unwrap();
        assert_eq!(r1, "note (restored).md");
        let r2 = restore_trash_copy(tmp.path(), &copy2.stamp, &copy2.rel_path).unwrap();
        assert_eq!(r2, "note (restored 2).md");

        assert_eq!(std::fs::read_to_string(&orig).unwrap(), "current");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("note (restored).md")).unwrap(),
            "v1"
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("note (restored 2).md")).unwrap(),
            "v2"
        );
    }

    #[test]
    fn restore_trash_copy_rejects_traversal_and_missing() {
        let tmp = TempDir::new().unwrap();
        assert_eq!(
            restore_trash_copy(tmp.path(), "123", "../escape.md").unwrap_err(),
            "path traversal ('..') is not allowed"
        );
        assert_eq!(
            restore_trash_copy(tmp.path(), "123", "missing.md").unwrap_err(),
            "recovery copy not found"
        );
    }
}
