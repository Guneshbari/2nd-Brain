use crate::db::Database;
use crate::notefile::{sha256_hex, validate_rel_path};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::de::DeserializeOwned;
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
    pub last_update_id: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppendYjsUpdateMeta {
    pub doc_id: String,
    pub expected_epoch: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveYjsSnapshotMeta {
    pub doc_id: String,
    pub expected_epoch: Option<u64>,
    pub snapshot_len: usize,
    pub up_to: Option<i64>,
}

pub type StateVectorPair = (String, Vec<u8>);

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveYjsStateVectorsMeta {
    pub expected_epoch: Option<u64>,
    pub entries: Vec<(String, usize)>,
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
        .prepare("SELECT id, \"update\" FROM yjs_updates WHERE doc_id = ?1 ORDER BY id ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([doc_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut updates = Vec::new();
    let mut last_update_id = None;
    for row in rows.flatten() {
        last_update_id = Some(row.0);
        updates.push(row.1);
    }

    Ok(match snap {
        Some((snapshot, state_vector, seq)) => YjsState {
            snapshot: Some(snapshot),
            state_vector,
            seq: Some(seq),
            updates,
            last_update_id,
        },
        None => YjsState {
            snapshot: None,
            state_vector: None,
            seq: None,
            updates,
            last_update_id,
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

pub fn list_yjs_state_vector_pairs(db: &Database) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut stmt = db
        .conn()
        .prepare("SELECT doc_id, state_vector FROM yjs_snapshot WHERE state_vector IS NOT NULL ORDER BY doc_id ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn save_yjs_state_vectors(
    db: &mut Database,
    entries: &[(String, Vec<u8>)],
) -> Result<(), String> {
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    for (doc_id, sv) in entries {
        tx.execute(
            "INSERT INTO yjs_snapshot (doc_id, snapshot, state_vector, seq) VALUES (?1, X'', ?2, 0)
             ON CONFLICT(doc_id) DO UPDATE SET state_vector=excluded.state_vector",
            params![doc_id, sv],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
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

/// Decodes a `G1(meta, ...chunks)` binary IPC request frame:
/// `[u32_le meta_len][UTF-8 JSON meta][raw tail bytes...]`
/// Uses the exact error strings recovered from `desktop` `.rodata`.
pub fn decode_g1_frame<T: DeserializeOwned>(frame: &[u8]) -> Result<(T, &[u8]), String> {
    if frame.len() < 4 {
        return Err("binary ipc: truncated frame".to_string());
    }
    let meta_len = u32::from_le_bytes(frame[0..4].try_into().unwrap()) as usize;
    let meta_end = 4usize
        .checked_add(meta_len)
        .filter(|&end| end <= frame.len())
        .ok_or_else(|| "binary ipc: meta length past end of frame".to_string())?;
    let meta: T = serde_json::from_slice(&frame[4..meta_end])
        .map_err(|e| format!("binary ipc: bad json payload: {e}"))?;
    Ok((meta, &frame[meta_end..]))
}

pub fn decode_save_yjs_snapshot_frame(
    frame: &[u8],
) -> Result<(SaveYjsSnapshotMeta, &[u8], &[u8]), String> {
    let (meta, tail) = decode_g1_frame::<SaveYjsSnapshotMeta>(frame)?;
    if meta.snapshot_len > tail.len() {
        return Err("binary ipc: snapshot length past end of frame".to_string());
    }
    let snapshot = &tail[..meta.snapshot_len];
    let state_vector = &tail[meta.snapshot_len..];
    Ok((meta, snapshot, state_vector))
}

pub fn decode_save_yjs_state_vectors_frame(
    frame: &[u8],
) -> Result<(SaveYjsStateVectorsMeta, Vec<StateVectorPair>), String> {
    let (meta, tail) = decode_g1_frame::<SaveYjsStateVectorsMeta>(frame)?;
    let mut offset = 0usize;
    let mut out = Vec::with_capacity(meta.entries.len());
    for (doc_id, sv_len) in &meta.entries {
        let end = offset
            .checked_add(*sv_len)
            .filter(|&e| e <= tail.len())
            .ok_or_else(|| "binary ipc: state vector past end of frame".to_string())?;
        out.push((doc_id.clone(), tail[offset..end].to_vec()));
        offset = end;
    }
    Ok((meta, out))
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

/// Encodes a `list_yjs_state_vectors` binary frame matching original frontend `Kpe` codec:
/// `[u32_le entry_count] ([u32_le doc_id_len][doc_id_utf8][u32_le sv_len][sv_bytes])*`
pub fn encode_state_vectors_frame(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (doc_id, sv) in entries {
        let id_bytes = doc_id.as_bytes();
        buf.extend_from_slice(&(id_bytes.len() as u32).to_le_bytes());
        buf.extend_from_slice(id_bytes);
        buf.extend_from_slice(&(sv.len() as u32).to_le_bytes());
        buf.extend_from_slice(sv);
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
        let frame = encode_yjs_state_frame(&state2, state2.last_update_id);
        assert_eq!(frame[0], 1); // has_snapshot
        let snap_len = u32::from_le_bytes(frame[1..5].try_into().unwrap()) as usize;
        assert_eq!(snap_len, 2);
        let trailer = &frame[frame.len() - 9..];
        assert_eq!(trailer[0], 1);
        assert_eq!(
            i64::from_le_bytes(trailer[1..9].try_into().unwrap()),
            state2.last_update_id.unwrap()
        );
    }

    fn make_g1(meta: &JsonValue, chunks: &[&[u8]]) -> Vec<u8> {
        let meta_bytes = serde_json::to_vec(meta).unwrap();
        let mut buf = Vec::new();
        buf.extend_from_slice(&(meta_bytes.len() as u32).to_le_bytes());
        buf.extend_from_slice(&meta_bytes);
        for c in chunks {
            buf.extend_from_slice(c);
        }
        buf
    }

    #[test]
    fn g1_kpe_roundtrip_and_malformed_input_errors() {
        // Truncated frame
        assert_eq!(
            decode_g1_frame::<AppendYjsUpdateMeta>(&[1, 2]).unwrap_err(),
            "binary ipc: truncated frame"
        );
        // Meta length past end
        assert_eq!(
            decode_g1_frame::<AppendYjsUpdateMeta>(&[99, 0, 0, 0, b'{']).unwrap_err(),
            "binary ipc: meta length past end of frame"
        );
        // Bad JSON
        let bad = make_g1(&json!("not-an-object"), &[]);
        assert!(decode_g1_frame::<AppendYjsUpdateMeta>(&bad)
            .unwrap_err()
            .starts_with("binary ipc: bad json payload:"));

        // save_yjs_snapshot round-trip + truncated snapshot
        let snap_frame = make_g1(
            &json!({"docId": "d1", "expectedEpoch": 1, "snapshotLen": 3, "upTo": 7}),
            &[&[10, 20, 30], &[40, 50]],
        );
        let (meta, snap, sv) = decode_save_yjs_snapshot_frame(&snap_frame).unwrap();
        assert_eq!(meta.doc_id, "d1");
        assert_eq!(meta.up_to, Some(7));
        assert_eq!(snap, &[10, 20, 30]);
        assert_eq!(sv, &[40, 50]);

        let short_snap = make_g1(
            &json!({"docId": "d1", "expectedEpoch": 1, "snapshotLen": 99, "upTo": null}),
            &[&[1, 2]],
        );
        assert_eq!(
            decode_save_yjs_snapshot_frame(&short_snap).unwrap_err(),
            "binary ipc: snapshot length past end of frame"
        );

        // save_yjs_state_vectors round-trip + truncated state vector
        let sv_frame = make_g1(
            &json!({"expectedEpoch": 1, "entries": [["a", 2], ["b-utf8-✓", 3]]}),
            &[&[1, 2], &[3, 4, 5]],
        );
        let (_, pairs) = decode_save_yjs_state_vectors_frame(&sv_frame).unwrap();
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[1].0, "b-utf8-✓");
        assert_eq!(pairs[1].1, vec![3, 4, 5]);

        let short_sv = make_g1(
            &json!({"expectedEpoch": null, "entries": [["a", 5]]}),
            &[&[1, 2]],
        );
        assert_eq!(
            decode_save_yjs_state_vectors_frame(&short_sv).unwrap_err(),
            "binary ipc: state vector past end of frame"
        );

        // Kpe encoding round-trip check
        let kpe = encode_state_vectors_frame(&pairs);
        assert_eq!(u32::from_le_bytes(kpe[0..4].try_into().unwrap()), 2);
        let id0_len = u32::from_le_bytes(kpe[4..8].try_into().unwrap()) as usize;
        assert_eq!(&kpe[8..8 + id0_len], b"a");

        // DB upsert via save_yjs_state_vectors
        let dir = tempdir().unwrap();
        let mut db = Database::open_vault(dir.path()).unwrap();
        save_yjs_state_vectors(&mut db, &pairs).unwrap();
        let loaded = list_yjs_state_vector_pairs(&db).unwrap();
        assert_eq!(loaded, pairs);
    }
}
