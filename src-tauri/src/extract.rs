use crate::db::Database;
use crate::notefile::sha256_hex;
use quick_xml::events::Event;
use quick_xml::Reader;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use zip::ZipArchive;

/// Verified `files.text_status` values from original SQLite DDL comment (`0x1bad576`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStatus {
    Pending,
    Ok,
    SkippedSize,
    Unsupported,
    Error,
}

impl TextStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ok => "ok",
            Self::SkippedSize => "skipped_size",
            Self::Unsupported => "unsupported",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRow {
    pub id: String,
    pub path: String,
    pub ext: Option<String>,
    pub kind: Option<String>,
    pub size: i64,
    pub mtime: i64,
    pub sha256: Option<String>,
    pub text_sha: Option<String>,
    pub text_status: Option<String>,
    pub indexed_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSearchHit {
    pub path: String,
    pub name: String,
    pub snip: String,
    pub score: f64,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Verified `files.kind` categories from `.rodata` (`0x1bb2367`).
pub fn classify_kind(ext: &str) -> &'static str {
    match ext {
        "docx" | "doc" | "odt" | "rtf" => "office-doc",
        "xlsx" | "xls" | "ods" | "csv" | "tsv" => "spreadsheet",
        "pptx" | "ppt" | "odp" => "presentation",
        "mp3" | "wav" | "m4a" | "ogg" | "aac" | "flac" => "audio",
        "mp4" | "m4v" | "mov" | "webm" | "mkv" => "video",
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "bmp" | "ico" | "tif" | "tiff" | "webp" => "image",
        "zip" | "tar" | "tgz" | "gz" | "7z" | "rar" => "archive",
        "pdf" => "pdf",
        "py" | "rs" | "go" | "sh" | "sql" | "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx"
        | "json" | "yml" | "yaml" | "toml" | "xml" | "css" | "c" | "cpp" | "h" | "java" => "code",
        "txt" | "md" | "mdx" | "htm" | "html" | "log" => "text",
        _ => "other",
    }
}

fn extract_xml_text(xml_bytes: &[u8]) -> Result<String, String> {
    let mut reader = Reader::from_reader(xml_bytes);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut parts = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Text(e)) => {
                if let Ok(decoded) = e.unescape() {
                    let s = decoded.trim();
                    if !s.is_empty() {
                        parts.push(s.to_string());
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("xml parse error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(parts.join(" "))
}

fn read_zip_entry(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Vec<u8>, String> {
    let mut entry = archive.by_name(name).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    entry.read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

pub fn extract_docx_text(bytes: &[u8]) -> Result<String, String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let xml = read_zip_entry(&mut archive, "word/document.xml")?;
    extract_xml_text(&xml)
}

pub fn extract_xlsx_text(bytes: &[u8]) -> Result<String, String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut chunks = Vec::new();

    if let Ok(shared) = read_zip_entry(&mut archive, "xl/sharedStrings.xml") {
        let t = extract_xml_text(&shared)?;
        if !t.is_empty() {
            chunks.push(t);
        }
    }

    let mut sheet_names: Vec<String> = archive
        .file_names()
        .filter(|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml"))
        .map(ToString::to_string)
        .collect();
    sheet_names.sort();

    for name in sheet_names {
        if let Ok(xml) = read_zip_entry(&mut archive, &name) {
            let t = extract_xml_text(&xml)?;
            if !t.is_empty() {
                chunks.push(t);
            }
        }
    }

    Ok(chunks.join("\n"))
}

pub fn extract_pptx_text(bytes: &[u8]) -> Result<String, String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut slide_names: Vec<String> = archive
        .file_names()
        .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))
        .map(ToString::to_string)
        .collect();
    slide_names.sort();

    let mut chunks = Vec::new();
    for name in slide_names {
        if let Ok(xml) = read_zip_entry(&mut archive, &name) {
            let t = extract_xml_text(&xml)?;
            if !t.is_empty() {
                chunks.push(t);
            }
        }
    }
    Ok(chunks.join("\n"))
}

/// Extracts searchable plain text according to extension.
/// Returns `(TextStatus, Option<body_text>)`.
pub fn extract_text_for_bytes(ext: &str, bytes: &[u8]) -> (TextStatus, Option<String>) {
    match ext {
        "docx" => match extract_docx_text(bytes) {
            Ok(t) => (TextStatus::Ok, Some(t)),
            Err(_) => (TextStatus::Error, None),
        },
        "xlsx" => match extract_xlsx_text(bytes) {
            Ok(t) => (TextStatus::Ok, Some(t)),
            Err(_) => (TextStatus::Error, None),
        },
        "pptx" => match extract_pptx_text(bytes) {
            Ok(t) => (TextStatus::Ok, Some(t)),
            Err(_) => (TextStatus::Error, None),
        },
        "csv" | "tsv" | "txt" | "json" | "yml" | "yaml" | "toml" | "xml" | "py" | "rs" | "go"
        | "sh" | "sql" | "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "css" | "c" | "cpp"
        | "h" | "java" | "log" => match std::str::from_utf8(bytes) {
            Ok(s) => (TextStatus::Ok, Some(s.to_string())),
            Err(_) => (TextStatus::Error, None),
        },
        _ => (TextStatus::Unsupported, None),
    }
}

/// Indexes a file row into `files`, caches extracted text by content SHA-256 in `file_text`,
/// and updates `files_fts`. Reuses cached `file_text` when `sha256` is already present.
///
/// NOTE: The original backend byte threshold for `TextStatus::SkippedSize` is **Unknown**
/// (see `STAGE-3-FILE-INTELLIGENCE-AUDIT.md`), so `index_file` passes `None` rather than
/// inventing a constant. Use `index_file_with_limit` when a verified cap is available.
pub fn index_file(db: &mut Database, rel_path: &str, abs_path: &Path) -> Result<FileRow, String> {
    index_file_with_limit(db, rel_path, abs_path, None)
}

pub fn index_file_with_limit(
    db: &mut Database,
    rel_path: &str,
    abs_path: &Path,
    max_extract_bytes: Option<u64>,
) -> Result<FileRow, String> {
    let meta = std::fs::metadata(abs_path).map_err(|e| format!("failed to stat file: {e}"))?;
    let size = meta.len() as i64;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let ext = abs_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let kind = classify_kind(&ext).to_string();
    let now = now_ms();
    let name = abs_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(rel_path)
        .to_string();

    if let Some(cap) = max_extract_bytes {
        if meta.len() > cap {
            let tx = db
                .conn_mut()
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|e| e.to_string())?;
            let existing_id: Option<(String, i64)> = tx
                .query_row(
                    "SELECT id, rowid FROM files WHERE path = ?1",
                    [rel_path],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let id = existing_id
                .as_ref()
                .map(|(id, _)| id.clone())
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            if let Some((_, old_rowid)) = existing_id {
                tx.execute("DELETE FROM files_fts WHERE rowid = ?1", [old_rowid])
                    .map_err(|e| e.to_string())?;
            }
            tx.execute(
                "INSERT INTO files (id, path, ext, kind, size, mtime, sha256, text_sha, text_status, indexed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, NULL, ?7, ?8)
                 ON CONFLICT(path) DO UPDATE SET
                   ext=excluded.ext,
                   kind=excluded.kind,
                   size=excluded.size,
                   mtime=excluded.mtime,
                   sha256=NULL,
                   text_sha=NULL,
                   text_status=excluded.text_status,
                   indexed_at=excluded.indexed_at",
                params![
                    &id,
                    rel_path,
                    if ext.is_empty() { None::<String> } else { Some(ext.clone()) },
                    &kind,
                    size,
                    mtime,
                    TextStatus::SkippedSize.as_str(),
                    now,
                ],
            )
            .map_err(|e| e.to_string())?;
            let rowid: i64 = tx
                .query_row("SELECT rowid FROM files WHERE path = ?1", [rel_path], |r| {
                    r.get(0)
                })
                .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO files_fts (rowid, name, body) VALUES (?1, ?2, '')",
                params![rowid, &name],
            )
            .map_err(|e| e.to_string())?;
            tx.commit().map_err(|e| e.to_string())?;

            return Ok(FileRow {
                id,
                path: rel_path.to_string(),
                ext: if ext.is_empty() { None } else { Some(ext) },
                kind: Some(kind),
                size,
                mtime,
                sha256: None,
                text_sha: None,
                text_status: Some(TextStatus::SkippedSize.as_str().to_string()),
                indexed_at: now,
            });
        }
    }

    let bytes = std::fs::read(abs_path).map_err(|e| format!("failed to read file: {e}"))?;
    let sha = sha256_hex(&bytes);

    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;

    // Check content-addressed cache before re-extracting.
    let cached_body: Option<String> = tx
        .query_row(
            "SELECT body FROM file_text WHERE sha256 = ?1",
            [&sha],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    let (status, text_sha, fts_body) = if let Some(body) = cached_body {
        (TextStatus::Ok, Some(sha.clone()), body)
    } else {
        let (st, extracted) = extract_text_for_bytes(&ext, &bytes);
        if let Some(body) = extracted {
            let chars = body.chars().count() as i64;
            tx.execute(
                "INSERT OR IGNORE INTO file_text (sha256, chars, body, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![&sha, chars, &body, now],
            )
            .map_err(|e| e.to_string())?;
            (st, Some(sha.clone()), body)
        } else {
            (st, None, String::new())
        }
    };

    let existing_id: Option<(String, i64)> = tx
        .query_row(
            "SELECT id, rowid FROM files WHERE path = ?1",
            [rel_path],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    let id = existing_id
        .as_ref()
        .map(|(id, _)| id.clone())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    if let Some((_, old_rowid)) = existing_id {
        tx.execute("DELETE FROM files_fts WHERE rowid = ?1", [old_rowid])
            .map_err(|e| e.to_string())?;
    }

    tx.execute(
        "INSERT INTO files (id, path, ext, kind, size, mtime, sha256, text_sha, text_status, indexed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(path) DO UPDATE SET
           ext=excluded.ext,
           kind=excluded.kind,
           size=excluded.size,
           mtime=excluded.mtime,
           sha256=excluded.sha256,
           text_sha=excluded.text_sha,
           text_status=excluded.text_status,
           indexed_at=excluded.indexed_at",
        params![
            &id,
            rel_path,
            if ext.is_empty() { None::<String> } else { Some(ext.clone()) },
            &kind,
            size,
            mtime,
            &sha,
            &text_sha,
            status.as_str(),
            now,
        ],
    )
    .map_err(|e| e.to_string())?;

    let rowid: i64 = tx
        .query_row("SELECT rowid FROM files WHERE path = ?1", [rel_path], |r| {
            r.get(0)
        })
        .map_err(|e| e.to_string())?;

    tx.execute(
        "INSERT INTO files_fts (rowid, name, body) VALUES (?1, ?2, ?3)",
        params![rowid, &name, &fts_body],
    )
    .map_err(|e| e.to_string())?;

    tx.commit().map_err(|e| e.to_string())?;

    Ok(FileRow {
        id,
        path: rel_path.to_string(),
        ext: if ext.is_empty() { None } else { Some(ext) },
        kind: Some(kind),
        size,
        mtime,
        sha256: Some(sha),
        text_sha,
        text_status: Some(status.as_str().to_string()),
        indexed_at: now,
    })
}

pub fn get_file_text(db: &Database, rel_path: &str) -> Result<Option<String>, String> {
    db.conn()
        .query_row(
            "SELECT ft.body FROM files f JOIN file_text ft ON ft.sha256 = f.text_sha WHERE f.path = ?1",
            [rel_path],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
}

pub fn list_file_rows(db: &Database) -> Result<Vec<FileRow>, String> {
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, path, ext, kind, size, mtime, sha256, text_sha, text_status, indexed_at
             FROM files ORDER BY path ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(FileRow {
                id: r.get(0)?,
                path: r.get(1)?,
                ext: r.get(2)?,
                kind: r.get(3)?,
                size: r.get(4)?,
                mtime: r.get(5)?,
                sha256: r.get(6)?,
                text_sha: r.get(7)?,
                text_status: r.get(8)?,
                indexed_at: r.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn search_files(db: &Database, query: &str) -> Result<Vec<FileSearchHit>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT f.path, files_fts.name,
                    snippet(files_fts, 1, '<mark>', '</mark>', '\u{2026}', 18),
                    bm25(files_fts)
             FROM files_fts
             JOIN files f ON f.rowid = files_fts.rowid
             WHERE files_fts MATCH ?1
             ORDER BY bm25(files_fts) ASC
             LIMIT 50",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([q], |r| {
            Ok(FileSearchHit {
                path: r.get(0)?,
                name: r.get(1)?,
                snip: r.get(2)?,
                score: r.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn prune_orphaned_file_texts(db: &Database) -> Result<usize, String> {
    db.conn()
        .execute(
            "DELETE FROM file_text WHERE sha256 NOT IN (SELECT text_sha FROM files WHERE text_sha IS NOT NULL)",
            [],
        )
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    fn make_zip(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            for (name, body) in entries {
                zw.start_file(*name, opts).unwrap();
                zw.write_all(body.as_bytes()).unwrap();
            }
            zw.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn extracts_docx_xlsx_and_pptx_ooxml_text() {
        let docx = make_zip(&[(
            "word/document.xml",
            "<w:document><w:body><w:p><w:r><w:t>Hello DOCX</w:t></w:r></w:p></w:body></w:document>",
        )]);
        assert_eq!(extract_docx_text(&docx).unwrap(), "Hello DOCX");

        let xlsx = make_zip(&[
            ("xl/sharedStrings.xml", "<sst><si><t>Revenue</t></si></sst>"),
            (
                "xl/worksheets/sheet1.xml",
                "<worksheet><sheetData><row><c><v>4200</v></c></row></sheetData></worksheet>",
            ),
        ]);
        let xlsx_text = extract_xlsx_text(&xlsx).unwrap();
        assert!(xlsx_text.contains("Revenue"));
        assert!(xlsx_text.contains("4200"));

        let pptx = make_zip(&[(
            "ppt/slides/slide1.xml",
            "<p:sld><a:t>Roadmap Slide</a:t></p:sld>",
        )]);
        assert_eq!(extract_pptx_text(&pptx).unwrap(), "Roadmap Slide");
    }

    #[test]
    fn indexes_file_uses_sha256_cache_searches_and_prunes() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();

        let docx = make_zip(&[(
            "word/document.xml",
            "<w:document><w:t>Quarterly Strategy Alpha</w:t></w:document>",
        )]);
        let p1 = tmp.path().join("report1.docx");
        let p2 = tmp.path().join("report2.docx");
        std::fs::write(&p1, &docx).unwrap();
        std::fs::write(&p2, &docx).unwrap();

        let row1 = index_file(&mut db, "report1.docx", &p1).unwrap();
        let row2 = index_file(&mut db, "report2.docx", &p2).unwrap();
        assert_eq!(row1.kind.as_deref(), Some("office-doc"));
        assert_eq!(row1.text_status.as_deref(), Some("ok"));
        assert_eq!(row1.text_sha, row2.text_sha);

        // Only one cached row in `file_text` for both identical files.
        let cached_count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM file_text", [], |r| r.get(0))
            .unwrap();
        assert_eq!(cached_count, 1);

        assert_eq!(
            get_file_text(&db, "report1.docx").unwrap().as_deref(),
            Some("Quarterly Strategy Alpha")
        );
        let hits = search_files(&db, "Strategy").unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(list_file_rows(&db).unwrap().len(), 2);

        // Unsupported binary format records `text_status = "unsupported"`.
        let bin = tmp.path().join("clip.bin");
        std::fs::write(&bin, [1, 2, 3, 4]).unwrap();
        let bin_row = index_file(&mut db, "clip.bin", &bin).unwrap();
        assert_eq!(bin_row.text_status.as_deref(), Some("unsupported"));

        assert_eq!(prune_orphaned_file_texts(&db).unwrap(), 0);
    }

    #[test]
    fn skipped_size_avoids_reading_when_caller_supplies_limit() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let big = tmp.path().join("notes.txt");
        std::fs::write(&big, "0123456789abcdef").unwrap();

        let row = index_file_with_limit(&mut db, "notes.txt", &big, Some(8)).unwrap();
        assert_eq!(row.text_status.as_deref(), Some("skipped_size"));
        assert!(row.sha256.is_none());
        assert!(row.text_sha.is_none());
        assert!(get_file_text(&db, "notes.txt").unwrap().is_none());
    }
}
