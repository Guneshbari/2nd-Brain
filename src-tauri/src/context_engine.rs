//! Stage 6.3.3 — Deterministic Project & Workspace Context Retrieval Engine.
//!
//! Assembles bounded, machine-readable, provenance-annotated project context for
//! external AI agents (and MCP tools) with ZERO LLM execution.

use crate::ai_runtime::AgentPrincipal;
use crate::db::Database;
use crate::index;
use crate::projects::{
    self, DecisionRecord, MilestoneRecord, ProgressEvent, ProjectRecord, ProjectStatus,
    SessionHandoff, TaskRecord,
};
use crate::workspace_core::{check_read_permission, now_ms};
use serde::{Deserialize, Serialize};
use std::path::Path;

const STALE_THRESHOLD_MS: i64 = 30 * 24 * 3_600_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextOptions {
    pub mode: Option<String>, // "summary" | "detailed"
    pub max_bytes: Option<usize>,
    pub max_notes: Option<usize>,
    pub history_limit: Option<usize>,
}

impl Default for ContextOptions {
    fn default() -> Self {
        Self {
            mode: Some("detailed".to_string()),
            max_bytes: Some(32_768),
            max_notes: Some(12),
            history_limit: Some(15),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvenanceEntry {
    pub section: String,
    pub source_id: String,
    pub updated_ms: i64,
    pub origin: String, // "explicit" | "derived"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreshnessInfo {
    pub project_updated_ms: i64,
    pub stale: bool,
    pub age_days: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TruncationInfo {
    pub truncated: bool,
    pub max_bytes: usize,
    pub returned_bytes: usize,
    pub omitted_notes: usize,
    pub omitted_sections: Vec<String>,
    pub omitted_records: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedNoteSnippet {
    pub rel_path: String,
    pub title: String,
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectContextResponse {
    pub project_identity: ProjectRecord,
    pub project_status: ProjectStatus,
    pub objectives: Vec<String>,
    pub completed_work: Vec<TaskRecord>,
    pub current_tasks: Vec<TaskRecord>,
    pub blockers: Vec<TaskRecord>,
    pub milestones: Vec<MilestoneRecord>,
    pub decisions: Vec<DecisionRecord>,
    pub recent_activity: Vec<ProgressEvent>,
    pub latest_handoff: Option<SessionHandoff>,
    pub related_knowledge: Vec<RelatedNoteSnippet>,
    pub provenance: Vec<ProvenanceEntry>,
    pub freshness: FreshnessInfo,
    pub truncation: TruncationInfo,
    pub model_execution: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceProjectSummary {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub status: ProjectStatus,
    pub priority: String,
    pub open_tasks: usize,
    pub blocked_tasks: usize,
    pub updated_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceContextResponse {
    pub active_projects: Vec<WorkspaceProjectSummary>,
    pub blocked_projects: Vec<WorkspaceProjectSummary>,
    pub total_accessible_projects: usize,
    pub model_execution: bool,
}

pub fn get_project_context(
    db: &Database,
    vault_root: &Path,
    principal: &AgentPrincipal,
    project_id: &str,
    options: ContextOptions,
) -> Result<ProjectContextResponse, String> {
    let proj = projects::get_project(db, principal, project_id)?;
    let max_bytes = options.max_bytes.unwrap_or(32_768).clamp(512, 262_144);
    let max_notes = options.max_notes.unwrap_or(12).clamp(1, 50);
    let history_limit = options.history_limit.unwrap_or(15).clamp(1, 100);
    let is_summary = options.mode.as_deref() == Some("summary");

    let all_tasks = projects::list_project_tasks(db, principal, &proj.id)?;
    let mut completed_work = Vec::new();
    let mut current_tasks = Vec::new();
    let mut blockers = Vec::new();
    for t in all_tasks {
        match t.status.as_str() {
            "done" => completed_work.push(t),
            "blocked" => blockers.push(t),
            _ => current_tasks.push(t),
        }
    }

    let milestones = projects::list_milestones(db, principal, &proj.id)?;
    let decisions = projects::list_decisions(db, principal, &proj.id)?;
    let recent_activity = projects::list_project_activity(db, principal, &proj.id, history_limit)?;
    let latest_handoff = projects::get_latest_handoff(db, principal, &proj.id)?;

    // Gather related notes inside the project folder (permission checked).
    let mut related_knowledge = Vec::new();
    let mut omitted_notes = 0usize;
    let mut used_bytes = 0usize;
    let mut truncated = false;
    let snippet_limit = if is_summary { 220 } else { 1_200 };

    if let Ok(entries) = index::list_tree(db) {
        let prefix = format!("{}/", proj.folder_path);
        for e in entries {
            if e.is_dir
                || !e.path.starts_with(&prefix)
                || !e.path.to_ascii_lowercase().ends_with(".md")
            {
                continue;
            }
            if check_read_permission(
                principal.permission_mode,
                principal.effective_read_folders(),
                &e.path,
            )
            .is_err()
            {
                continue;
            }
            if related_knowledge.len() >= max_notes || used_bytes >= max_bytes {
                omitted_notes += 1;
                truncated = true;
                continue;
            }
            let abs = vault_root.join(&e.path);
            if let Ok(text) = std::fs::read_to_string(&abs) {
                let excerpt: String = text.chars().take(snippet_limit).collect();
                used_bytes += excerpt.len();
                related_knowledge.push(RelatedNoteSnippet {
                    rel_path: e.path,
                    title: e.name,
                    excerpt,
                });
            }
        }
    }

    let now = now_ms();
    let age_ms = (now - proj.updated_ms).max(0);
    let freshness = FreshnessInfo {
        project_updated_ms: proj.updated_ms,
        stale: age_ms > STALE_THRESHOLD_MS,
        age_days: age_ms / 86_400_000,
    };

    let mut provenance = vec![
        ProvenanceEntry {
            section: "project_identity".into(),
            source_id: format!("{}/README.md", proj.folder_path),
            updated_ms: proj.updated_ms,
            origin: "explicit".into(),
        },
        ProvenanceEntry {
            section: "tasks".into(),
            source_id: format!("sqlite:project_tasks:{}", proj.id),
            updated_ms: proj.updated_ms,
            origin: "derived".into(),
        },
    ];
    if let Some(ref h) = latest_handoff {
        provenance.push(ProvenanceEntry {
            section: "latest_handoff".into(),
            source_id: format!("sqlite:project_handoffs:{}", h.id),
            updated_ms: h.ts_ms,
            origin: "explicit".into(),
        });
    }

    let mut resp = ProjectContextResponse {
        project_status: proj.status,
        objectives: proj.goals.clone(),
        project_identity: proj,
        completed_work,
        current_tasks,
        blockers,
        milestones,
        decisions,
        recent_activity,
        latest_handoff,
        related_knowledge,
        provenance,
        freshness,
        truncation: TruncationInfo {
            truncated,
            max_bytes,
            returned_bytes: 0,
            omitted_notes,
            omitted_sections: Vec::new(),
            omitted_records: omitted_notes,
        },
        model_execution: false,
    };

    // Enforce max_bytes against the COMPLETE serialized JSON payload.
    // Never drop project_identity, project_status, or unresolved blockers.
    let measure = |r: &ProjectContextResponse| -> usize {
        serde_json::to_vec(r).map(|b| b.len()).unwrap_or(0)
    };
    while measure(&resp) > max_bytes && !resp.related_knowledge.is_empty() {
        resp.related_knowledge.pop();
        resp.truncation.truncated = true;
        resp.truncation.omitted_notes += 1;
        resp.truncation.omitted_records += 1;
        if !resp
            .truncation
            .omitted_sections
            .iter()
            .any(|s| s == "related_knowledge")
        {
            resp.truncation
                .omitted_sections
                .push("related_knowledge".to_string());
        }
    }
    while measure(&resp) > max_bytes && !resp.recent_activity.is_empty() {
        resp.recent_activity.pop();
        resp.truncation.truncated = true;
        resp.truncation.omitted_records += 1;
        if !resp
            .truncation
            .omitted_sections
            .iter()
            .any(|s| s == "recent_activity")
        {
            resp.truncation
                .omitted_sections
                .push("recent_activity".to_string());
        }
    }
    while measure(&resp) > max_bytes && !resp.decisions.is_empty() {
        resp.decisions.pop();
        resp.truncation.truncated = true;
        resp.truncation.omitted_records += 1;
        if !resp
            .truncation
            .omitted_sections
            .iter()
            .any(|s| s == "decisions")
        {
            resp.truncation
                .omitted_sections
                .push("decisions".to_string());
        }
    }
    while measure(&resp) > max_bytes && !resp.completed_work.is_empty() {
        resp.completed_work.pop();
        resp.truncation.truncated = true;
        resp.truncation.omitted_records += 1;
        if !resp
            .truncation
            .omitted_sections
            .iter()
            .any(|s| s == "completed_work")
        {
            resp.truncation
                .omitted_sections
                .push("completed_work".to_string());
        }
    }
    resp.truncation.returned_bytes = measure(&resp);
    Ok(resp)
}

pub fn get_workspace_context(
    db: &Database,
    principal: &AgentPrincipal,
) -> Result<WorkspaceContextResponse, String> {
    let projs = projects::list_projects(db, principal)?;
    let mut active_projects = Vec::new();
    let mut blocked_projects = Vec::new();
    let total = projs.len();

    for p in projs {
        // Never silently swallow DB retrieval errors as empty task lists.
        let tasks = projects::list_project_tasks(db, principal, &p.id)?;
        let open_tasks = tasks
            .iter()
            .filter(|t| t.status == "open" || t.status == "in_progress")
            .count();
        let blocked_tasks = tasks.iter().filter(|t| t.status == "blocked").count();
        let summary = WorkspaceProjectSummary {
            id: p.id,
            slug: p.slug,
            name: p.name,
            status: p.status,
            priority: p.priority,
            open_tasks,
            blocked_tasks,
            updated_ms: p.updated_ms,
        };
        if p.status == ProjectStatus::Blocked {
            blocked_projects.push(summary);
        } else if p.status == ProjectStatus::Active {
            active_projects.push(summary);
        }
    }

    Ok(WorkspaceContextResponse {
        active_projects,
        blocked_projects,
        total_accessible_projects: total,
        model_execution: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::{
        create_project, create_session_handoff, create_task, record_decision, CreateProjectInput,
        SessionHandoff,
    };
    use tempfile::TempDir;

    #[test]
    fn context_engine_assembles_bounded_provenance_rich_project_context() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let writer = AgentPrincipal::with_independent_scopes(
            "claude",
            "Claude",
            "mcp-stdio",
            "ctx-1",
            vec!["Projects".into()],
            vec!["Projects".into()],
        );
        let proj = create_project(
            &mut db,
            tmp.path(),
            &writer,
            CreateProjectInput {
                name: "Alpha".into(),
                description: "Core engine".into(),
                status: Some("active".into()),
                priority: Some("high".into()),
                owner: None,
                goals: vec!["Ship v1".into()],
                repo_links: vec![],
                stack: vec!["Rust".into()],
            },
        )
        .unwrap();
        create_task(
            &db,
            &writer,
            &proj.id,
            "Implement API",
            "",
            None,
            Some("high"),
        )
        .unwrap();
        record_decision(
            &db,
            &writer,
            &proj.id,
            "Storage",
            "SQLite WAL",
            "Fast local",
            "Postgres",
            "Single file",
        )
        .unwrap();
        create_session_handoff(
            &db,
            &writer,
            &proj.id,
            SessionHandoff {
                id: String::new(),
                project_id: String::new(),
                completed_work: vec!["Schema".into()],
                current_state: "In progress".into(),
                changed_files: vec![],
                tests: "pass".into(),
                unresolved_issues: vec![],
                next_steps: vec!["Add MCP".into()],
                actor: String::new(),
                session_id: String::new(),
                ts_ms: 0,
            },
        )
        .unwrap();

        let ctx = get_project_context(
            &db,
            tmp.path(),
            &writer,
            &proj.id,
            ContextOptions::default(),
        )
        .unwrap();
        assert!(!ctx.model_execution);
        assert_eq!(ctx.current_tasks.len(), 1);
        assert_eq!(ctx.decisions.len(), 1);
        assert!(ctx.latest_handoff.is_some());
        assert!(!ctx.provenance.is_empty());

        // Cross-project permission isolation: Daily-only agent cannot read Projects/alpha.
        let daily_only =
            AgentPrincipal::read_only("other", "Other", "mcp-stdio", "s2", vec!["Daily".into()]);
        assert!(get_project_context(
            &db,
            tmp.path(),
            &daily_only,
            &proj.id,
            ContextOptions::default()
        )
        .is_err());

        let ws = get_workspace_context(&db, &writer).unwrap();
        assert_eq!(ws.active_projects.len(), 1);
        assert!(!ws.model_execution);

        // Complete serialized JSON byte budget check (critical fields stay intact).
        let tiny_ctx = get_project_context(
            &db,
            tmp.path(),
            &writer,
            &proj.id,
            ContextOptions {
                mode: Some("summary".into()),
                max_bytes: Some(512),
                max_notes: Some(12),
                history_limit: Some(10),
            },
        )
        .unwrap();
        assert!(tiny_ctx.truncation.truncated);
        assert_eq!(tiny_ctx.project_status, ProjectStatus::Active);
    }
}
