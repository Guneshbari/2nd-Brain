//! Shared, provider-independent AI execution interface for 2nd Brain.
//!
//! Designed to serve Autonomous Knowledge Operators, future desktop assistant features,
//! and external MCP clients through one authorization, budget, and observability layer.
//!
//! Security guarantees:
//! - Raw API keys are NEVER stored in SQLite; `AiProviderConfig` stores only `keychain_ref`.
//! - Every tool call passes through `authorize_tool_call`, reusing `workspace_core` permissions.
//! - Privileged or approval-required tools fail closed unless explicitly approved.
//! - Test doubles live strictly under `#[cfg(test)]`.

use crate::db::Database;
use crate::workspace_core::{
    check_read_permission, check_write_permission, ensure_workspace_tables, now_ms, PermissionMode,
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Cooperative cancellation handle shared across an agent run and its provider/tool calls.
pub type CancellationFlag = Arc<AtomicBool>;

pub fn new_cancellation_flag() -> CancellationFlag {
    Arc::new(AtomicBool::new(false))
}

pub fn is_cancelled(flag: &CancellationFlag) -> bool {
    flag.load(Ordering::Relaxed)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenAi,
    Anthropic,
    Gemini,
    Ollama,
    CustomCompatible,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::Ollama => "ollama",
            Self::CustomCompatible => "custom_compatible",
        }
    }

    pub fn parse_strict(s: &str) -> Result<Self, String> {
        match s {
            "openai" => Ok(Self::OpenAi),
            "anthropic" => Ok(Self::Anthropic),
            "gemini" => Ok(Self::Gemini),
            "ollama" => Ok(Self::Ollama),
            "custom_compatible" => Ok(Self::CustomCompatible),
            other => Err(format!(
                "unsupported provider kind \"{other}\": expected openai, anthropic, gemini, ollama, or custom_compatible"
            )),
        }
    }
}

/// Non-secret provider configuration persisted in SQLite.
/// Credentials are resolved at runtime from the OS keychain via `keychain_ref`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderConfig {
    pub id: String,
    pub kind: ProviderKind,
    pub label: String,
    pub base_url: Option<String>,
    pub model: String,
    pub enabled: bool,
    pub timeout_secs: u64,
    pub max_output_tokens: u32,
    pub keychain_ref: Option<String>,
    pub created_ms: i64,
    pub updated_ms: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChatRole {
    System,
    User,
    Assistant,
    Tool,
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
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    pub ok: bool,
    pub output: Value,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: ChatRole,
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsage {
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub total_tokens: u32,
    pub estimated_cost_usd: f64,
}

impl TokenUsage {
    pub fn add(&mut self, other: &TokenUsage) {
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.total_tokens = self.total_tokens.saturating_add(other.total_tokens);
        self.estimated_cost_usd += other.estimated_cost_usd;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionBudget {
    pub max_steps: u32,
    pub max_input_tokens: u32,
    pub max_output_tokens: u32,
    pub max_cost_usd: f64,
    pub timeout_secs: u64,
}

impl Default for ExecutionBudget {
    fn default() -> Self {
        Self {
            max_steps: 8,
            max_input_tokens: 32_000,
            max_output_tokens: 4_096,
            max_cost_usd: 0.50,
            timeout_secs: 60,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    Stop,
    ToolCalls,
    MaxTokens,
    Cancelled,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolDefinition>,
    pub max_output_tokens: u32,
    pub temperature: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionResponse {
    pub message: ChatMessage,
    pub finish_reason: FinishReason,
    pub usage: TokenUsage,
    pub provider_model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AiRuntimeError {
    NotConfigured(String),
    Unauthorized(String),
    RateLimited(String),
    Timeout(String),
    Cancelled(String),
    BudgetExceeded(String),
    PermissionDenied(String),
    ApprovalRequired(String),
    ProviderError(String),
    InvalidResponse(String),
}

impl std::fmt::Display for AiRuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotConfigured(m) => write!(f, "ai provider not configured: {m}"),
            Self::Unauthorized(m) => write!(f, "ai provider unauthorized: {m}"),
            Self::RateLimited(m) => write!(f, "ai provider rate limited: {m}"),
            Self::Timeout(m) => write!(f, "ai execution timed out: {m}"),
            Self::Cancelled(m) => write!(f, "ai execution cancelled: {m}"),
            Self::BudgetExceeded(m) => write!(f, "execution budget exceeded: {m}"),
            Self::PermissionDenied(m) => write!(f, "tool permission denied: {m}"),
            Self::ApprovalRequired(m) => write!(f, "approval required: {m}"),
            Self::ProviderError(m) => write!(f, "ai provider error: {m}"),
            Self::InvalidResponse(m) => write!(f, "invalid provider response: {m}"),
        }
    }
}

/// Provider-independent completion trait implemented by OpenAI, Anthropic, Gemini,
/// Ollama, and OpenAI-compatible adapters.
pub trait AiProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;
    fn complete(
        &self,
        req: &CompletionRequest,
        cancel: &CancellationFlag,
    ) -> Result<CompletionResponse, AiRuntimeError>;

    /// Streaming completion delivering text deltas incrementally as they arrive.
    /// Adapters override this to stream over SSE/NDJSON without buffering the whole response.
    fn complete_streaming(
        &self,
        req: &CompletionRequest,
        cancel: &CancellationFlag,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<CompletionResponse, AiRuntimeError> {
        let resp = self.complete(req, cancel)?;
        if !resp.message.content.is_empty() {
            on_delta(&resp.message.content);
        }
        Ok(resp)
    }
}

/// Authorizes a single tool call against least-privilege vault permissions and approval gates.
pub fn authorize_tool_call(
    mode: PermissionMode,
    allowed_folders: &[String],
    def: &ToolDefinition,
    target_rel_path: Option<&str>,
    approved: bool,
) -> Result<(), AiRuntimeError> {
    if (def.requires_approval || def.permission_scope == ToolPermissionScope::Privileged)
        && !approved
    {
        return Err(AiRuntimeError::ApprovalRequired(format!(
            "tool \"{}\" requires explicit user approval before execution",
            def.name
        )));
    }

    match def.permission_scope {
        ToolPermissionScope::ReadOnly => {
            if let Some(rel) = target_rel_path {
                check_read_permission(mode, allowed_folders, rel)
                    .map_err(AiRuntimeError::PermissionDenied)?;
            }
            Ok(())
        }
        ToolPermissionScope::ScopedWrite | ToolPermissionScope::Privileged => {
            let Some(rel) = target_rel_path else {
                return Err(AiRuntimeError::PermissionDenied(format!(
                    "write tool \"{}\" must declare a vault-relative target path",
                    def.name
                )));
            };
            check_write_permission(mode, allowed_folders, rel)
                .map_err(AiRuntimeError::PermissionDenied)
        }
    }
}

/// Verifies cumulative execution steps, tokens, and estimated USD cost stay within `budget`.
pub fn enforce_budget(
    budget: &ExecutionBudget,
    steps_used: u32,
    usage: &TokenUsage,
) -> Result<(), AiRuntimeError> {
    if steps_used > budget.max_steps {
        return Err(AiRuntimeError::BudgetExceeded(format!(
            "steps {steps_used} exceeded max_steps {}",
            budget.max_steps
        )));
    }
    if usage.input_tokens > budget.max_input_tokens {
        return Err(AiRuntimeError::BudgetExceeded(format!(
            "input tokens {} exceeded max_input_tokens {}",
            usage.input_tokens, budget.max_input_tokens
        )));
    }
    if usage.output_tokens > budget.max_output_tokens {
        return Err(AiRuntimeError::BudgetExceeded(format!(
            "output tokens {} exceeded max_output_tokens {}",
            usage.output_tokens, budget.max_output_tokens
        )));
    }
    if usage.estimated_cost_usd > budget.max_cost_usd {
        return Err(AiRuntimeError::BudgetExceeded(format!(
            "estimated cost ${:.4} exceeded max_cost_usd ${:.4}",
            usage.estimated_cost_usd, budget.max_cost_usd
        )));
    }
    Ok(())
}

/// Creates shared persistence tables for AI providers, agent runs, and tool invocations.
pub fn ensure_ai_runtime_tables(db: &Database) -> Result<(), String> {
    ensure_workspace_tables(db)?;
    db.conn()
        .execute_batch(
            "
            CREATE TABLE IF NOT EXISTS ai_providers (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                label TEXT NOT NULL,
                base_url TEXT,
                model TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                timeout_secs INTEGER NOT NULL DEFAULT 60,
                max_output_tokens INTEGER NOT NULL DEFAULT 4096,
                keychain_ref TEXT,
                created_ms INTEGER NOT NULL,
                updated_ms INTEGER NOT NULL
            );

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
        .map_err(|e| format!("failed to initialize ai runtime tables: {e}"))
}

pub fn upsert_provider_config(db: &Database, cfg: &AiProviderConfig) -> Result<(), String> {
    ensure_ai_runtime_tables(db)?;
    if cfg.id.trim().is_empty() || cfg.model.trim().is_empty() || cfg.label.trim().is_empty() {
        return Err("provider id, label, and model cannot be empty".to_string());
    }
    let now = now_ms();
    db.conn()
        .execute(
            "INSERT INTO ai_providers
                (id, kind, label, base_url, model, enabled, timeout_secs, max_output_tokens, keychain_ref, created_ms, updated_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET
                kind = excluded.kind,
                label = excluded.label,
                base_url = excluded.base_url,
                model = excluded.model,
                enabled = excluded.enabled,
                timeout_secs = excluded.timeout_secs,
                max_output_tokens = excluded.max_output_tokens,
                keychain_ref = excluded.keychain_ref,
                updated_ms = excluded.updated_ms",
            params![
                cfg.id.trim(),
                cfg.kind.as_str(),
                cfg.label.trim(),
                cfg.base_url.as_deref(),
                cfg.model.trim(),
                if cfg.enabled { 1i64 } else { 0i64 },
                cfg.timeout_secs as i64,
                cfg.max_output_tokens as i64,
                cfg.keychain_ref.as_deref(),
                if cfg.created_ms > 0 { cfg.created_ms } else { now },
                now
            ],
        )
        .map_err(|e| format!("failed to save provider config: {e}"))?;
    Ok(())
}

pub fn list_provider_configs(db: &Database) -> Result<Vec<AiProviderConfig>, String> {
    ensure_ai_runtime_tables(db)?;
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, kind, label, base_url, model, enabled, timeout_secs, max_output_tokens,
                    keychain_ref, created_ms, updated_ms
             FROM ai_providers ORDER BY created_ms ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            let kind_str: String = r.get(1)?;
            let kind = ProviderKind::parse_strict(&kind_str).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    1,
                    rusqlite::types::Type::Text,
                    Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
                )
            })?;
            Ok(AiProviderConfig {
                id: r.get(0)?,
                kind,
                label: r.get(2)?,
                base_url: r.get(3)?,
                model: r.get(4)?,
                enabled: r.get::<_, i64>(5)? != 0,
                timeout_secs: r.get::<_, i64>(6)? as u64,
                max_output_tokens: r.get::<_, i64>(7)? as u32,
                keychain_ref: r.get(8)?,
                created_ms: r.get(9)?,
                updated_ms: r.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn get_provider_config(db: &Database, id: &str) -> Result<AiProviderConfig, String> {
    let all = list_provider_configs(db)?;
    all.into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("ai provider \"{id}\" not found"))
}

pub fn delete_provider_config(db: &Database, id: &str) -> Result<(), String> {
    ensure_ai_runtime_tables(db)?;
    db.conn()
        .execute("DELETE FROM ai_providers WHERE id = ?1", [id])
        .map_err(|e| format!("failed to delete provider config: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    struct TestMockProvider;

    impl AiProvider for TestMockProvider {
        fn kind(&self) -> ProviderKind {
            ProviderKind::CustomCompatible
        }

        fn complete(
            &self,
            req: &CompletionRequest,
            cancel: &CancellationFlag,
        ) -> Result<CompletionResponse, AiRuntimeError> {
            if is_cancelled(cancel) {
                return Err(AiRuntimeError::Cancelled("cancelled before call".into()));
            }
            Ok(CompletionResponse {
                message: ChatMessage {
                    role: ChatRole::Assistant,
                    content: format!("ok:{}", req.model),
                    tool_calls: vec![],
                    tool_call_id: None,
                },
                finish_reason: FinishReason::Stop,
                usage: TokenUsage {
                    input_tokens: 100,
                    output_tokens: 20,
                    total_tokens: 120,
                    estimated_cost_usd: 0.01,
                },
                provider_model: req.model.clone(),
            })
        }
    }

    #[test]
    fn provider_persistence_never_stores_raw_secrets_and_round_trips() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();
        let cfg = AiProviderConfig {
            id: "openai-main".into(),
            kind: ProviderKind::OpenAi,
            label: "OpenAI".into(),
            base_url: None,
            model: "gpt-4o-mini".into(),
            enabled: true,
            timeout_secs: 60,
            max_output_tokens: 2048,
            keychain_ref: Some("second-brain:ai:openai-main".into()),
            created_ms: 0,
            updated_ms: 0,
        };
        upsert_provider_config(&db, &cfg).unwrap();
        let rows = list_provider_configs(&db).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, ProviderKind::OpenAi);
        assert_eq!(
            rows[0].keychain_ref.as_deref(),
            Some("second-brain:ai:openai-main")
        );
        assert!(ProviderKind::parse_strict("unknown_llm").is_err());
    }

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
            Err(AiRuntimeError::PermissionDenied(_))
        ));
        assert!(matches!(
            authorize_tool_call(
                PermissionMode::ReadOnly,
                &[],
                &write_tool,
                Some("Daily/out.md"),
                false
            ),
            Err(AiRuntimeError::PermissionDenied(_))
        ));
        assert!(matches!(
            authorize_tool_call(
                PermissionMode::Maintenance,
                &[],
                &priv_tool,
                Some("Daily/out.md"),
                false
            ),
            Err(AiRuntimeError::ApprovalRequired(_))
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
    fn budgets_and_cancellation_are_enforced() {
        let budget = ExecutionBudget {
            max_steps: 2,
            max_input_tokens: 150,
            max_output_tokens: 50,
            max_cost_usd: 0.05,
            timeout_secs: 30,
        };
        let ok_usage = TokenUsage {
            input_tokens: 100,
            output_tokens: 20,
            total_tokens: 120,
            estimated_cost_usd: 0.02,
        };
        assert!(enforce_budget(&budget, 2, &ok_usage).is_ok());
        assert!(matches!(
            enforce_budget(&budget, 3, &ok_usage),
            Err(AiRuntimeError::BudgetExceeded(_))
        ));
        let mut over = ok_usage.clone();
        over.estimated_cost_usd = 0.06;
        assert!(matches!(
            enforce_budget(&budget, 1, &over),
            Err(AiRuntimeError::BudgetExceeded(_))
        ));

        let provider = TestMockProvider;
        let req = CompletionRequest {
            model: "test-model".into(),
            messages: vec![],
            tools: vec![],
            max_output_tokens: 128,
            temperature: None,
        };
        let cancel = new_cancellation_flag();
        assert!(provider.complete(&req, &cancel).is_ok());
        cancel.store(true, Ordering::Relaxed);
        assert!(matches!(
            provider.complete(&req, &cancel),
            Err(AiRuntimeError::Cancelled(_))
        ));
    }
}
