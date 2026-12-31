//! Stage 6.9 — Universal Agent Context and Knowledge Synchronization.
//!
//! Provides a single durable, append-only change ledger (`knowledge_change_log`),
//! monotonic vault-scoped synchronization cursors with stable high-watermark pagination,
//! persistent optimistic-concurrency conflict tracking (`knowledge_sync_conflicts`),
//! and cross-agent handoff continuity — all inside the existing `.context/index.sqlite`.
//!
//! Architecture invariants:
//! - 2nd Brain owns persistent knowledge, sync state, provenance, permissions, and auditability.
//! - External agents own reasoning and execution (zero embedded LLM execution).
//! - All reads strictly enforce `principal.effective_read_folders()`.
//! - All mutations and conflict resolutions strictly enforce `principal.effective_write_folders()`.

use crate::ai_runtime::AgentPrincipal;
use crate::db::Database;
use crate::workspace_core::{
    check_read_permission, check_write_permission, classify_actor, log_audit, now_ms,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

pub const SYNC_VERSION: u32 = 1;
const DEFAULT_PAGE_LIMIT: usize = 50;
const MAX_PAGE_LIMIT: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRecord {
    pub seq: i64,
    pub change_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub operation: String,
    pub rel_path: Option<String>,
    pub project_id: Option<String>,
    pub prev_rev: Option<String>,
    pub new_rev: Option<String>,
    pub actor: String,
    pub transport: String,
    pub agent_id: Option<String>,
    pub session_id: String,
    pub ts_ms: i64,
    pub source_ref: Option<String>,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppendChangeInput<'a> {
    pub entity_type: &'a str,
    pub entity_id: &'a str,
    pub operation: &'a str,
    pub rel_path: Option<&'a str>,
    pub project_id: Option<&'a str>,
    pub prev_rev: Option<&'a str>,
    pub new_rev: Option<&'a str>,
    pub source_ref: Option<&'a str>,
    pub summary: Option<&'a str>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChangesOptions {
    pub limit: Option<usize>,
    pub high_watermark: Option<i64>,
    pub project_id: Option<String>,
    pub entity_type: Option<String>,
    pub operation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangesResponse {
    pub sync_version: u32,
    pub vault_id: String,
    pub next_cursor: String,
    pub has_more: bool,
    pub returned_count: usize,
    pub high_watermark: i64,
    pub truncated: bool,
    pub omitted_count: usize,
    pub changes: Vec<ChangeRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictRecord {
    pub conflict_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub rel_path: Option<String>,
    pub project_id: Option<String>,
    pub agent_id: Option<String>,
    pub session_id: String,
    pub transport: String,
    pub expected_rev: String,
    pub actual_rev: String,
    pub category: String,
    pub detected_ms: i64,
    pub status: String, // "unresolved" | "resolved" | "dismissed"
    pub resolved_by: Option<String>,
    pub resolved_ms: Option<i64>,
    pub resolution_strategy: Option<String>,
    pub related_change_seq: Option<i64>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordConflictInput<'a> {
    pub entity_type: &'a str,
    pub entity_id: &'a str,
    pub rel_path: Option<&'a str>,
    pub project_id: Option<&'a str>,
    pub expected_rev: &'a str,
    pub actual_rev: &'a str,
    pub category: &'a str,
    pub detail: Option<&'a str>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentContributionSummary {
    pub actor: String,
    pub transport: String,
    pub agent_id: Option<String>,
    pub change_count: usize,
    pub last_ts_ms: i64,
    pub last_seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatusResponse {
    pub sync_version: u32,
    pub vault_id: String,
    pub high_watermark: i64,
    pub latest_seq: i64,
    pub accessible_changes: usize,
    pub unresolved_conflicts: usize,
    pub agent_contributions: Vec<AgentContributionSummary>,
    pub model_execution: bool,
}

/// Idempotently creates Stage 6.9 synchronization tables and initializes the persistent `vault_id`.
pub fn ensure_sync_tables(db: &Database) -> Result<String, String> {
    db.conn()
        .execute_batch(
            "
            CREATE TABLE IF NOT EXISTS knowledge_sync_meta (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                vault_id TEXT NOT NULL,
                sync_version INTEGER NOT NULL DEFAULT 1,
                created_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS knowledge_change_log (
                seq INTEGER PRIMARY KEY AUTOINCREMENT,
                change_id TEXT NOT NULL UNIQUE,
                entity_type TEXT NOT NULL,
                entity_id TEXT NOT NULL,
                operation TEXT NOT NULL,
                rel_path TEXT,
                project_id TEXT,
                prev_rev TEXT,
                new_rev TEXT,
                actor TEXT NOT NULL,
                transport TEXT NOT NULL,
                agent_id TEXT,
                session_id TEXT NOT NULL,
                ts_ms INTEGER NOT NULL,
                source_ref TEXT,
                summary TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_change_log_proj_seq
                ON knowledge_change_log (project_id, seq);

            CREATE TABLE IF NOT EXISTS knowledge_sync_conflicts (
                conflict_id TEXT PRIMARY KEY,
                entity_type TEXT NOT NULL,
                entity_id TEXT NOT NULL,
                rel_path TEXT,
                project_id TEXT,
                agent_id TEXT,
                session_id TEXT NOT NULL,
                transport TEXT NOT NULL,
                expected_rev TEXT NOT NULL,
                actual_rev TEXT NOT NULL,
                category TEXT NOT NULL,
                detected_ms INTEGER NOT NULL,
                status TEXT NOT NULL DEFAULT 'unresolved',
                resolved_by TEXT,
                resolved_ms INTEGER,
                resolution_strategy TEXT,
                related_change_seq INTEGER,
                detail TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_sync_conflicts_status
                ON knowledge_sync_conflicts (status, detected_ms DESC);
            ",
        )
        .map_err(|e| format!("failed to initialize sync tables: {e}"))?;

    let existing: Option<String> = db
        .conn()
        .query_row(
            "SELECT vault_id FROM knowledge_sync_meta WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let vault_id = format!("vlt_{}", Uuid::new_v4().simple());
    db.conn()
        .execute(
            "INSERT OR IGNORE INTO knowledge_sync_meta (id, vault_id, sync_version, created_ms)
             VALUES (1, ?1, ?2, ?3)",
            params![vault_id, SYNC_VERSION, now_ms()],
        )
        .map_err(|e| e.to_string())?;
    db.conn()
        .query_row(
            "SELECT vault_id FROM knowledge_sync_meta WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())
}

pub fn format_cursor(vault_id: &str, seq: i64) -> String {
    format!("v{SYNC_VERSION}:{vault_id}:{seq}")
}

pub fn current_high_watermark(db: &Database) -> Result<i64, String> {
    ensure_sync_tables(db)?;
    db.conn()
        .query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM knowledge_change_log",
            [],
            |r| r.get::<_, i64>(0),
        )
        .map_err(|e| e.to_string())
}

/// Validates and parses a cursor string against the current vault ID and high-watermark.
pub fn parse_cursor(vault_id: &str, cursor: Option<&str>, max_seq: i64) -> Result<i64, String> {
    let Some(raw) = cursor.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(0);
    };
    if raw == "0" {
        return Ok(0);
    }
    let parts: Vec<&str> = raw.split(':').collect();
    if parts.len() != 3 {
        return Err(format!("invalid cursor format: \"{raw}\""));
    }
    if parts[0] != format!("v{SYNC_VERSION}") {
        return Err(format!("unsupported cursor version: \"{}\"", parts[0]));
    }
    if parts[1] != vault_id {
        return Err("cursor belongs to a different vault".to_string());
    }
    let seq = parts[2]
        .parse::<i64>()
        .map_err(|_| format!("invalid cursor sequence: \"{}\"", parts[2]))?;
    if seq < 0 {
        return Err("cursor sequence cannot be negative".to_string());
    }
    if seq > max_seq {
        return Err(format!(
            "cursor sequence {seq} exceeds current high-watermark {max_seq}"
        ));
    }
    Ok(seq)
}

/// Appends one durable change record to `knowledge_change_log`.
pub fn append_change(
    db: &Database,
    principal: &AgentPrincipal,
    input: AppendChangeInput<'_>,
) -> Result<ChangeRecord, String> {
    ensure_sync_tables(db)?;
    let actor = principal.actor_label();
    let (transport, agent_id) = classify_actor(&actor);
    let rec = ChangeRecord {
        seq: 0,
        change_id: format!("chg_{}", Uuid::new_v4().simple()),
        entity_type: input.entity_type.to_string(),
        entity_id: input.entity_id.to_string(),
        operation: input.operation.to_string(),
        rel_path: input.rel_path.map(str::to_string),
        project_id: input.project_id.map(str::to_string),
        prev_rev: input.prev_rev.map(str::to_string),
        new_rev: input.new_rev.map(str::to_string),
        actor,
        transport,
        agent_id,
        session_id: principal.session_id.clone(),
        ts_ms: now_ms(),
        source_ref: input.source_ref.map(str::to_string),
        summary: input.summary.map(str::to_string),
    };
    db.conn()
        .execute(
            "INSERT INTO knowledge_change_log
                (change_id, entity_type, entity_id, operation, rel_path, project_id, prev_rev, new_rev, actor, transport, agent_id, session_id, ts_ms, source_ref, summary)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                rec.change_id,
                rec.entity_type,
                rec.entity_id,
                rec.operation,
                rec.rel_path,
                rec.project_id,
                rec.prev_rev,
                rec.new_rev,
                rec.actor,
                rec.transport,
                rec.agent_id,
                rec.session_id,
                rec.ts_ms,
                rec.source_ref,
                rec.summary
            ],
        )
        .map_err(|e| format!("failed to append change ledger record: {e}"))?;
    let seq = db.conn().last_insert_rowid();
    Ok(ChangeRecord { seq, ..rec })
}

fn can_read_entity(principal: &AgentPrincipal, rel_path: Option<&str>) -> bool {
    match rel_path {
        Some(p) => check_read_permission(
            principal.permission_mode,
            principal.effective_read_folders(),
            p,
        )
        .is_ok(),
        None => principal.effective_read_folders().is_empty(),
    }
}

/// Retrieves permission-filtered incremental changes strictly after `cursor` up to `high_watermark`.
/// Uses monotonic `seq` ordering (never timestamps) so equal timestamps never skip events.
pub fn get_changes_since(
    db: &Database,
    principal: &AgentPrincipal,
    cursor: Option<&str>,
    options: ChangesOptions,
) -> Result<ChangesResponse, String> {
    let vault_id = ensure_sync_tables(db)?;
    let max_seq = current_high_watermark(db)?;
    let start_seq = parse_cursor(&vault_id, cursor, max_seq)?;
    let high_watermark = options
        .high_watermark
        .map(|hw| hw.clamp(start_seq, max_seq))
        .unwrap_or(max_seq);
    let limit = options
        .limit
        .unwrap_or(DEFAULT_PAGE_LIMIT)
        .clamp(1, MAX_PAGE_LIMIT);

    let mut stmt = db
        .conn()
        .prepare(
            "SELECT seq, change_id, entity_type, entity_id, operation, rel_path, project_id, prev_rev, new_rev, actor, transport, agent_id, session_id, ts_ms, source_ref, summary
             FROM knowledge_change_log
             WHERE seq > ?1 AND seq <= ?2
             ORDER BY seq ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![start_seq, high_watermark], |r| {
            Ok(ChangeRecord {
                seq: r.get(0)?,
                change_id: r.get(1)?,
                entity_type: r.get(2)?,
                entity_id: r.get(3)?,
                operation: r.get(4)?,
                rel_path: r.get(5)?,
                project_id: r.get(6)?,
                prev_rev: r.get(7)?,
                new_rev: r.get(8)?,
                actor: r.get(9)?,
                transport: r.get(10)?,
                agent_id: r.get(11)?,
                session_id: r.get(12)?,
                ts_ms: r.get(13)?,
                source_ref: r.get(14)?,
                summary: r.get(15)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut changes = Vec::new();
    let mut last_scanned = start_seq;
    let mut omitted_count = 0usize;
    let mut has_more = false;

    for row in rows {
        let rec = row.map_err(|e| e.to_string())?;
        let allowed = can_read_entity(principal, rec.rel_path.as_deref());
        let matches_proj = options
            .project_id
            .as_deref()
            .is_none_or(|p| rec.project_id.as_deref() == Some(p));
        let matches_type = options
            .entity_type
            .as_deref()
            .is_none_or(|t| rec.entity_type == t);
        let matches_op = options
            .operation
            .as_deref()
            .is_none_or(|o| rec.operation == o);

        if allowed && matches_proj && matches_type && matches_op {
            if changes.len() >= limit {
                has_more = true;
                break;
            }
            changes.push(rec);
            last_scanned = changes.last().map(|c| c.seq).unwrap_or(last_scanned);
        } else {
            omitted_count += 1;
            last_scanned = rec.seq;
        }
    }

    let returned_count = changes.len();
    Ok(ChangesResponse {
        sync_version: SYNC_VERSION,
        vault_id: vault_id.clone(),
        next_cursor: format_cursor(&vault_id, last_scanned),
        has_more,
        returned_count,
        high_watermark,
        truncated: has_more,
        omitted_count,
        changes,
    })
}

/// Persists a conflict record when an optimistic concurrency check fails.
pub fn record_conflict(
    db: &Database,
    principal: &AgentPrincipal,
    input: RecordConflictInput<'_>,
) -> Result<ConflictRecord, String> {
    ensure_sync_tables(db)?;
    let actor = principal.actor_label();
    let (transport, agent_id) = classify_actor(&actor);
    let conflict = ConflictRecord {
        conflict_id: format!("cnf_{}", Uuid::new_v4().simple()),
        entity_type: input.entity_type.to_string(),
        entity_id: input.entity_id.to_string(),
        rel_path: input.rel_path.map(str::to_string),
        project_id: input.project_id.map(str::to_string),
        agent_id,
        session_id: principal.session_id.clone(),
        transport,
        expected_rev: input.expected_rev.to_string(),
        actual_rev: input.actual_rev.to_string(),
        category: input.category.to_string(),
        detected_ms: now_ms(),
        status: "unresolved".to_string(),
        resolved_by: None,
        resolved_ms: None,
        resolution_strategy: None,
        related_change_seq: current_high_watermark(db).ok(),
        detail: input.detail.map(str::to_string),
    };
    db.conn()
        .execute(
            "INSERT INTO knowledge_sync_conflicts
                (conflict_id, entity_type, entity_id, rel_path, project_id, agent_id, session_id, transport, expected_rev, actual_rev, category, detected_ms, status, related_change_seq, detail)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'unresolved', ?13, ?14)",
            params![
                conflict.conflict_id,
                conflict.entity_type,
                conflict.entity_id,
                conflict.rel_path,
                conflict.project_id,
                conflict.agent_id,
                conflict.session_id,
                conflict.transport,
                conflict.expected_rev,
                conflict.actual_rev,
                conflict.category,
                conflict.detected_ms,
                conflict.related_change_seq,
                conflict.detail
            ],
        )
        .map_err(|e| format!("failed to persist sync conflict: {e}"))?;
    Ok(conflict)
}

pub fn list_conflicts(
    db: &Database,
    principal: &AgentPrincipal,
    status_filter: Option<&str>,
    limit: usize,
) -> Result<Vec<ConflictRecord>, String> {
    ensure_sync_tables(db)?;
    let lim = limit.clamp(1, MAX_PAGE_LIMIT);
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT conflict_id, entity_type, entity_id, rel_path, project_id, agent_id, session_id, transport, expected_rev, actual_rev, category, detected_ms, status, resolved_by, resolved_ms, resolution_strategy, related_change_seq, detail
             FROM knowledge_sync_conflicts
             ORDER BY detected_ms DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(ConflictRecord {
                conflict_id: r.get(0)?,
                entity_type: r.get(1)?,
                entity_id: r.get(2)?,
                rel_path: r.get(3)?,
                project_id: r.get(4)?,
                agent_id: r.get(5)?,
                session_id: r.get(6)?,
                transport: r.get(7)?,
                expected_rev: r.get(8)?,
                actual_rev: r.get(9)?,
                category: r.get(10)?,
                detected_ms: r.get(11)?,
                status: r.get(12)?,
                resolved_by: r.get(13)?,
                resolved_ms: r.get(14)?,
                resolution_strategy: r.get(15)?,
                related_change_seq: r.get(16)?,
                detail: r.get(17)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        let c = r.map_err(|e| e.to_string())?;
        if !can_read_entity(principal, c.rel_path.as_deref()) {
            continue;
        }
        if status_filter.is_some_and(|sf| sf != "all" && c.status != sf) {
            continue;
        }
        out.push(c);
        if out.len() >= lim {
            break;
        }
    }
    Ok(out)
}

pub fn get_conflict(
    db: &Database,
    principal: &AgentPrincipal,
    conflict_id: &str,
) -> Result<ConflictRecord, String> {
    ensure_sync_tables(db)?;
    let c = db
        .conn()
        .query_row(
            "SELECT conflict_id, entity_type, entity_id, rel_path, project_id, agent_id, session_id, transport, expected_rev, actual_rev, category, detected_ms, status, resolved_by, resolved_ms, resolution_strategy, related_change_seq, detail
             FROM knowledge_sync_conflicts WHERE conflict_id = ?1",
            [conflict_id],
            |r| {
                Ok(ConflictRecord {
                    conflict_id: r.get(0)?,
                    entity_type: r.get(1)?,
                    entity_id: r.get(2)?,
                    rel_path: r.get(3)?,
                    project_id: r.get(4)?,
                    agent_id: r.get(5)?,
                    session_id: r.get(6)?,
                    transport: r.get(7)?,
                    expected_rev: r.get(8)?,
                    actual_rev: r.get(9)?,
                    category: r.get(10)?,
                    detected_ms: r.get(11)?,
                    status: r.get(12)?,
                    resolved_by: r.get(13)?,
                    resolved_ms: r.get(14)?,
                    resolution_strategy: r.get(15)?,
                    related_change_seq: r.get(16)?,
                    detail: r.get(17)?,
                })
            },
        )
        .map_err(|_| "conflict not found".to_string())?;
    if !can_read_entity(principal, c.rel_path.as_deref()) {
        return Err("permission denied: conflict is outside authorized read folders".to_string());
    }
    Ok(c)
}

/// Explicitly resolves or dismisses a persisted conflict.
/// Requires write permission on the target path and never mutates canonical knowledge silently.
pub fn resolve_conflict(
    db: &Database,
    principal: &AgentPrincipal,
    conflict_id: &str,
    strategy: &str,
    expected_actual_rev: Option<&str>,
) -> Result<ConflictRecord, String> {
    let valid_strategies = ["accept_canonical", "reapplied", "replaced", "dismissed"];
    if !valid_strategies.contains(&strategy) {
        return Err(format!(
            "invalid resolution strategy \"{strategy}\": expected one of {}",
            valid_strategies.join(", ")
        ));
    }
    let existing = get_conflict(db, principal, conflict_id)?;
    if let Some(ref p) = existing.rel_path {
        check_write_permission(
            principal.permission_mode,
            principal.effective_write_folders(),
            p,
        )?;
    } else if !principal.effective_write_folders().is_empty()
        || principal.permission_mode == crate::workspace_core::PermissionMode::ReadOnly
    {
        return Err("permission denied: write scope required to resolve conflict".to_string());
    }
    if existing.status != "unresolved" {
        return Err(format!(
            "conflict \"{conflict_id}\" is already {}",
            existing.status
        ));
    }
    if let Some(exp) = expected_actual_rev {
        if exp != existing.actual_rev {
            return Err(format!(
                "stale resolution revision for conflict \"{conflict_id}\": expected {}, found {}",
                exp, existing.actual_rev
            ));
        }
    }
    let new_status = if strategy == "dismissed" {
        "dismissed"
    } else {
        "resolved"
    };
    let now = now_ms();
    let actor = principal.actor_label();
    db.conn()
        .execute(
            "UPDATE knowledge_sync_conflicts
             SET status = ?1, resolved_by = ?2, resolved_ms = ?3, resolution_strategy = ?4
             WHERE conflict_id = ?5",
            params![new_status, actor, now, strategy, conflict_id],
        )
        .map_err(|e| e.to_string())?;
    let _ = append_change(
        db,
        principal,
        AppendChangeInput {
            entity_type: "conflict",
            entity_id: conflict_id,
            operation: "resolve",
            rel_path: existing.rel_path.as_deref(),
            project_id: existing.project_id.as_deref(),
            prev_rev: Some(&existing.expected_rev),
            new_rev: Some(&existing.actual_rev),
            source_ref: Some(strategy),
            summary: Some(&format!("Conflict {new_status} via {strategy}")),
        },
    )?;
    let _ = log_audit(
        db,
        &actor,
        "knowledge_sync",
        "resolve_conflict",
        existing.rel_path.as_deref(),
        "allow",
        new_status,
        Some(&format!("conflictId={conflict_id} strategy={strategy}")),
    );
    get_conflict(db, principal, conflict_id)
}

/// Computes current synchronization status and agent contribution summary scoped to caller reads.
pub fn get_sync_status(
    db: &Database,
    principal: &AgentPrincipal,
) -> Result<SyncStatusResponse, String> {
    let vault_id = ensure_sync_tables(db)?;
    let hw = current_high_watermark(db)?;
    let page = get_changes_since(
        db,
        principal,
        Some("0"),
        ChangesOptions {
            limit: Some(MAX_PAGE_LIMIT),
            high_watermark: Some(hw),
            ..Default::default()
        },
    )?;
    let conflicts = list_conflicts(db, principal, Some("unresolved"), MAX_PAGE_LIMIT)?;

    let mut by_actor: HashMap<String, AgentContributionSummary> = HashMap::new();
    for ch in &page.changes {
        let entry = by_actor
            .entry(ch.actor.clone())
            .or_insert(AgentContributionSummary {
                actor: ch.actor.clone(),
                transport: ch.transport.clone(),
                agent_id: ch.agent_id.clone(),
                change_count: 0,
                last_ts_ms: ch.ts_ms,
                last_seq: ch.seq,
            });
        entry.change_count += 1;
        if ch.ts_ms >= entry.last_ts_ms {
            entry.last_ts_ms = ch.ts_ms;
        }
        if ch.seq >= entry.last_seq {
            entry.last_seq = ch.seq;
        }
    }
    let mut contributions: Vec<AgentContributionSummary> = by_actor.into_values().collect();
    contributions.sort_by_key(|a| std::cmp::Reverse(a.last_seq));

    Ok(SyncStatusResponse {
        sync_version: SYNC_VERSION,
        vault_id,
        high_watermark: hw,
        latest_seq: hw,
        accessible_changes: page.returned_count,
        unresolved_conflicts: conflicts.len(),
        agent_contributions: contributions,
        model_execution: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn change_ledger_monotonic_cursors_high_watermark_and_permission_isolation() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();
        let admin = AgentPrincipal::desktop("d1");
        let alpha_ro = AgentPrincipal::read_only(
            "agent-a",
            "Agent A",
            "mcp-stdio",
            "s-a",
            vec!["Projects/alpha".into()],
        );
        let beta_ro = AgentPrincipal::read_only(
            "agent-b",
            "Agent B",
            "cli",
            "s-b",
            vec!["Projects/beta".into()],
        );

        let c1 = append_change(
            &db,
            &admin,
            AppendChangeInput {
                entity_type: "note",
                entity_id: "n1",
                operation: "create",
                rel_path: Some("Projects/alpha/README.md"),
                project_id: Some("p-alpha"),
                prev_rev: None,
                new_rev: Some("sha-1"),
                source_ref: None,
                summary: Some("alpha created"),
            },
        )
        .unwrap();
        let c2 = append_change(
            &db,
            &admin,
            AppendChangeInput {
                entity_type: "note",
                entity_id: "n2",
                operation: "create",
                rel_path: Some("Projects/beta/README.md"),
                project_id: Some("p-beta"),
                prev_rev: None,
                new_rev: Some("sha-2"),
                source_ref: None,
                summary: Some("beta secret"),
            },
        )
        .unwrap();
        let c3 = append_change(
            &db,
            &admin,
            AppendChangeInput {
                entity_type: "note",
                entity_id: "n1",
                operation: "update",
                rel_path: Some("Projects/alpha/README.md"),
                project_id: Some("p-alpha"),
                prev_rev: Some("sha-1"),
                new_rev: Some("sha-3"),
                source_ref: None,
                summary: Some("alpha updated"),
            },
        )
        .unwrap();
        assert!(c1.seq < c2.seq && c2.seq < c3.seq);

        // Agent A sees ONLY alpha records; beta is filtered out without skipping c3.
        let p_a = get_changes_since(
            &db,
            &alpha_ro,
            Some("0"),
            ChangesOptions {
                limit: Some(10),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(p_a.returned_count, 2);
        assert_eq!(p_a.omitted_count, 1);
        assert!(p_a
            .changes
            .iter()
            .all(|c| c.project_id.as_deref() == Some("p-alpha")));

        // Agent B sees ONLY beta.
        let p_b = get_changes_since(&db, &beta_ro, Some("0"), ChangesOptions::default()).unwrap();
        assert_eq!(p_b.returned_count, 1);
        assert_eq!(p_b.changes[0].project_id.as_deref(), Some("p-beta"));

        // Invalid / cross-vault cursors are rejected.
        assert!(get_changes_since(
            &db,
            &admin,
            Some("v1:wrong_vault:0"),
            ChangesOptions::default()
        )
        .is_err());
        assert!(get_changes_since(&db, &admin, Some("bad"), ChangesOptions::default()).is_err());
        assert!(get_changes_since(
            &db,
            &admin,
            Some(&format_cursor(&p_a.vault_id, 999)),
            ChangesOptions::default()
        )
        .is_err());

        // Stable pagination with limit = 1 over admin view.
        let pg1 = get_changes_since(
            &db,
            &admin,
            Some("0"),
            ChangesOptions {
                limit: Some(1),
                high_watermark: Some(c2.seq),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(pg1.returned_count, 1);
        assert!(pg1.has_more);
        let pg2 = get_changes_since(
            &db,
            &admin,
            Some(&pg1.next_cursor),
            ChangesOptions {
                limit: Some(1),
                high_watermark: Some(c2.seq),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(pg2.returned_count, 1);
        assert!(!pg2.has_more);
        assert_eq!(pg2.changes[0].seq, c2.seq);
    }

    #[test]
    fn conflict_lifecycle_enforces_write_scope_and_persists_resolution() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();
        let ro = AgentPrincipal::read_only(
            "reader",
            "Reader",
            "mcp-http",
            "s-r",
            vec!["Projects/alpha".into()],
        );
        let rw = AgentPrincipal::with_independent_scopes(
            "writer",
            "Writer",
            "rest",
            "s-w",
            vec!["Projects/alpha".into()],
            vec!["Projects/alpha".into()],
        );

        let cnf = record_conflict(
            &db,
            &rw,
            RecordConflictInput {
                entity_type: "note",
                entity_id: "Projects/alpha/plan.md",
                rel_path: Some("Projects/alpha/plan.md"),
                project_id: Some("p-alpha"),
                expected_rev: "sha-old",
                actual_rev: "sha-new",
                category: "stale_note_revision",
                detail: Some("concurrent edit"),
            },
        )
        .unwrap();
        assert_eq!(cnf.status, "unresolved");

        // Read-only cannot resolve.
        assert!(resolve_conflict(&db, &ro, &cnf.conflict_id, "accept_canonical", None).is_err());

        // Stale expected_actual_rev rejected.
        assert!(resolve_conflict(
            &db,
            &rw,
            &cnf.conflict_id,
            "accept_canonical",
            Some("sha-wrong")
        )
        .is_err());

        // Authorized resolution succeeds and appends a change record.
        let resolved = resolve_conflict(
            &db,
            &rw,
            &cnf.conflict_id,
            "accept_canonical",
            Some("sha-new"),
        )
        .unwrap();
        assert_eq!(resolved.status, "resolved");
        assert_eq!(resolved.resolved_by.as_deref(), Some("rest:writer"));

        let st = get_sync_status(&db, &rw).unwrap();
        assert_eq!(st.unresolved_conflicts, 0);
        assert_eq!(st.accessible_changes, 1);
    }
}
