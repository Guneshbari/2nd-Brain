//! Shared infrastructure for Knowledge Workspace Setup, Optimizer, and Autonomous Operators.
//!
//! Provides:
//! - Vault-scoped SQLite tables (`workspace_audit_log`, `optimizer_runs`, `operators`, `operator_runs`).
//! - Least-privilege permission checks and protected-path enforcement.
//! - SHA-256 optimistic concurrency helpers.

use crate::db::Database;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn file_sha256(abs_path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(abs_path)
        .map_err(|e| format!("failed to read {}: {e}", abs_path.display()))?;
    Ok(sha256_bytes(&bytes))
}

/// Returns true for internal or binary-managed vault segments that Setup, Optimizer,
/// and Operators must never walk, modify, or delete.
pub fn is_protected_rel(rel_path: &str) -> bool {
    let normalized = rel_path.replace('\\', "/");
    normalized.trim_start_matches('/').split('/').any(|seg| {
        matches!(
            seg,
            ".context" | ".git" | "attachments" | ".obsidian" | ".trash"
        )
    })
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    #[default]
    ReadOnly,
    ReadWriteScoped,
    Maintenance,
}

impl PermissionMode {
    pub fn parse_strict(s: &str) -> Result<Self, String> {
        match s {
            "read_only" => Ok(Self::ReadOnly),
            "read_write_scoped" => Ok(Self::ReadWriteScoped),
            "maintenance" => Ok(Self::Maintenance),
            other => Err(format!(
                "invalid permission mode \"{other}\": expected read_only, read_write_scoped, or maintenance"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::ReadWriteScoped => "read_write_scoped",
            Self::Maintenance => "maintenance",
        }
    }
}

/// Validates a vault-relative folder path (no traversal, NUL bytes, leading/absolute roots,
/// or protected segments).
pub fn validate_rel_folder(folder: &str) -> Result<String, String> {
    let trimmed = folder.trim();
    if trimmed.is_empty() {
        return Err("folder path cannot be empty".to_string());
    }
    if trimmed.contains('\0') {
        return Err("invalid folder path: contains NUL byte".to_string());
    }
    let normalized = trimmed.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err(format!("folder path must be vault-relative: \"{folder}\""));
    }
    let clean = normalized.trim_matches('/').to_string();
    if clean.is_empty() {
        return Err("folder path cannot be empty".to_string());
    }
    if clean
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(format!("invalid folder path segment in \"{folder}\""));
    }
    if is_protected_rel(&clean) {
        return Err(format!(
            "refusing to authorize protected folder: \"{clean}\""
        ));
    }
    Ok(clean)
}

fn path_in_folders(normalized_rel: &str, allowed_folders: &[String]) -> bool {
    allowed_folders.iter().any(|folder| {
        let f = folder.replace('\\', "/").trim_matches('/').to_string();
        if f.is_empty() {
            return false;
        }
        normalized_rel == f || normalized_rel.starts_with(&format!("{f}/"))
    })
}

fn normalize_rel_target(rel_path: &str) -> Result<String, String> {
    if rel_path.contains('\0') {
        return Err("invalid target path".to_string());
    }
    let normalized = rel_path.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err("invalid target path".to_string());
    }
    let clean = normalized.trim_start_matches('/').to_string();
    if clean.is_empty()
        || clean
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err("invalid target path".to_string());
    }
    if is_protected_rel(&clean) {
        return Err(format!("refusing to access protected path: {clean}"));
    }
    Ok(clean)
}

/// Checks whether an operation with `mode` and `allowed_folders` may read `rel_path`.
///
/// - Always rejects traversal, invalid paths, and protected segments.
/// - In `ReadWriteScoped` mode, `allowed_folders` must be non-empty and must contain `rel_path`.
/// - In `ReadOnly` / `Maintenance` modes, if `allowed_folders` is non-empty, reads are
///   restricted to those folders as well (least privilege).
pub fn check_read_permission(
    mode: PermissionMode,
    allowed_folders: &[String],
    rel_path: &str,
) -> Result<(), String> {
    let normalized = normalize_rel_target(rel_path)?;
    match mode {
        PermissionMode::ReadWriteScoped => {
            if allowed_folders.is_empty() {
                return Err("read permission denied: no folders are authorized".to_string());
            }
            if !path_in_folders(&normalized, allowed_folders) {
                return Err(format!(
                    "read permission denied: \"{normalized}\" is outside authorized folders"
                ));
            }
            Ok(())
        }
        PermissionMode::ReadOnly | PermissionMode::Maintenance => {
            if !allowed_folders.is_empty() && !path_in_folders(&normalized, allowed_folders) {
                return Err(format!(
                    "read permission denied: \"{normalized}\" is outside authorized folders"
                ));
            }
            Ok(())
        }
    }
}

/// Checks whether an operation with `mode` and optional `allowed_folders` may write to `rel_path`.
pub fn check_write_permission(
    mode: PermissionMode,
    allowed_folders: &[String],
    rel_path: &str,
) -> Result<(), String> {
    let normalized = normalize_rel_target(rel_path)?;
    match mode {
        PermissionMode::ReadOnly => {
            Err("permission denied: operator/agent is in read-only mode".to_string())
        }
        PermissionMode::ReadWriteScoped => {
            if allowed_folders.is_empty() {
                return Err("permission denied: no writable folders are authorized".to_string());
            }
            if !path_in_folders(&normalized, allowed_folders) {
                return Err(format!(
                    "permission denied: \"{normalized}\" is outside authorized folders"
                ));
            }
            Ok(())
        }
        PermissionMode::Maintenance => Ok(()),
    }
}

/// Normalizes an actor label (from `AgentPrincipal::actor_label()` or historical audit rows)
/// into `(transport, agent_id)`. Unknown or unstructured actors are never fabricated into a
/// known transport.
pub fn classify_actor(actor: &str) -> (String, Option<String>) {
    let trimmed = actor.trim();
    if trimmed.is_empty() {
        return ("unknown".to_string(), None);
    }
    if let Some((prefix, rest)) = trimmed.split_once(':') {
        let id = rest.trim();
        let agent_id = if id.is_empty() {
            None
        } else {
            Some(id.to_string())
        };
        let transport = match prefix.trim().to_ascii_lowercase().as_str() {
            "desktop" => "desktop",
            "mcp-stdio" | "mcp-http" | "mcp" => "mcp",
            "rest" => "rest",
            "cli" => "cli",
            "operator" => "operator",
            _ => "unknown",
        };
        return (transport.to_string(), agent_id);
    }
    ("unknown".to_string(), Some(trimmed.to_string()))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogEntry {
    pub id: i64,
    pub ts_ms: i64,
    pub actor: String,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub agent_id: Option<String>,
    pub module: String,
    pub action: String,
    pub target_path: Option<String>,
    pub decision: String,
    pub outcome: String,
    pub detail: Option<String>,
}

/// Creates the shared tables used by Setup, Optimizer, and Operators idempotently.
pub fn ensure_workspace_tables(db: &Database) -> Result<(), String> {
    db.conn()
        .execute_batch(
            "
            CREATE TABLE IF NOT EXISTS workspace_audit_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ts_ms INTEGER NOT NULL,
                actor TEXT NOT NULL,
                module TEXT NOT NULL,
                action TEXT NOT NULL,
                target_path TEXT,
                decision TEXT NOT NULL,
                outcome TEXT NOT NULL,
                detail TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_workspace_audit_ts
                ON workspace_audit_log (ts_ms DESC);

            CREATE TABLE IF NOT EXISTS optimizer_runs (
                id TEXT PRIMARY KEY,
                ts_ms INTEGER NOT NULL,
                scope TEXT NOT NULL,
                total_files INTEGER NOT NULL,
                total_bytes INTEGER NOT NULL,
                fail_count INTEGER NOT NULL,
                warn_count INTEGER NOT NULL,
                info_count INTEGER NOT NULL,
                score INTEGER NOT NULL,
                findings_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_optimizer_runs_ts
                ON optimizer_runs (ts_ms DESC);

            CREATE TABLE IF NOT EXISTS operators (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                workflow TEXT NOT NULL,
                objective TEXT NOT NULL,
                instructions TEXT NOT NULL,
                prompt TEXT NOT NULL,
                cadence TEXT NOT NULL,
                cron_expr TEXT,
                enabled INTEGER NOT NULL DEFAULT 1,
                permission_mode TEXT NOT NULL DEFAULT 'read_only',
                allowed_folders_json TEXT NOT NULL DEFAULT '[]',
                max_reads INTEGER NOT NULL DEFAULT 50,
                max_writes INTEGER NOT NULL DEFAULT 30,
                max_housekeeping INTEGER NOT NULL DEFAULT 10,
                output_folder TEXT NOT NULL DEFAULT 'Daily',
                next_run_ms INTEGER,
                last_run_ms INTEGER,
                last_status TEXT,
                created_ms INTEGER NOT NULL,
                updated_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS operator_runs (
                id TEXT PRIMARY KEY,
                operator_id TEXT NOT NULL,
                started_ms INTEGER NOT NULL,
                finished_ms INTEGER,
                status TEXT NOT NULL,
                summary TEXT,
                output_path TEXT,
                reads_used INTEGER NOT NULL DEFAULT 0,
                writes_used INTEGER NOT NULL DEFAULT 0,
                error TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_operator_runs_op_ts
                ON operator_runs (operator_id, started_ms DESC);
            ",
        )
        .map_err(|e| format!("failed to initialize workspace tables: {e}"))
}

#[allow(clippy::too_many_arguments)]
pub fn log_audit(
    db: &Database,
    actor: &str,
    module: &str,
    action: &str,
    target_path: Option<&str>,
    decision: &str,
    outcome: &str,
    detail: Option<&str>,
) -> Result<(), String> {
    ensure_workspace_tables(db)?;
    db.conn()
        .execute(
            "INSERT INTO workspace_audit_log
                (ts_ms, actor, module, action, target_path, decision, outcome, detail)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                now_ms(),
                actor,
                module,
                action,
                target_path,
                decision,
                outcome,
                detail
            ],
        )
        .map_err(|e| format!("failed to write audit log: {e}"))?;
    Ok(())
}

pub fn list_audit_log(db: &Database, limit: usize) -> Result<Vec<AuditLogEntry>, String> {
    ensure_workspace_tables(db)?;
    let lim = limit.clamp(1, 500) as i64;
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, ts_ms, actor, module, action, target_path, decision, outcome, detail
             FROM workspace_audit_log
             ORDER BY ts_ms DESC, id DESC
             LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([lim], |r| {
            let actor: String = r.get(2)?;
            let (transport, agent_id) = classify_actor(&actor);
            Ok(AuditLogEntry {
                id: r.get(0)?,
                ts_ms: r.get(1)?,
                actor,
                transport,
                agent_id,
                module: r.get(3)?,
                action: r.get(4)?,
                target_path: r.get(5)?,
                decision: r.get(6)?,
                outcome: r.get(7)?,
                detail: r.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Returns audit log entries strictly scoped to `folder_path` using canonical path matching
/// (exact equality or `<folder_path>/` prefix after slash normalization). Never matches
/// sibling prefixes like `Projects/alpha-2` for `Projects/alpha`, and excludes entries with
/// no `target_path`.
pub fn list_audit_log_for_folder(
    db: &Database,
    folder_path: &str,
    limit: usize,
) -> Result<Vec<AuditLogEntry>, String> {
    ensure_workspace_tables(db)?;
    let clean = validate_rel_folder(folder_path)?;
    let prefix = format!("{clean}/");
    let lim = limit.clamp(1, 500);
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, ts_ms, actor, module, action, target_path, decision, outcome, detail
             FROM workspace_audit_log
             WHERE target_path IS NOT NULL
             ORDER BY ts_ms DESC, id DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            let actor: String = r.get(2)?;
            let (transport, agent_id) = classify_actor(&actor);
            Ok(AuditLogEntry {
                id: r.get(0)?,
                ts_ms: r.get(1)?,
                actor,
                transport,
                agent_id,
                module: r.get(3)?,
                action: r.get(4)?,
                target_path: r.get(5)?,
                decision: r.get(6)?,
                outcome: r.get(7)?,
                detail: r.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        let entry = row.map_err(|e| e.to_string())?;
        let Some(ref target) = entry.target_path else {
            continue;
        };
        let norm = target.replace('\\', "/");
        let norm_trimmed = norm.trim_start_matches('/').trim_end_matches('/');
        if norm_trimmed == clean || norm_trimmed.starts_with(&prefix) {
            out.push(entry);
            if out.len() >= lim {
                break;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn permission_checks_enforce_least_privilege_and_protected_paths() {
        assert!(
            check_write_permission(PermissionMode::ReadOnly, &[], "Daily/2026-12-30.md").is_err()
        );
        assert!(check_write_permission(
            PermissionMode::ReadWriteScoped,
            &["Daily".into()],
            "Daily/2026-12-30.md"
        )
        .is_ok());
        assert!(check_write_permission(
            PermissionMode::ReadWriteScoped,
            &["Daily".into()],
            "Context/me.md"
        )
        .is_err());
        assert!(
            check_write_permission(PermissionMode::Maintenance, &[], ".context/config.json")
                .is_err()
        );
        assert!(
            check_write_permission(PermissionMode::Maintenance, &[], "attachments/photo.png")
                .is_err()
        );
        assert!(check_write_permission(PermissionMode::Maintenance, &[], "../escape.md").is_err());

        // Read permissions & strict validation
        assert_eq!(
            PermissionMode::parse_strict("read_write_scoped").unwrap(),
            PermissionMode::ReadWriteScoped
        );
        assert!(PermissionMode::parse_strict("admin").is_err());
        assert!(validate_rel_folder("Daily/2026").is_ok());
        assert!(validate_rel_folder("../outside").is_err());
        assert!(validate_rel_folder("/abs").is_err());
        assert!(validate_rel_folder(".context").is_err());

        assert!(check_read_permission(
            PermissionMode::ReadWriteScoped,
            &["Daily".into()],
            "Daily/note.md"
        )
        .is_ok());
        assert!(check_read_permission(
            PermissionMode::ReadWriteScoped,
            &["Daily".into()],
            "Projects/secret.md"
        )
        .is_err());
        assert!(
            check_read_permission(PermissionMode::ReadWriteScoped, &[], "Daily/note.md").is_err()
        );
        assert!(check_read_permission(PermissionMode::ReadOnly, &[], "Projects/plan.md").is_ok());
        assert!(check_read_permission(
            PermissionMode::ReadOnly,
            &["Daily".into()],
            "Projects/plan.md"
        )
        .is_err());
        assert!(
            check_read_permission(PermissionMode::ReadOnly, &[], ".context/config.json").is_err()
        );
    }

    #[test]
    fn audit_log_persists_and_orders_newest_first() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();
        log_audit(
            &db,
            "user",
            "setup",
            "init",
            Some("CLAUDE.md"),
            "allow",
            "ok",
            Some("created"),
        )
        .unwrap();
        log_audit(
            &db,
            "operator:daily",
            "operator",
            "write",
            Some("Daily/2026-12-30.md"),
            "allow",
            "ok",
            None,
        )
        .unwrap();
        let logs = list_audit_log(&db, 10).unwrap();
        assert_eq!(logs.len(), 2);
        assert_eq!(logs[0].action, "write");
        assert_eq!(logs[1].action, "init");
    }

    #[test]
    fn classify_actor_and_folder_scoped_audit_isolation() {
        assert_eq!(
            classify_actor("desktop:desktop-user"),
            ("desktop".into(), Some("desktop-user".into()))
        );
        assert_eq!(
            classify_actor("mcp-stdio:claude"),
            ("mcp".into(), Some("claude".into()))
        );
        assert_eq!(
            classify_actor("cli:codex"),
            ("cli".into(), Some("codex".into()))
        );
        assert_eq!(
            classify_actor("operator:daily"),
            ("operator".into(), Some("daily".into()))
        );
        assert_eq!(
            classify_actor("custom-script"),
            ("unknown".into(), Some("custom-script".into()))
        );
        assert_eq!(classify_actor(""), ("unknown".into(), None));

        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();
        log_audit(
            &db,
            "desktop:desktop-user",
            "projects",
            "a_root",
            Some("Projects/alpha"),
            "allow",
            "ok",
            None,
        )
        .unwrap();
        log_audit(
            &db,
            "mcp-stdio:claude",
            "knowledge",
            "a_note",
            Some("Projects/alpha/notes/spec.md"),
            "allow",
            "ok",
            None,
        )
        .unwrap();
        log_audit(
            &db,
            "cli:codex",
            "projects",
            "a2_sibling",
            Some("Projects/alpha-2/README.md"),
            "allow",
            "ok",
            None,
        )
        .unwrap();
        log_audit(
            &db,
            "mcp-stdio:cursor",
            "projects",
            "b_note",
            Some("Projects/beta/project.json"),
            "allow",
            "ok",
            None,
        )
        .unwrap();
        log_audit(
            &db,
            "legacy-user",
            "setup",
            "unassoc",
            None,
            "allow",
            "ok",
            None,
        )
        .unwrap();

        let alpha = list_audit_log_for_folder(&db, "Projects/alpha", 20).unwrap();
        assert_eq!(alpha.len(), 2);
        assert_eq!(alpha[0].action, "a_note");
        assert_eq!(alpha[0].transport, "mcp");
        assert_eq!(alpha[0].agent_id.as_deref(), Some("claude"));
        assert_eq!(alpha[1].action, "a_root");
        assert_eq!(alpha[1].transport, "desktop");

        let beta = list_audit_log_for_folder(&db, "Projects/beta", 20).unwrap();
        assert_eq!(beta.len(), 1);
        assert_eq!(beta[0].action, "b_note");

        let all = list_audit_log(&db, 20).unwrap();
        assert_eq!(all.len(), 5);
        assert_eq!(all[0].action, "unassoc");
        assert_eq!(all[0].transport, "unknown");
    }
}
