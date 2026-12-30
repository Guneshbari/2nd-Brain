use crate::db::Database;
use crate::notefile::{
    atomic_write_bytes, is_note_extension, parse_note, sha256_hex, validate_rel_path,
};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeEntry {
    pub id: Option<String>,
    pub path: String,
    pub name: String,
    #[serde(rename = "isDir")]
    pub is_dir: bool,
    pub ext: Option<String>,
    pub mtime: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteSearchHit {
    pub id: String,
    pub path: String,
    pub title: Option<String>,
    pub snip: String,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteMeta {
    pub id: String,
    pub path: String,
    pub title: Option<String>,
    pub mtime: i64,
    pub sha256: Option<String>,
    pub frontmatter: Option<JsonValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub src_note_id: String,
    pub dst_note_id: Option<String>,
    pub dst_path_raw: Option<String>,
    pub link_text: Option<String>,
    pub position: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteQuery {
    pub doc_ids: Option<Vec<String>>,
    pub folder: Option<String>,
    pub tag: Option<String>,
    pub modified_since: Option<i64>,
    pub extensions: Option<Vec<String>>,
    pub frontmatter: Option<HashMap<String, String>>,
    pub sort: Option<String>,
    pub limit: Option<usize>,
}

fn file_mtime_ms(abs_path: &Path) -> i64 {
    std::fs::metadata(abs_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(unix)]
fn file_inode_id(abs_path: &Path) -> String {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(abs_path)
        .map(|m| format!("{}:{}", m.dev(), m.ino()))
        .unwrap_or_else(|_| uuid::Uuid::new_v4().to_string())
}

#[cfg(not(unix))]
fn file_inode_id(_abs_path: &Path) -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn index_vault(db: &mut Database, vault_root: &Path) -> Result<usize, String> {
    let t_start = std::time::Instant::now();
    let mut indexed = 0usize;
    let mut folder_writes = 0usize;
    let mut stale = 0usize;
    let mut live_paths = BTreeSet::new();

    for entry in WalkDir::new(vault_root)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".context" && name != ".git" && name != ".obsidian"
        })
        .flatten()
    {
        let abs = entry.path();
        let Ok(rel) = abs.strip_prefix(vault_root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str.is_empty() {
            continue;
        }
        if abs.is_dir() {
            upsert_folder(db, &rel_str)?;
            folder_writes += 1;
        } else if abs.is_file() && is_note_extension(abs) {
            live_paths.insert(rel_str.clone());
            index_single_note(db, vault_root, &rel_str, None)?;
            indexed += 1;
        }
    }

    // Remove deleted notes from index
    let existing: Vec<String> = {
        let mut stmt = db
            .conn()
            .prepare("SELECT path FROM notes")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.filter_map(Result::ok).collect()
    };
    for p in existing {
        if !live_paths.contains(&p) {
            remove_note_from_index(db, &p)?;
            stale += 1;
        }
    }

    flush_deferred_links(db)?;
    log::info!(
        "[index] link rules v1: re-derived links of {} notes",
        indexed
    );
    log::info!(
        "[index] rebuild: {} notes, 0 files to extract, {} folder writes, {} stale, {} ms",
        indexed,
        folder_writes,
        stale,
        t_start.elapsed().as_millis()
    );
    Ok(indexed)
}

pub fn upsert_folder_chain(db: &mut Database, rel_path: &str) -> Result<(), String> {
    let norm = rel_path.replace('\\', "/");
    let mut cur = String::new();
    for seg in norm.split('/').filter(|s| !s.is_empty() && *s != ".") {
        if !cur.is_empty() {
            cur.push('/');
        }
        cur.push_str(seg);
        upsert_folder(db, &cur)?;
    }
    Ok(())
}

fn upsert_folder(db: &mut Database, rel_path: &str) -> Result<(), String> {
    let name = Path::new(rel_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(rel_path);
    let parent_path = Path::new(rel_path)
        .parent()
        .and_then(|p| p.to_str())
        .filter(|s| !s.is_empty());

    let parent_id: Option<String> = if let Some(pp) = parent_path {
        db.conn()
            .query_row("SELECT id FROM folders WHERE path = ?1", [pp], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?
    } else {
        None
    };

    let existing_id: Option<String> = db
        .conn()
        .query_row("SELECT id FROM folders WHERE path = ?1", [rel_path], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    let id = existing_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    db.conn()
        .execute(
            "INSERT INTO folders (id, parent_id, name, path) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET parent_id=excluded.parent_id, name=excluded.name, path=excluded.path",
            params![id, parent_id, name, rel_path],
        )
        .map_err(|e| format!("failed to upsert folder: {e}"))?;
    Ok(())
}

pub fn index_single_note(
    db: &mut Database,
    vault_root: &Path,
    rel_path: &str,
    doc_id_override: Option<&str>,
) -> Result<String, String> {
    let abs = validate_rel_path(vault_root, rel_path)?;
    let content = std::fs::read_to_string(&abs)
        .map_err(|e| format!("failed to read note {rel_path}: {e}"))?;
    let mtime = file_mtime_ms(&abs);
    let file_id = file_inode_id(&abs);
    let parsed = parse_note(rel_path, &content);
    let fm_json = parsed
        .frontmatter
        .as_ref()
        .map(|v| serde_json::to_string(v).unwrap_or_default());

    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;

    // Resolve existing doc_id by path first, then by file_id (rename continuity).
    let existing_by_path: Option<(String, i64)> = tx
        .query_row(
            "SELECT id, rowid FROM notes WHERE path = ?1",
            [rel_path],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    let existing_by_identity: Option<String> = if existing_by_path.is_none() {
        tx.query_row(
            "SELECT doc_id FROM note_file_identity WHERE file_id = ?1 LIMIT 1",
            [&file_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
    } else {
        None
    };

    let doc_id = doc_id_override
        .map(ToString::to_string)
        .or_else(|| existing_by_path.as_ref().map(|(id, _)| id.clone()))
        .or(existing_by_identity)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    if let Some((_, old_rowid)) = existing_by_path {
        tx.execute("DELETE FROM notes_fts WHERE rowid = ?1", [old_rowid])
            .map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE notes SET title = ?1, mtime = ?2, sha256 = ?3, frontmatter = ?4 WHERE id = ?5",
            params![parsed.title, mtime, parsed.sha256, fm_json, doc_id],
        )
        .map_err(|e| e.to_string())?;
    } else {
        tx.execute(
            "INSERT INTO notes (id, path, title, mtime, sha256, frontmatter)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET path=excluded.path, title=excluded.title, mtime=excluded.mtime, sha256=excluded.sha256, frontmatter=excluded.frontmatter",
            params![doc_id, rel_path, parsed.title, mtime, parsed.sha256, fm_json],
        )
        .map_err(|e| e.to_string())?;
    }

    let rowid: i64 = tx
        .query_row("SELECT rowid FROM notes WHERE id = ?1", [&doc_id], |r| {
            r.get(0)
        })
        .map_err(|e| e.to_string())?;

    tx.execute("DELETE FROM notes_fts WHERE rowid = ?1", [rowid])
        .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO notes_fts (rowid, title, body) VALUES (?1, ?2, ?3)",
        params![rowid, parsed.title, parsed.body_for_fts],
    )
    .map_err(|e| e.to_string())?;

    tx.execute(
        "INSERT INTO note_file_identity (doc_id, path, file_id) VALUES (?1, ?2, ?3)
         ON CONFLICT(doc_id) DO UPDATE SET path=excluded.path, file_id=excluded.file_id",
        params![doc_id, rel_path, file_id],
    )
    .map_err(|e| e.to_string())?;

    tx.execute("DELETE FROM note_tags WHERE note_id = ?1", [&doc_id])
        .map_err(|e| e.to_string())?;
    for tag in &parsed.tags {
        tx.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [tag])
            .map_err(|e| e.to_string())?;
        let tag_id: i64 = tx
            .query_row("SELECT id FROM tags WHERE name = ?1", [tag], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT OR IGNORE INTO note_tags (note_id, tag_id) VALUES (?1, ?2)",
            params![doc_id, tag_id],
        )
        .map_err(|e| e.to_string())?;
    }

    tx.execute("DELETE FROM links WHERE src_note_id = ?1", [&doc_id])
        .map_err(|e| e.to_string())?;
    for link in &parsed.links {
        tx.execute(
            "INSERT INTO links (src_note_id, dst_note_id, dst_path_raw, link_text, position)
             VALUES (?1, NULL, ?2, ?3, ?4)",
            params![doc_id, link.raw_target, link.link_text, link.position],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.execute(
        "INSERT OR IGNORE INTO index_flags (name) VALUES ('links_dirty')",
        [],
    )
    .map_err(|e| e.to_string())?;

    tx.commit().map_err(|e| e.to_string())?;
    Ok(doc_id)
}

pub fn flush_deferred_links(db: &mut Database) -> Result<(), String> {
    let notes: Vec<(String, String, Option<String>)> = {
        let mut stmt = db
            .conn()
            .prepare("SELECT id, path, title FROM notes")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(|e| e.to_string())?;
        rows.filter_map(Result::ok).collect()
    };

    let unresolved: Vec<(i64, String)> = {
        let mut stmt = db
            .conn()
            .prepare("SELECT id, dst_path_raw FROM links WHERE dst_path_raw IS NOT NULL")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?;
        rows.filter_map(Result::ok).collect()
    };

    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;

    for (link_id, raw) in unresolved {
        let resolved = resolve_target_in_list(&notes, &raw);
        tx.execute(
            "UPDATE links SET dst_note_id = ?1 WHERE id = ?2",
            params![resolved, link_id],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.execute("DELETE FROM index_flags WHERE name = 'links_dirty'", [])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

fn resolve_target_in_list(notes: &[(String, String, Option<String>)], raw: &str) -> Option<String> {
    let norm = raw.trim().trim_start_matches("./");
    let norm_md = if norm.ends_with(".md") {
        norm.to_string()
    } else {
        format!("{norm}.md")
    };
    let lower = norm.to_lowercase();
    let lower_md = norm_md.to_lowercase();

    for (id, path, _) in notes {
        let p_low = path.to_lowercase();
        if p_low == lower || p_low == lower_md {
            return Some(id.clone());
        }
    }
    for (id, path, title) in notes {
        let stem = Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if stem == lower || title.as_deref().map(str::to_lowercase).as_deref() == Some(&lower) {
            return Some(id.clone());
        }
    }
    None
}

pub fn create_note(
    db: &mut Database,
    vault_root: &Path,
    parent: &str,
    name: &str,
) -> Result<NoteMeta, String> {
    let file_name = if name.contains('.') {
        name.to_string()
    } else {
        format!("{name}.md")
    };
    let rel = if parent.is_empty() || parent == "." {
        file_name
    } else {
        format!("{}/{file_name}", parent.trim_end_matches('/'))
    };
    let abs = validate_rel_path(vault_root, &rel)?;
    if abs.exists() {
        return Err("note already exists".to_string());
    }
    let stem = Path::new(&rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled");
    let initial = format!("# {stem}\n");
    atomic_write_bytes(&abs, initial.as_bytes())?;
    let trimmed_parent = parent.trim_matches('/');
    if !trimmed_parent.is_empty() && trimmed_parent != "." {
        upsert_folder_chain(db, trimmed_parent)?;
    }
    index_single_note(db, vault_root, &rel, None)?;
    flush_deferred_links(db)?;
    get_note_meta(db, &rel)?.ok_or_else(|| "could not index the note that was written".to_string())
}

pub fn read_note(vault_root: &Path, rel_path: &str) -> Result<String, String> {
    let abs = validate_rel_path(vault_root, rel_path)?;
    std::fs::read_to_string(&abs).map_err(|e| format!("failed to read note: {e}"))
}

pub fn write_note(
    db: &mut Database,
    vault_root: &Path,
    rel_path: &str,
    content: &str,
    doc_id: Option<&str>,
    expected_sha: Option<&str>,
) -> Result<NoteMeta, String> {
    let abs = validate_rel_path(vault_root, rel_path)?;
    if let Some(exp) = expected_sha {
        if abs.exists() {
            let current_bytes =
                std::fs::read(&abs).map_err(|e| format!("failed to read existing note: {e}"))?;
            let current_sha = sha256_hex(&current_bytes);
            if current_sha != exp {
                return Err(format!(
                    "conflict: expected sha256 {exp}, found {current_sha}"
                ));
            }
        }
    }
    atomic_write_bytes(&abs, content.as_bytes())?;
    index_single_note(db, vault_root, rel_path, doc_id)?;
    flush_deferred_links(db)?;
    get_note_meta(db, rel_path)?
        .ok_or_else(|| "could not index the note that was written".to_string())
}

pub fn write_note_if_missing(
    db: &mut Database,
    vault_root: &Path,
    rel_path: &str,
    content: &str,
    doc_id: Option<&str>,
) -> Result<bool, String> {
    let abs = validate_rel_path(vault_root, rel_path)?;
    if abs.exists() {
        return Ok(false);
    }
    atomic_write_bytes(&abs, content.as_bytes())?;
    index_single_note(db, vault_root, rel_path, doc_id)?;
    flush_deferred_links(db)?;
    Ok(true)
}

pub fn delete_note(db: &mut Database, vault_root: &Path, rel_path: &str) -> Result<(), String> {
    let abs = validate_rel_path(vault_root, rel_path)?;
    if abs.is_file() {
        std::fs::remove_file(&abs).map_err(|e| format!("failed to delete file: {e}"))?;
    } else if abs.is_dir() {
        std::fs::remove_dir_all(&abs).map_err(|e| format!("failed to delete directory: {e}"))?;
    }
    remove_note_from_index(db, rel_path)?;
    flush_deferred_links(db)?;
    Ok(())
}

pub fn rename_note(
    db: &mut Database,
    vault_root: &Path,
    from: &str,
    to: &str,
) -> Result<NoteMeta, String> {
    let abs_from = validate_rel_path(vault_root, from)?;
    let abs_to = validate_rel_path(vault_root, to)?;
    if !abs_from.exists() {
        return Err("source path does not exist".to_string());
    }
    if abs_to.exists() {
        return Err("destination already exists".to_string());
    }
    if let Some(parent) = abs_to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let old_doc_id: Option<String> = db
        .conn()
        .query_row("SELECT id FROM notes WHERE path = ?1", [from], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;

    std::fs::rename(&abs_from, &abs_to).map_err(|e| format!("rename failed: {e}"))?;
    remove_note_from_index(db, from)?;
    index_single_note(db, vault_root, to, old_doc_id.as_deref())?;
    flush_deferred_links(db)?;
    get_note_meta(db, to)?.ok_or_else(|| "renamed note missing from index".to_string())
}

fn remove_note_from_index(db: &mut Database, rel_path: &str) -> Result<(), String> {
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;

    let row: Option<(String, i64)> = tx
        .query_row(
            "SELECT id, rowid FROM notes WHERE path = ?1",
            [rel_path],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    if let Some((doc_id, rowid)) = row {
        tx.execute("DELETE FROM notes_fts WHERE rowid = ?1", [rowid])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM note_tags WHERE note_id = ?1", [&doc_id])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM links WHERE src_note_id = ?1", [&doc_id])
            .map_err(|e| e.to_string())?;
        tx.execute(
            "DELETE FROM note_file_identity WHERE doc_id = ?1",
            [&doc_id],
        )
        .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM notes WHERE id = ?1", [&doc_id])
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_note_meta(db: &Database, rel_path: &str) -> Result<Option<NoteMeta>, String> {
    db.conn()
        .query_row(
            "SELECT id, path, title, mtime, sha256, frontmatter FROM notes WHERE path = ?1",
            [rel_path],
            |r| {
                let fm_raw: Option<String> = r.get(5)?;
                let fm = fm_raw.and_then(|s| serde_json::from_str(&s).ok());
                Ok(NoteMeta {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    title: r.get(2)?,
                    mtime: r.get(3)?,
                    sha256: r.get(4)?,
                    frontmatter: fm,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
}

pub fn search_notes(db: &Database, query: &str) -> Result<Vec<NoteSearchHit>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT n.id, n.path, n.title, snippet(notes_fts, 1, char(1), char(2), '…', 12) AS snip, bm25(notes_fts) AS score
             FROM notes_fts
             JOIN notes n ON n.rowid = notes_fts.rowid
             WHERE notes_fts MATCH ?1
             ORDER BY bm25(notes_fts)
             LIMIT 100",
        )
        .map_err(|e| format!("failed to prepare search query: {e}"))?;

    let rows = stmt
        .query_map([trimmed], |r| {
            Ok(NoteSearchHit {
                id: r.get(0)?,
                path: r.get(1)?,
                title: r.get(2)?,
                snip: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                score: r.get(4)?,
            })
        })
        .map_err(|e| format!("search failed: {e}"))?;

    Ok(rows.filter_map(Result::ok).collect())
}

pub fn query_notes(db: &Database, query: &NoteQuery) -> Result<Vec<NoteMeta>, String> {
    let mut sql = String::from(
        "SELECT DISTINCT n.id, n.path, n.title, n.mtime, n.sha256, n.frontmatter FROM notes n WHERE 1=1",
    );
    let mut params_vec: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(doc_ids) = &query.doc_ids {
        if doc_ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders: Vec<String> = doc_ids
            .iter()
            .map(|id| {
                params_vec.push(rusqlite::types::Value::Text(id.clone()));
                format!("?{}", params_vec.len())
            })
            .collect();
        sql.push_str(&format!(" AND n.id IN ({})", placeholders.join(",")));
    }

    if let Some(folder) = &query.folder {
        let prefix = format!("{}/%", folder.trim_end_matches('/'));
        params_vec.push(rusqlite::types::Value::Text(prefix));
        sql.push_str(&format!(" AND n.path LIKE ?{}", params_vec.len()));
    }

    if let Some(tag) = &query.tag {
        params_vec.push(rusqlite::types::Value::Text(tag.clone()));
        sql.push_str(&format!(
            " AND EXISTS (SELECT 1 FROM note_tags nt JOIN tags t ON t.id = nt.tag_id WHERE nt.note_id = n.id AND t.name = ?{} COLLATE NOCASE)",
            params_vec.len()
        ));
    }

    if let Some(since) = query.modified_since {
        params_vec.push(rusqlite::types::Value::Integer(since));
        sql.push_str(&format!(" AND n.mtime >= ?{}", params_vec.len()));
    }

    if let Some(fm_filters) = &query.frontmatter {
        for (k, v) in fm_filters {
            params_vec.push(rusqlite::types::Value::Text(k.clone()));
            let k_idx = params_vec.len();
            params_vec.push(rusqlite::types::Value::Text(v.clone()));
            let v_idx = params_vec.len();
            sql.push_str(&format!(
                " AND json_valid(n.frontmatter) AND EXISTS (SELECT 1 FROM json_each(n.frontmatter) j WHERE j.key = ?{k_idx} AND CAST(j.value AS TEXT) = ?{v_idx})"
            ));
        }
    }

    let order_clause = match query.sort.as_deref() {
        Some("title") => " ORDER BY n.title ASC",
        Some("mtime_desc") => " ORDER BY n.mtime DESC",
        Some("mtime_asc") => " ORDER BY n.mtime ASC",
        _ => " ORDER BY n.path ASC",
    };
    sql.push_str(order_clause);
    let limit = query.limit.unwrap_or(500).min(5000);
    sql.push_str(&format!(" LIMIT {limit}"));

    let mut stmt = db.conn().prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params_vec), |r| {
            let fm_raw: Option<String> = r.get(5)?;
            let fm = fm_raw.and_then(|s| serde_json::from_str(&s).ok());
            Ok(NoteMeta {
                id: r.get(0)?,
                path: r.get(1)?,
                title: r.get(2)?,
                mtime: r.get(3)?,
                sha256: r.get(4)?,
                frontmatter: fm,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut out: Vec<NoteMeta> = rows.filter_map(Result::ok).collect();
    if let Some(exts) = &query.extensions {
        let lower_exts: Vec<String> = exts.iter().map(|e| e.to_lowercase()).collect();
        out.retain(|n| {
            Path::new(&n.path)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| lower_exts.contains(&e.to_lowercase()))
                .unwrap_or(false)
        });
    }
    Ok(out)
}

pub fn get_backlinks(db: &Database, note_id: &str) -> Result<Vec<JsonValue>, String> {
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT n.id, n.path, n.title, l.link_text, l.position
             FROM links l
             JOIN notes n ON n.id = l.src_note_id
             WHERE l.dst_note_id = ?1
             ORDER BY n.title",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([note_id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "path": r.get::<_, String>(1)?,
                "title": r.get::<_, Option<String>>(2)?,
                "linkText": r.get::<_, Option<String>>(3)?,
                "position": r.get::<_, i64>(4)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn graph_edges(db: &Database) -> Result<Vec<GraphEdge>, String> {
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT DISTINCT src_note_id, dst_note_id, dst_path_raw, link_text, position
             FROM links
             ORDER BY src_note_id, position",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(GraphEdge {
                src_note_id: r.get(0)?,
                dst_note_id: r.get(1)?,
                dst_path_raw: r.get(2)?,
                link_text: r.get(3)?,
                position: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn graph_edges_for(db: &Database, note_ids: &[String]) -> Result<Vec<GraphEdge>, String> {
    if note_ids.is_empty() {
        return Ok(Vec::new());
    }
    let all = graph_edges(db)?;
    Ok(all
        .into_iter()
        .filter(|e| {
            note_ids.contains(&e.src_note_id)
                || e.dst_note_id
                    .as_ref()
                    .map(|d| note_ids.contains(d))
                    .unwrap_or(false)
        })
        .collect())
}

pub fn resolve_wikilink(db: &Database, name: &str) -> Result<Option<String>, String> {
    let mut stmt = db
        .conn()
        .prepare("SELECT id, path, title FROM notes")
        .map_err(|e| e.to_string())?;
    let notes: Vec<(String, String, Option<String>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if let Some(id) = resolve_target_in_list(&notes, name) {
        return Ok(notes
            .into_iter()
            .find(|(nid, _, _)| nid == &id)
            .map(|(_, p, _)| p));
    }
    Ok(None)
}

pub fn list_tags(db: &Database) -> Result<Vec<String>, String> {
    let mut stmt = db
        .conn()
        .prepare("SELECT name FROM tags ORDER BY name ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn list_property_keys(db: &Database) -> Result<Vec<String>, String> {
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT DISTINCT j.key FROM notes n, json_each(n.frontmatter) j
             WHERE json_valid(n.frontmatter) ORDER BY j.key ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn list_property_values(db: &Database, key: &str) -> Result<Vec<String>, String> {
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT DISTINCT CAST(j.value AS TEXT) FROM notes n, json_each(n.frontmatter) j
             WHERE json_valid(n.frontmatter) AND j.key = ?1 ORDER BY 1 ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([key], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn list_note_titles(db: &Database) -> Result<Vec<JsonValue>, String> {
    let mut stmt = db
        .conn()
        .prepare("SELECT id, path, title FROM notes ORDER BY path ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "path": r.get::<_, String>(1)?,
                "title": r.get::<_, Option<String>>(2)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn list_tree(db: &Database) -> Result<Vec<TreeEntry>, String> {
    let mut out = Vec::new();
    let mut f_stmt = db
        .conn()
        .prepare("SELECT id, name, path FROM folders ORDER BY path ASC")
        .map_err(|e| e.to_string())?;
    let folders = f_stmt
        .query_map([], |r| {
            Ok(TreeEntry {
                id: Some(r.get(0)?),
                name: r.get(1)?,
                path: r.get(2)?,
                is_dir: true,
                ext: None,
                mtime: None,
            })
        })
        .map_err(|e| e.to_string())?;
    out.extend(folders.filter_map(Result::ok));

    let mut n_stmt = db
        .conn()
        .prepare("SELECT id, path, mtime FROM notes ORDER BY path ASC")
        .map_err(|e| e.to_string())?;
    let notes = n_stmt
        .query_map([], |r| {
            let id: String = r.get(0)?;
            let path: String = r.get(1)?;
            let mtime: Option<i64> = r.get(2)?;
            let name = Path::new(&path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&path)
                .to_string();
            let ext = Path::new(&path)
                .extension()
                .and_then(|s| s.to_str())
                .map(ToString::to_string);
            Ok(TreeEntry {
                id: Some(id),
                path,
                name,
                is_dir: false,
                ext,
                mtime,
            })
        })
        .map_err(|e| e.to_string())?;
    out.extend(notes.filter_map(Result::ok));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn note_crud_search_backlinks_tags_and_rename_preserve_doc_id() {
        let dir = tempdir().unwrap();
        let mut db = Database::open_vault(dir.path()).unwrap();

        let n1 = create_note(&mut db, dir.path(), "", "Alpha").unwrap();
        let n2 = write_note(
            &mut db,
            dir.path(),
            "Beta.md",
            "---\ntitle: Beta\ntags: [rust, graph]\nstatus: draft\n---\nLinks to [[Alpha]] #local\n",
            None,
            None,
        )
        .unwrap();

        // FTS5 search
        let hits = search_notes(&db, "Alpha").unwrap();
        assert!(!hits.is_empty());

        // Backlinks
        let backlinks = get_backlinks(&db, &n1.id).unwrap();
        assert_eq!(backlinks.len(), 1);
        assert_eq!(backlinks[0]["id"], n2.id);

        // Tags & NoteQuery
        assert_eq!(list_tags(&db).unwrap(), vec!["graph", "local", "rust"]);
        let mut fm = HashMap::new();
        fm.insert("status".to_string(), "draft".to_string());
        let q_hits = query_notes(
            &db,
            &NoteQuery {
                tag: Some("RUST".to_string()),
                frontmatter: Some(fm),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(q_hits.len(), 1);
        assert_eq!(q_hits[0].path, "Beta.md");

        // Rename preserves doc_id
        let renamed = rename_note(&mut db, dir.path(), "Beta.md", "sub/BetaRenamed.md").unwrap();
        assert_eq!(renamed.id, n2.id);
        assert_eq!(renamed.path, "sub/BetaRenamed.md");

        // Optimistic concurrency expected_sha mismatch
        let err = write_note(
            &mut db,
            dir.path(),
            "sub/BetaRenamed.md",
            "overwrite",
            None,
            Some("deadbeef"),
        )
        .unwrap_err();
        assert!(err.contains("conflict"));

        // Delete removes from disk and index
        delete_note(&mut db, dir.path(), "sub/BetaRenamed.md").unwrap();
        assert!(get_note_meta(&db, "sub/BetaRenamed.md").unwrap().is_none());
    }

    #[test]
    fn upsert_folder_chain_and_create_note_in_nested_folder_appear_in_tree() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Database::open_vault(dir.path()).unwrap();

        std::fs::create_dir_all(dir.path().join("Projects/Deep")).unwrap();
        upsert_folder_chain(&mut db, "Projects/Deep").unwrap();

        let created = create_note(&mut db, dir.path(), "Projects/Deep", "Plan").unwrap();
        assert_eq!(created.path, "Projects/Deep/Plan.md");

        let tree = list_tree(&db).unwrap();
        let paths: Vec<&str> = tree.iter().map(|e| e.path.as_str()).collect();
        assert!(paths.contains(&"Projects"));
        assert!(paths.contains(&"Projects/Deep"));
        assert!(paths.contains(&"Projects/Deep/Plan.md"));
    }
}
