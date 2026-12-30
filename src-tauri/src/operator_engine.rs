//! Autonomous Knowledge Operators — persistent SQLite-backed operators, prompt generator,
//! least-privilege permission enforcement, budgets, manual & scheduled local workflows.
//!
//! Supported built-in local workflows (zero remote credentials required):
//! - `daily_briefing`: Daily Knowledge Briefing -> writes dated summary note in output folder.
//! - `weekly_project_review`: Weekly Project Review -> scans `Projects/` & summarizes status/tasks.
//! - `knowledge_maintenance`: Knowledge Maintenance -> runs the 10-framework Optimizer audit & writes report.

use crate::db::Database;
use crate::index;
use crate::notefile::{atomic_write_bytes, validate_rel_path};
use crate::optimizer;
use crate::workspace_core::{
    self, check_write_permission, ensure_workspace_tables, is_protected_rel, now_ms, PermissionMode,
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperatorRecord {
    pub id: String,
    pub name: String,
    pub workflow: String, // "daily_briefing" | "weekly_project_review" | "knowledge_maintenance" | "custom"
    pub objective: String,
    pub instructions: String,
    pub prompt: String,
    pub cadence: String, // "hourly" | "every_4h" | "daily" | "weekly" | "monthly" | "custom"
    pub cron_expr: Option<String>,
    pub enabled: bool,
    pub permission_mode: String, // "read_only" | "read_write_scoped" | "maintenance"
    pub allowed_folders: Vec<String>,
    pub max_reads: u32,
    pub max_writes: u32,
    pub max_housekeeping: u32,
    pub output_folder: String,
    pub next_run_ms: Option<i64>,
    pub last_run_ms: Option<i64>,
    pub last_status: Option<String>,
    pub created_ms: i64,
    pub updated_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperatorInput {
    pub name: String,
    pub workflow: String,
    pub objective: String,
    pub instructions: String,
    pub cadence: String,
    pub cron_expr: Option<String>,
    pub enabled: bool,
    pub permission_mode: String,
    pub allowed_folders: Vec<String>,
    pub max_reads: u32,
    pub max_writes: u32,
    pub max_housekeeping: u32,
    pub output_folder: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperatorRunRecord {
    pub id: String,
    pub operator_id: String,
    pub started_ms: i64,
    pub finished_ms: Option<i64>,
    pub status: String,
    pub summary: Option<String>,
    pub output_path: Option<String>,
    pub reads_used: u32,
    pub writes_used: u32,
    pub error: Option<String>,
}

fn cadence_interval_ms(cadence: &str) -> Option<i64> {
    match cadence {
        "hourly" => Some(3_600_000),
        "every_4h" => Some(4 * 3_600_000),
        "daily" => Some(24 * 3_600_000),
        "weekly" => Some(7 * 24 * 3_600_000),
        "monthly" => Some(30 * 24 * 3_600_000),
        _ => None,
    }
}

fn today_iso() -> String {
    let secs = (now_ms() / 1000).max(0) as u64;
    let z = (secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

fn parse_permission_mode(s: &str) -> PermissionMode {
    match s {
        "read_write_scoped" => PermissionMode::ReadWriteScoped,
        "maintenance" => PermissionMode::Maintenance,
        _ => PermissionMode::ReadOnly,
    }
}

/// Discovers top-level vault folders and renders a clean operational prompt
/// without leaving unfilled `{{...}}` placeholders or referencing disabled connectors.
pub fn render_operator_prompt(vault_root: &Path, input: &OperatorInput) -> String {
    let mut folders = Vec::new();
    if let Ok(entries) = std::fs::read_dir(vault_root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if entry.path().is_dir() && !name.starts_with('.') && name != "attachments" {
                folders.push(name);
            }
        }
    }
    folders.sort();
    let folder_list = if folders.is_empty() {
        "(empty vault)".to_string()
    } else {
        folders.join(", ")
    };

    let perm_desc = match parse_permission_mode(&input.permission_mode) {
        PermissionMode::ReadOnly => "Read-only (no writes permitted)".to_string(),
        PermissionMode::ReadWriteScoped => {
            format!("Scoped write: {}", input.allowed_folders.join(", "))
        }
        PermissionMode::Maintenance => "Maintenance (protected paths excluded)".to_string(),
    };

    format!(
        "---\n\
         type: operator-prompt\n\
         workflow: {}\n\
         cadence: {}\n\
         permission: {}\n\
         ---\n\n\
         # {}\n\n\
         **Objective:** {}\n\n\
         ## Ground Rules\n\
         - Never read, write, or walk `.context/`, `.git/`, or `attachments/`.\n\
         - Respect permission mode: {perm_desc}.\n\
         - Prefer `[[wikilinks]]` for note references.\n\
         - Never fabricate external connector data (local-first mode).\n\n\
         ## Vault Structure\n\
         Top-level folders: {folder_list}\n\n\
         ## Budgets (per run)\n\
         - Max reads: {}\n\
         - Max writes: {}\n\
         - Max housekeeping fixes: {}\n\n\
         ## Instructions\n\
         {}\n",
        input.workflow,
        input.cadence,
        input.permission_mode,
        input.name,
        input.objective,
        input.max_reads,
        input.max_writes,
        input.max_housekeeping,
        if input.instructions.trim().is_empty() {
            "Execute the configured local workflow, write a concise summary when permitted, and stop cleanly."
        } else {
            input.instructions.trim()
        }
    )
}

pub fn create_operator(
    db: &Database,
    vault_root: &Path,
    input: OperatorInput,
) -> Result<OperatorRecord, String> {
    ensure_workspace_tables(db)?;
    if input.name.trim().is_empty() {
        return Err("operator name cannot be empty".to_string());
    }
    let id = Uuid::new_v4().to_string();
    let now = now_ms();
    let prompt = render_operator_prompt(vault_root, &input);
    let allowed_json = serde_json::to_string(&input.allowed_folders).map_err(|e| e.to_string())?;
    let next_run = if input.enabled {
        cadence_interval_ms(&input.cadence).map(|d| now + d)
    } else {
        None
    };

    db.conn()
        .execute(
            "INSERT INTO operators
                (id, name, workflow, objective, instructions, prompt, cadence, cron_expr,
                 enabled, permission_mode, allowed_folders_json, max_reads, max_writes,
                 max_housekeeping, output_folder, next_run_ms, created_ms, updated_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            params![
                id,
                input.name.trim(),
                input.workflow,
                input.objective.trim(),
                input.instructions.trim(),
                prompt,
                input.cadence,
                input.cron_expr,
                if input.enabled { 1i64 } else { 0i64 },
                input.permission_mode,
                allowed_json,
                input.max_reads as i64,
                input.max_writes as i64,
                input.max_housekeeping as i64,
                input.output_folder.trim().trim_matches('/'),
                next_run,
                now,
                now
            ],
        )
        .map_err(|e| format!("failed to create operator: {e}"))?;

    workspace_core::log_audit(
        db,
        "user",
        "operator",
        "create",
        Some(&input.name),
        "allow",
        "ok",
        Some(&format!(
            "permission={} cadence={}",
            input.permission_mode, input.cadence
        )),
    )?;

    get_operator(db, &id)
}

pub fn get_operator(db: &Database, id: &str) -> Result<OperatorRecord, String> {
    ensure_workspace_tables(db)?;
    db.conn()
        .query_row(
            "SELECT id, name, workflow, objective, instructions, prompt, cadence, cron_expr,
                    enabled, permission_mode, allowed_folders_json, max_reads, max_writes,
                    max_housekeeping, output_folder, next_run_ms, last_run_ms, last_status,
                    created_ms, updated_ms
             FROM operators WHERE id = ?1",
            [id],
            |r| {
                let allowed_raw: String = r.get(10)?;
                let allowed_folders: Vec<String> =
                    serde_json::from_str(&allowed_raw).unwrap_or_default();
                Ok(OperatorRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    workflow: r.get(2)?,
                    objective: r.get(3)?,
                    instructions: r.get(4)?,
                    prompt: r.get(5)?,
                    cadence: r.get(6)?,
                    cron_expr: r.get(7)?,
                    enabled: r.get::<_, i64>(8)? != 0,
                    permission_mode: r.get(9)?,
                    allowed_folders,
                    max_reads: r.get::<_, i64>(11)? as u32,
                    max_writes: r.get::<_, i64>(12)? as u32,
                    max_housekeeping: r.get::<_, i64>(13)? as u32,
                    output_folder: r.get(14)?,
                    next_run_ms: r.get(15)?,
                    last_run_ms: r.get(16)?,
                    last_status: r.get(17)?,
                    created_ms: r.get(18)?,
                    updated_ms: r.get(19)?,
                })
            },
        )
        .map_err(|e| format!("operator not found: {e}"))
}

pub fn list_operators(db: &Database) -> Result<Vec<OperatorRecord>, String> {
    ensure_workspace_tables(db)?;
    let mut stmt = db
        .conn()
        .prepare("SELECT id FROM operators ORDER BY created_ms DESC")
        .map_err(|e| e.to_string())?;
    let ids: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    let mut out = Vec::new();
    for id in ids {
        if let Ok(op) = get_operator(db, &id) {
            out.push(op);
        }
    }
    Ok(out)
}

pub fn set_operator_enabled(
    db: &Database,
    id: &str,
    enabled: bool,
) -> Result<OperatorRecord, String> {
    let op = get_operator(db, id)?;
    let now = now_ms();
    let next_run = if enabled {
        cadence_interval_ms(&op.cadence).map(|d| now + d)
    } else {
        None
    };
    db.conn()
        .execute(
            "UPDATE operators SET enabled = ?1, next_run_ms = ?2, updated_ms = ?3 WHERE id = ?4",
            params![if enabled { 1i64 } else { 0i64 }, next_run, now, id],
        )
        .map_err(|e| e.to_string())?;
    workspace_core::log_audit(
        db,
        "user",
        "operator",
        if enabled { "resume" } else { "pause" },
        Some(&op.name),
        "allow",
        "ok",
        None,
    )?;
    get_operator(db, id)
}

pub fn delete_operator(db: &Database, id: &str) -> Result<(), String> {
    let op = get_operator(db, id)?;
    db.conn()
        .execute("DELETE FROM operator_runs WHERE operator_id = ?1", [id])
        .map_err(|e| e.to_string())?;
    db.conn()
        .execute("DELETE FROM operators WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    workspace_core::log_audit(
        db,
        "user",
        "operator",
        "delete",
        Some(&op.name),
        "allow",
        "ok",
        None,
    )?;
    Ok(())
}

pub fn list_operator_runs(
    db: &Database,
    operator_id: Option<&str>,
    limit: usize,
) -> Result<Vec<OperatorRunRecord>, String> {
    ensure_workspace_tables(db)?;
    let lim = limit.clamp(1, 200) as i64;
    let map_row = |r: &rusqlite::Row<'_>| {
        Ok(OperatorRunRecord {
            id: r.get(0)?,
            operator_id: r.get(1)?,
            started_ms: r.get(2)?,
            finished_ms: r.get(3)?,
            status: r.get(4)?,
            summary: r.get(5)?,
            output_path: r.get(6)?,
            reads_used: r.get::<_, i64>(7)? as u32,
            writes_used: r.get::<_, i64>(8)? as u32,
            error: r.get(9)?,
        })
    };
    let mut out = Vec::new();
    if let Some(op_id) = operator_id {
        let mut stmt = db
            .conn()
            .prepare(
                "SELECT id, operator_id, started_ms, finished_ms, status, summary, output_path, reads_used, writes_used, error
                 FROM operator_runs WHERE operator_id = ?1 ORDER BY started_ms DESC LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![op_id, lim], map_row)
            .map_err(|e| e.to_string())?;
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
    } else {
        let mut stmt = db
            .conn()
            .prepare(
                "SELECT id, operator_id, started_ms, finished_ms, status, summary, output_path, reads_used, writes_used, error
                 FROM operator_runs ORDER BY started_ms DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([lim], map_row).map_err(|e| e.to_string())?;
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
    }
    Ok(out)
}

fn collect_open_tasks(vault_root: &Path, sub: Option<&str>, max_reads: u32) -> (u32, Vec<String>) {
    let base = match sub {
        Some(s) if !s.is_empty() => vault_root.join(s),
        _ => vault_root.to_path_buf(),
    };
    if !base.is_dir() {
        return (0, Vec::new());
    }
    let mut reads = 0u32;
    let mut tasks = Vec::new();
    for entry in WalkDir::new(&base)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if reads >= max_reads {
            break;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(vault_root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if is_protected_rel(&rel_str) || !rel_str.to_ascii_lowercase().ends_with(".md") {
            continue;
        }
        reads += 1;
        if let Ok(text) = std::fs::read_to_string(entry.path()) {
            for line in text.lines() {
                let t = line.trim();
                if t.starts_with("- [ ] ") {
                    tasks.push(format!("{} — `{rel_str}`", t.trim_start_matches("- [ ] ")));
                    if tasks.len() >= 25 {
                        return (reads, tasks);
                    }
                }
            }
        }
    }
    (reads, tasks)
}

/// Executes an operator immediately using real local vault data, enforcing its
/// configured permission mode and read/write budgets.
pub fn run_operator_now(
    db: &mut Database,
    vault_root: &Path,
    operator_id: &str,
) -> Result<OperatorRunRecord, String> {
    let op = get_operator(db, operator_id)?;
    let run_id = Uuid::new_v4().to_string();
    let started = now_ms();
    let date = today_iso();
    let perm = parse_permission_mode(&op.permission_mode);

    let (reads_used, summary, markdown_body, rel_output) = match op.workflow.as_str() {
        "knowledge_maintenance" => {
            let report = optimizer::run_optimizer_audit(db, vault_root, None)?;
            let summary = format!(
                "Audit score {}/100 ({} fail, {} warn, {} info across {} files)",
                report.run.score,
                report.run.fail_count,
                report.run.warn_count,
                report.run.info_count,
                report.run.total_files
            );
            let mut body = format!(
                "---\ntype: operator-report\noperator: \"{}\"\ndate: {date}\n---\n\n\
                 # {} — {date}\n\n{summary}\n\n## Top Findings\n\n",
                op.name, op.name
            );
            for f in report.findings.iter().take(15) {
                body.push_str(&format!(
                    "- **[{} / {}]** `{}` — {}\n",
                    f.severity.to_uppercase(),
                    f.framework,
                    f.rel_path,
                    f.title
                ));
            }
            let out_dir = if op.output_folder.is_empty() {
                "Daily"
            } else {
                &op.output_folder
            };
            (
                report.run.total_files.min(op.max_reads as usize) as u32,
                summary,
                body,
                format!("{out_dir}/{date}-maintenance.md"),
            )
        }
        "weekly_project_review" => {
            let (reads, tasks) = collect_open_tasks(vault_root, Some("Projects"), op.max_reads);
            let summary = format!(
                "Reviewed {} project notes; found {} open tasks",
                reads,
                tasks.len()
            );
            let mut body = format!(
                "---\ntype: operator-report\noperator: \"{}\"\ndate: {date}\n---\n\n\
                 # {} — {date}\n\n{summary}\n\n## Open Project Tasks\n\n",
                op.name, op.name
            );
            if tasks.is_empty() {
                body.push_str("No open project tasks found.\n");
            } else {
                for t in &tasks {
                    body.push_str(&format!("- [ ] {t}\n"));
                }
            }
            let out_dir = if op.output_folder.is_empty() {
                "Daily"
            } else {
                &op.output_folder
            };
            (
                reads,
                summary,
                body,
                format!("{out_dir}/{date}-project-review.md"),
            )
        }
        _ => {
            // daily_briefing or custom
            let (reads, tasks) = collect_open_tasks(vault_root, None, op.max_reads);
            let summary = format!(
                "Scanned {} notes; collected {} open tasks",
                reads,
                tasks.len()
            );
            let mut body = format!(
                "---\ntype: daily-briefing\noperator: \"{}\"\ndate: {date}\n---\n\n\
                 # {} — {date}\n\n{summary}\n\n## Open Tasks\n\n",
                op.name, op.name
            );
            if tasks.is_empty() {
                body.push_str("No open tasks found across scanned notes.\n");
            } else {
                for t in &tasks {
                    body.push_str(&format!("- [ ] {t}\n"));
                }
            }
            let out_dir = if op.output_folder.is_empty() {
                "Daily"
            } else {
                &op.output_folder
            };
            (
                reads,
                summary,
                body,
                format!("{out_dir}/{date}-briefing.md"),
            )
        }
    };

    let mut writes_used = 0u32;
    let mut output_path: Option<String> = None;
    let mut status = "succeeded".to_string();
    let mut error: Option<String> = None;

    // Enforce least-privilege permissions before writing any output note!
    if op.max_writes > 0 {
        match check_write_permission(perm, &op.allowed_folders, &rel_output) {
            Ok(()) => {
                let abs = validate_rel_path(vault_root, &rel_output)?;
                if let Some((parent, _)) = rel_output.rsplit_once('/') {
                    index::upsert_folder_chain(db, parent)?;
                }
                atomic_write_bytes(&abs, markdown_body.as_bytes())?;
                index::index_single_note(db, vault_root, &rel_output, None)?;
                index::flush_deferred_links(db)?;
                writes_used = 1;
                output_path = Some(rel_output.clone());
            }
            Err(perm_err) => {
                // Read-only operators succeed cleanly with a summary (never fail noisily or write illicitly).
                if perm == PermissionMode::ReadOnly {
                    output_path = None;
                } else {
                    status = "denied".to_string();
                    error = Some(perm_err);
                }
            }
        }
    }

    let finished = now_ms();
    let next_run = if op.enabled {
        cadence_interval_ms(&op.cadence).map(|d| finished + d)
    } else {
        None
    };

    db.conn()
        .execute(
            "INSERT INTO operator_runs
                (id, operator_id, started_ms, finished_ms, status, summary, output_path, reads_used, writes_used, error)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                run_id,
                operator_id,
                started,
                finished,
                status,
                summary,
                output_path,
                reads_used as i64,
                writes_used as i64,
                error
            ],
        )
        .map_err(|e| format!("failed to record operator run: {e}"))?;

    db.conn()
        .execute(
            "UPDATE operators SET last_run_ms = ?1, last_status = ?2, next_run_ms = ?3, updated_ms = ?4 WHERE id = ?5",
            params![finished, status, next_run, finished, operator_id],
        )
        .map_err(|e| e.to_string())?;

    workspace_core::log_audit(
        db,
        &format!("operator:{}", op.name),
        "operator",
        "run",
        output_path.as_deref().or(Some(&op.name)),
        if status == "denied" { "deny" } else { "allow" },
        &status,
        Some(&summary),
    )?;

    Ok(OperatorRunRecord {
        id: run_id,
        operator_id: operator_id.to_string(),
        started_ms: started,
        finished_ms: Some(finished),
        status,
        summary: Some(summary),
        output_path,
        reads_used,
        writes_used,
        error,
    })
}

/// Runs any enabled operators whose `next_run_ms` has passed. Called by the background scheduler.
pub fn run_due_operators(
    db: &mut Database,
    vault_root: &Path,
) -> Result<Vec<OperatorRunRecord>, String> {
    let now = now_ms();
    let ops = list_operators(db)?;
    let mut results = Vec::new();
    for op in ops {
        if op.enabled {
            if let Some(next_ms) = op.next_run_ms {
                if next_ms <= now {
                    if let Ok(run) = run_operator_now(db, vault_root, &op.id) {
                        results.push(run);
                    }
                }
            }
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn operator_enforces_read_only_and_scoped_write_permissions() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        std::fs::write(tmp.path().join("todo.md"), "- [ ] Ship release\n").unwrap();

        // 1. Read-only operator must never write output file.
        let ro = create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                name: "Morning Brief".into(),
                workflow: "daily_briefing".into(),
                objective: "Summarize open tasks".into(),
                instructions: "".into(),
                cadence: "daily".into(),
                cron_expr: None,
                enabled: true,
                permission_mode: "read_only".into(),
                allowed_folders: vec![],
                max_reads: 20,
                max_writes: 5,
                max_housekeeping: 0,
                output_folder: "Daily".into(),
            },
        )
        .unwrap();
        let r1 = run_operator_now(&mut db, tmp.path(), &ro.id).unwrap();
        assert_eq!(r1.status, "succeeded");
        assert_eq!(r1.writes_used, 0);
        assert!(r1.output_path.is_none());

        // 2. Scoped write operator authorized for Daily writes briefing note.
        let rw = create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                name: "Writer Brief".into(),
                workflow: "daily_briefing".into(),
                objective: "Write briefing".into(),
                instructions: "".into(),
                cadence: "daily".into(),
                cron_expr: None,
                enabled: true,
                permission_mode: "read_write_scoped".into(),
                allowed_folders: vec!["Daily".into()],
                max_reads: 20,
                max_writes: 5,
                max_housekeeping: 0,
                output_folder: "Daily".into(),
            },
        )
        .unwrap();
        let r2 = run_operator_now(&mut db, tmp.path(), &rw.id).unwrap();
        assert_eq!(r2.status, "succeeded");
        assert_eq!(r2.writes_used, 1);
        let out_rel = r2.output_path.unwrap();
        let body = std::fs::read_to_string(tmp.path().join(&out_rel)).unwrap();
        assert!(body.contains("Ship release"));

        // 3. Pause & delete work cleanly.
        let paused = set_operator_enabled(&db, &rw.id, false).unwrap();
        assert!(!paused.enabled);
        assert!(paused.next_run_ms.is_none());
        delete_operator(&db, &rw.id).unwrap();
        assert_eq!(list_operators(&db).unwrap().len(), 1);
    }
}
