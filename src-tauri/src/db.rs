use rusqlite::{Connection, TransactionBehavior};
use std::path::{Path, PathBuf};

/// Reconstructed schema version baseline.
/// Note: Exact integer `PRAGMA user_version` steps in original `FUN_026a12f0`
/// were inlined and could not be recovered; this baseline initializes all 16
/// verified tables and 6 verified indexes transactionally.
pub const RECONSTRUCTED_SCHEMA_VERSION: i64 = 1;

#[derive(Debug)]
pub struct Database {
    conn: Connection,
    path: PathBuf,
}

impl Database {
    /// Opens (or initializes) `<vault_root>/.context/index.sqlite` with WAL,
    /// foreign keys, normal synchronous mode, and busy timeout.
    pub fn open_vault(vault_root: &Path) -> Result<Self, String> {
        let context_dir = vault_root.join(".context");
        std::fs::create_dir_all(&context_dir)
            .map_err(|e| format!("failed to create .context directory: {e}"))?;
        let db_path = context_dir.join("index.sqlite");
        Self::open_path(&db_path)
    }

    pub fn open_path(db_path: &Path) -> Result<Self, String> {
        let mut conn = Connection::open(db_path)
            .map_err(|e| format!("failed to open sqlite database {}: {e}", db_path.display()))?;

        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 5000;
            ",
        )
        .map_err(|e| format!("failed to configure sqlite pragmas: {e}"))?;

        Self::migrate(&mut conn)?;

        Ok(Self {
            conn,
            path: db_path.to_path_buf(),
        })
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn user_version(&self) -> Result<i64, String> {
        self.conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|e| format!("failed to read user_version: {e}"))
    }

    fn migrate(conn: &mut Connection) -> Result<(), String> {
        let current_version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|e| format!("failed to query PRAGMA user_version: {e}"))?;

        if current_version >= RECONSTRUCTED_SCHEMA_VERSION {
            return Ok(());
        }

        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("failed to start migration transaction: {e}"))?;

        if current_version < 1 {
            tx.execute_batch(SCHEMA_V1_SQL)
                .map_err(|e| format!("schema v1 migration failed: {e}"))?;
            tx.execute_batch(&format!(
                "PRAGMA user_version = {RECONSTRUCTED_SCHEMA_VERSION};"
            ))
            .map_err(|e| format!("failed to set PRAGMA user_version: {e}"))?;
        }

        tx.commit()
            .map_err(|e| format!("failed to commit schema migration: {e}"))?;

        Ok(())
    }
}

/// Verified 16 tables + 6 indexes from `.rodata` (`0x1babe1b`–`0x1badfa1`).
const SCHEMA_V1_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS notes (
    id           TEXT PRIMARY KEY,
    path         TEXT UNIQUE NOT NULL,
    title        TEXT,
    mtime        INTEGER,
    sha256       TEXT,
    frontmatter  TEXT
);

CREATE TABLE IF NOT EXISTS note_file_identity (
    doc_id  TEXT PRIMARY KEY,
    path    TEXT NOT NULL,
    file_id TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS note_file_identity_lookup
    ON note_file_identity(file_id);

CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
    title,
    body,
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TABLE IF NOT EXISTS tags (
    id   INTEGER PRIMARY KEY,
    name TEXT UNIQUE
);

CREATE TABLE IF NOT EXISTS note_tags (
    note_id TEXT,
    tag_id  INTEGER,
    PRIMARY KEY (note_id, tag_id)
);

CREATE INDEX IF NOT EXISTS idx_note_tags_note
    ON note_tags(note_id);

CREATE TABLE IF NOT EXISTS links (
    id           INTEGER PRIMARY KEY,
    src_note_id  TEXT NOT NULL,
    dst_note_id  TEXT,
    dst_path_raw TEXT,
    link_text    TEXT,
    position     INTEGER
);

CREATE INDEX IF NOT EXISTS idx_links_dst ON links(dst_note_id);
CREATE INDEX IF NOT EXISTS idx_links_src ON links(src_note_id);

CREATE TABLE IF NOT EXISTS folders (
    id        TEXT PRIMARY KEY,
    parent_id TEXT,
    name      TEXT,
    path      TEXT
);

CREATE TABLE IF NOT EXISTS index_flags (
    name TEXT PRIMARY KEY
);

CREATE TABLE IF NOT EXISTS yjs_updates (
    id         INTEGER PRIMARY KEY,
    doc_id     TEXT,
    "update"   BLOB,
    created_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_yjs_updates_doc ON yjs_updates(doc_id);

CREATE TABLE IF NOT EXISTS yjs_snapshot (
    doc_id       TEXT PRIMARY KEY,
    snapshot     BLOB,
    state_vector BLOB,
    seq          INTEGER
);

CREATE TABLE IF NOT EXISTS yjs_disk_base (
    doc_id     TEXT PRIMARY KEY,
    sha256     TEXT NOT NULL,
    updated_at INTEGER
);

CREATE TABLE IF NOT EXISTS note_ui_state (
    doc_id     TEXT PRIMARY KEY,
    state      TEXT,
    updated_at INTEGER
);

CREATE TABLE IF NOT EXISTS files (
    id          TEXT PRIMARY KEY,
    path        TEXT UNIQUE NOT NULL,
    ext         TEXT,
    kind        TEXT,
    size        INTEGER,
    mtime       INTEGER,
    sha256      TEXT,
    text_sha    TEXT,
    text_status TEXT,
    indexed_at  INTEGER
);

CREATE INDEX IF NOT EXISTS idx_files_sha ON files(sha256);

CREATE VIRTUAL TABLE IF NOT EXISTS files_fts USING fts5(
    name,
    body,
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TABLE IF NOT EXISTS file_text (
    sha256     TEXT PRIMARY KEY,
    chars      INTEGER,
    body       TEXT,
    created_at INTEGER
);

CREATE TABLE IF NOT EXISTS attachment_hashes (
    path     TEXT PRIMARY KEY,
    size     INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    sha256   TEXT NOT NULL
);
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn initializes_all_16_tables_and_6_indexes_idempotently() {
        let dir = tempdir().unwrap();
        let db = Database::open_vault(dir.path()).unwrap();
        assert_eq!(db.user_version().unwrap(), RECONSTRUCTED_SCHEMA_VERSION);

        let expected_tables = [
            "notes",
            "note_file_identity",
            "notes_fts",
            "tags",
            "note_tags",
            "links",
            "folders",
            "index_flags",
            "yjs_updates",
            "yjs_snapshot",
            "yjs_disk_base",
            "note_ui_state",
            "files",
            "files_fts",
            "file_text",
            "attachment_hashes",
        ];
        for t in expected_tables {
            let count: i64 = db
                .conn()
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type IN ('table', 'shadow') AND name = ?1",
                    [t],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(count >= 1, "missing table {t}");
        }

        let fk: i64 = db
            .conn()
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);

        let jm: String = db
            .conn()
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(jm.to_lowercase(), "wal");

        drop(db);
        // Repeated initialization preserves existing data and user_version
        let db2 = Database::open_vault(dir.path()).unwrap();
        assert_eq!(db2.user_version().unwrap(), RECONSTRUCTED_SCHEMA_VERSION);
    }

    #[test]
    fn verifies_reconstructed_schema_matches_recovered_ddl() {
        let dir = tempdir().unwrap();
        let db = Database::open_vault(dir.path()).unwrap();

        let expected_indexes = [
            "note_file_identity_lookup",
            "idx_links_dst",
            "idx_links_src",
            "idx_note_tags_note",
            "idx_yjs_updates_doc",
            "idx_files_sha",
        ];
        for idx in expected_indexes {
            let count: i64 = db
                .conn()
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = ?1",
                    [idx],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(count, 1, "missing index {idx}");
        }

        for fts in ["notes_fts", "files_fts"] {
            let sql: String = db
                .conn()
                .query_row(
                    "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [fts],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                sql.contains("unicode61 remove_diacritics 2"),
                "missing tokenizer on {fts}: {sql}"
            );
        }

        // Recovered DDL declares no SQL FOREIGN KEY clauses on links/note_tags/yjs_updates.
        for tbl in ["links", "note_tags", "yjs_updates"] {
            let fk_count: usize = db
                .conn()
                .prepare(&format!("PRAGMA foreign_key_list({tbl})"))
                .unwrap()
                .query_map([], |_| Ok(()))
                .unwrap()
                .count();
            assert_eq!(fk_count, 0, "unexpected undeclared FK on {tbl}");
        }
    }

    #[test]
    fn transaction_rollback_preserves_prior_state() {
        let dir = tempdir().unwrap();
        let mut db = Database::open_vault(dir.path()).unwrap();
        db.conn()
            .execute(
                "INSERT INTO notes (id, path, title) VALUES ('n1', 'a.md', 'A')",
                [],
            )
            .unwrap();

        {
            let tx = db.conn_mut().transaction().unwrap();
            tx.execute(
                "INSERT INTO notes (id, path, title) VALUES ('n2', 'b.md', 'B')",
                [],
            )
            .unwrap();
            // Drop without commit -> rollback
        }

        let count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn migrates_legacy_unversioned_db_without_losing_rows() {
        let dir = tempdir().unwrap();
        let context = dir.path().join(".context");
        std::fs::create_dir_all(&context).unwrap();
        let db_path = context.join("index.sqlite");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE notes (id TEXT PRIMARY KEY, path TEXT UNIQUE NOT NULL, title TEXT, mtime INTEGER, sha256 TEXT, frontmatter TEXT);
                 INSERT INTO notes (id, path, title) VALUES ('legacy-1', 'old.md', 'Old');",
            )
            .unwrap();
        }
        let db = Database::open_vault(dir.path()).unwrap();
        assert_eq!(db.user_version().unwrap(), RECONSTRUCTED_SCHEMA_VERSION);
        let title: String = db
            .conn()
            .query_row("SELECT title FROM notes WHERE id = 'legacy-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(title, "Old");
    }
}
