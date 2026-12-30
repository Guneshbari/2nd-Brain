//! Reusable security, identity, budget, cancellation, and activity-recording primitives
//! for external AI agents accessing 2nd Brain through the shared Knowledge API and MCP.
//!
//! Architecture boundary (Stage 6.2.1):
//! - 2nd Brain stores and exposes knowledge; it does NOT execute LLM completions,
//!   discover/test model providers, or proxy consumer OAuth credentials.
//! - Legacy `ai_providers` SQLite tables (if present in existing vaults) are preserved
//!   untouched and are never read or dropped by active code.

use crate::db::Database;
use crate::workspace_core::{
    check_read_permission, check_write_permission, ensure_workspace_tables, now_ms, PermissionMode,
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use uuid::Uuid;

/// Cooperative cancellation handle shared across an external-agent operation.
pub type CancellationFlag = Arc<AtomicBool>;

pub fn new_cancellation_flag() -> CancellationFlag {
    Arc::new(AtomicBool::new(false))
}

pub fn is_cancelled(flag: &CancellationFlag) -> bool {
    flag.load(Ordering::Relaxed)
}

/// Identity and least-privilege grant context for any caller of the Knowledge API
/// (desktop UI, deterministic local operator, MCP client, or CLI).
///
/// Read and write folder scopes are independent:
/// - `read_folders` authorizes reads only (never implies write permission).
/// - `write_folders` authorizes writes only (must be a subset of read scope for MCP callers).
/// - For backward compatibility, when `read_folders` and `write_folders` are both empty,
///   `allowed_folders` is used as the fallback scope.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentPrincipal {
    pub agent_id: String,
    pub display_name: String,
    pub protocol: String, // "desktop" | "operator" | "mcp-stdio" | "cli"
    pub session_id: String,
    pub permission_mode: PermissionMode,
    pub allowed_folders: Vec<String>,
    #[serde(default)]
    pub read_folders: Vec<String>,
    #[serde(default)]
    pub write_folders: Vec<String>,
    /// Empty means "all operations permitted by permission_mode".
    pub allowed_operations: Vec<String>,
}

impl AgentPrincipal {
    pub fn desktop(session_id: impl Into<String>) -> Self {
        Self {
            agent_id: "desktop-user".to_string(),
            display_name: "Desktop User".to_string(),
            protocol: "desktop".to_string(),
            session_id: session_id.into(),
            permission_mode: PermissionMode::Maintenance,
            allowed_folders: Vec::new(),
            read_folders: Vec::new(),
            write_folders: Vec::new(),
            allowed_operations: Vec::new(),
        }
    }

    pub fn read_only(
        agent_id: impl Into<String>,
        display_name: impl Into<String>,
        protocol: impl Into<String>,
        session_id: impl Into<String>,
        read_folders: Vec<String>,
    ) -> Self {
        Self {
            agent_id: agent_id.into(),
            display_name: display_name.into(),
            protocol: protocol.into(),
            session_id: session_id.into(),
            permission_mode: PermissionMode::ReadOnly,
            allowed_folders: read_folders.clone(),
            read_folders,
            write_folders: Vec::new(),
            allowed_operations: Vec::new(),
        }
    }

    pub fn with_independent_scopes(
        agent_id: impl Into<String>,
        display_name: impl Into<String>,
        protocol: impl Into<String>,
        session_id: impl Into<String>,
        read_folders: Vec<String>,
        write_folders: Vec<String>,
    ) -> Self {
        let mode = if write_folders.is_empty() {
            PermissionMode::ReadOnly
        } else {
            PermissionMode::ReadWriteScoped
        };
        Self {
            agent_id: agent_id.into(),
            display_name: display_name.into(),
            protocol: protocol.into(),
            session_id: session_id.into(),
            permission_mode: mode,
            allowed_folders: read_folders.clone(),
            read_folders,
            write_folders,
            allowed_operations: Vec::new(),
        }
    }

    pub fn effective_read_folders(&self) -> &[String] {
        if !self.read_folders.is_empty() {
            &self.read_folders
        } else {
            &self.allowed_folders
        }
    }

    pub fn effective_write_folders(&self) -> &[String] {
        if !self.write_folders.is_empty() {
            &self.write_folders
        } else if !self.read_folders.is_empty() {
            // Explicit read_folders without write_folders MUST NOT imply write permission.
            &[]
        } else {
            &self.allowed_folders
        }
    }

    pub fn actor_label(&self) -> String {
        format!("{}:{}", self.protocol, self.agent_id)
    }

    pub fn allows_operation(&self, op: &str) -> bool {
        self.allowed_operations.is_empty() || self.allowed_operations.iter().any(|a| a == op)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolPermissionScope {
    ReadOnly,
    ScopedWrite,
    Privileged,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub permission_scope: ToolPermissionScope,
    pub requires_approval: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionBudget {
    pub max_steps: u32,
    pub max_reads: u32,
    pub max_writes: u32,
    pub timeout_secs: u64,
}

impl Default for ExecutionBudget {
    fn default() -> Self {
        Self {
            max_steps: 32,
            max_reads: 100,
            max_writes: 25,
            timeout_secs: 60,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentRuntimeError {
    Cancelled(String),
    Timeout(String),
    BudgetExceeded(String),
    PermissionDenied(String),
    ApprovalRequired(String),
}

impl std::fmt::Display for AgentRuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled(m) => write!(f, "operation cancelled: {m}"),
            Self::Timeout(m) => write!(f, "operation timed out: {m}"),
            Self::BudgetExceeded(m) => write!(f, "operation budget exceeded: {m}"),
            Self::PermissionDenied(m) => write!(f, "permission denied: {m}"),
            Self::ApprovalRequired(m) => write!(f, "approval required: {m}"),
        }
    }
}

/// Authorizes an external-agent operation against least-privilege vault permissions,
/// operation allow-lists, and approval gates.
pub fn authorize_tool_call(
    mode: PermissionMode,
    allowed_folders: &[String],
    def: &ToolDefinition,
    target_rel_path: Option<&str>,
    approved: bool,
) -> Result<(), AgentRuntimeError> {
    if (def.requires_approval || def.permission_scope == ToolPermissionScope::Privileged)
        && !approved
    {
        return Err(AgentRuntimeError::ApprovalRequired(format!(
            "operation \"{}\" requires explicit user approval before execution",
            def.name
        )));
    }

    match def.permission_scope {
        ToolPermissionScope::ReadOnly => {
            if let Some(rel) = target_rel_path {
                check_read_permission(mode, allowed_folders, rel)
                    .map_err(AgentRuntimeError::PermissionDenied)?;
            }
            Ok(())
        }
        ToolPermissionScope::ScopedWrite | ToolPermissionScope::Privileged => {
            let Some(rel) = target_rel_path else {
                return Err(AgentRuntimeError::PermissionDenied(format!(
                    "write operation \"{}\" must declare a vault-relative target path",
                    def.name
                )));
            };
            check_write_permission(mode, allowed_folders, rel)
                .map_err(AgentRuntimeError::PermissionDenied)
        }
    }
}

/// Verifies cumulative external-agent steps, reads, and writes stay within `budget`.
pub fn enforce_budget(
    budget: &ExecutionBudget,
    steps_used: u32,
    reads_used: u32,
    writes_used: u32,
) -> Result<(), AgentRuntimeError> {
    if steps_used > budget.max_steps {
        return Err(AgentRuntimeError::BudgetExceeded(format!(
            "steps {steps_used} exceeded max_steps {}",
            budget.max_steps
        )));
    }
    if reads_used > budget.max_reads {
        return Err(AgentRuntimeError::BudgetExceeded(format!(
            "reads {reads_used} exceeded max_reads {}",
            budget.max_reads
        )));
    }
    if writes_used > budget.max_writes {
        return Err(AgentRuntimeError::BudgetExceeded(format!(
            "writes {writes_used} exceeded max_writes {}",
            budget.max_writes
        )));
    }
    Ok(())
}

/// Creates external-agent activity & tool-call audit tables idempotently.
/// Does NOT drop or modify any legacy `ai_providers` table from earlier stages.
pub fn ensure_agent_tables(db: &Database) -> Result<(), String> {
    ensure_workspace_tables(db)?;
    db.conn()
        .execute_batch(
            "
            CREATE TABLE IF NOT EXISTS agent_runs (
                id TEXT PRIMARY KEY,
                source TEXT NOT NULL,
                source_id TEXT,
                provider_id TEXT,
                model TEXT,
                execution_type TEXT NOT NULL,
                status TEXT NOT NULL,
                steps_used INTEGER NOT NULL DEFAULT 0,
                input_tokens INTEGER NOT NULL DEFAULT 0,
                output_tokens INTEGER NOT NULL DEFAULT 0,
                estimated_cost_usd REAL NOT NULL DEFAULT 0.0,
                started_ms INTEGER NOT NULL,
                finished_ms INTEGER,
                error TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_agent_runs_started
                ON agent_runs (started_ms DESC);

            CREATE TABLE IF NOT EXISTS agent_tool_calls (
                id TEXT PRIMARY KEY,
                run_id TEXT NOT NULL,
                tool_name TEXT NOT NULL,
                target_path TEXT,
                decision TEXT NOT NULL,
                approved INTEGER NOT NULL DEFAULT 0,
                ok INTEGER NOT NULL DEFAULT 0,
                error TEXT,
                ts_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_agent_tool_calls_run
                ON agent_tool_calls (run_id, ts_ms ASC);
            ",
        )
        .map_err(|e| format!("failed to initialize agent tables: {e}"))
}

/// Records an external-agent tool/API call outcome for observability and audit correlation.
#[allow(clippy::too_many_arguments)]
pub fn record_tool_call(
    db: &Database,
    run_id: &str,
    tool_name: &str,
    target_path: Option<&str>,
    decision: &str,
    approved: bool,
    ok: bool,
    error: Option<&str>,
) -> Result<String, String> {
    ensure_agent_tables(db)?;
    let id = Uuid::new_v4().to_string();
    db.conn()
        .execute(
            "INSERT INTO agent_tool_calls
                (id, run_id, tool_name, target_path, decision, approved, ok, error, ts_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                run_id,
                tool_name,
                target_path,
                decision,
                if approved { 1i64 } else { 0i64 },
                if ok { 1i64 } else { 0i64 },
                error,
                now_ms()
            ],
        )
        .map_err(|e| format!("failed to record tool call: {e}"))?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn tool_authorization_enforces_scope_and_approval_gates() {
        let read_tool = ToolDefinition {
            name: "read_note".into(),
            description: "Read a note".into(),
            input_schema: serde_json::json!({}),
            permission_scope: ToolPermissionScope::ReadOnly,
            requires_approval: false,
        };
        let write_tool = ToolDefinition {
            name: "write_note".into(),
            description: "Write a note".into(),
            input_schema: serde_json::json!({}),
            permission_scope: ToolPermissionScope::ScopedWrite,
            requires_approval: false,
        };
        let priv_tool = ToolDefinition {
            name: "delete_note".into(),
            description: "Delete a note".into(),
            input_schema: serde_json::json!({}),
            permission_scope: ToolPermissionScope::Privileged,
            requires_approval: true,
        };

        assert!(authorize_tool_call(
            PermissionMode::ReadWriteScoped,
            &["Daily".into()],
            &read_tool,
            Some("Daily/today.md"),
            false
        )
        .is_ok());
        assert!(matches!(
            authorize_tool_call(
                PermissionMode::ReadWriteScoped,
                &["Daily".into()],
                &read_tool,
                Some("Private/secret.md"),
                false
            ),
            Err(AgentRuntimeError::PermissionDenied(_))
        ));
        assert!(matches!(
            authorize_tool_call(
                PermissionMode::ReadOnly,
                &[],
                &write_tool,
                Some("Daily/out.md"),
                false
            ),
            Err(AgentRuntimeError::PermissionDenied(_))
        ));
        assert!(matches!(
            authorize_tool_call(
                PermissionMode::Maintenance,
                &[],
                &priv_tool,
                Some("Daily/out.md"),
                false
            ),
            Err(AgentRuntimeError::ApprovalRequired(_))
        ));
        assert!(authorize_tool_call(
            PermissionMode::Maintenance,
            &[],
            &priv_tool,
            Some("Daily/out.md"),
            true
        )
        .is_ok());
    }

    #[test]
    fn budgets_cancellation_and_legacy_db_compatibility() {
        let budget = ExecutionBudget {
            max_steps: 2,
            max_reads: 5,
            max_writes: 1,
            timeout_secs: 30,
        };
        assert!(enforce_budget(&budget, 2, 5, 1).is_ok());
        assert!(matches!(
            enforce_budget(&budget, 3, 1, 0),
            Err(AgentRuntimeError::BudgetExceeded(_))
        ));
        assert!(matches!(
            enforce_budget(&budget, 1, 6, 0),
            Err(AgentRuntimeError::BudgetExceeded(_))
        ));
        assert!(matches!(
            enforce_budget(&budget, 1, 1, 2),
            Err(AgentRuntimeError::BudgetExceeded(_))
        ));

        let cancel = new_cancellation_flag();
        assert!(!is_cancelled(&cancel));
        cancel.store(true, Ordering::Relaxed);
        assert!(is_cancelled(&cancel));

        // Legacy `ai_providers` rows must NOT be dropped or altered by ensure_agent_tables.
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();
        db.conn()
            .execute_batch(
                "CREATE TABLE ai_providers (id TEXT PRIMARY KEY, label TEXT NOT NULL);
                 INSERT INTO ai_providers (id, label) VALUES ('legacy-1', 'Legacy');",
            )
            .unwrap();
        ensure_agent_tables(&db).unwrap();
        let count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM ai_providers", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        let id = record_tool_call(
            &db,
            "session-1",
            "read_note",
            Some("Daily/a.md"),
            "allow",
            false,
            true,
            None,
        )
        .unwrap();
        assert!(!id.is_empty());
    }
}
