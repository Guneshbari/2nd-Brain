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
//! - `vault_stats` (Stage 8.3) implements the recovered nested JSON schema, SQL queries,
//!   and `activity` bucket calculations from Stages 8.2.1–8.2.5. Four unresolved unknowns
//!   remain isolated in provisional helpers (`PROVISIONAL_TOP_N`, `is_attachment_file_provisional`,
//!   `is_orphan_doc_provisional`, `compute_index_bytes_provisional`).

use crate::db::Database;
use crate::folder_safety;
use crate::sync_rules;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

/// Recovered activity constants from Stage 8.2.5 (`0x26c44b8..0x26c49c2`).
pub const MS_PER_DAY: i64 = 86_400_000;
pub const MS_PER_WEEK: i64 = 604_800_000;
pub const MS_PER_30_DAYS: i64 = 2_592_000_000;
pub const ACTIVITY_WEEKS_LEN: usize = 12;
pub const ACTIVITY_DAYS_LEN: usize = 371;
pub const ACTIVITY_DAYS_WINDOW_MS: i64 = (ACTIVITY_DAYS_LEN as i64) * MS_PER_DAY;

/// Provisional top-N truncation limit (UNKNOWN in native evidence; isolated helper).
const PROVISIONAL_TOP_N: usize = 10;

/// Provisional attachment vs `otherFiles` classification (UNKNOWN in native evidence; isolated helper).
fn is_attachment_file_provisional(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "svg"
            | "bmp"
            | "ico"
            | "pdf"
            | "mp3"
            | "wav"
            | "m4a"
            | "ogg"
            | "flac"
            | "mp4"
            | "webm"
            | "mov"
            | "docx"
            | "xlsx"
            | "pptx"
            | "csv"
            | "tsv"
            | "zip"
    )
}

/// Provisional empty/missing `liveDocs` orphan check (UNKNOWN in native evidence; isolated helper).
/// When `live_docs` is `None` or empty, returns `false` so missing caller state does not flag
/// every CRDT doc as orphaned.
fn is_orphan_doc_provisional(doc_id: &str, live_set: Option<&HashSet<&str>>) -> bool {
    match live_set {
        None => false,
        Some(set) if set.is_empty() => false,
        Some(set) => !set.contains(doc_id),
    }
}

/// Provisional `index.bytes` calculation (UNKNOWN in native evidence: disk DB size vs `files_fts`).
fn compute_index_bytes_provisional(db: &Database) -> Result<u64, String> {
    match std::fs::metadata(db.path()) {
        Ok(meta) => Ok(meta.len()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(format!("failed to stat sqlite index: {e}")),
    }
}

#[derive(Debug, Clone)]
struct FileEntry {
    path: String,
    bytes: u64,
    mtime: i64,
}

#[derive(Debug, Clone)]
struct HistoryEntry {
    doc_id: String,
    path: Option<String>,
    updates: u64,
    bytes: u64,
}

/// Provisional sort & top-N truncation for `largestNotes` / `largestFiles` (UNKNOWN in native evidence).
fn truncate_top_files_provisional(mut entries: Vec<FileEntry>) -> Vec<Value> {
    entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    entries.truncate(PROVISIONAL_TOP_N);
    entries
        .into_iter()
        .map(|e| {
            json!({
                "path": e.path,
                "bytes": e.bytes,
                "mtime": e.mtime,
            })
        })
        .collect()
}

/// Provisional sort & top-N truncation for `heaviestHistory` (UNKNOWN in native evidence).
fn truncate_top_history_provisional(mut entries: Vec<HistoryEntry>) -> Vec<Value> {
    entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.doc_id.cmp(&b.doc_id)));
    entries.truncate(PROVISIONAL_TOP_N);
    entries
        .into_iter()
        .map(|e| {
            json!({
                "docId": e.doc_id,
                "path": e.path,
                "updates": e.updates,
                "bytes": e.bytes,
            })
        })
        .collect()
}

fn system_time_ms(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_millis()).unwrap_or(i64::MAX),
    }
}

/// Records one note's modification timestamp into the recovered `activity` counters and buckets.
/// Matches Stage 8.2.5 instruction-level evidence (`0x26c44b8..0x26c49c2`).
fn record_activity(
    mtime_ms: i64,
    now_ms: i64,
    today_start_ms: Option<i64>,
    modified_last_7d: &mut u64,
    modified_last_30d: &mut u64,
    weeks: &mut [u64; ACTIVITY_WEEKS_LEN],
    days: &mut [u64; ACTIVITY_DAYS_LEN],
) {
    let age_ms = now_ms.saturating_sub(mtime_ms);
    if age_ms < MS_PER_WEEK {
        *modified_last_7d += 1;
    }
    if age_ms < MS_PER_30_DAYS {
        *modified_last_30d += 1;
    }

    let weeks_ago = age_ms.max(0) / MS_PER_WEEK;
    if (weeks_ago as usize) < ACTIVITY_WEEKS_LEN {
        weeks[ACTIVITY_WEEKS_LEN - 1 - weeks_ago as usize] += 1;
    }

    match today_start_ms {
        Some(t) => {
            if mtime_ms >= t {
                days[ACTIVITY_DAYS_LEN - 1] += 1;
            } else {
                let delta = t.saturating_sub(mtime_ms);
                if delta < ACTIVITY_DAYS_WINDOW_MS {
                    let days_ago = delta / MS_PER_DAY;
                    let idx = (ACTIVITY_DAYS_LEN as i64 - 1) - days_ago;
                    if (0..ACTIVITY_DAYS_LEN as i64).contains(&idx) {
                        days[idx as usize] += 1;
                    }
                }
            }
        }
        None => {
            let days_ago = age_ms.max(0) / MS_PER_DAY;
            if (days_ago as usize) < ACTIVITY_DAYS_LEN {
                days[ACTIVITY_DAYS_LEN - 1 - days_ago as usize] += 1;
            }
        }
    }
}

/// Computes vault statistics using the recovered Stage 8.2.1–8.2.5 nested schema and SQL.
/// Four unresolved behaviors remain isolated in provisional helpers documented in
/// `STAGE-8.3-VAULT-STATS-IMPLEMENTATION-REPORT.md`.
pub fn vault_stats(
    db: &Database,
    vault_root: &Path,
    live_docs: Option<&[String]>,
    today_start_ms: Option<i64>,
) -> Result<Value, String> {
    vault_stats_at(
        db,
        vault_root,
        live_docs,
        today_start_ms,
        system_time_ms(SystemTime::now()),
    )
}

fn vault_stats_at(
    db: &Database,
    vault_root: &Path,
    live_docs: Option<&[String]>,
    today_start_ms: Option<i64>,
    now_ms: i64,
) -> Result<Value, String> {
    let conn = db.conn();

    // 1. Links & brokenLinks (recovered SQL `.rodata 0x1ba9b08`).
    let (links, broken_links): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(dst_note_id), COUNT(*) - COUNT(dst_note_id) FROM links",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| format!("failed to query link stats: {e}"))?;

    // 2. Tags count.
    let tags: i64 = conn
        .query_row("SELECT COUNT(DISTINCT tag_id) FROM note_tags", [], |r| {
            r.get(0)
        })
        .map_err(|e| format!("failed to query tag stats: {e}"))?;

    // 3. Index stats (recovered SQL `.rodata 0x1bab58d` & `0x1bab595`).
    let index_files: i64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .map_err(|e| format!("failed to query file count: {e}"))?;
    let extracted_text_bytes: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(length(CAST(body AS BLOB))), 0) FROM file_text",
            [],
            |r| r.get(0),
        )
        .map_err(|e| format!("failed to query extracted text bytes: {e}"))?;
    let index_bytes = compute_index_bytes_provisional(db)?;

    // 4. Note id -> path lookup for heaviestHistory.
    let mut note_paths: HashMap<String, String> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, path FROM notes")
            .map_err(|e| format!("failed to prepare notes lookup: {e}"))?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| format!("failed to query notes lookup: {e}"))?;
        for row in rows {
            let (id, path) = row.map_err(|e| format!("failed to read notes row: {e}"))?;
            note_paths.insert(id, path);
        }
    }

    // 5. History aggregation (recovered UNION ALL SQL `.rodata 0x1bab337`).
    let live_set: Option<HashSet<&str>> = live_docs.map(|s| s.iter().map(String::as_str).collect());
    let mut history_docs: u64 = 0;
    let mut history_updates: u64 = 0;
    let mut history_bytes: u64 = 0;
    let mut orphan_docs: u64 = 0;
    let mut orphan_bytes: u64 = 0;
    let mut history_entries: Vec<HistoryEntry> = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                r#"SELECT doc_id, SUM(updates) AS updates, SUM(bytes) AS bytes FROM (
                     SELECT doc_id,
                            COUNT(*) AS updates,
                            COALESCE(SUM(LENGTH("update")), 0) AS bytes
                       FROM yjs_updates
                      WHERE doc_id IS NOT NULL
                      GROUP BY doc_id
                     UNION ALL
                     SELECT doc_id, 0 AS updates, LENGTH(snapshot) AS bytes
                       FROM yjs_snapshot
                      WHERE doc_id IS NOT NULL AND snapshot IS NOT NULL
                 )
                 GROUP BY doc_id"#,
            )
            .map_err(|e| format!("failed to prepare history stats: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| format!("failed to query history stats: {e}"))?;
        for row in rows {
            let (doc_id, updates_i64, bytes_i64) =
                row.map_err(|e| format!("failed to read history row: {e}"))?;
            let updates = u64::try_from(updates_i64.max(0)).unwrap_or(0);
            let bytes = u64::try_from(bytes_i64.max(0)).unwrap_or(0);
            history_docs += 1;
            history_updates += updates;
            history_bytes += bytes;
            if is_orphan_doc_provisional(&doc_id, live_set.as_ref()) {
                orphan_docs += 1;
                orphan_bytes += bytes;
            }
            history_entries.push(HistoryEntry {
                path: note_paths.get(&doc_id).cloned(),
                doc_id,
                updates,
                bytes,
            });
        }
    }

    // 6. Filesystem walk for notes, attachments, otherFiles, largestNotes, largestFiles, activity.
    // Excludes `.context` and symlinks; uses UTF-8 byte length on disk (`meta.len()`).
    let mut notes_count: u64 = 0;
    let mut notes_bytes: u64 = 0;
    let mut notes_empty: u64 = 0;
    let mut notes_folders: u64 = 0;
    let mut att_count: u64 = 0;
    let mut att_bytes: u64 = 0;
    let mut other_count: u64 = 0;
    let mut other_bytes: u64 = 0;
    let mut note_entries: Vec<FileEntry> = Vec::new();
    let mut file_entries: Vec<FileEntry> = Vec::new();
    let mut modified_last_7d: u64 = 0;
    let mut modified_last_30d: u64 = 0;
    let mut weeks = [0u64; ACTIVITY_WEEKS_LEN];
    let mut days = [0u64; ACTIVITY_DAYS_LEN];

    if vault_root.is_dir() {
        let walker = walkdir::WalkDir::new(vault_root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| e.file_name().to_string_lossy() != sync_rules::CONTEXT_DIR);
        for entry in walker {
            let entry = entry.map_err(|e| format!("failed to walk vault: {e}"))?;
            if entry.depth() == 0 {
                continue;
            }
            let ft = entry.file_type();
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                notes_folders += 1;
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let meta = entry
                .metadata()
                .map_err(|e| format!("failed to stat {}: {e}", entry.path().display()))?;
            let bytes = meta.len();
            let mtime = meta.modified().map(system_time_ms).unwrap_or(0);
            let rel = entry
                .path()
                .strip_prefix(vault_root)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            let ext = entry
                .path()
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("");

            if ext.eq_ignore_ascii_case("md") {
                notes_count += 1;
                notes_bytes += bytes;
                if bytes == 0 {
                    notes_empty += 1;
                }
                record_activity(
                    mtime,
                    now_ms,
                    today_start_ms,
                    &mut modified_last_7d,
                    &mut modified_last_30d,
                    &mut weeks,
                    &mut days,
                );
                note_entries.push(FileEntry {
                    path: rel,
                    bytes,
                    mtime,
                });
            } else {
                if is_attachment_file_provisional(ext) {
                    att_count += 1;
                    att_bytes += bytes;
                } else {
                    other_count += 1;
                    other_bytes += bytes;
                }
                file_entries.push(FileEntry {
                    path: rel,
                    bytes,
                    mtime,
                });
            }
        }
    }

    Ok(json!({
        "computedAt": now_ms,
        "notes": {
            "count": notes_count,
            "bytes": notes_bytes,
            "empty": notes_empty,
            "folders": notes_folders,
        },
        "attachments": {
            "count": att_count,
            "bytes": att_bytes,
        },
        "otherFiles": {
            "count": other_count,
            "bytes": other_bytes,
        },
        "tags": u64::try_from(tags.max(0)).unwrap_or(0),
        "links": u64::try_from(links.max(0)).unwrap_or(0),
        "brokenLinks": u64::try_from(broken_links.max(0)).unwrap_or(0),
        "index": {
            "bytes": index_bytes,
            "files": u64::try_from(index_files.max(0)).unwrap_or(0),
            "extractedTextBytes": u64::try_from(extracted_text_bytes.max(0)).unwrap_or(0),
        },
        "history": {
            "docs": history_docs,
            "updates": history_updates,
            "bytes": history_bytes,
            "orphanDocs": orphan_docs,
            "orphanBytes": orphan_bytes,
        },
        "largestNotes": truncate_top_files_provisional(note_entries),
        "largestFiles": truncate_top_files_provisional(file_entries),
        "heaviestHistory": truncate_top_history_provisional(history_entries),
        "activity": {
            "modifiedLast7d": modified_last_7d,
            "modifiedLast30d": modified_last_30d,
            "weeks": weeks.to_vec(),
            "days": days.to_vec(),
        },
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
    fn vault_stats_empty_vault_has_exact_recovered_schema() {
        let tmp = TempDir::new().unwrap();
        let vault = tmp.path().join("empty");
        std::fs::create_dir_all(&vault).unwrap();
        let db = Database::open_vault(&vault).unwrap();
        let now_ms = 1_750_000_000_000i64;
        let stats = vault_stats_at(&db, &vault, None, None, now_ms).unwrap();

        assert_eq!(stats["computedAt"], now_ms);
        assert_eq!(
            stats["notes"],
            json!({ "count": 0, "bytes": 0, "empty": 0, "folders": 0 })
        );
        assert_eq!(stats["attachments"], json!({ "count": 0, "bytes": 0 }));
        assert_eq!(stats["otherFiles"], json!({ "count": 0, "bytes": 0 }));
        assert_eq!(stats["tags"], 0);
        assert_eq!(stats["links"], 0);
        assert_eq!(stats["brokenLinks"], 0);
        assert_eq!(stats["index"]["files"], 0);
        assert_eq!(stats["index"]["extractedTextBytes"], 0);
        assert!(stats["index"]["bytes"].as_u64().unwrap() > 0);
        assert_eq!(
            stats["history"],
            json!({ "docs": 0, "updates": 0, "bytes": 0, "orphanDocs": 0, "orphanBytes": 0 })
        );
        assert_eq!(stats["largestNotes"], json!([]));
        assert_eq!(stats["largestFiles"], json!([]));
        assert_eq!(stats["heaviestHistory"], json!([]));
        assert_eq!(stats["activity"]["modifiedLast7d"], 0);
        assert_eq!(stats["activity"]["modifiedLast30d"], 0);
        assert_eq!(stats["activity"]["weeks"].as_array().unwrap().len(), 12);
        assert_eq!(stats["activity"]["days"].as_array().unwrap().len(), 371);
    }

    #[test]
    fn vault_stats_populates_links_history_orphans_utf8_and_binary_sizes() {
        let tmp = TempDir::new().unwrap();
        let vault = tmp.path().join("populated");
        std::fs::create_dir_all(vault.join("sub")).unwrap();
        let db = Database::open_vault(&vault).unwrap();

        // UTF-8 note (4 chars "é🚀" = 6 bytes) + empty note + binary attachment + other file.
        std::fs::write(vault.join("utf8.md"), "é🚀").unwrap();
        std::fs::write(vault.join("sub/empty.md"), "").unwrap();
        let bin_bytes = vec![0u8; 256];
        std::fs::write(vault.join("img.png"), &bin_bytes).unwrap();
        std::fs::write(vault.join("notes.txt"), b"hello").unwrap();

        let conn = db.conn();
        conn.execute(
            "INSERT INTO notes (id, path, title) VALUES ('doc-1', 'utf8.md', 'UTF8')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO notes (id, path, title) VALUES ('doc-2', 'sub/empty.md', 'Empty')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tags (id, name) VALUES (1, 't1'), (2, 't2')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO note_tags (note_id, tag_id) VALUES ('doc-1', 1), ('doc-2', 1), ('doc-2', 2)",
            [],
        )
        .unwrap();
        // 2 resolved links + 1 unresolved (broken) link.
        conn.execute(
            "INSERT INTO links (src_note_id, dst_note_id, dst_path_raw) VALUES ('doc-1', 'doc-2', 'sub/empty.md'), ('doc-2', 'doc-1', 'utf8.md'), ('doc-1', NULL, 'missing.md')",
            [],
        )
        .unwrap();
        // Files + extracted text bytes (UTF-8 blob byte length).
        conn.execute(
            "INSERT INTO files (id, path, ext, size) VALUES ('f1', 'img.png', 'png', 256), ('f2', 'notes.txt', 'txt', 5)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO file_text (sha256, body) VALUES ('s1', 'éé')",
            [],
        )
        .unwrap();
        // Yjs updates & snapshot across live doc-1 and orphan doc-orphan.
        conn.execute(
            "INSERT INTO yjs_updates (doc_id, \"update\") VALUES ('doc-1', X'010203'), ('doc-1', X'0405'), ('doc-orphan', X'0102030405')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO yjs_snapshot (doc_id, snapshot) VALUES ('doc-1', X'01020304'), ('doc-orphan', X'0102')",
            [],
        )
        .unwrap();

        let live = vec!["doc-1".to_string(), "doc-2".to_string()];
        let stats = vault_stats_at(&db, &vault, Some(&live), None, 1_750_000_000_000).unwrap();

        assert_eq!(stats["notes"]["count"], 2);
        assert_eq!(stats["notes"]["bytes"], 6);
        assert_eq!(stats["notes"]["empty"], 1);
        assert_eq!(stats["notes"]["folders"], 1);
        assert_eq!(stats["attachments"], json!({ "count": 1, "bytes": 256 }));
        assert_eq!(stats["otherFiles"], json!({ "count": 1, "bytes": 5 }));
        assert_eq!(stats["tags"], 2);
        assert_eq!(stats["links"], 2);
        assert_eq!(stats["brokenLinks"], 1);
        assert_eq!(stats["index"]["files"], 2);
        assert_eq!(stats["index"]["extractedTextBytes"], 4);
        assert_eq!(
            stats["history"],
            json!({ "docs": 2, "updates": 3, "bytes": 16, "orphanDocs": 1, "orphanBytes": 7 })
        );
        assert_eq!(stats["heaviestHistory"][0]["docId"], "doc-1");
        assert_eq!(stats["heaviestHistory"][0]["path"], "utf8.md");
        assert_eq!(stats["heaviestHistory"][0]["updates"], 2);
        assert_eq!(stats["heaviestHistory"][0]["bytes"], 9);
        assert_eq!(stats["heaviestHistory"][1]["docId"], "doc-orphan");
        assert!(stats["heaviestHistory"][1]["path"].is_null());

        // Provisional empty / missing liveDocs returns 0 orphans.
        let stats_empty_live =
            vault_stats_at(&db, &vault, Some(&[]), None, 1_750_000_000_000).unwrap();
        assert_eq!(stats_empty_live["history"]["orphanDocs"], 0);
        assert_eq!(stats_empty_live["history"]["orphanBytes"], 0);
        let stats_no_live = vault_stats_at(&db, &vault, None, None, 1_750_000_000_000).unwrap();
        assert_eq!(stats_no_live["history"]["orphanDocs"], 0);
        assert_eq!(stats_no_live["history"]["orphanBytes"], 0);
    }

    #[test]
    fn vault_stats_activity_boundaries_and_both_today_start_paths() {
        let now_ms = 2_000_000_000_000i64;
        let mut m7 = 0;
        let mut m30 = 0;
        let mut weeks = [0u64; ACTIVITY_WEEKS_LEN];
        let mut days = [0u64; ACTIVITY_DAYS_LEN];

        // Future timestamp clamps to week 11 & day 370.
        record_activity(
            now_ms + 50_000,
            now_ms,
            None,
            &mut m7,
            &mut m30,
            &mut weeks,
            &mut days,
        );
        // Exact 7-day boundary: strictly `< 604_800_000`, so excluded from m7, included in m30.
        record_activity(
            now_ms - MS_PER_WEEK,
            now_ms,
            None,
            &mut m7,
            &mut m30,
            &mut weeks,
            &mut days,
        );
        // 1 ms before 7-day boundary: included in m7 & m30.
        record_activity(
            now_ms - MS_PER_WEEK + 1,
            now_ms,
            None,
            &mut m7,
            &mut m30,
            &mut weeks,
            &mut days,
        );
        // Exact 30-day boundary: excluded from m30.
        record_activity(
            now_ms - MS_PER_30_DAYS,
            now_ms,
            None,
            &mut m7,
            &mut m30,
            &mut weeks,
            &mut days,
        );
        // Outside 371-day window & 12-week window.
        record_activity(
            now_ms - ACTIVITY_DAYS_WINDOW_MS,
            now_ms,
            None,
            &mut m7,
            &mut m30,
            &mut weeks,
            &mut days,
        );

        assert_eq!(m7, 2);
        assert_eq!(m30, 3);
        assert_eq!(weeks[11], 2);
        assert_eq!(weeks[10], 1);
        assert_eq!(days[370], 1);
        assert_eq!(days[364], 1);
        assert_eq!(days[363], 1);
        assert_eq!(days[340], 1);
        assert_eq!(days.iter().sum::<u64>(), 4);

        // Separate `todayStartMs: Some(t)` path aligns relative to `t`, not `now_ms`.
        let today = now_ms - (2 * MS_PER_DAY);
        let mut t7 = 0;
        let mut t30 = 0;
        let mut tweeks = [0u64; ACTIVITY_WEEKS_LEN];
        let mut tdays = [0u64; ACTIVITY_DAYS_LEN];
        // At `today` -> slot 370.
        record_activity(
            today,
            now_ms,
            Some(today),
            &mut t7,
            &mut t30,
            &mut tweeks,
            &mut tdays,
        );
        // 1 day before `today` -> slot 369.
        record_activity(
            today - MS_PER_DAY,
            now_ms,
            Some(today),
            &mut t7,
            &mut t30,
            &mut tweeks,
            &mut tdays,
        );
        // Exact window edge -> excluded.
        record_activity(
            today - ACTIVITY_DAYS_WINDOW_MS,
            now_ms,
            Some(today),
            &mut t7,
            &mut t30,
            &mut tweeks,
            &mut tdays,
        );
        assert_eq!(tdays[370], 1);
        assert_eq!(tdays[369], 1);
        assert_eq!(tdays.iter().sum::<u64>(), 2);
    }

    #[test]
    fn provisional_helpers_are_deterministic_and_isolated() {
        assert!(is_attachment_file_provisional("PNG"));
        assert!(!is_attachment_file_provisional("txt"));

        let mut live = HashSet::new();
        live.insert("a");
        assert!(!is_orphan_doc_provisional("a", Some(&live)));
        assert!(is_orphan_doc_provisional("b", Some(&live)));
        assert!(!is_orphan_doc_provisional("b", None));
        assert!(!is_orphan_doc_provisional("b", Some(&HashSet::new())));

        let entries: Vec<FileEntry> = (0..15)
            .map(|i| FileEntry {
                path: format!("f{i:02}.md"),
                bytes: i,
                mtime: 0,
            })
            .collect();
        let top = truncate_top_files_provisional(entries);
        assert_eq!(top.len(), PROVISIONAL_TOP_N);
        assert_eq!(top[0]["bytes"], 14);
        assert_eq!(top[9]["bytes"], 5);
    }
}
