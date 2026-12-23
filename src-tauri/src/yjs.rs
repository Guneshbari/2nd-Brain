use crate::db::Database;
use crate::notefile::{sha256_hex, validate_rel_path};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YjsState {
    pub snapshot: Option<Vec<u8>>,
    pub state_vector: Option<Vec<u8>>,
    pub seq: Option<i64>,
    pub updates: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskDriftEntry {
    pub doc_id: String,
    pub path: String,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn load_yjs_state(db: &Database, doc_id: &str) -> Result<YjsState, String> {
    let snap: Option<(Vec<u8>, Option<Vec<u8>>, i64)> = db
        .conn()
        .query_row(
            "SELECT snapshot, state_vector, seq FROM yjs_snapshot WHERE doc_id = ?1",
            [doc_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    let mut stmt = db
        .conn()
        .prepare("SELECT \"update\" FROM yjs_updates WHERE doc_id = ?1 ORDER BY id ASC")
        .map_err(|e| e.to_string())?;
    let updates: Vec<Vec<u8>> = stmt
        .query_map([doc_id], |r| r.get::<_, Vec<u8>>(0))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();

    Ok(match snap {
        Some((snapshot, state_vector, seq)) => YjsState {
            snapshot: Some(snapshot),
            state_vector,
            seq: Some(seq),
            updates,
        },
        None => YjsState {
            snapshot: None,
            state_vector: None,
            seq: None,
            updates,
        },
    })
}

pub fn append_yjs_update(db: &Database, doc_id: &str, update: &[u8]) -> Result<(), String> {
    db.conn()
        .execute(
            "INSERT INTO yjs_updates (doc_id, \"update\", created_at) VALUES (?1, ?2, ?3)",
            params![doc_id, update, now_ms()],
        )
        .map_err(|e| format!("failed to append yjs update: {e}"))?;
    Ok(())
}

pub fn save_yjs_snapshot(
    db: &mut Database,
    doc_id: &str,
    snapshot: &[u8],
    state_vector: &[u8],
    seq: Option<i64>,
    compact_up_to_id: Option<i64>,
) -> Result<i64, String> {
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;

    let next_seq = match seq {
        Some(s) => {
            tx.execute(
                "INSERT INTO yjs_snapshot (doc_id, snapshot, state_vector, seq) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(doc_id) DO UPDATE SET snapshot=excluded.snapshot, state_vector=excluded.state_vector, seq=excluded.seq",
                params![doc_id, snapshot, state_vector, s],
            )
            .map_err(|e| e.to_string())?;
            s
        }
        None => {
            tx.execute(
                "INSERT INTO yjs_snapshot (doc_id, snapshot, state_vector, seq) VALUES (?1, ?2, ?3, 1)
                 ON CONFLICT(doc_id) DO UPDATE SET snapshot=excluded.snapshot, state_vector=excluded.state_vector, seq=yjs_snapshot.seq + 1",
                params![doc_id, snapshot, state_vector],
            )
            .map_err(|e| e.to_string())?;
            tx.query_row(
                "SELECT seq FROM yjs_snapshot WHERE doc_id = ?1",
                [doc_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?
        }
    };

    if let Some(max_id) = compact_up_to_id {
        tx.execute(
            "DELETE FROM yjs_updates WHERE doc_id = ?1 AND id <= ?2",
            params![doc_id, max_id],
        )
        .map_err(|e| e.to_string())?;
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok(next_seq)
}

pub fn list_yjs_state_vectors(db: &Database) -> Result<Vec<JsonValue>, String> {
    let mut stmt = db
        .conn()
        .prepare("SELECT doc_id, state_vector, seq FROM yjs_snapshot")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "docId": r.get::<_, String>(0)?,
                "stateVector": r.get::<_, Option<Vec<u8>>>(1)?,
                "seq": r.get::<_, i64>(2)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn clear_yjs_doc(db: &mut Database, doc_id: &str) -> Result<(), String> {
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM yjs_updates WHERE doc_id = ?1", [doc_id])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM yjs_snapshot WHERE doc_id = ?1", [doc_id])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM yjs_disk_base WHERE doc_id = ?1", [doc_id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn prune_yjs_docs(db: &mut Database, live_docs: &[String]) -> Result<usize, String> {
    if live_docs.is_empty() {
        return Err("refusing to prune CRDT rows against an empty live set".to_string());
    }
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;

    tx.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS _live_docs (doc_id TEXT PRIMARY KEY);
         DELETE FROM _live_docs;",
    )
    .map_err(|e| e.to_string())?;

    for doc_id in live_docs {
        tx.execute(
            "INSERT OR IGNORE INTO _live_docs (doc_id) VALUES (?1)",
            [doc_id],
        )
        .map_err(|e| e.to_string())?;
    }

    let mut removed = 0usize;
    for tbl in [
        "yjs_snapshot",
        "yjs_updates",
        "note_ui_state",
        "yjs_disk_base",
    ] {
        let sql = format!("DELETE FROM {tbl} WHERE doc_id NOT IN (SELECT doc_id FROM _live_docs)");
        removed += tx.execute(&sql, []).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(removed)
}

pub fn get_disk_base(db: &Database, doc_id: &str) -> Result<Option<String>, String> {
    db.conn()
        .query_row(
            "SELECT sha256 FROM yjs_disk_base WHERE doc_id = ?1",
            [doc_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
}

pub fn set_disk_base(db: &Database, doc_id: &str, sha256: &str) -> Result<(), String> {
    db.conn()
        .execute(
            "INSERT INTO yjs_disk_base (doc_id, sha256, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(doc_id) DO UPDATE SET sha256=excluded.sha256, updated_at=excluded.updated_at",
            params![doc_id, sha256, now_ms()],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn list_disk_drift(
    db: &Database,
    vault_root: &Path,
    entries: &[DiskDriftEntry],
) -> Result<Vec<JsonValue>, String> {
    let mut drifted = Vec::new();
    for entry in entries {
        let base_sha = get_disk_base(db, &entry.doc_id)?;
        let abs = validate_rel_path(vault_root, &entry.path)?;
        let disk_sha = if abs.is_file() {
            let bytes = std::fs::read(&abs).map_err(|e| e.to_string())?;
            Some(sha256_hex(&bytes))
        } else {
            None
        };
        if base_sha != disk_sha {
            drifted.push(json!({
                "docId": entry.doc_id,
                "path": entry.path,
                "baseSha256": base_sha,
                "diskSha256": disk_sha,
            }));
        }
    }
    Ok(drifted)
}

pub fn get_note_ui_state(db: &Database, doc_id: &str) -> Result<Option<JsonValue>, String> {
    let raw: Option<String> = db
        .conn()
        .query_row(
            "SELECT state FROM note_ui_state WHERE doc_id = ?1",
            [doc_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
}

pub fn set_note_ui_state(db: &Database, doc_id: &str, ui_state: &JsonValue) -> Result<(), String> {
    let serialized = serde_json::to_string(ui_state).map_err(|e| e.to_string())?;
    db.conn()
        .execute(
            "INSERT INTO note_ui_state (doc_id, state, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(doc_id) DO UPDATE SET state=excluded.state, updated_at=excluded.updated_at",
            params![doc_id, serialized, now_ms()],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Encodes a `load_yjs_state` binary frame matching original frontend `Gpe` + `Tme` codec:
/// `[u8 has_snapshot][u32_le snap_len][snap_bytes]`
/// `[u32_le update_count] ([u32_le update_len][update_bytes])*`
/// `[u8 has_last_id][i64_le last_update_id]` (9-byte `Tme` trailer)
pub fn encode_yjs_state_frame(state: &YjsState, last_update_id: Option<i64>) -> Vec<u8> {
    let mut buf = Vec::new();
    match &state.snapshot {
        Some(snap) => {
            buf.push(1);
            buf.extend_from_slice(&(snap.len() as u32).to_le_bytes());
            buf.extend_from_slice(snap);
        }
        None => {
            buf.push(0);
            buf.extend_from_slice(&0u32.to_le_bytes());
        }
    }
    buf.extend_from_slice(&(state.updates.len() as u32).to_le_bytes());
    for u in &state.updates {
        buf.extend_from_slice(&(u.len() as u32).to_le_bytes());
        buf.extend_from_slice(u);
    }
    match last_update_id {
        Some(id) => {
            buf.push(1);
            buf.extend_from_slice(&id.to_le_bytes());
        }
        None => {
            buf.push(0);
            buf.extend_from_slice(&0i64.to_le_bytes());
        }
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notefile::atomic_write_bytes;
    use tempfile::tempdir;

    #[test]
    fn yjs_updates_snapshot_prune_and_disk_drift() {
        let dir = tempdir().unwrap();
        let mut db = Database::open_vault(dir.path()).unwrap();

        append_yjs_update(&db, "doc-1", &[1, 2, 3]).unwrap();
        append_yjs_update(&db, "doc-1", &[4, 5]).unwrap();
        let state = load_yjs_state(&db, "doc-1").unwrap();
        assert_eq!(state.updates.len(), 2);
        assert!(state.snapshot.is_none());

        let seq = save_yjs_snapshot(&mut db, "doc-1", &[9, 9], &[1, 0], None, Some(1)).unwrap();
        assert_eq!(seq, 1);
        let state2 = load_yjs_state(&db, "doc-1").unwrap();
        assert_eq!(state2.snapshot.as_deref(), Some(&[9u8, 9][..]));
        assert_eq!(state2.updates.len(), 1);

        // Disk base drift detection
        let note_path = dir.path().join("note.md");
        atomic_write_bytes(&note_path, b"hello").unwrap();
        set_disk_base(&db, "doc-1", &sha256_hex(b"hello")).unwrap();
        let drift0 = list_disk_drift(
            &db,
            dir.path(),
            &[DiskDriftEntry {
                doc_id: "doc-1".into(),
                path: "note.md".into(),
            }],
        )
        .unwrap();
        assert!(drift0.is_empty());

        atomic_write_bytes(&note_path, b"modified externally").unwrap();
        let drift1 = list_disk_drift(
            &db,
            dir.path(),
            &[DiskDriftEntry {
                doc_id: "doc-1".into(),
                path: "note.md".into(),
            }],
        )
        .unwrap();
        assert_eq!(drift1.len(), 1);

        // Empty live set prune guard
        assert!(prune_yjs_docs(&mut db, &[]).is_err());
        append_yjs_update(&db, "orphan-doc", &[7]).unwrap();
        let pruned = prune_yjs_docs(&mut db, &["doc-1".to_string()]).unwrap();
        assert!(pruned >= 1);

        // Verify binary frame matches original Gpe + Tme layout
        let frame = encode_yjs_state_frame(&state2, Some(42));
        assert_eq!(frame[0], 1); // has_snapshot
        let snap_len = u32::from_le_bytes(frame[1..5].try_into().unwrap()) as usize;
        assert_eq!(snap_len, 2);
        let trailer = &frame[frame.len() - 9..];
        assert_eq!(trailer[0], 1);
        assert_eq!(i64::from_le_bytes(trailer[1..9].try_into().unwrap()), 42);
    }
}
