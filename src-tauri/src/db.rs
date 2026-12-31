use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Centralized SQLite schema version (Stage 6.16).
/// - v1: 16 core tables + 6 indexes.
/// - v2: All 5 extension module schemas (`workspace_core`, `ai_runtime`,
///   `projects`, `remote_auth`, `knowledge_sync`) + additive `project_decisions`
///   linking columns, recorded in `schema_migrations`.
pub const RECONSTRUCTED_SCHEMA_VERSION: i64 = 2;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ForeignKeyViolation {
    pub table: String,
    pub rowid: i64,
    pub parent: String,
    pub fkid: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityReport {
    /// "healthy" | "integrity_failure" | "foreign_key_violation" | "execution_error"
    pub status: String,
    pub integrity_messages: Vec<String>,
    pub foreign_key_violations: Vec<ForeignKeyViolation>,
    pub schema_version: i64,
    pub checked_ms: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedMigration {
    pub version: i64,
    pub name: String,
    pub applied_ms: i64,
}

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

        Self::migrate_v1(&mut conn)?;

        let db = Self {
            conn,
            path: db_path.to_path_buf(),
        };
        db.migrate_extensions_v2()?;
        Ok(db)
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

    pub fn applied_migrations(&self) -> Result<Vec<AppliedMigration>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT version, name, applied_ms FROM schema_migrations ORDER BY version ASC")
            .map_err(|e| format!("failed to query schema_migrations: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok(AppliedMigration {
                    version: r.get(0)?,
                    name: r.get(1)?,
                    applied_ms: r.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    /// Read-only database integrity check (`PRAGMA integrity_check` + `PRAGMA foreign_key_check`).
    /// Never modifies or repairs database contents.
    pub fn verify_integrity(&self) -> IntegrityReport {
        let checked_ms = crate::workspace_core::now_ms();
        let schema_version = self.user_version().unwrap_or(-1);

        let integrity_messages = match self.conn.prepare("PRAGMA integrity_check") {
            Ok(mut stmt) => match stmt.query_map([], |r| r.get::<_, String>(0)) {
                Ok(rows) => rows.filter_map(Result::ok).collect::<Vec<_>>(),
                Err(e) => {
                    return IntegrityReport {
                        status: "execution_error".into(),
                        integrity_messages: Vec::new(),
                        foreign_key_violations: Vec::new(),
                        schema_version,
                        checked_ms,
                        error: Some(format!("PRAGMA integrity_check failed: {e}")),
                    }
                }
            },
            Err(e) => {
                return IntegrityReport {
                    status: "execution_error".into(),
                    integrity_messages: Vec::new(),
                    foreign_key_violations: Vec::new(),
                    schema_version,
                    checked_ms,
                    error: Some(format!("failed to prepare PRAGMA integrity_check: {e}")),
                }
            }
        };

        let integrity_ok =
            integrity_messages.len() == 1 && integrity_messages[0].eq_ignore_ascii_case("ok");

        let foreign_key_violations = match self.conn.prepare("PRAGMA foreign_key_check") {
            Ok(mut stmt) => match stmt.query_map([], |r| {
                Ok(ForeignKeyViolation {
                    table: r.get(0)?,
                    rowid: r.get(1)?,
                    parent: r.get(2)?,
                    fkid: r.get(3)?,
                })
            }) {
                Ok(rows) => rows.filter_map(Result::ok).collect::<Vec<_>>(),
                Err(e) => {
                    return IntegrityReport {
                        status: "execution_error".into(),
                        integrity_messages,
                        foreign_key_violations: Vec::new(),
                        schema_version,
                        checked_ms,
                        error: Some(format!("PRAGMA foreign_key_check failed: {e}")),
                    }
                }
            },
            Err(e) => {
                return IntegrityReport {
                    status: "execution_error".into(),
                    integrity_messages,
                    foreign_key_violations: Vec::new(),
                    schema_version,
                    checked_ms,
                    error: Some(format!("failed to prepare PRAGMA foreign_key_check: {e}")),
                }
            }
        };

        let status = if !integrity_ok {
            "integrity_failure"
        } else if !foreign_key_violations.is_empty() {
            "foreign_key_violation"
        } else {
            "healthy"
        };

        IntegrityReport {
            status: status.into(),
            integrity_messages,
            foreign_key_violations,
            schema_version,
            checked_ms,
            error: None,
        }
    }

    fn migrate_v1(conn: &mut Connection) -> Result<(), String> {
        let current_version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|e| format!("failed to query PRAGMA user_version: {e}"))?;

        if current_version > RECONSTRUCTED_SCHEMA_VERSION {
            return Err(format!(
                "unsupported future database schema version {current_version} (max supported: {RECONSTRUCTED_SCHEMA_VERSION})"
            ));
        }

        if current_version >= 1 {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS schema_migrations (
                    version    INTEGER PRIMARY KEY,
                    name       TEXT NOT NULL,
                    applied_ms INTEGER NOT NULL
                );",
            )
            .map_err(|e| format!("failed to ensure schema_migrations: {e}"))?;
            return Ok(());
        }

        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("failed to start migration transaction: {e}"))?;

        tx.execute_batch(SCHEMA_V1_SQL)
            .map_err(|e| format!("schema v1 migration failed: {e}"))?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version    INTEGER PRIMARY KEY,
                name       TEXT NOT NULL,
                applied_ms INTEGER NOT NULL
            );",
        )
        .map_err(|e| format!("failed to create schema_migrations: {e}"))?;
        tx.execute(
            "INSERT OR REPLACE INTO schema_migrations (version, name, applied_ms) VALUES (1, 'core_schema_v1', ?1)",
            [crate::workspace_core::now_ms()],
        )
        .map_err(|e| format!("failed to record schema v1 migration: {e}"))?;
        tx.execute_batch("PRAGMA user_version = 1;")
            .map_err(|e| format!("failed to set PRAGMA user_version = 1: {e}"))?;

        tx.commit()
            .map_err(|e| format!("failed to commit schema v1 migration: {e}"))?;

        Ok(())
    }

    /// Centralized v2 migration bringing all 5 extension modules under `PRAGMA user_version = 2`
    /// atomically without duplicating DDL or nesting transactions.
    fn migrate_extensions_v2(&self) -> Result<(), String> {
        let current_version = self.user_version()?;
        if current_version >= 2 {
            return Ok(());
        }

        self.conn
            .execute_batch("BEGIN IMMEDIATE;")
            .map_err(|e| format!("failed to start v2 migration transaction: {e}"))?;

        let result = (|| -> Result<(), String> {
            crate::workspace_core::ensure_workspace_tables(self)?;
            crate::ai_runtime::ensure_agent_tables(self)?;
            crate::projects::ensure_project_tables(self)?;
            crate::remote_auth::ensure_remote_tables(self)?;
            let _ = crate::knowledge_sync::ensure_sync_tables(self)?;
            self.conn
                .execute(
                    "INSERT OR REPLACE INTO schema_migrations (version, name, applied_ms) VALUES (2, 'extension_tables_v2', ?1)",
                    [crate::workspace_core::now_ms()],
                )
                .map_err(|e| format!("failed to record schema v2 migration: {e}"))?;
            self.conn
                .execute_batch("PRAGMA user_version = 2;")
                .map_err(|e| format!("failed to set PRAGMA user_version = 2: {e}"))?;
            Ok(())
        })();

        match result {
            Ok(()) => self
                .conn
                .execute_batch("COMMIT;")
                .map_err(|e| format!("failed to commit v2 migration: {e}")),
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(format!("schema v2 migration failed and rolled back: {err}"))
            }
        }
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

    #[test]
    fn stage_616_centralized_migrations_future_version_guard_and_integrity_checks() {
        let dir = tempdir().unwrap();
        let db = Database::open_vault(dir.path()).unwrap();
        assert_eq!(db.user_version().unwrap(), 2);

        // Both v1 and v2 migrations are recorded and idempotent.
        let migrations = db.applied_migrations().unwrap();
        assert_eq!(migrations.len(), 2);
        assert_eq!(migrations[0].version, 1);
        assert_eq!(migrations[1].version, 2);

        // Extension tables exist immediately on open without lazy ensure_* calls.
        for tbl in [
            "workspace_audit_log",
            "operators",
            "agent_runs",
            "projects",
            "project_decisions",
            "remote_access_config",
            "knowledge_change_log",
            "knowledge_sync_conflicts",
        ] {
            let cnt: i64 = db
                .conn()
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [tbl],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(cnt, 1, "missing centralized v2 extension table: {tbl}");
        }

        // Healthy DB reports "healthy".
        let report = db.verify_integrity();
        assert_eq!(report.status, "healthy");
        assert!(report.foreign_key_violations.is_empty());
        assert_eq!(report.schema_version, 2);

        // Deliberate foreign-key violation is detected without mutating DB.
        db.conn()
            .execute_batch(
                "CREATE TABLE fk_parent (id INTEGER PRIMARY KEY);
                 CREATE TABLE fk_child (id INTEGER PRIMARY KEY, pid INTEGER REFERENCES fk_parent(id));
                 PRAGMA foreign_keys = OFF;
                 INSERT INTO fk_child (id, pid) VALUES (1, 9999);
                 PRAGMA foreign_keys = ON;",
            )
            .unwrap();
        let fk_report = db.verify_integrity();
        assert_eq!(fk_report.status, "foreign_key_violation");
        assert!(!fk_report.foreign_key_violations.is_empty());

        // Unsupported future schema version is rejected cleanly.
        drop(db);
        let future_dir = tempdir().unwrap();
        let f_db = future_dir.path().join(".context/index.sqlite");
        std::fs::create_dir_all(f_db.parent().unwrap()).unwrap();
        {
            let conn = Connection::open(&f_db).unwrap();
            conn.execute_batch("PRAGMA user_version = 99;").unwrap();
        }
        let err = Database::open_vault(future_dir.path()).unwrap_err();
        assert!(err.contains("unsupported future database schema version 99"));
    }
}
