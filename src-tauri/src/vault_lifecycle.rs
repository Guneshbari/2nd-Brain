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
//! - `delete_vault` (Stage 8.2.3) moves the vault folder to OS Trash via `trash =5.2.6`
//!   with 3 attempts and 300 ms backoff, returning the exact 108-byte error on failure
//!   and never falling back to `remove_dir_all`.
//!   Note: matching `3 × 300 ms` across `src/commands.rs:675` and `src/commands.rs:755`
//!   remains high-confidence CFG evidence (indirect `spawn_blocking` vtable pointer was
//!   not statically dereferenced in Stage 8.2.2).
//! - Trash vs permanent delete & unsynced-item retention for `delete_departed_vault`
//!   remain Unknown; `remove_vault_dir_unverified()` is still isolated for that path.
//! - Exact preserved-vs-removed file list in `.context/` for `reset_vault_local_copy` is
//!   Partial / Unknown; removes `.context/` while preserving user files.
//! - Exact JSON response schema of `vault_stats` is partially recovered in Stage 8.2.2;
//!   implementation remains on hold pending `activity.weeks[]`/`days[]` and metric queries.

use crate::db::Database;
use crate::folder_safety;
use crate::sync_rules;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// Recovered retry count for OS Trash moves (`src/commands.rs:675`, `0x26f4a8d`).
pub const TRASH_MAX_ATTEMPTS: usize = 3;

/// Recovered constant backoff between OS Trash attempts (`src/commands.rs:675`, `0x26f52c0`).
pub const TRASH_RETRY_BACKOFF: Duration = Duration::from_millis(300);

/// Exact 108-byte user-facing failure message (`src/commands.rs:675` & `:755`, `.rodata 0x151bf4`).
pub const TRASH_MOVE_ERROR: &str = "Couldn't move the folder to the Trash. Close any Finder dialog and try again, or delete the folder yourself.";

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

/// Moves a vault folder to the OS Trash with retry and no permanent-deletion fallback.
fn move_vault_to_trash_with_retry<F>(
    path: &Path,
    max_attempts: usize,
    backoff: Duration,
    mut mover: F,
) -> Result<(), String>
where
    F: FnMut(&Path) -> Result<(), String>,
{
    let mut last_err = String::new();
    for attempt in 1..=max_attempts {
        match mover(path) {
            Ok(()) => return Ok(()),
            Err(err) => {
                eprintln!("move to trash failed (attempt {attempt}/{max_attempts}): {err}");
                last_err = err;
                if attempt < max_attempts && !backoff.is_zero() {
                    std::thread::sleep(backoff);
                }
            }
        }
    }
    eprintln!("could not move {} to trash: {last_err}", path.display());
    Err(TRASH_MOVE_ERROR.to_string())
}

/// Validates and moves a vault folder to the OS Trash using an injectable mover.
/// Never falls back to permanent deletion.
#[cfg(test)]
fn delete_vault_with_mover<F>(path: &Path, mover: F) -> Result<(), String>
where
    F: FnMut(&Path) -> Result<(), String>,
{
    ensure_safe_non_symlink_dir(path)?;
    move_vault_to_trash_with_retry(path, TRASH_MAX_ATTEMPTS, TRASH_RETRY_BACKOFF, mover)
}

/// Moves a vault folder to the OS Trash after verifying it is not `/`, `$HOME`, an ancestor
/// of `$HOME`, or a symlink. Retries 3 times with 300 ms backoff and never falls back to
/// permanent deletion.
pub fn delete_vault(path: &Path) -> Result<(), String> {
    ensure_safe_non_symlink_dir(path)?;
    move_vault_to_trash_with_retry(path, TRASH_MAX_ATTEMPTS, TRASH_RETRY_BACKOFF, |p| {
        trash::delete(p).map_err(|e| e.to_string())
    })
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
        let not_a_dir = vault.join("hello.md");
        assert_eq!(
            delete_vault(&not_a_dir).unwrap_err(),
            "selected path is not a folder"
        );
        assert!(delete_departed_vault(&vault, "").is_err());
        assert_eq!(
            delete_departed_vault(&tmp.path().join("missing"), "org-x").unwrap(),
            0
        );
        // Verify delete_vault_with_mover succeeds cleanly without permanent fallback.
        let mut called = 0usize;
        delete_vault_with_mover(&vault, |p| {
            called += 1;
            std::fs::remove_dir_all(p).map_err(|e| e.to_string())
        })
        .unwrap();
        assert_eq!(called, 1);
        assert!(!vault.exists());
    }

    #[test]
    fn delete_vault_retries_three_times_and_preserves_target_on_failure() {
        let tmp = TempDir::new().unwrap();
        let vault = tmp.path().join("v-retry");
        std::fs::create_dir_all(&vault).unwrap();
        let marker = vault.join("keep.md");
        std::fs::write(&marker, "# Keep me\n").unwrap();

        // Fails twice, succeeds on the 3rd attempt.
        let mut attempts = 0usize;
        delete_vault_with_mover(&vault, |_| {
            attempts += 1;
            if attempts < TRASH_MAX_ATTEMPTS {
                Err(format!("transient failure {attempts}"))
            } else {
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(attempts, 3);
        assert!(marker.exists());

        // Fails all 3 attempts: returns exact recovered 108-byte error and preserves target.
        let mut fail_attempts = 0usize;
        let err = delete_vault_with_mover(&vault, |_| {
            fail_attempts += 1;
            Err("trash daemon unavailable".to_string())
        })
        .unwrap_err();
        assert_eq!(fail_attempts, 3);
        assert_eq!(err.len(), 108);
        assert_eq!(err, TRASH_MOVE_ERROR);
        assert!(vault.is_dir());
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "# Keep me\n");
    }

    #[test]
    fn trash_retry_constants_match_recovered_evidence() {
        assert_eq!(TRASH_MAX_ATTEMPTS, 3);
        assert_eq!(TRASH_RETRY_BACKOFF, Duration::from_millis(300));
        assert_eq!(TRASH_MOVE_ERROR.len(), 108);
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
