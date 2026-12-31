//! Autonomous Knowledge Operators — persistent SQLite-backed operators, prompt generator,
//! least-privilege permission enforcement, budgets, manual & scheduled local workflows.
//!
//! Supported built-in local workflows (zero remote credentials required):
//! - `daily_briefing`: Daily Knowledge Briefing -> writes dated summary note in output folder.
//! - `weekly_project_review`: Weekly Project Review -> scans `Projects/` & summarizes status/tasks.
//! - `knowledge_maintenance`: Knowledge Maintenance -> runs the 10-framework Optimizer audit & writes report.

use crate::db::Database;
use crate::optimizer;
use crate::workspace_core::{
    self, check_read_permission, check_write_permission, ensure_workspace_tables, is_protected_rel,
    now_ms, validate_rel_folder, PermissionMode,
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

/// Explicit timezone used for all cron and calendar-based operator schedules.
pub const SCHEDULE_TIMEZONE: &str = "UTC";

/// Explicit missed-run catch-up policy:
/// when an enabled operator is overdue after restart, execute once and advance `next_run_ms`
/// strictly into the future relative to execution completion.
pub const CATCH_UP_POLICY: &str = "coalesce_one";

/// Parses a standard 5-field POSIX cron expression in UTC:
/// `minute(0-59) hour(0-23) dom(1-31) month(1-12) dow(0-6, 7=0)`.
#[derive(Debug, Clone)]
pub struct CronSchedule {
    minutes: Vec<bool>, // len 60
    hours: Vec<bool>,   // len 24
    dom: Vec<bool>,     // len 32 (1..=31)
    months: Vec<bool>,  // len 13 (1..=12)
    dow: Vec<bool>,     // len 7 (0=Sunday..=6=Saturday)
}

fn parse_cron_field(
    field: &str,
    min: u32,
    max: u32,
    wrap_seven_to_zero: bool,
) -> Result<Vec<bool>, String> {
    let size = (max + 1) as usize;
    let mut allowed = vec![false; size];
    if field.trim().is_empty() {
        return Err("empty cron field".to_string());
    }
    for part in field.split(',') {
        let part = part.trim();
        let (range_part, step) = if let Some((r, s)) = part.split_once('/') {
            let st: u32 = s
                .parse()
                .map_err(|_| format!("invalid cron step \"{s}\""))?;
            if st == 0 {
                return Err("cron step must be >= 1".to_string());
            }
            (r, st)
        } else {
            (part, 1)
        };

        let (start, end) = if range_part == "*" {
            (min, max)
        } else if let Some((a, b)) = range_part.split_once('-') {
            let sa: u32 = a
                .parse()
                .map_err(|_| format!("invalid cron value \"{a}\""))?;
            let sb: u32 = b
                .parse()
                .map_err(|_| format!("invalid cron value \"{b}\""))?;
            (sa, sb)
        } else {
            let v: u32 = range_part
                .parse()
                .map_err(|_| format!("invalid cron value \"{range_part}\""))?;
            if part.contains('/') {
                (v, max)
            } else {
                (v, v)
            }
        };

        let upper_limit = if wrap_seven_to_zero { 7 } else { max };
        if start < min || end > upper_limit || start > end {
            return Err(format!(
                "cron value \"{part}\" out of bounds ({min}-{upper_limit})"
            ));
        }
        let mut cur = start;
        while cur <= end {
            let idx = if wrap_seven_to_zero && cur == 7 {
                0
            } else {
                cur as usize
            };
            allowed[idx] = true;
            cur += step;
        }
    }
    if !allowed.iter().any(|b| *b) {
        return Err(format!("cron field \"{field}\" matches no values"));
    }
    Ok(allowed)
}

pub fn parse_cron(expr: &str) -> Result<CronSchedule, String> {
    let parts: Vec<&str> = expr.split_whitespace().collect();
    if parts.len() != 5 {
        return Err(format!(
            "invalid cron expression \"{expr}\": expected 5 space-separated fields (min hour dom month dow)"
        ));
    }
    Ok(CronSchedule {
        minutes: parse_cron_field(parts[0], 0, 59, false)?,
        hours: parse_cron_field(parts[1], 0, 23, false)?,
        dom: parse_cron_field(parts[2], 1, 31, false)?,
        months: parse_cron_field(parts[3], 1, 12, false)?,
        dow: parse_cron_field(parts[4], 0, 6, true)?,
    })
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Converts Unix seconds (UTC) into (year, month 1..=12, day 1..=31, hour, minute, dow 0=Sun..=6).
fn unix_secs_to_utc(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let day_secs = secs.rem_euclid(86_400) as u32;
    let hour = day_secs / 3_600;
    let minute = (day_secs % 3_600) / 60;
    // 1970-01-01 was Thursday (4)
    let dow = (days + 4).rem_euclid(7) as u32;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d, hour, minute, dow)
}

/// Converts a UTC calendar date/time back to Unix seconds (Howard Hinnant algorithm).
fn utc_to_unix_secs(year: i64, month: u32, day: u32, hour: u32, minute: u32, sec: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) as u64 + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe as i64 - 719_468;
    days * 86_400 + hour as i64 * 3_600 + minute as i64 * 60 + sec as i64
}

/// Computes the next calendar-correct monthly run (clamping day to the target month's length).
pub fn next_monthly_run_ms(after_ms: i64) -> i64 {
    let secs = after_ms.div_euclid(1000);
    let sec_in_min = secs.rem_euclid(60) as u32;
    let (year, month, day, hour, minute, _dow) = unix_secs_to_utc(secs);
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let clamped_day = day.min(days_in_month(next_year, next_month));
    utc_to_unix_secs(next_year, next_month, clamped_day, hour, minute, sec_in_min) * 1000
}

/// Computes the next UTC timestamp strictly after `after_ms` matching `cron_expr`.
pub fn next_cron_run_ms(cron_expr: &str, after_ms: i64) -> Result<i64, String> {
    let sched = parse_cron(cron_expr)?;
    // Start at the next whole minute strictly after `after_ms`.
    let mut candidate_secs = (after_ms.div_euclid(1000) / 60 + 1) * 60;
    // Search up to 4 years (+ 1 day) to cover leap years (Feb 29).
    let max_secs = candidate_secs + (4 * 366 * 86_400);
    while candidate_secs <= max_secs {
        let (_y, m, d, h, min, dow) = unix_secs_to_utc(candidate_secs);
        if !sched.months[m as usize] {
            candidate_secs += 86_400;
            // Jump to 00:00 of next day
            candidate_secs = candidate_secs.div_euclid(86_400) * 86_400;
            continue;
        }
        if !sched.dom[d as usize] || !sched.dow[dow as usize] {
            candidate_secs = (candidate_secs.div_euclid(86_400) + 1) * 86_400;
            continue;
        }
        if !sched.hours[h as usize] {
            candidate_secs = (candidate_secs.div_euclid(3_600) + 1) * 3_600;
            continue;
        }
        if sched.minutes[min as usize] {
            return Ok(candidate_secs * 1000);
        }
        candidate_secs += 60;
    }
    Err(format!(
        "cron expression \"{cron_expr}\" has no matching timestamp within 4 years"
    ))
}

/// Computes the next scheduled execution timestamp (UTC ms) for any cadence / cron expression.
pub fn compute_next_run_ms(cadence: &str, cron_expr: Option<&str>, after_ms: i64) -> Option<i64> {
    match cadence {
        "hourly" => Some(after_ms + 3_600_000),
        "every_4h" => Some(after_ms + 4 * 3_600_000),
        "daily" => Some(after_ms + 24 * 3_600_000),
        "weekly" => Some(after_ms + 7 * 24 * 3_600_000),
        "monthly" => Some(next_monthly_run_ms(after_ms)),
        "custom" => cron_expr.and_then(|e| next_cron_run_ms(e, after_ms).ok()),
        _ => None,
    }
}

fn today_iso() -> String {
    let secs = now_ms().div_euclid(1000).max(0);
    let (year, m, d, _h, _min, _dow) = unix_secs_to_utc(secs);
    format!("{year:04}-{m:02}-{d:02}")
}

pub const SUPPORTED_WORKFLOWS: &[&str] = &[
    "daily_briefing",
    "weekly_project_review",
    "knowledge_maintenance",
];

fn validate_workflow(workflow: &str) -> Result<&'static str, String> {
    match workflow.trim() {
        "daily_briefing" => Ok("daily_briefing"),
        "weekly_project_review" => Ok("weekly_project_review"),
        "knowledge_maintenance" => Ok("knowledge_maintenance"),
        other => Err(format!(
            "unsupported workflow \"{other}\": expected daily_briefing, weekly_project_review, or knowledge_maintenance"
        )),
    }
}

fn validate_operator_input(
    input: &OperatorInput,
) -> Result<(PermissionMode, Vec<String>, String, &'static str), String> {
    if input.name.trim().is_empty() {
        return Err("operator name cannot be empty".to_string());
    }
    let wf = validate_workflow(&input.workflow)?;
    let perm = PermissionMode::parse_strict(&input.permission_mode)?;
    let mut clean_folders = Vec::new();
    for f in &input.allowed_folders {
        clean_folders.push(validate_rel_folder(f)?);
    }
    if perm == PermissionMode::ReadWriteScoped && clean_folders.is_empty() {
        return Err("read_write_scoped mode requires at least one authorized folder".to_string());
    }
    let out_folder = if input.output_folder.trim().is_empty() {
        "Daily".to_string()
    } else {
        validate_rel_folder(&input.output_folder)?
    };
    if !matches!(
        input.cadence.as_str(),
        "hourly" | "every_4h" | "daily" | "weekly" | "monthly" | "custom"
    ) {
        return Err(format!("invalid cadence \"{}\"", input.cadence));
    }
    if input.cadence == "custom" {
        let expr = input
            .cron_expr
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "custom cadence requires a valid 5-field cron expression".to_string())?;
        parse_cron(expr)?;
    } else if let Some(expr) = input
        .cron_expr
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        parse_cron(expr)?;
    }
    Ok((perm, clean_folders, out_folder, wf))
}

fn parse_permission_mode(s: &str) -> PermissionMode {
    PermissionMode::parse_strict(s).unwrap_or(PermissionMode::ReadOnly)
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
    let (perm, clean_folders, clean_output, wf) = validate_operator_input(&input)?;
    let normalized_input = OperatorInput {
        workflow: wf.to_string(),
        permission_mode: perm.as_str().to_string(),
        allowed_folders: clean_folders.clone(),
        output_folder: clean_output.clone(),
        ..input
    };
    let id = Uuid::new_v4().to_string();
    let now = now_ms();
    let prompt = render_operator_prompt(vault_root, &normalized_input);
    let allowed_json = serde_json::to_string(&clean_folders).map_err(|e| e.to_string())?;
    let next_run = if normalized_input.enabled {
        compute_next_run_ms(
            &normalized_input.cadence,
            normalized_input.cron_expr.as_deref(),
            now,
        )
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
                normalized_input.name.trim(),
                wf,
                normalized_input.objective.trim(),
                normalized_input.instructions.trim(),
                prompt,
                normalized_input.cadence,
                normalized_input.cron_expr,
                if normalized_input.enabled { 1i64 } else { 0i64 },
                perm.as_str(),
                allowed_json,
                normalized_input.max_reads as i64,
                normalized_input.max_writes as i64,
                normalized_input.max_housekeeping as i64,
                clean_output,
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
        Some(normalized_input.name.trim()),
        "allow",
        "ok",
        Some(&format!(
            "workflow={wf} permission={} cadence={} output={clean_output}",
            perm.as_str(),
            normalized_input.cadence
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
        compute_next_run_ms(&op.cadence, op.cron_expr.as_deref(), now)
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

fn collect_open_tasks_authorized(
    db: &Database,
    vault_root: &Path,
    actor: &str,
    perm: PermissionMode,
    allowed_folders: &[String],
    sub: Option<&str>,
    max_reads: u32,
) -> Result<(u32, u32, Vec<String>), String> {
    if let Some(s) = sub.filter(|s| !s.is_empty()) {
        if let Err(err) = check_read_permission(perm, allowed_folders, s) {
            let _ = workspace_core::log_audit(
                db,
                actor,
                "operator",
                "read",
                Some(s),
                "deny",
                "denied",
                Some(&err),
            );
            return Err(err);
        }
    }

    let base = match sub {
        Some(s) if !s.is_empty() => vault_root.join(s),
        _ => vault_root.to_path_buf(),
    };
    if !base.is_dir() {
        return Ok((0, 0, Vec::new()));
    }
    let mut reads = 0u32;
    let mut denied = 0u32;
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
        if let Err(err) = check_read_permission(perm, allowed_folders, &rel_str) {
            denied += 1;
            if denied <= 20 {
                let _ = workspace_core::log_audit(
                    db,
                    actor,
                    "operator",
                    "read",
                    Some(&rel_str),
                    "deny",
                    "denied",
                    Some(&err),
                );
            }
            continue;
        }
        reads += 1;
        if let Ok(text) = std::fs::read_to_string(entry.path()) {
            for line in text.lines() {
                let t = line.trim();
                if t.starts_with("- [ ] ") {
                    tasks.push(format!("{} — `{rel_str}`", t.trim_start_matches("- [ ] ")));
                    if tasks.len() >= 25 {
                        return Ok((reads, denied, tasks));
                    }
                }
            }
        }
    }
    Ok((reads, denied, tasks))
}

/// Marks any stale `running` operator runs (left behind by a crash or forced shutdown)
/// as `interrupted` so they cannot block future scheduled runs after restart.
pub fn recover_interrupted_runs(db: &Database) -> Result<usize, String> {
    ensure_workspace_tables(db)?;
    let finished = now_ms();
    let changed = db
        .conn()
        .execute(
            "UPDATE operator_runs
             SET status = 'interrupted',
                 finished_ms = ?1,
                 error = COALESCE(error, 'interrupted by application restart')
             WHERE status = 'running'",
            [finished],
        )
        .map_err(|e| format!("failed to recover interrupted runs: {e}"))?;
    Ok(changed)
}

/// Atomically claims a run slot for `operator_id` inside SQLite so concurrent scheduler
/// ticks or double-clicks cannot execute the same operator simultaneously.
fn try_claim_run(db: &Database, operator_id: &str, started: i64) -> Result<Option<String>, String> {
    ensure_workspace_tables(db)?;
    let tx = db
        .conn()
        .unchecked_transaction()
        .map_err(|e| e.to_string())?;
    let active: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM operator_runs WHERE operator_id = ?1 AND status = 'running'",
            [operator_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if active > 0 {
        tx.commit().map_err(|e| e.to_string())?;
        return Ok(None);
    }
    let run_id = Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO operator_runs (id, operator_id, started_ms, status, reads_used, writes_used)
         VALUES (?1, ?2, ?3, 'running', 0, 0)",
        params![run_id, operator_id, started],
    )
    .map_err(|e| format!("failed to claim operator run: {e}"))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(Some(run_id))
}

/// Executes an operator immediately using real local vault data, enforcing its
/// configured permission mode and read/write budgets for both reads and writes.
pub fn run_operator_now(
    db: &mut Database,
    vault_root: &Path,
    operator_id: &str,
) -> Result<OperatorRunRecord, String> {
    let op = get_operator(db, operator_id)?;
    let started = now_ms();
    let date = today_iso();
    let actor = format!("operator:{}", op.name);
    let perm = PermissionMode::parse_strict(&op.permission_mode)?;
    let out_dir = if op.output_folder.is_empty() {
        "Daily".to_string()
    } else {
        validate_rel_folder(&op.output_folder)?
    };
    let Some(run_id) = try_claim_run(db, operator_id, started)? else {
        return Err(format!(
            "operator \"{}\" is already running (duplicate execution prevented)",
            op.name
        ));
    };

    let workflow_res: Result<(u32, String, String, String), String> = match op.workflow.as_str() {
        "knowledge_maintenance" => {
            let scoped_folders =
                if perm == PermissionMode::ReadWriteScoped || !op.allowed_folders.is_empty() {
                    Some(op.allowed_folders.as_slice())
                } else {
                    None
                };
            optimizer::run_optimizer_audit_scoped(
                db,
                vault_root,
                None,
                scoped_folders,
                Some(op.max_reads),
                &actor,
            )
            .map(|report| {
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
                (
                    report.run.total_files.min(op.max_reads as usize) as u32,
                    summary,
                    body,
                    format!("{out_dir}/{date}-maintenance.md"),
                )
            })
        }
        "weekly_project_review" => collect_open_tasks_authorized(
            db,
            vault_root,
            &actor,
            perm,
            &op.allowed_folders,
            Some("Projects"),
            op.max_reads,
        )
        .map(|(reads, denied, tasks)| {
            let summary = if denied > 0 {
                format!(
                    "Reviewed {} project notes ({} denied by scope); found {} open tasks",
                    reads,
                    denied,
                    tasks.len()
                )
            } else {
                format!(
                    "Reviewed {} project notes; found {} open tasks",
                    reads,
                    tasks.len()
                )
            };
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
            (
                reads,
                summary,
                body,
                format!("{out_dir}/{date}-project-review.md"),
            )
        }),
        "daily_briefing" => collect_open_tasks_authorized(
            db,
            vault_root,
            &actor,
            perm,
            &op.allowed_folders,
            None,
            op.max_reads,
        )
        .map(|(reads, denied, tasks)| {
            let summary = if denied > 0 {
                format!(
                    "Scanned {} authorized notes ({} denied by scope); collected {} open tasks",
                    reads,
                    denied,
                    tasks.len()
                )
            } else {
                format!(
                    "Scanned {} notes; collected {} open tasks",
                    reads,
                    tasks.len()
                )
            };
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
            (
                reads,
                summary,
                body,
                format!("{out_dir}/{date}-briefing.md"),
            )
        }),
        other => Err(format!(
            "unsupported workflow \"{other}\": refusing to fall back to daily_briefing"
        )),
    };

    let mut reads_used = 0u32;
    let mut writes_used = 0u32;
    let mut output_path: Option<String> = None;
    let mut status = "succeeded".to_string();
    let summary: String;
    let mut error: Option<String> = None;

    match workflow_res {
        Ok((r_used, sum, markdown_body, rel_output)) => {
            reads_used = r_used;
            summary = sum;
            // Enforce least-privilege permissions before writing any output note!
            if op.max_writes > 0 {
                match check_write_permission(perm, &op.allowed_folders, &rel_output) {
                    Ok(()) => {
                        let operator_principal = crate::ai_runtime::AgentPrincipal {
                            agent_id: format!("operator:{}", op.id),
                            display_name: op.name.clone(),
                            protocol: "operator".to_string(),
                            session_id: format!("op-{}-{}", op.id, now_ms()),
                            permission_mode: perm,
                            allowed_folders: op.allowed_folders.clone(),
                            read_folders: op.allowed_folders.clone(),
                            write_folders: op.allowed_folders.clone(),
                            allowed_operations: Vec::new(),
                        };
                        crate::knowledge_sync::write_vault_file_and_record(
                            db,
                            vault_root,
                            &operator_principal,
                            &rel_output,
                            markdown_body.as_bytes(),
                            true,
                            &format!(
                                "Operator \"{}\" ({}) wrote {rel_output}",
                                op.name, op.workflow
                            ),
                        )?;
                        writes_used = 1;
                        output_path = Some(rel_output.clone());
                    }
                    Err(perm_err) => {
                        if perm == PermissionMode::ReadOnly {
                            output_path = None;
                        } else {
                            status = "denied".to_string();
                            error = Some(perm_err);
                        }
                    }
                }
            }
        }
        Err(err_msg) => {
            status = if err_msg.contains("permission denied") {
                "denied".to_string()
            } else {
                "failed".to_string()
            };
            summary = err_msg.clone();
            error = Some(err_msg);
        }
    }

    let finished = now_ms();
    let next_run = if op.enabled {
        compute_next_run_ms(&op.cadence, op.cron_expr.as_deref(), finished)
    } else {
        None
    };

    db.conn()
        .execute(
            "UPDATE operator_runs
             SET finished_ms = ?1, status = ?2, summary = ?3, output_path = ?4,
                 reads_used = ?5, writes_used = ?6, error = ?7
             WHERE id = ?8",
            params![
                finished,
                status,
                summary,
                output_path,
                reads_used as i64,
                writes_used as i64,
                error,
                run_id
            ],
        )
        .map_err(|e| format!("failed to finalize operator run: {e}"))?;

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

/// Runs any enabled operators whose `next_run_ms` has passed.
///
/// - Enforces catch-up policy (`coalesce_one`): runs once per overdue operator, then advances
///   `next_run_ms` strictly into the future.
/// - Recovers stale `running` records from unexpected restarts before scanning.
/// - Skips paused operators and prevents duplicate concurrent execution.
pub fn run_due_operators(
    db: &mut Database,
    vault_root: &Path,
) -> Result<Vec<OperatorRunRecord>, String> {
    let _ = recover_interrupted_runs(db);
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

        // 2. Scoped write operator authorized for Daily writes briefing note and ONLY reads Daily/.
        std::fs::create_dir_all(tmp.path().join("Daily")).unwrap();
        std::fs::write(tmp.path().join("Daily/todo.md"), "- [ ] Ship release\n").unwrap();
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
        // Root todo.md outside allowed_folders must not be read.
        assert!(!body.contains("`todo.md`"));

        // 3. Pause & delete work cleanly.
        let paused = set_operator_enabled(&db, &rw.id, false).unwrap();
        assert!(!paused.enabled);
        assert!(paused.next_run_ms.is_none());
        delete_operator(&db, &rw.id).unwrap();
        assert_eq!(list_operators(&db).unwrap().len(), 1);
    }

    #[test]
    fn operator_enforces_folder_scoped_reads_and_logs_denials() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        std::fs::create_dir_all(tmp.path().join("Daily")).unwrap();
        std::fs::create_dir_all(tmp.path().join("Projects")).unwrap();
        std::fs::create_dir_all(tmp.path().join("Private")).unwrap();
        std::fs::write(tmp.path().join("Daily/today.md"), "- [ ] Daily task\n").unwrap();
        std::fs::write(
            tmp.path().join("Projects/roadmap.md"),
            "- [ ] Secret project task\n",
        )
        .unwrap();
        std::fs::write(
            tmp.path().join("Private/journal.md"),
            "- [ ] Private diary task\n",
        )
        .unwrap();

        // Daily-scoped daily_briefing must ONLY read Daily, never Projects or Private.
        let daily_op = create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                name: "Daily Only".into(),
                workflow: "daily_briefing".into(),
                objective: "Daily tasks only".into(),
                instructions: "".into(),
                cadence: "daily".into(),
                cron_expr: None,
                enabled: true,
                permission_mode: "read_write_scoped".into(),
                allowed_folders: vec!["Daily".into()],
                max_reads: 20,
                max_writes: 2,
                max_housekeeping: 0,
                output_folder: "Daily".into(),
            },
        )
        .unwrap();
        let r_daily = run_operator_now(&mut db, tmp.path(), &daily_op.id).unwrap();
        assert_eq!(r_daily.status, "succeeded");
        let out_daily =
            std::fs::read_to_string(tmp.path().join(r_daily.output_path.unwrap())).unwrap();
        assert!(out_daily.contains("Daily task"));
        assert!(!out_daily.contains("Secret project task"));
        assert!(!out_daily.contains("Private diary task"));

        // Daily-scoped operator must NOT bypass via weekly_project_review.
        let bypass_op = create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                name: "Bypass Attempt".into(),
                workflow: "weekly_project_review".into(),
                objective: "Try reading Projects".into(),
                instructions: "".into(),
                cadence: "weekly".into(),
                cron_expr: None,
                enabled: true,
                permission_mode: "read_write_scoped".into(),
                allowed_folders: vec!["Daily".into()],
                max_reads: 20,
                max_writes: 2,
                max_housekeeping: 0,
                output_folder: "Daily".into(),
            },
        )
        .unwrap();
        let r_bypass = run_operator_now(&mut db, tmp.path(), &bypass_op.id).unwrap();
        assert_eq!(r_bypass.status, "denied");
        assert_eq!(r_bypass.writes_used, 0);
        assert!(r_bypass.error.unwrap().contains("permission denied"));

        // Projects-scoped operator cannot read Private.
        let proj_op = create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                name: "Projects Only".into(),
                workflow: "daily_briefing".into(),
                objective: "Projects only".into(),
                instructions: "".into(),
                cadence: "daily".into(),
                cron_expr: None,
                enabled: true,
                permission_mode: "read_write_scoped".into(),
                allowed_folders: vec!["Projects".into()],
                max_reads: 20,
                max_writes: 2,
                max_housekeeping: 0,
                output_folder: "Projects".into(),
            },
        )
        .unwrap();
        let r_proj = run_operator_now(&mut db, tmp.path(), &proj_op.id).unwrap();
        assert_eq!(r_proj.status, "succeeded");
        let out_proj =
            std::fs::read_to_string(tmp.path().join(r_proj.output_path.unwrap())).unwrap();
        assert!(out_proj.contains("Secret project task"));
        assert!(!out_proj.contains("Private diary task"));

        // knowledge_maintenance must respect allowed_folders as well.
        let maint_op = create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                name: "Scoped Maintenance".into(),
                workflow: "knowledge_maintenance".into(),
                objective: "Audit Daily only".into(),
                instructions: "".into(),
                cadence: "daily".into(),
                cron_expr: None,
                enabled: true,
                permission_mode: "read_write_scoped".into(),
                allowed_folders: vec!["Daily".into()],
                max_reads: 10,
                max_writes: 2,
                max_housekeeping: 0,
                output_folder: "Daily".into(),
            },
        )
        .unwrap();
        let r_maint = run_operator_now(&mut db, tmp.path(), &maint_op.id).unwrap();
        assert_eq!(r_maint.status, "succeeded");
        // Only files inside Daily/ (Daily/today.md + Daily/<date>-briefing.md) are audited.
        assert_eq!(r_maint.reads_used, 2);

        // Audit log must record denied reads.
        let logs = workspace_core::list_audit_log(&db, 50).unwrap();
        assert!(logs.iter().any(|l| l.decision == "deny"));
    }

    #[test]
    fn operator_validates_workflow_permission_mode_paths_and_budgets() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();

        let base = OperatorInput {
            name: "Validator".into(),
            workflow: "daily_briefing".into(),
            objective: "Test".into(),
            instructions: "".into(),
            cadence: "daily".into(),
            cron_expr: None,
            enabled: true,
            permission_mode: "read_only".into(),
            allowed_folders: vec![],
            max_reads: 2,
            max_writes: 0,
            max_housekeeping: 0,
            output_folder: "Daily".into(),
        };

        assert!(create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                permission_mode: "super_admin".into(),
                ..base.clone()
            }
        )
        .is_err());

        assert!(create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                workflow: "unknown_workflow".into(),
                ..base.clone()
            }
        )
        .is_err());

        assert!(create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                output_folder: "../escape".into(),
                ..base.clone()
            }
        )
        .is_err());

        assert!(create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                permission_mode: "read_write_scoped".into(),
                allowed_folders: vec![],
                ..base.clone()
            }
        )
        .is_err());

        // Enforce max_reads = 2 across 5 notes.
        for i in 0..5 {
            std::fs::write(
                tmp.path().join(format!("n{i}.md")),
                format!("- [ ] Task {i}\n"),
            )
            .unwrap();
        }
        let op = create_operator(&db, tmp.path(), base).unwrap();
        let run = run_operator_now(&mut db, tmp.path(), &op.id).unwrap();
        assert_eq!(run.reads_used, 2);
        assert_eq!(run.writes_used, 0);
    }

    #[test]
    fn custom_cron_monthly_calendar_catchup_and_duplicate_prevention() {
        // 1. Valid cron parses and computes next UTC timestamp strictly after `after_ms`.
        let base_ms = utc_to_unix_secs(2026, 12, 30, 10, 15, 0) * 1000;
        let next = next_cron_run_ms("30 10 * * *", base_ms).unwrap();
        assert_eq!(next, utc_to_unix_secs(2026, 12, 30, 10, 30, 0) * 1000);
        let step = next_cron_run_ms("*/15 * * * *", base_ms).unwrap();
        assert_eq!(step, utc_to_unix_secs(2026, 12, 30, 10, 30, 0) * 1000);
        // Sunday = 7 wraps to 0.
        assert!(parse_cron("0 9 * * 7").is_ok());

        // 2. Invalid cron expressions are rejected.
        assert!(parse_cron("invalid").is_err());
        assert!(parse_cron("60 10 * * *").is_err());
        assert!(parse_cron("0 24 * * *").is_err());
        assert!(parse_cron("*/0 * * * *").is_err());

        // 3. Calendar-correct monthly schedule clamps Jan 31 -> Feb 28 (non-leap) and Feb 29 (leap).
        let jan31_2025 = utc_to_unix_secs(2025, 1, 31, 9, 0, 0) * 1000;
        assert_eq!(
            next_monthly_run_ms(jan31_2025),
            utc_to_unix_secs(2025, 2, 28, 9, 0, 0) * 1000
        );
        let jan31_2024 = utc_to_unix_secs(2024, 1, 31, 9, 0, 0) * 1000;
        assert_eq!(
            next_monthly_run_ms(jan31_2024),
            utc_to_unix_secs(2024, 2, 29, 9, 0, 0) * 1000
        );

        // 4. Operator validation rejects custom cadence without valid cron_expr.
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        assert!(create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                name: "Bad Cron".into(),
                workflow: "daily_briefing".into(),
                objective: "x".into(),
                instructions: "".into(),
                cadence: "custom".into(),
                cron_expr: Some("bad cron".into()),
                enabled: true,
                permission_mode: "read_only".into(),
                allowed_folders: vec![],
                max_reads: 10,
                max_writes: 0,
                max_housekeeping: 0,
                output_folder: "Daily".into(),
            }
        )
        .is_err());

        // 5. Missed run coalesces to one; paused operator does not execute.
        let op = create_operator(
            &db,
            tmp.path(),
            OperatorInput {
                name: "Cron Brief".into(),
                workflow: "daily_briefing".into(),
                objective: "x".into(),
                instructions: "".into(),
                cadence: "custom".into(),
                cron_expr: Some("*/15 * * * *".into()),
                enabled: true,
                permission_mode: "read_only".into(),
                allowed_folders: vec![],
                max_reads: 10,
                max_writes: 0,
                max_housekeeping: 0,
                output_folder: "Daily".into(),
            },
        )
        .unwrap();
        assert!(op.next_run_ms.is_some());

        // Simulate overdue by 2 hours.
        let past = now_ms() - 2 * 3_600_000;
        db.conn()
            .execute(
                "UPDATE operators SET next_run_ms = ?1 WHERE id = ?2",
                params![past, op.id],
            )
            .unwrap();
        let due_runs = run_due_operators(&mut db, tmp.path()).unwrap();
        assert_eq!(due_runs.len(), 1);
        let refreshed = get_operator(&db, &op.id).unwrap();
        assert!(refreshed.next_run_ms.unwrap() > now_ms());

        // 6. Duplicate execution is prevented while a `running` claim exists, and
        // recover_interrupted_runs clears stale claims after restart.
        let claim = try_claim_run(&db, &op.id, now_ms()).unwrap();
        assert!(claim.is_some());
        assert!(try_claim_run(&db, &op.id, now_ms()).unwrap().is_none());
        assert!(run_operator_now(&mut db, tmp.path(), &op.id).is_err());
        assert_eq!(recover_interrupted_runs(&db).unwrap(), 1);
        assert!(run_operator_now(&mut db, tmp.path(), &op.id).is_ok());

        // 7. Paused operator does not execute even if next_run_ms is in the past.
        set_operator_enabled(&db, &op.id, false).unwrap();
        db.conn()
            .execute(
                "UPDATE operators SET next_run_ms = ?1 WHERE id = ?2",
                params![past, op.id],
            )
            .unwrap();
        assert!(run_due_operators(&mut db, tmp.path()).unwrap().is_empty());
    }
}
