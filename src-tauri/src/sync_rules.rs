//! Stage 6.3 — Vault Config, Types, Sync Rules & `.benaiosignore` (`src/sync_rules.rs`).
//!
//! Recovered paths & contracts (`index-DmslMJJJ.js` & `.rodata`):
//! - `.context/config.json` (`0x152856`): raw UTF-8 `Option<String>` via `get_vault_config` / `set_vault_config`
//! - `.context/types.json` (`0x1528d0`): raw UTF-8 `Option<String>` via `get_vault_types` / `set_vault_types`
//! - `.context/sync-rules.json` (`0x1bb03a8`): JSON `Option<Value>` via `get_sync_rules` / `set_sync_rules`
//! - `.benaiosignore` (`0x147385`, `0x1bb03a8`–`0x1bb03c2`): raw UTF-8 `Option<String>` via
//!   `read_rules_file` / `write_rules_file`
//!   - Exact errors: `".benaiosignore is too long"`, `".benaiosignore is not a plain file"`
//!   - Size limit: `64 * 1024` bytes (verified in JS `tve = 64 * 1024`; strong inference for Rust backend cap).
//!
//! No content normalization or reformatting is performed on config, types, or `.benaiosignore`.
//! Writes use `create_new(true)` sibling temp files, `sync_all()`, and `rename()` with cleanup on
//! failure. Atomic replacement via `std::fs::rename` is guaranteed on **Unix** only (cross-platform
//! Windows replace semantics are not established).
//!
//! Security & concurrency qualifications (Stage 6.3.1):
//! - `open_plain_file_read` uses `O_NOFOLLOW` on Linux (`x86_64` / `aarch64`) and verifies
//!   `file.metadata().is_file()` on the opened descriptor.
//! - `read_rules_file` bounds reads with `File::take(RULES_FILE_MAX_BYTES + 1)` and validates UTF-8.
//! - Without a descriptor-relative `openat`/`renameat` crate, a residual TOCTOU window remains
//!   between `.context/` validation, temp-file creation, and final `rename()` under concurrent
//!   external filesystem modification.
//! - Command handlers validate `expectedEpoch` under `AppState`'s mutex and release the lock before
//!   filesystem I/O (matching Stage 1–5 `commands.rs` conventions), so an in-flight call may finish
//!   against the previously open vault if a vault switch races with it.

use serde_json::Value;
use std::io::{Read, Write};
use std::path::Path;
use uuid::Uuid;

pub const CONTEXT_DIR: &str = ".context";
pub const CONFIG_FILE: &str = "config.json";
pub const TYPES_FILE: &str = "types.json";
pub const SYNC_RULES_FILE: &str = "sync-rules.json";
pub const RULES_FILE: &str = ".benaiosignore";
/// Verified from `index-DmslMJJJ.js` (`const tve = 64 * 1024`). Strong inference for Rust backend cap.
pub const RULES_FILE_MAX_BYTES: usize = 64 * 1024;

pub const MSG_RULES_TOO_LONG: &str = ".benaiosignore is too long";
pub const MSG_RULES_NOT_PLAIN_FILE: &str = ".benaiosignore is not a plain file";

fn ensure_context_dir(
    vault_root: &Path,
    create_if_missing: bool,
) -> Result<Option<std::path::PathBuf>, String> {
    let dir = vault_root.join(CONTEXT_DIR);
    match std::fs::symlink_metadata(&dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(".context directory is a symlink".to_string());
            }
            if !meta.is_dir() {
                return Err(".context is not a directory".to_string());
            }
            Ok(Some(dir))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if create_if_missing {
                std::fs::create_dir(&dir)
                    .map_err(|err| format!("failed to create .context directory: {err}"))?;
                let meta = std::fs::symlink_metadata(&dir)
                    .map_err(|err| format!("failed to inspect .context directory: {err}"))?;
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    return Err(".context directory is a symlink".to_string());
                }
                Ok(Some(dir))
            } else {
                Ok(None)
            }
        }
        Err(e) => Err(format!("failed to inspect .context directory: {e}")),
    }
}

fn check_plain_file_if_exists(path: &Path, not_plain_msg: &str) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(not_plain_msg.to_string());
            }
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("failed to inspect {}: {e}", path.display())),
    }
}

fn open_plain_file_read(path: &Path, not_plain_msg: &str) -> Result<std::fs::File, String> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    // Verified against libc-0.2.192:
    // - linux/gnu/b64/x86_64/mod.rs:448  -> O_NOFOLLOW = 0x20000 (0o400_000)
    // - linux/gnu/b64/aarch64/mod.rs:359 -> O_NOFOLLOW = 0x8000  (0o100_000)
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(0x20000); // O_NOFOLLOW on Linux x86_64
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(0x8000); // O_NOFOLLOW on Linux aarch64
    }
    let file = opts.open(path).map_err(|e| {
        #[cfg(target_os = "linux")]
        if e.raw_os_error() == Some(40) {
            // ELOOP on Linux (asm-generic/errno.h)
            return not_plain_msg.to_string();
        }
        format!("failed to open {}: {e}", path.display())
    })?;
    let meta = file
        .metadata()
        .map_err(|e| format!("failed to inspect {}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(not_plain_msg.to_string());
    }
    Ok(file)
}

fn atomic_write_plain_file(path: &Path, bytes: &[u8], not_plain_msg: &str) -> Result<(), String> {
    let _ = check_plain_file_if_exists(path, not_plain_msg)?;
    let parent = path
        .parent()
        .ok_or_else(|| "target has no parent directory".to_string())?;
    let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    let tmp = parent.join(format!(".{file_name}.tmp-{}", Uuid::new_v4().simple()));

    let write_res = (|| -> Result<(), String> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| format!("failed to create temp file: {e}"))?;
        f.write_all(bytes)
            .map_err(|e| format!("failed to write temp file: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("failed to sync temp file: {e}"))?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("failed to replace {}: {e}", path.display()));
    }
    Ok(())
}

fn read_context_text(vault_root: &Path, file_name: &str) -> Result<Option<String>, String> {
    let Some(dir) = ensure_context_dir(vault_root, false)? else {
        return Ok(None);
    };
    let path = dir.join(file_name);
    let msg = format!("{CONTEXT_DIR}/{file_name} is not a plain file");
    if !check_plain_file_if_exists(&path, &msg)? {
        return Ok(None);
    }
    let mut file = open_plain_file_read(&path, &msg)?;
    let mut text = String::new();
    file.read_to_string(&mut text)
        .map_err(|e| format!("failed to read {CONTEXT_DIR}/{file_name}: {e}"))?;
    Ok(Some(text))
}

fn write_context_text(vault_root: &Path, file_name: &str, content: &str) -> Result<(), String> {
    let dir = ensure_context_dir(vault_root, true)?
        .ok_or_else(|| "failed to prepare .context directory".to_string())?;
    let path = dir.join(file_name);
    let msg = format!("{CONTEXT_DIR}/{file_name} is not a plain file");
    atomic_write_plain_file(&path, content.as_bytes(), &msg)
}

pub fn get_vault_config(vault_root: &Path) -> Result<Option<String>, String> {
    read_context_text(vault_root, CONFIG_FILE)
}

pub fn set_vault_config(vault_root: &Path, content: &str) -> Result<(), String> {
    write_context_text(vault_root, CONFIG_FILE, content)
}

pub fn get_vault_types(vault_root: &Path) -> Result<Option<String>, String> {
    read_context_text(vault_root, TYPES_FILE)
}

pub fn set_vault_types(vault_root: &Path, content: &str) -> Result<(), String> {
    write_context_text(vault_root, TYPES_FILE, content)
}

pub fn get_sync_rules(vault_root: &Path) -> Result<Option<Value>, String> {
    let Some(text) = read_context_text(vault_root, SYNC_RULES_FILE)? else {
        return Ok(None);
    };
    let val: Value = serde_json::from_str(&text)
        .map_err(|e| format!("failed to parse {CONTEXT_DIR}/{SYNC_RULES_FILE}: {e}"))?;
    Ok(Some(val))
}

pub fn set_sync_rules(vault_root: &Path, doc: &Value) -> Result<(), String> {
    let json = serde_json::to_string_pretty(doc)
        .map_err(|e| format!("failed to serialize {CONTEXT_DIR}/{SYNC_RULES_FILE}: {e}"))?;
    write_context_text(vault_root, SYNC_RULES_FILE, &json)
}

pub fn read_rules_file(vault_root: &Path) -> Result<Option<String>, String> {
    let path = vault_root.join(RULES_FILE);
    if !check_plain_file_if_exists(&path, MSG_RULES_NOT_PLAIN_FILE)? {
        return Ok(None);
    }
    let file = open_plain_file_read(&path, MSG_RULES_NOT_PLAIN_FILE)?;
    let mut bytes = Vec::new();
    file.take((RULES_FILE_MAX_BYTES as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| format!("failed to read {RULES_FILE}: {e}"))?;
    if bytes.len() > RULES_FILE_MAX_BYTES {
        return Err(MSG_RULES_TOO_LONG.to_string());
    }
    let text = String::from_utf8(bytes).map_err(|e| format!("failed to read {RULES_FILE}: {e}"))?;
    Ok(Some(text))
}

pub fn write_rules_file(vault_root: &Path, text: &str) -> Result<(), String> {
    if text.len() > RULES_FILE_MAX_BYTES {
        return Err(MSG_RULES_TOO_LONG.to_string());
    }
    let path = vault_root.join(RULES_FILE);
    atomic_write_plain_file(&path, text.as_bytes(), MSG_RULES_NOT_PLAIN_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    #[test]
    fn config_types_and_sync_rules_round_trip_verbatim() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();

        assert_eq!(get_vault_config(root).unwrap(), None);
        assert_eq!(get_vault_types(root).unwrap(), None);
        assert_eq!(get_sync_rules(root).unwrap(), None);

        // Exact formatting/whitespace is preserved verbatim (no rewriting).
        let raw_cfg = "{  \"serverVaultId\": \"v-1\" }\n";
        set_vault_config(root, raw_cfg).unwrap();
        assert_eq!(get_vault_config(root).unwrap().as_deref(), Some(raw_cfg));

        let raw_types = "{\"version\":1,\"types\":{\"status\":\"select\"}}\n";
        set_vault_types(root, raw_types).unwrap();
        assert_eq!(get_vault_types(root).unwrap().as_deref(), Some(raw_types));

        let rules = json!({ "version": 2, "patterns": "*.log\n", "types": { "code": true }, "folders": {} });
        set_sync_rules(root, &rules).unwrap();
        assert_eq!(get_sync_rules(root).unwrap(), Some(rules));

        // Malformed sync-rules.json surfaces a parse error.
        std::fs::write(root.join(".context/sync-rules.json"), "{not json").unwrap();
        assert!(get_sync_rules(root).is_err());
    }

    #[test]
    fn rules_file_enforces_size_cap_and_missing_behaviour() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();

        assert_eq!(read_rules_file(root).unwrap(), None);

        let exact = "a".repeat(RULES_FILE_MAX_BYTES);
        write_rules_file(root, &exact).unwrap();
        assert_eq!(
            read_rules_file(root).unwrap().unwrap().len(),
            RULES_FILE_MAX_BYTES
        );

        let over = "a".repeat(RULES_FILE_MAX_BYTES + 1);
        assert_eq!(
            write_rules_file(root, &over).unwrap_err(),
            MSG_RULES_TOO_LONG
        );
        // Existing file remains intact after rejected oversized write.
        assert_eq!(
            read_rules_file(root).unwrap().unwrap().len(),
            RULES_FILE_MAX_BYTES
        );

        std::fs::write(root.join(RULES_FILE), &over).unwrap();
        assert_eq!(read_rules_file(root).unwrap_err(), MSG_RULES_TOO_LONG);

        // Overwrite existing file cleanly with no leftover temp files.
        write_rules_file(root, "dist/\n").unwrap();
        assert_eq!(read_rules_file(root).unwrap().as_deref(), Some("dist/\n"));
        let leftovers: Vec<_> = std::fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());

        // Invalid UTF-8 surfaces a read error.
        std::fs::write(root.join(RULES_FILE), [0xff, 0xfe]).unwrap();
        assert!(read_rules_file(root).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_and_non_plain_files() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let outside = TempDir::new().unwrap();
        std::fs::write(outside.path().join("secret"), "nope").unwrap();

        // Symlinked .benaiosignore is rejected directly by open_plain_file_read (O_NOFOLLOW/ELOOP)
        // on Linux x86_64/aarch64 as well as by read_rules_file / write_rules_file on all Unix.
        std::os::unix::fs::symlink(outside.path().join("secret"), root.join(RULES_FILE)).unwrap();
        #[cfg(all(
            target_os = "linux",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        assert_eq!(
            open_plain_file_read(&root.join(RULES_FILE), MSG_RULES_NOT_PLAIN_FILE).unwrap_err(),
            MSG_RULES_NOT_PLAIN_FILE
        );
        assert_eq!(read_rules_file(root).unwrap_err(), MSG_RULES_NOT_PLAIN_FILE);
        assert_eq!(
            write_rules_file(root, "ok\n").unwrap_err(),
            MSG_RULES_NOT_PLAIN_FILE
        );
        std::fs::remove_file(root.join(RULES_FILE)).unwrap();

        // Directory named .benaiosignore is rejected as not a plain file.
        std::fs::create_dir(root.join(RULES_FILE)).unwrap();
        assert_eq!(read_rules_file(root).unwrap_err(), MSG_RULES_NOT_PLAIN_FILE);
        assert_eq!(
            write_rules_file(root, "ok\n").unwrap_err(),
            MSG_RULES_NOT_PLAIN_FILE
        );

        // Symlinked .context directory is rejected.
        std::os::unix::fs::symlink(outside.path(), root.join(CONTEXT_DIR)).unwrap();
        assert!(get_vault_config(root).is_err());
        assert!(set_vault_config(root, "{}").is_err());
        assert!(get_vault_types(root).is_err());
        assert!(set_sync_rules(root, &json!({})).is_err());
    }
}
