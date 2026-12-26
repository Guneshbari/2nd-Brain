//! Stage 6.4 — Vault Lifecycle & Stats (`src/vault_lifecycle.rs`).
//!
//! Implements the 5 Stage 6.4 commands backed by `STAGE-6.4-VAULT-LIFECYCLE-AND-STATS-AUDIT.md`:
//! - `peek_vault_stamp({ path })`
//! - `delete_vault({ path })`
//! - `delete_departed_vault({ path, organizationId })`
//! - `reset_vault_local_copy({ path, expectedEpoch })`
//! - `vault_stats({ liveDocs, todayStartMs, expectedEpoch })`
//!
//! Explicitly preserved unknowns / partial details:
//! - Trash vs permanent delete for `delete_vault` / `delete_departed_vault` is Unknown;
//!   implemented with `folder_safety` guards + symlink rejection + `remove_dir_all`.
//! - Exact preserved-vs-removed file list in `.context/` for `reset_vault_local_copy` is
//!   Partial / Unknown; removes `.context/` while preserving user files.
//! - Exact JSON response schema of `vault_stats` is Unknown (`mat` has 0 callers in JS).

use crate::db::Database;
use crate::folder_safety;
use crate::sync_rules;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VaultStamp {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organization_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_vault_id: Option<String>,
}

fn ensure_safe_non_symlink_dir(path: &Path) -> Result<(), String> {
    folder_safety::validate_delete_target(path)?;
    folder_safety::validate_vault_location(path)?;
    let meta =
        std::fs::symlink_metadata(path).map_err(|e| format!("failed to inspect vault: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("refusing to operate on a symlinked vault folder".to_string());
    }
    if !meta.is_dir() {
        return Err("selected path is not a folder".to_string());
    }
    Ok(())
}

/// Reads `organizationId` and `serverVaultId` from `.context/config.json` without modifying disk.
pub fn peek_vault_stamp(path: &Path) -> Result<Option<VaultStamp>, String> {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Ok(None);
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Ok(None);
    }
    let Some(raw) = sync_rules::get_vault_config(path)? else {
        return Ok(None);
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return Ok(None);
    };
    let organization_id = val
        .get("organizationId")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let server_vault_id = val
        .get("serverVaultId")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    if organization_id.is_none() && server_vault_id.is_none() {
        return Ok(None);
    }
    Ok(Some(VaultStamp {
        organization_id,
        server_vault_id,
    }))
}

/// Isolated destructive folder removal helper.
///
/// UNVERIFIED PARITY: the original binary links `trash-5.2.6` (`freedesktop.rs`)
/// and contains both `"could not move .. to trash: ..."` and `"delete the vault folder"`.
/// Native disassembly has not yet established whether `delete_vault` or
/// `delete_departed_vault` moves folders to OS trash or removes them permanently.
fn remove_vault_dir_unverified(path: &Path) -> Result<(), String> {
    std::fs::remove_dir_all(path).map_err(|e| format!("failed to delete the vault folder: {e}"))
}

/// Isolated local sync-state reset helper.
///
/// UNVERIFIED PARITY: `.rodata` contains `"delete the vault's sync data"` (`0x1bb272b`),
/// and the JS caller immediately runs `applyVaultFolder(..., { create: true })`.
/// The exact preserved-vs-removed file list inside `.context/` is not yet recovered;
/// user files and `.benaiosignore` outside `.context/` are preserved.
fn remove_context_dir_unverified(ctx: &Path) -> Result<(), String> {
    std::fs::remove_dir_all(ctx).map_err(|e| format!("failed to delete the vault's sync data: {e}"))
}

/// Removes a vault folder after verifying it is not `/`, `$HOME`, an ancestor of `$HOME`,
/// or a symlink. See [`remove_vault_dir_unverified`] for the trash-vs-permanent caveat.
pub fn delete_vault(path: &Path) -> Result<(), String> {
    ensure_safe_non_symlink_dir(path)?;
    remove_vault_dir_unverified(path)
}

/// Deletes a departed vault only when its `.context/config.json` stamp matches `organization_id`.
/// Returns `1` when deleted, `0` when missing or unstamped; refuses if stamped with a different org.
///
/// Note: JS callers check `typeof res == "number"`, but whether the original returns a file count
/// or folder count (and trash vs permanent delete) remains unverified.
pub fn delete_departed_vault(path: &Path, organization_id: &str) -> Result<u64, String> {
    if organization_id.trim().is_empty() {
        return Err("organizationId must not be empty".to_string());
    }
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("failed to inspect vault: {e}")),
        Ok(_) => {}
    }
    ensure_safe_non_symlink_dir(path)?;
    let Some(stamp) = peek_vault_stamp(path)? else {
        return Ok(0);
    };
    if stamp.organization_id.as_deref() != Some(organization_id) {
        return Err("vault-mismatch".to_string());
    }
    remove_vault_dir_unverified(path)?;
    Ok(1)
}

/// Removes local `.context/` sync state while leaving user files and `.benaiosignore` intact.
/// See [`remove_context_dir_unverified`] for the unverified deletion-scope caveat.
pub fn reset_vault_local_copy(path: &Path) -> Result<(), String> {
    ensure_safe_non_symlink_dir(path)?;
    let ctx = path.join(sync_rules::CONTEXT_DIR);
    match std::fs::symlink_metadata(&ctx) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(".context directory is a symlink".to_string());
            }
            if !meta.is_dir() {
                return Err(".context is not a directory".to_string());
            }
            remove_context_dir_unverified(&ctx)?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("failed to inspect .context directory: {e}")),
    }
    Ok(())
}

/// Computes basic vault statistics from the live SQLite index.
/// Note: exact original JSON response field names remain Unknown (`mat` has 0 callers in JS).
pub fn vault_stats(
    db: &Database,
    live_docs: Option<u64>,
    today_start_ms: Option<i64>,
) -> Result<Value, String> {
    let conn = db.conn();
    let count = |sql: &str| -> Result<i64, String> {
        conn.query_row(sql, [], |r| r.get::<_, i64>(0))
            .map_err(|e| e.to_string())
    };
    let notes = count("SELECT COUNT(*) FROM notes")?;
    let files = count("SELECT COUNT(*) FROM files")?;
    let links = count("SELECT COUNT(*) FROM links")?;
    let tags = count("SELECT COUNT(DISTINCT tag_id) FROM note_tags")?;
    Ok(json!({
        "notes": notes,
        "files": files,
        "links": links,
        "tags": tags,
        "liveDocs": live_docs,
        "todayStartMs": today_start_ms,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn peek_stamp_and_delete_departed_vault_enforce_org_match() {
        let tmp = TempDir::new().unwrap();
        let vault = tmp.path().join("v1");
        std::fs::create_dir_all(&vault).unwrap();

        assert_eq!(peek_vault_stamp(&vault).unwrap(), None);
        // Unstamped vault is not deleted.
        assert_eq!(delete_departed_vault(&vault, "org-1").unwrap(), 0);
        assert!(vault.is_dir());

        sync_rules::set_vault_config(
            &vault,
            r#"{"organizationId":"org-1","serverVaultId":"sv-9"}"#,
        )
        .unwrap();
        assert_eq!(
            peek_vault_stamp(&vault).unwrap(),
            Some(VaultStamp {
                organization_id: Some("org-1".to_string()),
                server_vault_id: Some("sv-9".to_string()),
            })
        );

        // Wrong organization is refused with vault-mismatch.
        assert_eq!(
            delete_departed_vault(&vault, "org-2").unwrap_err(),
            "vault-mismatch"
        );
        assert!(vault.is_dir());

        // Matching organization deletes the vault and returns 1.
        assert_eq!(delete_departed_vault(&vault, "org-1").unwrap(), 1);
        assert!(!vault.exists());
    }

    #[test]
    fn reset_local_copy_preserves_user_notes_and_delete_vault_guards_root() {
        let tmp = TempDir::new().unwrap();
        let vault = tmp.path().join("v2");
        std::fs::create_dir_all(&vault).unwrap();
        std::fs::write(vault.join("hello.md"), "# Hi\n").unwrap();
        std::fs::write(vault.join(".benaiosignore"), "*.log\n").unwrap();
        sync_rules::set_vault_config(&vault, r#"{"organizationId":"org-x"}"#).unwrap();

        reset_vault_local_copy(&vault).unwrap();
        assert!(!vault.join(".context").exists());
        assert_eq!(
            std::fs::read_to_string(vault.join("hello.md")).unwrap(),
            "# Hi\n"
        );
        assert_eq!(
            std::fs::read_to_string(vault.join(".benaiosignore")).unwrap(),
            "*.log\n"
        );

        assert_eq!(
            delete_vault(Path::new("/")).unwrap_err(),
            folder_safety::ROOT_DELETE_ERROR
        );
        if let Some(home) = std::env::var_os("HOME") {
            assert!(delete_vault(Path::new(&home)).is_err());
        }
        assert!(delete_departed_vault(&vault, "").is_err());
        assert_eq!(
            delete_departed_vault(&tmp.path().join("missing"), "org-x").unwrap(),
            0
        );
        delete_vault(&vault).unwrap();
        assert!(!vault.exists());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinked_vault_targets() {
        let tmp = TempDir::new().unwrap();
        let target = TempDir::new().unwrap();
        let link = tmp.path().join("sym-vault");
        std::os::unix::fs::symlink(target.path(), &link).unwrap();

        assert_eq!(peek_vault_stamp(&link).unwrap(), None);
        assert!(delete_vault(&link).is_err());
        assert!(delete_departed_vault(&link, "org-1").is_err());
        assert!(reset_vault_local_copy(&link).is_err());
        assert!(target.path().is_dir());
    }

    #[test]
    fn vault_stats_returns_counts_from_sqlite_index() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_path(&tmp.path().join("test.db")).unwrap();
        let stats = vault_stats(&db, Some(2), Some(1_700_000_000_000)).unwrap();
        assert_eq!(stats["notes"], 0);
        assert_eq!(stats["files"], 0);
        assert_eq!(stats["links"], 0);
        assert_eq!(stats["tags"], 0);
        assert_eq!(stats["liveDocs"], 2);
        assert_eq!(stats["todayStartMs"], 1_700_000_000_000i64);
    }
}
