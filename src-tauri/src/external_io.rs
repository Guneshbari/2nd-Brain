//! Stage 7.1 — External File & Import/Export (`src/external_io.rs`).
//!
//! Recovered contracts (`index-DmslMJJJ.js`):
//! - `read_external_file({ path, maxBytes })` -> raw binary `Vec<u8>` (`Response`),
//!   exact error `"file too large: {bytes}"` matched by JS `KY`/`GY` (`/file too large: (\d+)/`).
//! - `import_paths({ dest, sources, expectedEpoch })` -> `ImportResult { imported, skipped }`.
//!   `imported: string[]` is verified from `Pt.imported` in `index-DmslMJJJ.js`;
//!   `skipped` / conflict overwrite semantics remain **Partial / Reconstructed** (skip on
//!   existing target without overwriting user files).
//! - `export_path({ rel, dest, expectedEpoch })` -> `()`.

use crate::notefile::validate_rel_path;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportPathsResult {
    pub imported: Vec<String>,
    pub skipped: Vec<String>,
}

/// Reads an external plain file up to `max_bytes` using a bounded descriptor read.
/// Returns exact recovered error `"file too large: {actual_len}"` when exceeded.
pub fn read_external_file(path: &Path, max_bytes: Option<u64>) -> Result<Vec<u8>, String> {
    let meta =
        std::fs::symlink_metadata(path).map_err(|e| format!("failed to inspect file: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("path is not a plain file".to_string());
    }
    if let Some(limit) = max_bytes {
        if meta.len() > limit {
            return Err(format!("file too large: {}", meta.len()));
        }
    }
    let file = std::fs::File::open(path).map_err(|e| format!("failed to open file: {e}"))?;
    let mut buf = Vec::new();
    match max_bytes {
        Some(limit) => {
            file.take(limit.saturating_add(1))
                .read_to_end(&mut buf)
                .map_err(|e| format!("failed to read file: {e}"))?;
            if buf.len() as u64 > limit {
                return Err(format!(
                    "file too large: {}",
                    meta.len().max(buf.len() as u64)
                ));
            }
        }
        None => {
            file.take(u64::MAX)
                .read_to_end(&mut buf)
                .map_err(|e| format!("failed to read file: {e}"))?;
        }
    }
    Ok(buf)
}

fn ensure_safe_vault_dest(vault_root: &Path, dest: &str) -> Result<(String, PathBuf), String> {
    if dest.is_empty() {
        return Ok((String::new(), vault_root.to_path_buf()));
    }
    let full = validate_rel_path(vault_root, dest)?;
    let norm = dest.trim_matches('/').replace('\\', "/");
    Ok((norm, full))
}

fn copy_file_no_overwrite(src: &Path, dst: &Path) -> Result<bool, String> {
    if dst.exists() || std::fs::symlink_metadata(dst).is_ok() {
        return Ok(false);
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create destination folder: {e}"))?;
    }
    let mut src_f = std::fs::File::open(src).map_err(|e| format!("failed to open source: {e}"))?;
    let mut dst_f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)
        .map_err(|e| format!("failed to create destination: {e}"))?;
    if let Err(e) = std::io::copy(&mut src_f, &mut dst_f) {
        let _ = std::fs::remove_file(dst);
        return Err(format!("failed to copy file: {e}"));
    }
    Ok(true)
}

/// Imports external files or directories into `vault_root/dest` without overwriting existing files.
/// Skips symlinks and already-existing targets.
pub fn import_paths(
    vault_root: &Path,
    dest: &str,
    sources: &[String],
) -> Result<ImportPathsResult, String> {
    let (dest_rel, dest_abs) = ensure_safe_vault_dest(vault_root, dest)?;
    std::fs::create_dir_all(&dest_abs)
        .map_err(|e| format!("failed to prepare import destination: {e}"))?;

    let mut imported = Vec::new();
    let mut skipped = Vec::new();

    for raw_src in sources {
        let src = Path::new(raw_src);
        let meta = match std::fs::symlink_metadata(src) {
            Ok(m) => m,
            Err(e) => return Err(format!("failed to inspect import source: {e}")),
        };
        if meta.file_type().is_symlink() {
            skipped.push(raw_src.clone());
            continue;
        }
        let Some(base_name) = src.file_name().and_then(|s| s.to_str()) else {
            skipped.push(raw_src.clone());
            continue;
        };

        if meta.is_file() {
            let rel = if dest_rel.is_empty() {
                base_name.to_string()
            } else {
                format!("{dest_rel}/{base_name}")
            };
            let target = validate_rel_path(vault_root, &rel)?;
            if copy_file_no_overwrite(src, &target)? {
                imported.push(rel);
            } else {
                skipped.push(rel);
            }
        } else if meta.is_dir() {
            for entry in WalkDir::new(src).follow_links(false) {
                let entry = entry.map_err(|e| format!("failed to walk import folder: {e}"))?;
                let ft = entry.file_type();
                if ft.is_symlink() || ft.is_dir() {
                    continue;
                }
                if !ft.is_file() {
                    continue;
                }
                let sub = entry
                    .path()
                    .strip_prefix(src)
                    .map_err(|_| "invalid import relative path".to_string())?
                    .to_string_lossy()
                    .replace('\\', "/");
                let rel = if dest_rel.is_empty() {
                    format!("{base_name}/{sub}")
                } else {
                    format!("{dest_rel}/{base_name}/{sub}")
                };
                let target = validate_rel_path(vault_root, &rel)?;
                if copy_file_no_overwrite(entry.path(), &target)? {
                    imported.push(rel);
                } else {
                    skipped.push(rel);
                }
            }
        } else {
            skipped.push(raw_src.clone());
        }
    }

    Ok(ImportPathsResult { imported, skipped })
}

/// Exports a vault-relative file or folder to an external absolute destination path.
pub fn export_path(vault_root: &Path, rel: &str, dest: &Path) -> Result<(), String> {
    if !dest.is_absolute() {
        return Err("export destination must be absolute".to_string());
    }
    let src = validate_rel_path(vault_root, rel)?;
    let meta = std::fs::symlink_metadata(&src)
        .map_err(|e| format!("failed to inspect export source: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("refusing to export a symlink".to_string());
    }

    if meta.is_file() {
        let parent = dest
            .parent()
            .ok_or_else(|| "export destination has no parent directory".to_string())?;
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create export directory: {e}"))?;
        let mut sf =
            std::fs::File::open(&src).map_err(|e| format!("failed to open source: {e}"))?;
        let mut df = std::fs::File::create(dest)
            .map_err(|e| format!("failed to create export file: {e}"))?;
        std::io::copy(&mut sf, &mut df).map_err(|e| format!("failed to export file: {e}"))?;
        return Ok(());
    }

    if meta.is_dir() {
        std::fs::create_dir_all(dest)
            .map_err(|e| format!("failed to create export folder: {e}"))?;
        for entry in WalkDir::new(&src).follow_links(false) {
            let entry = entry.map_err(|e| format!("failed to walk export folder: {e}"))?;
            let ft = entry.file_type();
            if ft.is_symlink() {
                continue;
            }
            let sub = entry
                .path()
                .strip_prefix(&src)
                .map_err(|_| "invalid export relative path".to_string())?;
            if sub.as_os_str().is_empty() {
                continue;
            }
            let target = dest.join(sub);
            if ft.is_dir() {
                std::fs::create_dir_all(&target)
                    .map_err(|e| format!("failed to create export subfolder: {e}"))?;
            } else if ft.is_file() {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("failed to create export subfolder: {e}"))?;
                }
                let mut sf = std::fs::File::open(entry.path())
                    .map_err(|e| format!("failed to open source: {e}"))?;
                let mut df = std::fs::File::create(&target)
                    .map_err(|e| format!("failed to create export file: {e}"))?;
                std::io::copy(&mut sf, &mut df)
                    .map_err(|e| format!("failed to export file: {e}"))?;
            }
        }
        return Ok(());
    }

    Err("export source is not a file or folder".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn read_external_file_enforces_exact_too_large_error_and_binary_integrity() {
        let tmp = TempDir::new().unwrap();
        let f = tmp.path().join("bin.dat");
        let payload = vec![0x00, 0x01, 0xff, 0xfe, 0x42];
        std::fs::write(&f, &payload).unwrap();

        assert_eq!(read_external_file(&f, Some(5)).unwrap(), payload);
        assert_eq!(read_external_file(&f, None).unwrap(), payload);
        assert_eq!(
            read_external_file(&f, Some(4)).unwrap_err(),
            "file too large: 5"
        );
    }

    #[test]
    fn import_and_export_preserve_existing_files_and_round_trip() {
        let vault_tmp = TempDir::new().unwrap();
        let ext_tmp = TempDir::new().unwrap();
        let out_tmp = TempDir::new().unwrap();

        let src_file = ext_tmp.path().join("note.md");
        std::fs::write(&src_file, "# Imported\n").unwrap();
        let src_dir = ext_tmp.path().join("sub");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(src_dir.join("a.md"), "alpha").unwrap();

        let res = import_paths(
            vault_tmp.path(),
            "inbox",
            &[
                src_file.to_string_lossy().to_string(),
                src_dir.to_string_lossy().to_string(),
            ],
        )
        .unwrap();
        assert_eq!(res.imported.len(), 2);
        assert!(res.skipped.is_empty());

        // Re-importing skips existing files without overwriting.
        std::fs::write(&src_file, "overwrite attempt").unwrap();
        let res2 = import_paths(
            vault_tmp.path(),
            "inbox",
            &[src_file.to_string_lossy().to_string()],
        )
        .unwrap();
        assert!(res2.imported.is_empty());
        assert_eq!(res2.skipped, vec!["inbox/note.md"]);
        assert_eq!(
            std::fs::read_to_string(vault_tmp.path().join("inbox/note.md")).unwrap(),
            "# Imported\n"
        );

        // Export file and folder.
        let out_file = out_tmp.path().join("exported.md");
        assert!(export_path(vault_tmp.path(), "inbox/note.md", Path::new("rel.md")).is_err());
        export_path(vault_tmp.path(), "inbox/note.md", &out_file).unwrap();
        assert_eq!(std::fs::read_to_string(&out_file).unwrap(), "# Imported\n");

        let out_dir = out_tmp.path().join("exported-sub");
        export_path(vault_tmp.path(), "inbox/sub", &out_dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(out_dir.join("a.md")).unwrap(),
            "alpha"
        );
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_external_read_and_export() {
        let vault_tmp = TempDir::new().unwrap();
        let ext_tmp = TempDir::new().unwrap();
        let secret = ext_tmp.path().join("secret");
        std::fs::write(&secret, b"secret").unwrap();
        let link = ext_tmp.path().join("link");
        std::os::unix::fs::symlink(&secret, &link).unwrap();

        assert!(read_external_file(&link, None).is_err());
        let vlink = vault_tmp.path().join("vlink");
        std::os::unix::fs::symlink(&secret, &vlink).unwrap();
        assert!(export_path(vault_tmp.path(), "vlink", &ext_tmp.path().join("out")).is_err());
    }
}
