//! Stage 7.2 — Note-ID Repair & Sync Helpers (`src/note_id_sync.rs`).
//!
//! Recovered verbatim contracts from `index-DmslMJJJ.js`:
//! - `heal_note_id({ path, docId, expectedEpoch })` (`mme`)
//! - `rebind_note_id({ path, docId, expectedEpoch })` (`Mo`)
//! - `swap_note_ids({ entries: [{ docId, path }], expectedEpoch })` (`UL`)
//! - `content_evidence({ docIds, expectedEpoch })` (`gme`) ->
//!   `{ bases: [[docId, sha256]], files: [[path, sha256]] }`
//! - `excluded_hashes({ paths, expectedEpoch })` (`qme`) ->
//!   `[{ path, sha256 }]`
//!
//! Note: Exact original SQLite update ordering inside `heal_note_id`, `rebind_note_id`,
//! and `swap_note_ids` is reconstructed as a single atomic transaction updating all
//! tables that reference `notes.id` / `doc_id`.

use crate::db::Database;
use crate::notefile::validate_rel_path;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SwapNoteIdEntry {
    pub doc_id: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContentEvidence {
    pub bases: Vec<(String, String)>,
    pub files: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExcludedHash {
    pub path: String,
    pub sha256: String,
}

fn rekey_note_id_in_tx(
    tx: &rusqlite::Transaction<'_>,
    old_id: &str,
    new_id: &str,
) -> Result<(), String> {
    if old_id == new_id {
        return Ok(());
    }
    let exec = |sql: &str| -> Result<(), String> {
        tx.execute(sql, params![new_id, old_id])
            .map(|_| ())
            .map_err(|e| format!("failed to rekey note id: {e}"))
    };
    exec("UPDATE notes SET id = ?1 WHERE id = ?2")?;
    exec("UPDATE note_file_identity SET doc_id = ?1 WHERE doc_id = ?2")?;
    exec("UPDATE note_tags SET note_id = ?1 WHERE note_id = ?2")?;
    exec("UPDATE links SET src_note_id = ?1 WHERE src_note_id = ?2")?;
    exec("UPDATE links SET dst_note_id = ?1 WHERE dst_note_id = ?2")?;
    exec("UPDATE yjs_updates SET doc_id = ?1 WHERE doc_id = ?2")?;
    exec("UPDATE yjs_snapshot SET doc_id = ?1 WHERE doc_id = ?2")?;
    exec("UPDATE yjs_disk_base SET doc_id = ?1 WHERE doc_id = ?2")?;
    exec("UPDATE note_ui_state SET doc_id = ?1 WHERE doc_id = ?2")?;
    Ok(())
}

fn rebind_single_note_id(db: &mut Database, path: &str, new_doc_id: &str) -> Result<(), String> {
    let trimmed_id = new_doc_id.trim();
    if trimmed_id.is_empty() {
        return Err("docId must not be empty".to_string());
    }
    let tx = db
        .conn_mut()
        .transaction()
        .map_err(|e| format!("failed to begin note-id transaction: {e}"))?;

    let existing_id: Option<String> = tx
        .query_row("SELECT id FROM notes WHERE path = ?1", params![path], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|e| format!("failed to look up note: {e}"))?;
    let Some(old_id) = existing_id else {
        return Err(format!("note not found in index: {path}"));
    };
    if old_id == trimmed_id {
        tx.commit().map_err(|e| e.to_string())?;
        return Ok(());
    }

    let conflict: Option<String> = tx
        .query_row(
            "SELECT path FROM notes WHERE id = ?1",
            params![trimmed_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("failed to check docId conflict: {e}"))?;
    if let Some(other_path) = conflict {
        return Err(format!(
            "docId {trimmed_id} is already bound to {other_path}"
        ));
    }

    rekey_note_id_in_tx(&tx, &old_id, trimmed_id)?;
    tx.commit()
        .map_err(|e| format!("failed to commit note-id update: {e}"))
}

pub fn heal_note_id(db: &mut Database, path: &str, doc_id: &str) -> Result<(), String> {
    rebind_single_note_id(db, path, doc_id)
}

pub fn rebind_note_id(db: &mut Database, path: &str, doc_id: &str) -> Result<(), String> {
    rebind_single_note_id(db, path, doc_id)
}

/// Atomically reassigns note IDs for a batch of `{ docId, path }` entries using
/// temporary UUID placeholders to avoid PRIMARY KEY collisions during cycles/swaps.
pub fn swap_note_ids(db: &mut Database, entries: &[SwapNoteIdEntry]) -> Result<(), String> {
    if entries.is_empty() {
        return Ok(());
    }
    let mut seen_ids = HashSet::new();
    let mut seen_paths = HashSet::new();
    for entry in entries {
        if entry.doc_id.trim().is_empty() {
            return Err("docId must not be empty".to_string());
        }
        if !seen_ids.insert(entry.doc_id.as_str()) {
            return Err(format!("duplicate docId in swap batch: {}", entry.doc_id));
        }
        if !seen_paths.insert(entry.path.as_str()) {
            return Err(format!("duplicate path in swap batch: {}", entry.path));
        }
    }

    let tx = db
        .conn_mut()
        .transaction()
        .map_err(|e| format!("failed to begin swap_note_ids transaction: {e}"))?;

    // Resolve current IDs for all requested paths.
    let mut plan: Vec<(String, String, String)> = Vec::with_capacity(entries.len());
    let mut old_ids_in_batch = HashSet::new();
    for entry in entries {
        let cur_id: Option<String> = tx
            .query_row(
                "SELECT id FROM notes WHERE path = ?1",
                params![entry.path],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("failed to look up note: {e}"))?;
        let Some(old_id) = cur_id else {
            return Err(format!("note not found in index: {}", entry.path));
        };
        let tmp_id = format!("__swap_tmp_{}", Uuid::new_v4().simple());
        old_ids_in_batch.insert(old_id.clone());
        plan.push((old_id, tmp_id, entry.doc_id.clone()));
    }

    // Refuse colliding with a note outside the swap batch.
    for (_, _, target_id) in &plan {
        let holder: Option<String> = tx
            .query_row(
                "SELECT id FROM notes WHERE id = ?1",
                params![target_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("failed to check swap conflict: {e}"))?;
        if let Some(h) = holder {
            if !old_ids_in_batch.contains(&h) {
                return Err(format!(
                    "docId {target_id} is already held by another note outside swap batch"
                ));
            }
        }
    }

    // Pass 1: move all participating rows to unique temp IDs.
    for (old_id, tmp_id, _) in &plan {
        rekey_note_id_in_tx(&tx, old_id, tmp_id)?;
    }
    // Pass 2: assign final target IDs.
    for (_, tmp_id, target_id) in &plan {
        rekey_note_id_in_tx(&tx, tmp_id, target_id)?;
    }

    tx.commit()
        .map_err(|e| format!("failed to commit swap_note_ids: {e}"))
}

/// Returns `{ bases: [[docId, sha256]], files: [[path, sha256]] }` matching JS `gme`.
pub fn content_evidence(db: &Database, doc_ids: &[String]) -> Result<ContentEvidence, String> {
    let conn = db.conn();
    let requested: HashSet<&str> = doc_ids.iter().map(String::as_str).collect();

    let mut bases = Vec::new();
    if !requested.is_empty() {
        let mut stmt = conn
            .prepare("SELECT doc_id, sha256 FROM yjs_disk_base ORDER BY doc_id")
            .map_err(|e| format!("failed to query yjs_disk_base: {e}"))?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| format!("failed to iterate yjs_disk_base: {e}"))?;
        for row in rows {
            let (doc_id, sha) = row.map_err(|e| format!("failed to read yjs_disk_base: {e}"))?;
            if requested.contains(doc_id.as_str()) {
                bases.push((doc_id, sha));
            }
        }
    }

    let mut files = Vec::new();
    let mut stmt = conn
        .prepare("SELECT path, sha256 FROM notes WHERE sha256 IS NOT NULL ORDER BY path")
        .map_err(|e| format!("failed to query notes sha256: {e}"))?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| format!("failed to iterate notes sha256: {e}"))?;
    for row in rows {
        files.push(row.map_err(|e| format!("failed to read note sha256: {e}"))?);
    }

    Ok(ContentEvidence { bases, files })
}

/// Computes SHA-256 digests for valid plain non-symlink vault files in `paths`.
/// Missing files, symlinks, and invalid paths are skipped cleanly.
pub fn excluded_hashes(vault_root: &Path, paths: &[String]) -> Result<Vec<ExcludedHash>, String> {
    let mut out = Vec::new();
    let mut seen: HashMap<String, ()> = HashMap::new();
    for raw in paths {
        if seen.insert(raw.clone(), ()).is_some() {
            continue;
        }
        let Ok(full) = validate_rel_path(vault_root, raw) else {
            continue;
        };
        let Ok(meta) = std::fs::symlink_metadata(&full) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let Ok(mut file) = std::fs::File::open(&full) else {
            continue;
        };
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 8192];
        let mut failed = false;
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => hasher.update(&buf[..n]),
                Err(_) => {
                    failed = true;
                    break;
                }
            }
        }
        if !failed {
            out.push(ExcludedHash {
                path: raw.clone(),
                sha256: hex::encode(hasher.finalize()),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn seed_note(db: &Database, id: &str, path: &str, sha: &str) {
        db.conn()
            .execute(
                "INSERT INTO notes (id, path, title, mtime, sha256, frontmatter) VALUES (?1, ?2, ?3, 1, ?4, '{}')",
                params![id, path, path, sha],
            )
            .unwrap();
        db.conn()
            .execute(
                "INSERT INTO yjs_disk_base (doc_id, sha256, updated_at) VALUES (?1, ?2, 1)",
                params![id, sha],
            )
            .unwrap();
    }

    #[test]
    fn heal_rebind_and_swap_note_ids_preserve_consistency_and_reject_conflicts() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_path(&tmp.path().join("idx.db")).unwrap();
        seed_note(&db, "id-a", "a.md", "sha-a");
        seed_note(&db, "id-b", "b.md", "sha-b");
        seed_note(&db, "id-c", "c.md", "sha-c");

        // Conflict with another note is rejected.
        assert!(heal_note_id(&mut db, "a.md", "id-b").is_err());
        heal_note_id(&mut db, "c.md", "id-c2").unwrap();
        rebind_note_id(&mut db, "c.md", "id-c").unwrap();

        // Swap id-a and id-b atomically.
        swap_note_ids(
            &mut db,
            &[
                SwapNoteIdEntry {
                    doc_id: "id-b".to_string(),
                    path: "a.md".to_string(),
                },
                SwapNoteIdEntry {
                    doc_id: "id-a".to_string(),
                    path: "b.md".to_string(),
                },
            ],
        )
        .unwrap();

        let id_at_a: String = db
            .conn()
            .query_row("SELECT id FROM notes WHERE path = 'a.md'", [], |r| r.get(0))
            .unwrap();
        let id_at_b: String = db
            .conn()
            .query_row("SELECT id FROM notes WHERE path = 'b.md'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(id_at_a, "id-b");
        assert_eq!(id_at_b, "id-a");

        // Swap colliding with an outside note rolls back cleanly.
        assert!(swap_note_ids(
            &mut db,
            &[SwapNoteIdEntry {
                doc_id: "id-c".to_string(),
                path: "a.md".to_string(),
            }],
        )
        .is_err());

        let ev = content_evidence(&db, &["id-a".to_string()]).unwrap();
        // After swapping id-a <-> id-b, id-a now owns b.md's disk base (sha-b).
        assert_eq!(ev.bases, vec![("id-a".to_string(), "sha-b".to_string())]);
        assert_eq!(ev.files.len(), 3);
    }

    #[test]
    fn excluded_hashes_hashes_plain_files_and_skips_missing_and_traversal() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("x.md"), b"hello").unwrap();
        let res = excluded_hashes(
            tmp.path(),
            &[
                "x.md".to_string(),
                "missing.md".to_string(),
                "../evil.md".to_string(),
                "x.md".to_string(),
            ],
        )
        .unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].path, "x.md");
        assert_eq!(
            res[0].sha256,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }
}
