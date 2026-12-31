//! Stage 6.3.2 — Structured Project Intelligence & Progress Management.
//!
//! Architecture:
//! - Markdown (`Projects/<slug>/README.md`) remains the portable canonical format.
//! - SQLite stores derived queryable indexes for projects, tasks, milestones,
//!   decisions, append-only progress events, and session handoffs.
//! - All writes validate `AgentPrincipal` permissions, attribute actor/session,
//!   and enforce optimistic concurrency (`version`).
//! - Zero LLM execution inside 2nd Brain.

use crate::ai_runtime::AgentPrincipal;
use crate::db::Database;
use crate::index;
use crate::notefile::{atomic_write_bytes, validate_rel_path};
use crate::workspace_core::{
    self, check_read_permission, check_write_permission, ensure_workspace_tables, now_ms,
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

pub const PROJECT_STATUSES: &[&str] = &[
    "planned",
    "active",
    "blocked",
    "paused",
    "completed",
    "archived",
];

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Planned,
    Active,
    Blocked,
    Paused,
    Completed,
    Archived,
}

impl ProjectStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Active => "active",
            Self::Blocked => "blocked",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Archived => "archived",
        }
    }

    pub fn parse_strict(s: &str) -> Result<Self, String> {
        match s.trim() {
            "planned" => Ok(Self::Planned),
            "active" => Ok(Self::Active),
            "blocked" => Ok(Self::Blocked),
            "paused" => Ok(Self::Paused),
            "completed" => Ok(Self::Completed),
            "archived" => Ok(Self::Archived),
            other => Err(format!(
                "invalid project status \"{other}\": expected one of {}",
                PROJECT_STATUSES.join(", ")
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRecord {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub status: ProjectStatus,
    pub priority: String,
    pub owner: Option<String>,
    pub goals: Vec<String>,
    pub repo_links: Vec<String>,
    pub stack: Vec<String>,
    pub folder_path: String,
    pub version: i64,
    pub created_ms: i64,
    pub updated_ms: i64,
    pub updated_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProjectInput {
    pub name: String,
    pub description: String,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub owner: Option<String>,
    pub goals: Vec<String>,
    pub repo_links: Vec<String>,
    pub stack: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRecord {
    pub id: String,
    pub project_id: String,
    pub milestone_id: Option<String>,
    pub title: String,
    pub description: String,
    pub status: String, // "open" | "in_progress" | "blocked" | "done"
    pub priority: String,
    pub owner: Option<String>,
    pub due_date: Option<String>,
    pub dependencies: Vec<String>,
    pub version: i64,
    pub created_ms: i64,
    pub updated_ms: i64,
    pub updated_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MilestoneRecord {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub target_date: Option<String>,
    pub completion_criteria: String,
    pub status: String, // "planned" | "in_progress" | "completed"
    pub updated_ms: i64,
    pub updated_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTaskInput {
    pub title: Option<String>,
    pub description: Option<String>,
    pub priority: Option<String>,
    pub milestone_id: Option<Option<String>>,
    pub expected_version: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionRecord {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub decision: String,
    pub rationale: String,
    pub alternatives: String,
    pub consequences: String,
    pub author: String,
    pub ts_ms: i64,
    #[serde(default = "default_decision_status")]
    pub status: String, // "active" | "superseded"
    #[serde(default)]
    pub superseded_by_id: Option<String>,
    #[serde(default)]
    pub supersedes_id: Option<String>,
}

fn default_decision_status() -> String {
    "active".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub id: String,
    pub project_id: String,
    pub event_type: String,
    pub summary: String,
    pub detail: Option<String>,
    pub actor: String,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub agent_id: Option<String>,
    pub session_id: String,
    pub ts_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionHandoff {
    pub id: String,
    pub project_id: String,
    pub completed_work: Vec<String>,
    pub current_state: String,
    pub changed_files: Vec<String>,
    pub tests: String,
    pub unresolved_issues: Vec<String>,
    pub next_steps: Vec<String>,
    pub actor: String,
    pub session_id: String,
    pub ts_ms: i64,
}

fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "project".to_string()
    } else {
        trimmed
    }
}

pub fn ensure_project_tables(db: &Database) -> Result<(), String> {
    ensure_workspace_tables(db)?;
    db.conn()
        .execute_batch(
            "
            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                slug TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                description TEXT NOT NULL,
                status TEXT NOT NULL,
                priority TEXT NOT NULL DEFAULT 'normal',
                owner TEXT,
                goals_json TEXT NOT NULL DEFAULT '[]',
                repos_json TEXT NOT NULL DEFAULT '[]',
                stack_json TEXT NOT NULL DEFAULT '[]',
                folder_path TEXT NOT NULL,
                version INTEGER NOT NULL DEFAULT 1,
                created_ms INTEGER NOT NULL,
                updated_ms INTEGER NOT NULL,
                updated_by TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS project_tasks (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                milestone_id TEXT,
                title TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'open',
                priority TEXT NOT NULL DEFAULT 'normal',
                owner TEXT,
                due_date TEXT,
                deps_json TEXT NOT NULL DEFAULT '[]',
                version INTEGER NOT NULL DEFAULT 1,
                created_ms INTEGER NOT NULL,
                updated_ms INTEGER NOT NULL,
                updated_by TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_project_tasks_proj ON project_tasks (project_id);

            CREATE TABLE IF NOT EXISTS project_milestones (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                title TEXT NOT NULL,
                target_date TEXT,
                completion_criteria TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'planned',
                updated_ms INTEGER NOT NULL,
                updated_by TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_project_milestones_proj ON project_milestones (project_id);

            CREATE TABLE IF NOT EXISTS project_decisions (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                title TEXT NOT NULL,
                decision TEXT NOT NULL,
                rationale TEXT NOT NULL,
                alternatives TEXT NOT NULL DEFAULT '',
                consequences TEXT NOT NULL DEFAULT '',
                author TEXT NOT NULL,
                ts_ms INTEGER NOT NULL,
                status TEXT NOT NULL DEFAULT 'active',
                superseded_by_id TEXT,
                supersedes_id TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_project_decisions_proj ON project_decisions (project_id, ts_ms DESC);

            CREATE TABLE IF NOT EXISTS project_progress_events (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                event_type TEXT NOT NULL,
                summary TEXT NOT NULL,
                detail TEXT,
                actor TEXT NOT NULL,
                session_id TEXT NOT NULL,
                ts_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_project_progress_proj ON project_progress_events (project_id, ts_ms DESC);

            CREATE TABLE IF NOT EXISTS project_handoffs (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                completed_json TEXT NOT NULL DEFAULT '[]',
                current_state TEXT NOT NULL,
                changed_files_json TEXT NOT NULL DEFAULT '[]',
                tests TEXT NOT NULL DEFAULT '',
                unresolved_json TEXT NOT NULL DEFAULT '[]',
                next_steps_json TEXT NOT NULL DEFAULT '[]',
                actor TEXT NOT NULL,
                session_id TEXT NOT NULL,
                ts_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_project_handoffs_proj ON project_handoffs (project_id, ts_ms DESC);
            ",
        )
        .map_err(|e| format!("failed to initialize project tables: {e}"))?;

    // Additive Stage 6.13 migration for existing databases created before decision linking.
    for (col, ddl) in [
        (
            "status",
            "ALTER TABLE project_decisions ADD COLUMN status TEXT NOT NULL DEFAULT 'active'",
        ),
        (
            "superseded_by_id",
            "ALTER TABLE project_decisions ADD COLUMN superseded_by_id TEXT",
        ),
        (
            "supersedes_id",
            "ALTER TABLE project_decisions ADD COLUMN supersedes_id TEXT",
        ),
    ] {
        let mut stmt = db
            .conn()
            .prepare("PRAGMA table_info(project_decisions)")
            .map_err(|e| e.to_string())?;
        let exists = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .any(|name| name == col);
        if !exists {
            db.conn().execute(ddl, []).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn render_project_readme(p: &ProjectRecord) -> String {
    let goals = if p.goals.is_empty() {
        "- (none specified yet)\n".to_string()
    } else {
        p.goals
            .iter()
            .map(|g| format!("- {g}\n"))
            .collect::<String>()
    };
    let stack = if p.stack.is_empty() {
        String::new()
    } else {
        format!("\n## Stack\n\n{}\n", p.stack.join(", "))
    };
    let repos = if p.repo_links.is_empty() {
        String::new()
    } else {
        format!(
            "\n## Repositories\n\n{}\n",
            p.repo_links
                .iter()
                .map(|r| format!("- {r}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    format!(
        "---\n\
         id: \"{}\"\n\
         type: project\n\
         name: \"{}\"\n\
         status: {}\n\
         priority: {}\n\
         version: {}\n\
         updated_by: \"{}\"\n\
         ---\n\n\
         # {}\n\n\
         {}\n\n\
         ## Goals\n\n\
         {goals}{stack}{repos}",
        p.id,
        p.name.replace('"', "'"),
        p.status.as_str(),
        p.priority,
        p.version,
        p.updated_by.replace('"', "'"),
        p.name,
        p.description
    )
}

fn write_project_markdown(
    db: &mut Database,
    vault_root: &Path,
    p: &ProjectRecord,
) -> Result<(), String> {
    let rel = format!("{}/README.md", p.folder_path);
    let abs = validate_rel_path(vault_root, &rel)?;
    index::upsert_folder_chain(db, &p.folder_path)?;
    atomic_write_bytes(&abs, render_project_readme(p).as_bytes())?;
    let _ = index::index_single_note(db, vault_root, &rel, None);
    Ok(())
}

pub fn create_project(
    db: &mut Database,
    vault_root: &Path,
    principal: &AgentPrincipal,
    input: CreateProjectInput,
) -> Result<ProjectRecord, String> {
    ensure_project_tables(db)?;
    if input.name.trim().is_empty() {
        return Err("project name cannot be empty".to_string());
    }
    let slug = slugify(&input.name);
    let folder_path = format!("Projects/{slug}");
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &format!("{folder_path}/README.md"),
    )?;
    let status = match input.status.as_deref() {
        Some(s) => ProjectStatus::parse_strict(s)?,
        None => ProjectStatus::Active,
    };
    let now = now_ms();
    let rec = ProjectRecord {
        id: Uuid::new_v4().to_string(),
        slug,
        name: input.name.trim().to_string(),
        description: input.description.trim().to_string(),
        status,
        priority: input.priority.unwrap_or_else(|| "normal".to_string()),
        owner: input.owner,
        goals: input.goals,
        repo_links: input.repo_links,
        stack: input.stack,
        folder_path,
        version: 1,
        created_ms: now,
        updated_ms: now,
        updated_by: principal.actor_label(),
    };
    db.conn()
        .execute_batch("SAVEPOINT sp_proj_create")
        .map_err(|e| format!("failed to start savepoint: {e}"))?;
    let res = (|| -> Result<ProjectRecord, String> {
        db.conn()
            .execute(
                "INSERT INTO projects
                    (id, slug, name, description, status, priority, owner, goals_json, repos_json, stack_json, folder_path, version, created_ms, updated_ms, updated_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    rec.id,
                    rec.slug,
                    rec.name,
                    rec.description,
                    rec.status.as_str(),
                    rec.priority,
                    rec.owner,
                    serde_json::to_string(&rec.goals).unwrap_or_else(|_| "[]".into()),
                    serde_json::to_string(&rec.repo_links).unwrap_or_else(|_| "[]".into()),
                    serde_json::to_string(&rec.stack).unwrap_or_else(|_| "[]".into()),
                    rec.folder_path,
                    rec.version,
                    rec.created_ms,
                    rec.updated_ms,
                    rec.updated_by
                ],
            )
            .map_err(|e| format!("failed to create project: {e}"))?;
        write_project_markdown(db, vault_root, &rec)?;
        write_project_snapshot_json(db, vault_root, &rec.id)?;
        crate::knowledge_sync::append_change(
            db,
            principal,
            crate::knowledge_sync::AppendChangeInput {
                entity_type: "project",
                entity_id: &rec.id,
                operation: "create",
                rel_path: Some(&rec.folder_path),
                project_id: Some(&rec.id),
                prev_rev: None,
                new_rev: Some(&format!("v{}", rec.version)),
                source_ref: None,
                summary: Some(&format!("Created project {}", rec.name)),
            },
        )?;
        workspace_core::log_audit(
            db,
            &principal.actor_label(),
            "projects",
            "create_project",
            Some(&rec.folder_path),
            "allow",
            "ok",
            Some(&format!("session={} id={}", principal.session_id, rec.id)),
        )?;
        Ok(rec.clone())
    })();
    match res {
        Ok(saved) => {
            db.conn()
                .execute_batch("RELEASE SAVEPOINT sp_proj_create")
                .map_err(|e| format!("failed to commit savepoint: {e}"))?;
            Ok(saved)
        }
        Err(err) => {
            let _ = db.conn().execute_batch(
                "ROLLBACK TO SAVEPOINT sp_proj_create; RELEASE SAVEPOINT sp_proj_create",
            );
            let readme_path = vault_root.join(&rec.folder_path).join("README.md");
            let _ = std::fs::remove_file(readme_path);
            Err(err)
        }
    }
}

pub fn get_project(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
) -> Result<ProjectRecord, String> {
    ensure_project_tables(db)?;
    let rec = db
        .conn()
        .query_row(
            "SELECT id, slug, name, description, status, priority, owner, goals_json, repos_json, stack_json, folder_path, version, created_ms, updated_ms, updated_by
             FROM projects WHERE id = ?1 OR slug = ?1",
            [project_id],
            |r| {
                let status_s: String = r.get(4)?;
                let goals_s: String = r.get(7)?;
                let repos_s: String = r.get(8)?;
                let stack_s: String = r.get(9)?;
                Ok(ProjectRecord {
                    id: r.get(0)?,
                    slug: r.get(1)?,
                    name: r.get(2)?,
                    description: r.get(3)?,
                    status: ProjectStatus::parse_strict(&status_s).unwrap_or(ProjectStatus::Active),
                    priority: r.get(5)?,
                    owner: r.get(6)?,
                    goals: serde_json::from_str(&goals_s).unwrap_or_default(),
                    repo_links: serde_json::from_str(&repos_s).unwrap_or_default(),
                    stack: serde_json::from_str(&stack_s).unwrap_or_default(),
                    folder_path: r.get(10)?,
                    version: r.get(11)?,
                    created_ms: r.get(12)?,
                    updated_ms: r.get(13)?,
                    updated_by: r.get(14)?,
                })
            },
        )
        .map_err(|e| format!("project not found: {e}"))?;
    check_read_permission(
        principal.permission_mode,
        principal.effective_read_folders(),
        &rec.folder_path,
    )?;
    Ok(rec)
}

pub fn list_projects(
    db: &Database,
    principal: &AgentPrincipal,
) -> Result<Vec<ProjectRecord>, String> {
    ensure_project_tables(db)?;
    let mut stmt = db
        .conn()
        .prepare("SELECT id FROM projects ORDER BY updated_ms DESC")
        .map_err(|e| e.to_string())?;
    let ids: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    let mut out = Vec::new();
    for id in ids {
        if let Ok(p) = get_project(db, principal, &id) {
            out.push(p);
        }
    }
    Ok(out)
}

pub fn update_project_status(
    db: &mut Database,
    vault_root: &Path,
    principal: &AgentPrincipal,
    project_id: &str,
    new_status: &str,
    expected_version: Option<i64>,
) -> Result<ProjectRecord, String> {
    let mut rec = get_project(db, principal, project_id)?;
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &format!("{}/README.md", rec.folder_path),
    )?;
    if let Some(exp) = expected_version {
        if exp != rec.version {
            if let Err(err) = crate::knowledge_sync::record_conflict(
                db,
                principal,
                crate::knowledge_sync::RecordConflictInput {
                    entity_type: "project",
                    entity_id: &rec.id,
                    rel_path: Some(&rec.folder_path),
                    project_id: Some(&rec.id),
                    expected_rev: &format!("v{exp}"),
                    actual_rev: &format!("v{}", rec.version),
                    category: "stale_project_version",
                    detail: Some("project version mismatch on status update"),
                },
            ) {
                return Err(format!(
                    "conflict on project \"{}\": expected version {exp}, found {} (and failed to persist conflict record: {err})",
                    rec.slug, rec.version
                ));
            }
            return Err(format!(
                "conflict on project \"{}\": expected version {exp}, found {}",
                rec.slug, rec.version
            ));
        }
    }
    let prev_ver = rec.version;
    let prev_readme = vault_root.join(&rec.folder_path).join("README.md");
    let prev_readme_bytes = std::fs::read(&prev_readme).ok();
    rec.status = ProjectStatus::parse_strict(new_status)?;
    rec.version += 1;
    rec.updated_ms = now_ms();
    rec.updated_by = principal.actor_label();
    db.conn()
        .execute_batch("SAVEPOINT sp_proj_status")
        .map_err(|e| format!("failed to start savepoint: {e}"))?;
    let res = (|| -> Result<ProjectRecord, String> {
        db.conn()
            .execute(
                "UPDATE projects SET status = ?1, version = ?2, updated_ms = ?3, updated_by = ?4 WHERE id = ?5",
                params![
                    rec.status.as_str(),
                    rec.version,
                    rec.updated_ms,
                    rec.updated_by,
                    rec.id
                ],
            )
            .map_err(|e| e.to_string())?;
        write_project_markdown(db, vault_root, &rec)?;
        write_project_snapshot_json(db, vault_root, &rec.id)?;
        crate::knowledge_sync::append_change(
            db,
            principal,
            crate::knowledge_sync::AppendChangeInput {
                entity_type: "project",
                entity_id: &rec.id,
                operation: "status_change",
                rel_path: Some(&rec.folder_path),
                project_id: Some(&rec.id),
                prev_rev: Some(&format!("v{prev_ver}")),
                new_rev: Some(&format!("v{}", rec.version)),
                source_ref: None,
                summary: Some(&format!("Project status -> {}", rec.status.as_str())),
            },
        )?;
        Ok(rec.clone())
    })();
    match res {
        Ok(saved) => {
            db.conn()
                .execute_batch("RELEASE SAVEPOINT sp_proj_status")
                .map_err(|e| format!("failed to commit savepoint: {e}"))?;
            Ok(saved)
        }
        Err(err) => {
            let _ = db.conn().execute_batch(
                "ROLLBACK TO SAVEPOINT sp_proj_status; RELEASE SAVEPOINT sp_proj_status",
            );
            if let Some(old_bytes) = prev_readme_bytes {
                let _ = atomic_write_bytes(&prev_readme, &old_bytes);
            }
            Err(err)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSnapshot {
    pub project: ProjectRecord,
    pub tasks: Vec<TaskRecord>,
    pub milestones: Vec<MilestoneRecord>,
    pub decisions: Vec<DecisionRecord>,
    pub progress_events: Vec<ProgressEvent>,
    pub handoffs: Vec<SessionHandoff>,
}

/// Persists a complete canonical snapshot of a project to `Projects/<slug>/project.json`
/// so all structured project history survives SQLite index loss or rebuild.
pub fn write_project_snapshot_json(
    db: &Database,
    vault_root: &Path,
    project_id: &str,
) -> Result<(), String> {
    let sys = AgentPrincipal::desktop("snapshot-sync");
    let proj = get_project(db, &sys, project_id)?;
    let tasks = list_project_tasks(db, &sys, &proj.id)?;
    let milestones = list_milestones(db, &sys, &proj.id)?;
    let decisions = list_decisions(db, &sys, &proj.id)?;
    let progress_events = list_project_activity(db, &sys, &proj.id, 200)?;
    let mut h_stmt = db
        .conn()
        .prepare(
            "SELECT id, project_id, completed_json, current_state, changed_files_json, tests, unresolved_json, next_steps_json, actor, session_id, ts_ms
             FROM project_handoffs WHERE project_id = ?1 ORDER BY ts_ms DESC",
        )
        .map_err(|e| e.to_string())?;
    let h_rows = h_stmt
        .query_map([&proj.id], |r| {
            let c: String = r.get(2)?;
            let f: String = r.get(4)?;
            let u: String = r.get(6)?;
            let n: String = r.get(7)?;
            Ok(SessionHandoff {
                id: r.get(0)?,
                project_id: r.get(1)?,
                completed_work: serde_json::from_str(&c).unwrap_or_default(),
                current_state: r.get(3)?,
                changed_files: serde_json::from_str(&f).unwrap_or_default(),
                tests: r.get(5)?,
                unresolved_issues: serde_json::from_str(&u).unwrap_or_default(),
                next_steps: serde_json::from_str(&n).unwrap_or_default(),
                actor: r.get(8)?,
                session_id: r.get(9)?,
                ts_ms: r.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut handoffs = Vec::new();
    for r in h_rows {
        handoffs.push(r.map_err(|e| e.to_string())?);
    }
    let snap = ProjectSnapshot {
        project: proj.clone(),
        tasks,
        milestones,
        decisions,
        progress_events,
        handoffs,
    };
    let rel = format!("{}/project.json", proj.folder_path);
    let abs = validate_rel_path(vault_root, &rel)?;
    let bytes = serde_json::to_vec_pretty(&snap).map_err(|e| e.to_string())?;
    atomic_write_bytes(&abs, &bytes)
}

/// Rebuilds all derived SQLite project tables from canonical `Projects/*/project.json` files.
pub fn reconcile_projects_from_disk(db: &Database, vault_root: &Path) -> Result<usize, String> {
    ensure_project_tables(db)?;
    let projects_dir = vault_root.join("Projects");
    if !projects_dir.is_dir() {
        return Ok(0);
    }
    let mut restored = 0usize;
    let rd = std::fs::read_dir(&projects_dir).map_err(|e| e.to_string())?;
    for entry in rd.flatten() {
        let snap_path = entry.path().join("project.json");
        if !snap_path.is_file() {
            continue;
        }
        let Ok(raw) = std::fs::read(&snap_path) else {
            continue;
        };
        let Ok(snap) = serde_json::from_slice::<ProjectSnapshot>(&raw) else {
            continue;
        };
        let p = &snap.project;
        db.conn()
            .execute(
                "INSERT OR REPLACE INTO projects
                    (id, slug, name, description, status, priority, owner, goals_json, repos_json, stack_json, folder_path, version, created_ms, updated_ms, updated_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    p.id,
                    p.slug,
                    p.name,
                    p.description,
                    p.status.as_str(),
                    p.priority,
                    p.owner,
                    serde_json::to_string(&p.goals).unwrap_or_else(|_| "[]".into()),
                    serde_json::to_string(&p.repo_links).unwrap_or_else(|_| "[]".into()),
                    serde_json::to_string(&p.stack).unwrap_or_else(|_| "[]".into()),
                    p.folder_path,
                    p.version,
                    p.created_ms,
                    p.updated_ms,
                    p.updated_by
                ],
            )
            .map_err(|e| e.to_string())?;
        for t in &snap.tasks {
            db.conn()
                .execute(
                    "INSERT OR REPLACE INTO project_tasks
                        (id, project_id, milestone_id, title, description, status, priority, owner, due_date, deps_json, version, created_ms, updated_ms, updated_by)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                    params![
                        t.id, t.project_id, t.milestone_id, t.title, t.description, t.status,
                        t.priority, t.owner, t.due_date,
                        serde_json::to_string(&t.dependencies).unwrap_or_else(|_| "[]".into()),
                        t.version, t.created_ms, t.updated_ms, t.updated_by
                    ],
                )
                .map_err(|e| e.to_string())?;
        }
        for m in &snap.milestones {
            db.conn()
                .execute(
                    "INSERT OR REPLACE INTO project_milestones
                        (id, project_id, title, target_date, completion_criteria, status, updated_ms, updated_by)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![m.id, m.project_id, m.title, m.target_date, m.completion_criteria, m.status, m.updated_ms, m.updated_by],
                )
                .map_err(|e| e.to_string())?;
        }
        for d in &snap.decisions {
            db.conn()
                .execute(
                    "INSERT OR REPLACE INTO project_decisions
                        (id, project_id, title, decision, rationale, alternatives, consequences, author, ts_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![d.id, d.project_id, d.title, d.decision, d.rationale, d.alternatives, d.consequences, d.author, d.ts_ms],
                )
                .map_err(|e| e.to_string())?;
        }
        for ev in &snap.progress_events {
            db.conn()
                .execute(
                    "INSERT OR REPLACE INTO project_progress_events
                        (id, project_id, event_type, summary, detail, actor, session_id, ts_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        ev.id,
                        ev.project_id,
                        ev.event_type,
                        ev.summary,
                        ev.detail,
                        ev.actor,
                        ev.session_id,
                        ev.ts_ms
                    ],
                )
                .map_err(|e| e.to_string())?;
        }
        for h in &snap.handoffs {
            db.conn()
                .execute(
                    "INSERT OR REPLACE INTO project_handoffs
                        (id, project_id, completed_json, current_state, changed_files_json, tests, unresolved_json, next_steps_json, actor, session_id, ts_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        h.id, h.project_id,
                        serde_json::to_string(&h.completed_work).unwrap_or_else(|_| "[]".into()),
                        h.current_state,
                        serde_json::to_string(&h.changed_files).unwrap_or_else(|_| "[]".into()),
                        h.tests,
                        serde_json::to_string(&h.unresolved_issues).unwrap_or_else(|_| "[]".into()),
                        serde_json::to_string(&h.next_steps).unwrap_or_else(|_| "[]".into()),
                        h.actor, h.session_id, h.ts_ms
                    ],
                )
                .map_err(|e| e.to_string())?;
        }
        restored += 1;
    }
    Ok(restored)
}

pub fn archive_project(
    db: &mut Database,
    vault_root: &Path,
    principal: &AgentPrincipal,
    project_id: &str,
) -> Result<ProjectRecord, String> {
    update_project_status(db, vault_root, principal, project_id, "archived", None)
}

pub fn create_task(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
    title: &str,
    description: &str,
    milestone_id: Option<&str>,
    priority: Option<&str>,
) -> Result<TaskRecord, String> {
    let proj = get_project(db, principal, project_id)?;
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &proj.folder_path,
    )?;
    if title.trim().is_empty() {
        return Err("task title cannot be empty".to_string());
    }
    let now = now_ms();
    let task = TaskRecord {
        id: Uuid::new_v4().to_string(),
        project_id: proj.id,
        milestone_id: milestone_id.map(str::to_string),
        title: title.trim().to_string(),
        description: description.trim().to_string(),
        status: "open".to_string(),
        priority: priority.unwrap_or("normal").to_string(),
        owner: None,
        due_date: None,
        dependencies: Vec::new(),
        version: 1,
        created_ms: now,
        updated_ms: now,
        updated_by: principal.actor_label(),
    };
    db.conn()
        .execute(
            "INSERT INTO project_tasks
                (id, project_id, milestone_id, title, description, status, priority, version, created_ms, updated_ms, updated_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                task.id,
                task.project_id,
                task.milestone_id,
                task.title,
                task.description,
                task.status,
                task.priority,
                task.version,
                task.created_ms,
                task.updated_ms,
                task.updated_by
            ],
        )
        .map_err(|e| e.to_string())?;
    crate::knowledge_sync::append_change(
        db,
        principal,
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "task",
            entity_id: &task.id,
            operation: "create",
            rel_path: Some(&proj.folder_path),
            project_id: Some(&task.project_id),
            prev_rev: None,
            new_rev: Some("v1"),
            source_ref: None,
            summary: Some(&format!("Created task: {}", task.title)),
        },
    )?;
    Ok(task)
}

pub fn list_project_tasks(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
) -> Result<Vec<TaskRecord>, String> {
    let proj = get_project(db, principal, project_id)?;
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, project_id, milestone_id, title, description, status, priority, owner, due_date, deps_json, version, created_ms, updated_ms, updated_by
             FROM project_tasks WHERE project_id = ?1 ORDER BY created_ms ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([proj.id], |r| {
            let deps_s: String = r.get(9)?;
            Ok(TaskRecord {
                id: r.get(0)?,
                project_id: r.get(1)?,
                milestone_id: r.get(2)?,
                title: r.get(3)?,
                description: r.get(4)?,
                status: r.get(5)?,
                priority: r.get(6)?,
                owner: r.get(7)?,
                due_date: r.get(8)?,
                dependencies: serde_json::from_str(&deps_s).unwrap_or_default(),
                version: r.get(10)?,
                created_ms: r.get(11)?,
                updated_ms: r.get(12)?,
                updated_by: r.get(13)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn update_task_status(
    db: &Database,
    principal: &AgentPrincipal,
    task_id: &str,
    new_status: &str,
    expected_version: Option<i64>,
) -> Result<(), String> {
    if !matches!(new_status, "open" | "in_progress" | "blocked" | "done") {
        return Err(format!("invalid task status \"{new_status}\""));
    }
    let (project_id, cur_version): (String, i64) = db
        .conn()
        .query_row(
            "SELECT project_id, version FROM project_tasks WHERE id = ?1",
            [task_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| format!("task not found: {e}"))?;
    let proj = get_project(db, principal, &project_id)?;
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &proj.folder_path,
    )?;
    if let Some(exp) = expected_version {
        if exp != cur_version {
            if let Err(err) = crate::knowledge_sync::record_conflict(
                db,
                principal,
                crate::knowledge_sync::RecordConflictInput {
                    entity_type: "task",
                    entity_id: task_id,
                    rel_path: Some(&proj.folder_path),
                    project_id: Some(&proj.id),
                    expected_rev: &format!("v{exp}"),
                    actual_rev: &format!("v{cur_version}"),
                    category: "stale_task_version",
                    detail: Some("task version mismatch on status update"),
                },
            ) {
                return Err(format!(
                    "conflict on task \"{task_id}\": expected version {exp}, found {cur_version} (and failed to persist conflict record: {err})"
                ));
            }
            return Err(format!(
                "conflict on task \"{task_id}\": expected version {exp}, found {cur_version}"
            ));
        }
    }
    db.conn()
        .execute(
            "UPDATE project_tasks SET status = ?1, version = ?2, updated_ms = ?3, updated_by = ?4 WHERE id = ?5",
            params![new_status, cur_version + 1, now_ms(), principal.actor_label(), task_id],
        )
        .map_err(|e| e.to_string())?;
    crate::knowledge_sync::append_change(
        db,
        principal,
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "task",
            entity_id: task_id,
            operation: "status_change",
            rel_path: Some(&proj.folder_path),
            project_id: Some(&proj.id),
            prev_rev: Some(&format!("v{cur_version}")),
            new_rev: Some(&format!("v{}", cur_version + 1)),
            source_ref: None,
            summary: Some(&format!("Task status -> {new_status}")),
        },
    )?;
    Ok(())
}

/// Stage 6.13 — Edit a task's title, description, priority, or milestone assignment
/// with optimistic concurrency (`expected_version`) and change-ledger attribution.
pub fn update_task(
    db: &Database,
    principal: &AgentPrincipal,
    task_id: &str,
    input: UpdateTaskInput,
) -> Result<TaskRecord, String> {
    let (project_id, cur_version, cur_title, cur_desc, cur_prio, cur_ms): (
        String,
        i64,
        String,
        String,
        String,
        Option<String>,
    ) = db
        .conn()
        .query_row(
            "SELECT project_id, version, title, description, priority, milestone_id
             FROM project_tasks WHERE id = ?1",
            [task_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .map_err(|e| format!("task not found: {e}"))?;
    let proj = get_project(db, principal, &project_id)?;
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &proj.folder_path,
    )?;
    if let Some(exp) = input.expected_version {
        if exp != cur_version {
            if let Err(err) = crate::knowledge_sync::record_conflict(
                db,
                principal,
                crate::knowledge_sync::RecordConflictInput {
                    entity_type: "task",
                    entity_id: task_id,
                    rel_path: Some(&proj.folder_path),
                    project_id: Some(&proj.id),
                    expected_rev: &format!("v{exp}"),
                    actual_rev: &format!("v{cur_version}"),
                    category: "stale_task_version",
                    detail: Some("task version mismatch on edit"),
                },
            ) {
                return Err(format!(
                    "conflict on task \"{task_id}\": expected version {exp}, found {cur_version} (and failed to persist conflict record: {err})"
                ));
            }
            return Err(format!(
                "conflict on task \"{task_id}\": expected version {exp}, found {cur_version}"
            ));
        }
    }
    let next_title = input
        .title
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(cur_title);
    let next_desc = input
        .description
        .map(|s| s.trim().to_string())
        .unwrap_or(cur_desc);
    let next_prio = input
        .priority
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(cur_prio);
    if !matches!(next_prio.as_str(), "low" | "normal" | "high" | "critical") {
        return Err(format!("invalid task priority \"{next_prio}\""));
    }
    let next_ms = input.milestone_id.unwrap_or(cur_ms);
    let next_version = cur_version + 1;
    let now = now_ms();
    let actor = principal.actor_label();

    db.conn()
        .execute(
            "UPDATE project_tasks
             SET title = ?1, description = ?2, priority = ?3, milestone_id = ?4,
                 version = ?5, updated_ms = ?6, updated_by = ?7
             WHERE id = ?8",
            params![
                next_title,
                next_desc,
                next_prio,
                next_ms,
                next_version,
                now,
                actor,
                task_id
            ],
        )
        .map_err(|e| e.to_string())?;
    crate::knowledge_sync::append_change(
        db,
        principal,
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "task",
            entity_id: task_id,
            operation: "update",
            rel_path: Some(&proj.folder_path),
            project_id: Some(&proj.id),
            prev_rev: Some(&format!("v{cur_version}")),
            new_rev: Some(&format!("v{next_version}")),
            source_ref: None,
            summary: Some(&format!("Updated task: {next_title}")),
        },
    )?;
    let tasks = list_project_tasks(db, principal, &proj.id)?;
    tasks
        .into_iter()
        .find(|t| t.id == task_id)
        .ok_or_else(|| "updated task missing".to_string())
}

/// Stage 6.13 — Delete a task with explicit approval and optional optimistic concurrency check.
pub fn delete_task(
    db: &Database,
    principal: &AgentPrincipal,
    task_id: &str,
    expected_version: Option<i64>,
    approved: bool,
) -> Result<(), String> {
    if !approved {
        return Err("approval required: set approved=true to delete a task".to_string());
    }
    let (project_id, cur_version, title): (String, i64, String) = db
        .conn()
        .query_row(
            "SELECT project_id, version, title FROM project_tasks WHERE id = ?1",
            [task_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|e| format!("task not found: {e}"))?;
    let proj = get_project(db, principal, &project_id)?;
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &proj.folder_path,
    )?;
    if let Some(exp) = expected_version {
        if exp != cur_version {
            if let Err(err) = crate::knowledge_sync::record_conflict(
                db,
                principal,
                crate::knowledge_sync::RecordConflictInput {
                    entity_type: "task",
                    entity_id: task_id,
                    rel_path: Some(&proj.folder_path),
                    project_id: Some(&proj.id),
                    expected_rev: &format!("v{exp}"),
                    actual_rev: &format!("v{cur_version}"),
                    category: "stale_task_version",
                    detail: Some("task version mismatch on delete"),
                },
            ) {
                return Err(format!(
                    "conflict on task \"{task_id}\": expected version {exp}, found {cur_version} (and failed to persist conflict record: {err})"
                ));
            }
            return Err(format!(
                "conflict on task \"{task_id}\": expected version {exp}, found {cur_version}"
            ));
        }
    }
    db.conn()
        .execute("DELETE FROM project_tasks WHERE id = ?1", [task_id])
        .map_err(|e| e.to_string())?;
    let _ = crate::workspace_core::log_audit(
        db,
        &principal.actor_label(),
        "projects",
        "delete_task",
        Some(task_id),
        "allow",
        "ok",
        Some(&format!("Deleted task \"{title}\" from {}", proj.slug)),
    );
    crate::knowledge_sync::append_change(
        db,
        principal,
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "task",
            entity_id: task_id,
            operation: "delete",
            rel_path: Some(&proj.folder_path),
            project_id: Some(&proj.id),
            prev_rev: Some(&format!("v{cur_version}")),
            new_rev: None,
            source_ref: None,
            summary: Some(&format!("Deleted task: {title}")),
        },
    )?;
    Ok(())
}

pub fn resolve_project_id_for_milestone(
    db: &Database,
    milestone_id: &str,
) -> Result<String, String> {
    db.conn()
        .query_row(
            "SELECT project_id FROM project_milestones WHERE id = ?1",
            [milestone_id],
            |r| r.get(0),
        )
        .map_err(|e| format!("milestone not found: {e}"))
}

/// Stage 6.13 — Transition a milestone's status (`planned` | `in_progress` | `completed` | `cancelled`).
pub fn update_milestone_status(
    db: &Database,
    principal: &AgentPrincipal,
    milestone_id: &str,
    new_status: &str,
) -> Result<MilestoneRecord, String> {
    if !matches!(
        new_status,
        "planned" | "in_progress" | "completed" | "cancelled"
    ) {
        return Err(format!("invalid milestone status \"{new_status}\""));
    }
    let (project_id, title, prev_status): (String, String, String) = db
        .conn()
        .query_row(
            "SELECT project_id, title, status FROM project_milestones WHERE id = ?1",
            [milestone_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|e| format!("milestone not found: {e}"))?;
    let proj = get_project(db, principal, &project_id)?;
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &proj.folder_path,
    )?;
    let now = now_ms();
    let actor = principal.actor_label();
    db.conn()
        .execute(
            "UPDATE project_milestones SET status = ?1, updated_ms = ?2, updated_by = ?3 WHERE id = ?4",
            params![new_status, now, actor, milestone_id],
        )
        .map_err(|e| e.to_string())?;
    crate::knowledge_sync::append_change(
        db,
        principal,
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "milestone",
            entity_id: milestone_id,
            operation: "status_change",
            rel_path: Some(&proj.folder_path),
            project_id: Some(&proj.id),
            prev_rev: Some(&prev_status),
            new_rev: Some(new_status),
            source_ref: None,
            summary: Some(&format!("Milestone \"{title}\" -> {new_status}")),
        },
    )?;
    let all = list_milestones(db, principal, &proj.id)?;
    all.into_iter()
        .find(|m| m.id == milestone_id)
        .ok_or_else(|| "updated milestone missing".to_string())
}

pub fn create_milestone(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
    title: &str,
    target_date: Option<&str>,
    completion_criteria: &str,
) -> Result<MilestoneRecord, String> {
    let proj = get_project(db, principal, project_id)?;
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &proj.folder_path,
    )?;
    let ms = MilestoneRecord {
        id: Uuid::new_v4().to_string(),
        project_id: proj.id,
        title: title.trim().to_string(),
        target_date: target_date.map(str::to_string),
        completion_criteria: completion_criteria.trim().to_string(),
        status: "planned".to_string(),
        updated_ms: now_ms(),
        updated_by: principal.actor_label(),
    };
    db.conn()
        .execute(
            "INSERT INTO project_milestones
                (id, project_id, title, target_date, completion_criteria, status, updated_ms, updated_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                ms.id,
                ms.project_id,
                ms.title,
                ms.target_date,
                ms.completion_criteria,
                ms.status,
                ms.updated_ms,
                ms.updated_by
            ],
        )
        .map_err(|e| e.to_string())?;
    crate::knowledge_sync::append_change(
        db,
        principal,
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "milestone",
            entity_id: &ms.id,
            operation: "create",
            rel_path: Some(&proj.folder_path),
            project_id: Some(&ms.project_id),
            prev_rev: None,
            new_rev: None,
            source_ref: None,
            summary: Some(&format!("Created milestone: {}", ms.title)),
        },
    )?;
    Ok(ms)
}

pub fn list_milestones(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
) -> Result<Vec<MilestoneRecord>, String> {
    let proj = get_project(db, principal, project_id)?;
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, project_id, title, target_date, completion_criteria, status, updated_ms, updated_by
             FROM project_milestones WHERE project_id = ?1 ORDER BY updated_ms DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([proj.id], |r| {
            Ok(MilestoneRecord {
                id: r.get(0)?,
                project_id: r.get(1)?,
                title: r.get(2)?,
                target_date: r.get(3)?,
                completion_criteria: r.get(4)?,
                status: r.get(5)?,
                updated_ms: r.get(6)?,
                updated_by: r.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn record_decision(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
    title: &str,
    decision: &str,
    rationale: &str,
    alternatives: &str,
    consequences: &str,
) -> Result<DecisionRecord, String> {
    let proj = get_project(db, principal, project_id)?;
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &proj.folder_path,
    )?;
    let rec = DecisionRecord {
        id: Uuid::new_v4().to_string(),
        project_id: proj.id,
        title: title.trim().to_string(),
        decision: decision.trim().to_string(),
        rationale: rationale.trim().to_string(),
        alternatives: alternatives.trim().to_string(),
        consequences: consequences.trim().to_string(),
        author: principal.actor_label(),
        ts_ms: now_ms(),
        status: "active".to_string(),
        superseded_by_id: None,
        supersedes_id: None,
    };
    db.conn()
        .execute(
            "INSERT INTO project_decisions
                (id, project_id, title, decision, rationale, alternatives, consequences, author, ts_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                rec.id,
                rec.project_id,
                rec.title,
                rec.decision,
                rec.rationale,
                rec.alternatives,
                rec.consequences,
                rec.author,
                rec.ts_ms
            ],
        )
        .map_err(|e| e.to_string())?;
    crate::knowledge_sync::append_change(
        db,
        principal,
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "decision",
            entity_id: &rec.id,
            operation: "create",
            rel_path: Some(&proj.folder_path),
            project_id: Some(&rec.project_id),
            prev_rev: None,
            new_rev: None,
            source_ref: None,
            summary: Some(&format!("Recorded decision: {}", rec.title)),
        },
    )?;
    Ok(rec)
}

pub fn list_decisions(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
) -> Result<Vec<DecisionRecord>, String> {
    let proj = get_project(db, principal, project_id)?;
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, project_id, title, decision, rationale, alternatives, consequences, author, ts_ms,
                    status, superseded_by_id, supersedes_id
             FROM project_decisions WHERE project_id = ?1 ORDER BY ts_ms DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([proj.id], |r| {
            Ok(DecisionRecord {
                id: r.get(0)?,
                project_id: r.get(1)?,
                title: r.get(2)?,
                decision: r.get(3)?,
                rationale: r.get(4)?,
                alternatives: r.get(5)?,
                consequences: r.get(6)?,
                author: r.get(7)?,
                ts_ms: r.get(8)?,
                status: r
                    .get::<_, Option<String>>(9)?
                    .unwrap_or_else(default_decision_status),
                superseded_by_id: r.get(10)?,
                supersedes_id: r.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn resolve_project_id_for_decision(db: &Database, decision_id: &str) -> Result<String, String> {
    db.conn()
        .query_row(
            "SELECT project_id FROM project_decisions WHERE id = ?1",
            [decision_id],
            |r| r.get(0),
        )
        .map_err(|e| format!("decision not found: {e}"))
}

/// Stage 6.13 — Supersede an active decision with a new linked decision record.
#[allow(clippy::too_many_arguments)]
pub fn supersede_decision(
    db: &Database,
    principal: &AgentPrincipal,
    old_decision_id: &str,
    title: &str,
    decision: &str,
    rationale: &str,
    alternatives: &str,
    consequences: &str,
) -> Result<DecisionRecord, String> {
    let (project_id, cur_status, old_title): (String, String, String) = db
        .conn()
        .query_row(
            "SELECT project_id, status, title FROM project_decisions WHERE id = ?1",
            [old_decision_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|e| format!("decision not found: {e}"))?;
    if cur_status == "superseded" {
        return Err(format!(
            "decision \"{old_decision_id}\" is already superseded"
        ));
    }
    let proj = get_project(db, principal, &project_id)?;
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &proj.folder_path,
    )?;
    let new_rec = DecisionRecord {
        id: Uuid::new_v4().to_string(),
        project_id: proj.id.clone(),
        title: title.trim().to_string(),
        decision: decision.trim().to_string(),
        rationale: rationale.trim().to_string(),
        alternatives: alternatives.trim().to_string(),
        consequences: consequences.trim().to_string(),
        author: principal.actor_label(),
        ts_ms: now_ms(),
        status: "active".to_string(),
        superseded_by_id: None,
        supersedes_id: Some(old_decision_id.to_string()),
    };
    db.conn()
        .execute(
            "INSERT INTO project_decisions
                (id, project_id, title, decision, rationale, alternatives, consequences, author, ts_ms, status, superseded_by_id, supersedes_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'active', NULL, ?10)",
            params![
                new_rec.id,
                new_rec.project_id,
                new_rec.title,
                new_rec.decision,
                new_rec.rationale,
                new_rec.alternatives,
                new_rec.consequences,
                new_rec.author,
                new_rec.ts_ms,
                old_decision_id
            ],
        )
        .map_err(|e| e.to_string())?;
    db.conn()
        .execute(
            "UPDATE project_decisions SET status = 'superseded', superseded_by_id = ?1 WHERE id = ?2",
            params![new_rec.id, old_decision_id],
        )
        .map_err(|e| e.to_string())?;
    crate::knowledge_sync::append_change(
        db,
        principal,
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "decision",
            entity_id: old_decision_id,
            operation: "supersede",
            rel_path: Some(&proj.folder_path),
            project_id: Some(&proj.id),
            prev_rev: Some("active"),
            new_rev: Some("superseded"),
            source_ref: Some(&new_rec.id),
            summary: Some(&format!(
                "Superseded \"{old_title}\" with \"{}\"",
                new_rec.title
            )),
        },
    )?;
    crate::knowledge_sync::append_change(
        db,
        principal,
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "decision",
            entity_id: &new_rec.id,
            operation: "create",
            rel_path: Some(&proj.folder_path),
            project_id: Some(&proj.id),
            prev_rev: None,
            new_rev: None,
            source_ref: Some(old_decision_id),
            summary: Some(&format!(
                "Recorded decision (supersedes {old_decision_id}): {}",
                new_rec.title
            )),
        },
    )?;
    Ok(new_rec)
}

/// Returns the owning `project_id` for a task so callers never snapshot the wrong project.
pub fn resolve_project_id_for_task(db: &Database, task_id: &str) -> Result<String, String> {
    db.conn()
        .query_row(
            "SELECT project_id FROM project_tasks WHERE id = ?1",
            [task_id],
            |r| r.get::<_, String>(0),
        )
        .map_err(|e| format!("task not found: {e}"))
}

/// Executes a project mutation closure and persists the canonical `project.json` snapshot
/// inside a SQLite SAVEPOINT. If snapshot persistence fails, the SQLite mutation is rolled back
/// and the error is propagated so no misleading success is returned.
pub fn run_mutation_with_snapshot<T, F>(
    db: &Database,
    vault_root: &Path,
    project_id: &str,
    mutate: F,
) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String>,
{
    db.conn()
        .execute_batch("SAVEPOINT sp_proj_mut")
        .map_err(|e| format!("failed to start savepoint: {e}"))?;
    let res = (|| -> Result<T, String> {
        let out = mutate()?;
        write_project_snapshot_json(db, vault_root, project_id)?;
        Ok(out)
    })();
    match res {
        Ok(val) => {
            db.conn()
                .execute_batch("RELEASE SAVEPOINT sp_proj_mut")
                .map_err(|e| format!("failed to commit savepoint: {e}"))?;
            Ok(val)
        }
        Err(err) => {
            let _ = db
                .conn()
                .execute_batch("ROLLBACK TO SAVEPOINT sp_proj_mut; RELEASE SAVEPOINT sp_proj_mut");
            Err(err)
        }
    }
}

/// Returns audit log entries strictly scoped to `project_id`'s canonical folder path.
pub fn list_project_audit_log(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
    limit: usize,
) -> Result<Vec<workspace_core::AuditLogEntry>, String> {
    let proj = get_project(db, principal, project_id)?;
    workspace_core::list_audit_log_for_folder(db, &proj.folder_path, limit)
}

pub fn record_progress(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
    event_type: &str,
    summary: &str,
    detail: Option<&str>,
) -> Result<ProgressEvent, String> {
    let proj = get_project(db, principal, project_id)?;
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &proj.folder_path,
    )?;
    let actor = principal.actor_label();
    let (transport, agent_id) = workspace_core::classify_actor(&actor);
    let ev = ProgressEvent {
        id: Uuid::new_v4().to_string(),
        project_id: proj.id,
        event_type: event_type.trim().to_string(),
        summary: summary.trim().to_string(),
        detail: detail.map(str::to_string),
        actor,
        transport,
        agent_id,
        session_id: principal.session_id.clone(),
        ts_ms: now_ms(),
    };
    db.conn()
        .execute(
            "INSERT INTO project_progress_events
                (id, project_id, event_type, summary, detail, actor, session_id, ts_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                ev.id,
                ev.project_id,
                ev.event_type,
                ev.summary,
                ev.detail,
                ev.actor,
                ev.session_id,
                ev.ts_ms
            ],
        )
        .map_err(|e| e.to_string())?;
    crate::knowledge_sync::append_change(
        db,
        principal,
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "progress",
            entity_id: &ev.id,
            operation: "create",
            rel_path: Some(&proj.folder_path),
            project_id: Some(&ev.project_id),
            prev_rev: None,
            new_rev: None,
            source_ref: Some(&ev.session_id),
            summary: Some(&ev.summary),
        },
    )?;
    Ok(ev)
}

pub fn list_project_activity(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
    limit: usize,
) -> Result<Vec<ProgressEvent>, String> {
    let proj = get_project(db, principal, project_id)?;
    let lim = limit.clamp(1, 200) as i64;
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, project_id, event_type, summary, detail, actor, session_id, ts_ms
             FROM project_progress_events WHERE project_id = ?1 ORDER BY ts_ms DESC LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![proj.id, lim], |r| {
            let actor: String = r.get(5)?;
            let (transport, agent_id) = workspace_core::classify_actor(&actor);
            Ok(ProgressEvent {
                id: r.get(0)?,
                project_id: r.get(1)?,
                event_type: r.get(2)?,
                summary: r.get(3)?,
                detail: r.get(4)?,
                actor,
                transport,
                agent_id,
                session_id: r.get(6)?,
                ts_ms: r.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn create_session_handoff(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
    mut handoff: SessionHandoff,
) -> Result<SessionHandoff, String> {
    let proj = get_project(db, principal, project_id)?;
    check_write_permission(
        principal.permission_mode,
        principal.effective_write_folders(),
        &proj.folder_path,
    )?;
    handoff.id = Uuid::new_v4().to_string();
    handoff.project_id = proj.id;
    handoff.actor = principal.actor_label();
    handoff.session_id = principal.session_id.clone();
    handoff.ts_ms = now_ms();
    db.conn()
        .execute(
            "INSERT INTO project_handoffs
                (id, project_id, completed_json, current_state, changed_files_json, tests, unresolved_json, next_steps_json, actor, session_id, ts_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                handoff.id,
                handoff.project_id,
                serde_json::to_string(&handoff.completed_work).unwrap_or_else(|_| "[]".into()),
                handoff.current_state,
                serde_json::to_string(&handoff.changed_files).unwrap_or_else(|_| "[]".into()),
                handoff.tests,
                serde_json::to_string(&handoff.unresolved_issues).unwrap_or_else(|_| "[]".into()),
                serde_json::to_string(&handoff.next_steps).unwrap_or_else(|_| "[]".into()),
                handoff.actor,
                handoff.session_id,
                handoff.ts_ms
            ],
        )
        .map_err(|e| e.to_string())?;
    crate::knowledge_sync::append_change(
        db,
        principal,
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "handoff",
            entity_id: &handoff.id,
            operation: "create",
            rel_path: Some(&proj.folder_path),
            project_id: Some(&handoff.project_id),
            prev_rev: None,
            new_rev: None,
            source_ref: Some(&handoff.session_id),
            summary: Some(&format!("Session handoff: {}", handoff.current_state)),
        },
    )?;
    Ok(handoff)
}

pub fn get_latest_handoff(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
) -> Result<Option<SessionHandoff>, String> {
    let proj = get_project(db, principal, project_id)?;
    let res = db.conn().query_row(
        "SELECT id, project_id, completed_json, current_state, changed_files_json, tests, unresolved_json, next_steps_json, actor, session_id, ts_ms
         FROM project_handoffs WHERE project_id = ?1 ORDER BY ts_ms DESC LIMIT 1",
        [proj.id],
        |r| {
            let c: String = r.get(2)?;
            let f: String = r.get(4)?;
            let u: String = r.get(6)?;
            let n: String = r.get(7)?;
            Ok(SessionHandoff {
                id: r.get(0)?,
                project_id: r.get(1)?,
                completed_work: serde_json::from_str(&c).unwrap_or_default(),
                current_state: r.get(3)?,
                changed_files: serde_json::from_str(&f).unwrap_or_default(),
                tests: r.get(5)?,
                unresolved_issues: serde_json::from_str(&u).unwrap_or_default(),
                next_steps: serde_json::from_str(&n).unwrap_or_default(),
                actor: r.get(8)?,
                session_id: r.get(9)?,
                ts_ms: r.get(10)?,
            })
        },
    );
    match res {
        Ok(h) => Ok(Some(h)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Stage 6.13 — List session handoffs for a project, newest first.
pub fn list_session_handoffs(
    db: &Database,
    principal: &AgentPrincipal,
    project_id: &str,
    limit: usize,
) -> Result<Vec<SessionHandoff>, String> {
    let proj = get_project(db, principal, project_id)?;
    let lim = limit.clamp(1, 200) as i64;
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, project_id, completed_json, current_state, changed_files_json, tests,
                    unresolved_json, next_steps_json, actor, session_id, ts_ms
             FROM project_handoffs WHERE project_id = ?1 ORDER BY ts_ms DESC LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![proj.id, lim], |r| {
            let c: String = r.get(2)?;
            let f: String = r.get(4)?;
            let u: String = r.get(6)?;
            let n: String = r.get(7)?;
            Ok(SessionHandoff {
                id: r.get(0)?,
                project_id: r.get(1)?,
                completed_work: serde_json::from_str(&c).unwrap_or_default(),
                current_state: r.get(3)?,
                changed_files: serde_json::from_str(&f).unwrap_or_default(),
                tests: r.get(5)?,
                unresolved_issues: serde_json::from_str(&u).unwrap_or_default(),
                next_steps: serde_json::from_str(&n).unwrap_or_default(),
                actor: r.get(8)?,
                session_id: r.get(9)?,
                ts_ms: r.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn project_lifecycle_tasks_decisions_progress_and_handoffs() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let writer = AgentPrincipal::with_independent_scopes(
            "codex",
            "Codex",
            "mcp-stdio",
            "s-100",
            vec!["Projects".into()],
            vec!["Projects".into()],
        );

        let proj = create_project(
            &mut db,
            tmp.path(),
            &writer,
            CreateProjectInput {
                name: "Second Brain MCP".into(),
                description: "Universal knowledge server".into(),
                status: Some("active".into()),
                priority: Some("high".into()),
                owner: Some("gunesh".into()),
                goals: vec!["Ship stdio transport".into()],
                repo_links: vec!["https://github.com/Guneshbari/2nd-Brain".into()],
                stack: vec!["Rust".into(), "SQLite".into()],
            },
        )
        .unwrap();
        assert!(tmp
            .path()
            .join("Projects/second-brain-mcp/README.md")
            .is_file());

        // Optimistic concurrency conflict check.
        assert!(
            update_project_status(&mut db, tmp.path(), &writer, &proj.id, "blocked", Some(99))
                .is_err()
        );
        let blocked =
            update_project_status(&mut db, tmp.path(), &writer, &proj.id, "blocked", Some(1))
                .unwrap();
        assert_eq!(blocked.status, ProjectStatus::Blocked);
        assert_eq!(blocked.version, 2);

        let ms =
            create_milestone(&db, &writer, &proj.id, "M1", Some("2027-01-15"), "CI green").unwrap();
        assert_eq!(list_milestones(&db, &writer, &proj.id).unwrap().len(), 1);

        let task = create_task(
            &db,
            &writer,
            &proj.id,
            "Write stdio loop",
            "JSON-RPC 2.0",
            Some(&ms.id),
            Some("high"),
        )
        .unwrap();
        assert!(update_task_status(&db, &writer, &task.id, "done", Some(99)).is_err());
        update_task_status(&db, &writer, &task.id, "done", Some(1)).unwrap();
        assert_eq!(
            list_project_tasks(&db, &writer, &proj.id).unwrap()[0].status,
            "done"
        );

        record_decision(
            &db,
            &writer,
            &proj.id,
            "MCP Transport",
            "Use stdio first",
            "Zero open ports",
            "HTTP",
            "Local only",
        )
        .unwrap();
        assert_eq!(list_decisions(&db, &writer, &proj.id).unwrap().len(), 1);

        record_progress(
            &db,
            &writer,
            &proj.id,
            "completed",
            "Implemented Knowledge API",
            None,
        )
        .unwrap();
        assert_eq!(
            list_project_activity(&db, &writer, &proj.id, 10)
                .unwrap()
                .len(),
            1
        );

        create_session_handoff(
            &db,
            &writer,
            &proj.id,
            SessionHandoff {
                id: String::new(),
                project_id: String::new(),
                completed_work: vec!["Stage 6.3.1".into()],
                current_state: "Ready for MCP".into(),
                changed_files: vec!["knowledge_api.rs".into()],
                tests: "all green".into(),
                unresolved_issues: vec![],
                next_steps: vec!["Build secondbrain-mcp".into()],
                actor: String::new(),
                session_id: String::new(),
                ts_ms: 0,
            },
        )
        .unwrap();
        let handoff = get_latest_handoff(&db, &writer, &proj.id).unwrap().unwrap();
        assert_eq!(handoff.current_state, "Ready for MCP");
        assert_eq!(handoff.actor, "mcp-stdio:codex");

        // Recover full project state from canonical Projects/<slug>/project.json after SQLite loss.
        write_project_snapshot_json(&db, tmp.path(), &proj.id).unwrap();
        drop(db);
        let _ = std::fs::remove_file(tmp.path().join(".context/index.sqlite"));
        let fresh_db = Database::open_vault(tmp.path()).unwrap();
        let restored = reconcile_projects_from_disk(&fresh_db, tmp.path()).unwrap();
        assert_eq!(restored, 1);
        assert_eq!(
            list_project_tasks(&fresh_db, &writer, &proj.id)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            list_milestones(&fresh_db, &writer, &proj.id).unwrap().len(),
            1
        );
        assert_eq!(
            list_decisions(&fresh_db, &writer, &proj.id).unwrap().len(),
            1
        );
        assert_eq!(
            list_project_activity(&fresh_db, &writer, &proj.id, 10)
                .unwrap()
                .len(),
            1
        );
        assert!(get_latest_handoff(&fresh_db, &writer, &proj.id)
            .unwrap()
            .is_some());
    }

    #[test]
    fn nested_independent_write_scope_blocks_sibling_project_mutations() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let admin = AgentPrincipal::desktop("admin");
        let alpha = create_project(
            &mut db,
            tmp.path(),
            &admin,
            CreateProjectInput {
                name: "Alpha".into(),
                description: "Allowed".into(),
                status: Some("active".into()),
                priority: None,
                owner: None,
                goals: vec![],
                repo_links: vec![],
                stack: vec![],
            },
        )
        .unwrap();
        let beta = create_project(
            &mut db,
            tmp.path(),
            &admin,
            CreateProjectInput {
                name: "Beta".into(),
                description: "Read-only".into(),
                status: Some("active".into()),
                priority: None,
                owner: None,
                goals: vec![],
                repo_links: vec![],
                stack: vec![],
            },
        )
        .unwrap();
        let beta_task = create_task(&db, &admin, &beta.id, "Locked", "", None, None).unwrap();

        // Read Projects/*, write ONLY Projects/alpha.
        let scoped = AgentPrincipal::with_independent_scopes(
            "nested-agent",
            "Nested",
            "mcp-stdio",
            "s-nest",
            vec!["Projects".into()],
            vec!["Projects/alpha".into()],
        );

        // Reads succeed on both alpha and beta.
        assert!(get_project(&db, &scoped, &alpha.id).is_ok());
        assert!(get_project(&db, &scoped, &beta.id).is_ok());

        // Writes succeed on alpha.
        assert!(record_progress(&db, &scoped, &alpha.id, "update", "ok", None).is_ok());

        // Writes MUST be denied on sibling project beta across EVERY mutable operation.
        assert!(
            update_project_status(&mut db, tmp.path(), &scoped, &beta.id, "blocked", None).is_err()
        );
        assert!(create_task(&db, &scoped, &beta.id, "sneak", "", None, None).is_err());
        assert!(update_task_status(&db, &scoped, &beta_task.id, "done", None).is_err());
        assert!(create_milestone(&db, &scoped, &beta.id, "m", None, "").is_err());
        assert!(record_decision(&db, &scoped, &beta.id, "d", "x", "y", "", "").is_err());
        assert!(record_progress(&db, &scoped, &beta.id, "update", "bad", None).is_err());
        assert!(create_session_handoff(
            &db,
            &scoped,
            &beta.id,
            SessionHandoff {
                id: String::new(),
                project_id: String::new(),
                completed_work: vec![],
                current_state: "bad".into(),
                changed_files: vec![],
                tests: String::new(),
                unresolved_issues: vec![],
                next_steps: vec![],
                actor: String::new(),
                session_id: String::new(),
                ts_ms: 0,
            },
        )
        .is_err());
    }

    #[test]
    fn snapshot_persistence_failure_rolls_back_sqlite_and_propagates_error() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let admin = AgentPrincipal::desktop("desktop-ui");
        let alpha = create_project(
            &mut db,
            tmp.path(),
            &admin,
            CreateProjectInput {
                name: "Alpha".into(),
                description: "Snapshot test".into(),
                status: Some("active".into()),
                priority: None,
                owner: None,
                goals: vec![],
                repo_links: vec![],
                stack: vec![],
            },
        )
        .unwrap();
        assert!(tmp.path().join("Projects/alpha/project.json").is_file());

        // Obstruct project.json with a directory so atomic write MUST fail.
        let snap_path = tmp.path().join("Projects/alpha/project.json");
        std::fs::remove_file(&snap_path).unwrap();
        std::fs::create_dir(&snap_path).unwrap();

        let err = run_mutation_with_snapshot(&db, tmp.path(), &alpha.id, || {
            create_task(&db, &admin, &alpha.id, "Ghost Task", "", None, None)
        });
        assert!(
            err.is_err(),
            "snapshot persistence failure must return an error"
        );
        // Savepoint rollback guarantees SQLite does NOT retain the uncommitted task.
        assert!(list_project_tasks(&db, &admin, &alpha.id)
            .unwrap()
            .is_empty());

        // Restore snapshot file and confirm normal mutation + ownership lookup succeed.
        std::fs::remove_dir(&snap_path).unwrap();
        let task = run_mutation_with_snapshot(&db, tmp.path(), &alpha.id, || {
            create_task(&db, &admin, &alpha.id, "Real Task", "", None, None)
        })
        .unwrap();
        assert_eq!(
            resolve_project_id_for_task(&db, &task.id).unwrap(),
            alpha.id
        );
        let raw = std::fs::read_to_string(&snap_path).unwrap();
        assert!(raw.contains("Real Task"));

        // Verify project-scoped audit log isolation.
        let beta = create_project(
            &mut db,
            tmp.path(),
            &admin,
            CreateProjectInput {
                name: "Beta".into(),
                description: "Other project".into(),
                status: Some("active".into()),
                priority: None,
                owner: None,
                goals: vec![],
                repo_links: vec![],
                stack: vec![],
            },
        )
        .unwrap();
        let alpha_logs = list_project_audit_log(&db, &admin, &alpha.id, 20).unwrap();
        assert!(!alpha_logs.is_empty());
        assert!(alpha_logs
            .iter()
            .all(|l| l.target_path.as_deref() == Some("Projects/alpha")));
        let beta_logs = list_project_audit_log(&db, &admin, &beta.id, 20).unwrap();
        assert!(!beta_logs.is_empty());
        assert!(beta_logs
            .iter()
            .all(|l| l.target_path.as_deref() == Some("Projects/beta")));
    }

    #[test]
    fn stage_613_task_edit_delete_milestone_status_decision_supersede_and_handoff_history() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let writer = AgentPrincipal::with_independent_scopes(
            "agent-613",
            "Agent 613",
            "mcp-http",
            "s-613",
            vec!["Projects".into()],
            vec!["Projects".into()],
        );
        let proj = create_project(
            &mut db,
            tmp.path(),
            &writer,
            CreateProjectInput {
                name: "Lifecycle".into(),
                description: "Stage 6.13 test".into(),
                status: Some("active".into()),
                priority: None,
                owner: None,
                goals: vec![],
                repo_links: vec![],
                stack: vec![],
            },
        )
        .unwrap();

        // 1. Milestone status transitions.
        let ms =
            create_milestone(&db, &writer, &proj.id, "Beta Release", None, "All green").unwrap();
        let ms_ip = update_milestone_status(&db, &writer, &ms.id, "in_progress").unwrap();
        assert_eq!(ms_ip.status, "in_progress");
        let ms_done = update_milestone_status(&db, &writer, &ms.id, "completed").unwrap();
        assert_eq!(ms_done.status, "completed");
        assert!(update_milestone_status(&db, &writer, &ms.id, "bogus").is_err());

        // 2. Task editing with optimistic concurrency & conflict recording.
        let task = create_task(&db, &writer, &proj.id, "Draft", "", None, Some("normal")).unwrap();
        let edited = update_task(
            &db,
            &writer,
            &task.id,
            UpdateTaskInput {
                title: Some("Draft v2".into()),
                description: Some("Updated details".into()),
                priority: Some("high".into()),
                milestone_id: Some(Some(ms.id.clone())),
                expected_version: Some(task.version),
            },
        )
        .unwrap();
        assert_eq!(edited.title, "Draft v2");
        assert_eq!(edited.priority, "high");
        assert_eq!(edited.version, task.version + 1);
        assert!(update_task(
            &db,
            &writer,
            &task.id,
            UpdateTaskInput {
                title: Some("Stale".into()),
                description: None,
                priority: None,
                milestone_id: None,
                expected_version: Some(task.version),
            },
        )
        .is_err());

        // 3. Task deletion requires explicit approval.
        assert!(delete_task(&db, &writer, &task.id, Some(edited.version), false).is_err());
        delete_task(&db, &writer, &task.id, Some(edited.version), true).unwrap();
        assert!(list_project_tasks(&db, &writer, &proj.id)
            .unwrap()
            .is_empty());

        // 4. Decision superseding & linking.
        let d1 = record_decision(
            &db,
            &writer,
            &proj.id,
            "Initial DB",
            "Use SQLite",
            "Local first",
            "",
            "",
        )
        .unwrap();
        let d2 = supersede_decision(
            &db,
            &writer,
            &d1.id,
            "DB with FTS5",
            "Use SQLite + FTS5",
            "Fast search",
            "",
            "",
        )
        .unwrap();
        assert_eq!(d2.supersedes_id.as_deref(), Some(d1.id.as_str()));
        assert_eq!(d2.status, "active");
        // Cannot supersede an already-superseded decision.
        assert!(supersede_decision(&db, &writer, &d1.id, "Again", "Nope", "", "", "").is_err());
        let decisions = list_decisions(&db, &writer, &proj.id).unwrap();
        let old = decisions.iter().find(|d| d.id == d1.id).unwrap();
        assert_eq!(old.status, "superseded");
        assert_eq!(old.superseded_by_id.as_deref(), Some(d2.id.as_str()));

        // 5. Session handoff history listing (newest first).
        for i in 1..=3 {
            let h = SessionHandoff {
                id: String::new(),
                project_id: proj.id.clone(),
                completed_work: vec![],
                current_state: format!("State {i}"),
                changed_files: vec![],
                tests: "ok".into(),
                unresolved_issues: vec![],
                next_steps: vec![],
                actor: String::new(),
                session_id: format!("s-{i}"),
                ts_ms: 0,
            };
            create_session_handoff(&db, &writer, &proj.id, h).unwrap();
        }
        let history = list_session_handoffs(&db, &writer, &proj.id, 10).unwrap();
        assert_eq!(history.len(), 3);

        // Verify sync ledger observed the lifecycle events.
        let page = crate::knowledge_sync::get_changes_since(
            &db,
            &writer,
            None,
            crate::knowledge_sync::ChangesOptions {
                limit: Some(50),
                ..Default::default()
            },
        )
        .unwrap();
        let ops: Vec<&str> = page.changes.iter().map(|c| c.operation.as_str()).collect();
        assert!(ops.contains(&"delete"));
        assert!(ops.contains(&"supersede"));
        assert!(ops.contains(&"status_change"));
    }
}
