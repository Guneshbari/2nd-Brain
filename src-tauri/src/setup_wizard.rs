//! Knowledge Workspace Setup — native implementation of the reference `setup` skill.
//!
//! Supports both source OS modes (`professional` for Solopreneurs/Professionals,
//! `business` for Business/Teams) plus profile presets (`personal`, `student`, `developer`, `custom`).
//! Onboarding state is resumable at `<vault>/.context/setup-state.json`.
//! Existing user files are never overwritten unless explicitly requested.

use crate::db::Database;
use crate::index;
use crate::notefile::{atomic_write_bytes, validate_rel_path};
use crate::workspace_core::{self, is_protected_rel, now_ms};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn state_path(vault_root: &Path) -> PathBuf {
    vault_root.join(".context").join("setup-state.json")
}

fn today_iso() -> String {
    let secs = (now_ms() / 1000).max(0) as u64;
    // Simple civil-from-days conversion (UTC) to avoid adding chrono dependency.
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

fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in input.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "item".to_string()
    } else {
        trimmed
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SetupAnswers {
    // 1-4: You & Business / Company
    pub name: String,
    pub role: String,
    pub location: String,
    pub pov: String,
    pub products: String,
    pub promise: String,
    // 5-8: Customer, Voice, Positioning, Priorities
    pub customer: String,
    pub voice: String,
    pub positioning: String,
    pub priorities: String,
    // 9-12: Projects, People, Stack, Drains/Workflows
    pub projects: String,
    pub people: String,
    pub stack: String,
    pub drains: String,
    // Business/Teams extensions
    pub company: String,
    pub market: String,
    pub departments: String,
    pub stakeholders: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupState {
    /// Source mode: "professional" or "business"
    pub os_mode: String,
    /// Preset: "professional" | "business" | "personal" | "student" | "developer" | "custom"
    pub profile: String,
    pub step: u32,
    pub completed: bool,
    pub updated_ms: i64,
    pub answers: SetupAnswers,
    pub custom_folders: Vec<String>,
}

impl Default for SetupState {
    fn default() -> Self {
        Self {
            os_mode: "professional".to_string(),
            profile: "professional".to_string(),
            step: 0,
            completed: false,
            updated_ms: 0,
            answers: SetupAnswers::default(),
            custom_folders: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupFilePreview {
    pub rel_path: String,
    pub content: String,
    pub exists: bool,
    /// "create" or "conflict"
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupPlan {
    pub os_mode: String,
    pub folders: Vec<String>,
    pub files: Vec<SetupFilePreview>,
    pub conflicts: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupApplyResult {
    pub created_folders: Vec<String>,
    pub created_files: Vec<String>,
    pub updated_files: Vec<String>,
    pub skipped_files: Vec<String>,
}

pub fn load_setup_state(vault_root: &Path) -> Result<SetupState, String> {
    let p = state_path(vault_root);
    if !p.is_file() {
        return Ok(SetupState::default());
    }
    let raw =
        std::fs::read_to_string(&p).map_err(|e| format!("failed to read setup state: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("invalid setup state: {e}"))
}

pub fn save_setup_state(vault_root: &Path, mut state: SetupState) -> Result<SetupState, String> {
    if state.os_mode != "business" {
        state.os_mode = "professional".to_string();
    }
    state.updated_ms = now_ms();
    let p = state_path(vault_root);
    let json = serde_json::to_string_pretty(&state)
        .map_err(|e| format!("failed to serialize setup state: {e}"))?;
    atomic_write_bytes(&p, json.as_bytes())?;
    Ok(state)
}

fn non_empty(s: &str) -> Option<&str> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

fn build_root_claude_md(state: &SetupState, date: &str) -> String {
    let is_business = state.os_mode == "business";
    let org_line = if is_business {
        non_empty(&state.answers.company).unwrap_or("Workspace")
    } else {
        non_empty(&state.answers.name).unwrap_or("Personal Workspace")
    };
    let mut routing = String::from(
        "| What it is | Where it lives | Read first |\n\
         | --- | --- | --- |\n\
         | Identity, context & strategy | `Context/` | `Context/CLAUDE.md` |\n\
         | Active projects | `Projects/` | `Projects/CLAUDE.md` |\n\
         | Daily notes & briefings | `Daily/` | `Daily/CLAUDE.md` |\n\
         | Meetings, market & decisions | `Intelligence/` | `Intelligence/CLAUDE.md` |\n\
         | Templates & reference library | `Resources/` | `Resources/CLAUDE.md` |\n\
         | Reusable playbooks & skills | `Skills/` | `Skills/CLAUDE.md` |\n",
    );
    if is_business {
        routing.push_str(
            "| Department charters & SOPs | `Departments/` | `Departments/CLAUDE.md` |\n\
             | Team profiles & tasks | `Team/` | `Team/CLAUDE.md` |\n\
             | Onboarding guides | `Onboarding/` | `Onboarding/CLAUDE.md` |\n",
        );
    }

    let mut voice_section = String::new();
    if let Some(voice) = non_empty(&state.answers.voice) {
        voice_section = format!("\n## Voice & Style\n\n{voice}\n");
    }

    format!(
        "---\n\
         os-mode: {}\n\
         profile: {}\n\
         updated: {date}\n\
         ---\n\n\
         # {org_line} — Vault Guide\n\n\
         This vault is a local-first **2nd Brain** workspace made of plain Markdown files.\n\
         Every note uses standard YAML frontmatter, `[[wikilinks]]`, and `#tags`.\n\n\
         ## Ground Rules\n\n\
         - Keep `.context/` and `attachments/` untouched; they are managed by the app.\n\
         - Prefer `[[wikilinks]]` over brittle relative paths so links survive moves.\n\
         - Keep notes atomic and update folder indexes when adding major topics.\n\n\
         ## Knowledge Routing\n\n\
         {routing}{voice_section}",
        state.os_mode, state.profile
    )
}

fn build_folder_index(folder: &str, purpose: &str, date: &str) -> String {
    format!(
        "---\n\
         type: folder-index\n\
         folder: {folder}\n\
         updated: {date}\n\
         ---\n\n\
         # {folder}\n\n\
         {purpose}\n"
    )
}

fn add_file(vault_root: &Path, files: &mut Vec<SetupFilePreview>, rel_path: &str, content: String) {
    let exists = vault_root.join(rel_path).exists();
    files.push(SetupFilePreview {
        rel_path: rel_path.to_string(),
        content,
        exists,
        action: if exists {
            "conflict".to_string()
        } else {
            "create".to_string()
        },
    });
}

/// Computes the exact folder and Markdown file plan without touching disk.
pub fn build_setup_plan(vault_root: &Path, state: &SetupState) -> SetupPlan {
    let date = today_iso();
    let is_business = state.os_mode == "business";
    let a = &state.answers;

    let mut folders = vec![
        "Context".to_string(),
        "Projects".to_string(),
        "Daily".to_string(),
        "Resources".to_string(),
        "Skills".to_string(),
        "Intelligence/meetings/team-standups".to_string(),
        "Intelligence/meetings/client-calls".to_string(),
        "Intelligence/meetings/one-on-ones".to_string(),
        "Intelligence/meetings/general".to_string(),
        "Intelligence/competitors".to_string(),
        "Intelligence/market".to_string(),
        "Intelligence/decisions".to_string(),
        "Intelligence/archive".to_string(),
    ];

    if is_business {
        folders.extend([
            "Intelligence/meetings/board-reviews".to_string(),
            "Intelligence/meetings/all-hands".to_string(),
            "Intelligence/meetings/cross-team".to_string(),
            "Intelligence/processes".to_string(),
            "Departments".to_string(),
            "Team".to_string(),
            "Onboarding".to_string(),
            "Resources/templates".to_string(),
        ]);
    }

    for custom in &state.custom_folders {
        let cleaned = custom.replace('\\', "/").trim_matches('/').to_string();
        if !cleaned.is_empty()
            && !cleaned.contains("..")
            && !is_protected_rel(&cleaned)
            && !folders.contains(&cleaned)
        {
            folders.push(cleaned);
        }
    }

    let mut files = Vec::new();
    add_file(
        vault_root,
        &mut files,
        "CLAUDE.md",
        build_root_claude_md(state, &date),
    );
    add_file(
        vault_root,
        &mut files,
        "Context/CLAUDE.md",
        build_folder_index(
            "Context",
            "Canonical facts about you, your focus, audience, brand voice, and strategy.",
            &date,
        ),
    );
    add_file(
        vault_root,
        &mut files,
        "Projects/CLAUDE.md",
        build_folder_index(
            "Projects",
            "One subfolder per active project with a README.md index.",
            &date,
        ),
    );
    add_file(
        vault_root,
        &mut files,
        "Daily/CLAUDE.md",
        build_folder_index(
            "Daily",
            "Dated daily notes and automated briefings (`YYYY-MM-DD.md`).",
            &date,
        ),
    );
    add_file(
        vault_root,
        &mut files,
        "Intelligence/CLAUDE.md",
        build_folder_index(
            "Intelligence",
            "Meeting notes, market research, decisions, and archived insights.",
            &date,
        ),
    );
    add_file(
        vault_root,
        &mut files,
        "Resources/CLAUDE.md",
        build_folder_index(
            "Resources",
            "Reusable prompts, frameworks, templates, and reference material.",
            &date,
        ),
    );
    add_file(
        vault_root,
        &mut files,
        "Skills/CLAUDE.md",
        build_folder_index(
            "Skills",
            "Repeatable playbooks and workflows (`SKILL.md` + references).",
            &date,
        ),
    );

    if is_business {
        add_file(
            vault_root,
            &mut files,
            "Departments/CLAUDE.md",
            build_folder_index(
                "Departments",
                "Department charters, owners, and SOPs.",
                &date,
            ),
        );
        add_file(
            vault_root,
            &mut files,
            "Team/CLAUDE.md",
            build_folder_index(
                "Team",
                "Team member profiles, daily logs, and task lists.",
                &date,
            ),
        );
        add_file(
            vault_root,
            &mut files,
            "Onboarding/CLAUDE.md",
            build_folder_index(
                "Onboarding",
                "Guides and checklists for bringing new teammates up to speed.",
                &date,
            ),
        );
        add_file(
            vault_root,
            &mut files,
            "Intelligence/processes/CLAUDE.md",
            build_folder_index(
                "Processes",
                "Organization-wide SOPs and operational runbooks.",
                &date,
            ),
        );
    }

    // Personalized context files — only include populated sections (no bracketed placeholders!).
    if is_business {
        let mut op = format!("---\ntype: context\nupdated: {date}\n---\n\n# Operator Profile\n");
        if let Some(v) = non_empty(&a.name) {
            op.push_str(&format!("\n- **Name:** {v}\n"));
        }
        if let Some(v) = non_empty(&a.role) {
            op.push_str(&format!("- **Role:** {v}\n"));
        }
        if let Some(v) = non_empty(&a.location) {
            op.push_str(&format!("- **Location:** {v}\n"));
        }
        if let Some(v) = non_empty(&a.drains) {
            op.push_str(&format!("\n## Attention & Open Loops\n\n{v}\n"));
        }
        add_file(vault_root, &mut files, "Context/operator.md", op);

        let mut org = format!("---\ntype: context\nupdated: {date}\n---\n\n# Organization\n");
        if let Some(v) = non_empty(&a.company) {
            org.push_str(&format!("\n- **Company:** {v}\n"));
        }
        if let Some(v) = non_empty(&a.pov) {
            org.push_str(&format!("\n## Mission & Point of View\n\n{v}\n"));
        }
        add_file(vault_root, &mut files, "Context/organization.md", org);

        if let Some(v) = non_empty(&a.market) {
            add_file(
                vault_root,
                &mut files,
                "Context/market.md",
                format!("---\ntype: context\nupdated: {date}\n---\n\n# Market\n\n{v}\n"),
            );
        }
        if let Some(v) = non_empty(&a.stakeholders) {
            add_file(
                vault_root,
                &mut files,
                "Context/stakeholders.md",
                format!("---\ntype: context\nupdated: {date}\n---\n\n# Stakeholders\n\n{v}\n"),
            );
        }
    } else {
        let mut me = format!("---\ntype: context\nupdated: {date}\n---\n\n# About Me\n");
        if let Some(v) = non_empty(&a.name) {
            me.push_str(&format!("\n- **Name:** {v}\n"));
        }
        if let Some(v) = non_empty(&a.role) {
            me.push_str(&format!("- **Role:** {v}\n"));
        }
        if let Some(v) = non_empty(&a.location) {
            me.push_str(&format!("- **Location:** {v}\n"));
        }
        if let Some(v) = non_empty(&a.pov) {
            me.push_str(&format!("\n## Point of View\n\n{v}\n"));
        }
        if let Some(v) = non_empty(&a.drains) {
            me.push_str(&format!("\n## Workflows & Open Loops\n\n{v}\n"));
        }
        add_file(vault_root, &mut files, "Context/me.md", me);
    }

    if let Some(v) = non_empty(&a.products) {
        add_file(
            vault_root,
            &mut files,
            "Context/services.md",
            format!("---\ntype: context\nupdated: {date}\n---\n\n# Offerings & Work\n\n{v}\n"),
        );
    }
    if let Some(v) = non_empty(&a.promise) {
        add_file(
            vault_root,
            &mut files,
            "Context/pain-points.md",
            format!("---\ntype: context\nupdated: {date}\n---\n\n# Problems & Promise\n\n{v}\n"),
        );
    }
    if let Some(v) = non_empty(&a.customer) {
        add_file(
            vault_root,
            &mut files,
            "Context/icp.md",
            format!("---\ntype: context\nupdated: {date}\n---\n\n# Audience & Customers\n\n{v}\n"),
        );
    }
    if non_empty(&a.voice).is_some() || non_empty(&a.positioning).is_some() {
        let mut brand = format!("---\ntype: context\nupdated: {date}\n---\n\n# Brand & Voice\n");
        if let Some(v) = non_empty(&a.voice) {
            brand.push_str(&format!("\n## Voice\n\n{v}\n"));
        }
        if let Some(v) = non_empty(&a.positioning) {
            brand.push_str(&format!("\n## Positioning\n\n{v}\n"));
        }
        add_file(vault_root, &mut files, "Context/brand.md", brand);
    }
    if let Some(v) = non_empty(&a.priorities) {
        add_file(
            vault_root,
            &mut files,
            "Context/strategy.md",
            format!("---\ntype: context\nupdated: {date}\n---\n\n# Priorities & Strategy\n\n{v}\n"),
        );
    }
    if let Some(v) = non_empty(&a.people) {
        add_file(
            vault_root,
            &mut files,
            "Context/team.md",
            format!("---\ntype: context\nupdated: {date}\n---\n\n# People & Team\n\n{v}\n"),
        );
    }
    if non_empty(&a.stack).is_some() || non_empty(&a.drains).is_some() {
        let mut infra =
            format!("---\ntype: context\nupdated: {date}\n---\n\n# Tools & Workflows\n");
        if let Some(v) = non_empty(&a.stack) {
            infra.push_str(&format!("\n## Stack\n\n{v}\n"));
        }
        if let Some(v) = non_empty(&a.drains) {
            infra.push_str(&format!("\n## Workflows to Automate\n\n{v}\n"));
        }
        add_file(vault_root, &mut files, "Context/infrastructure.md", infra);
    }

    // Create project folders & README.md per non-empty line in `projects`
    for line in a.projects.lines() {
        let trimmed = line.trim().trim_start_matches('-').trim();
        if trimmed.is_empty() {
            continue;
        }
        let slug = slugify(trimmed.split(':').next().unwrap_or(trimmed));
        let proj_dir = format!("Projects/{slug}");
        if !folders.contains(&proj_dir) {
            folders.push(proj_dir.clone());
        }
        add_file(
            vault_root,
            &mut files,
            &format!("{proj_dir}/README.md"),
            format!(
                "---\ntype: project\nstatus: active\ncreated: {date}\nupdated: {date}\n---\n\n\
                 # {trimmed}\n\n\
                 ## Next Steps\n\n\
                 - [ ] Capture initial notes and link related context.\n"
            ),
        );
    }

    // Business mode departments
    if is_business {
        for line in a.departments.lines() {
            let trimmed = line.trim().trim_start_matches('-').trim();
            if trimmed.is_empty() {
                continue;
            }
            let slug = slugify(trimmed.split(':').next().unwrap_or(trimmed));
            let dept_dir = format!("Departments/{slug}");
            if !folders.contains(&dept_dir) {
                folders.push(dept_dir.clone());
            }
            add_file(
                vault_root,
                &mut files,
                &format!("{dept_dir}/README.md"),
                format!(
                    "---\ntype: department\nupdated: {date}\n---\n\n# {trimmed}\n\n\
                     Charter and links to department SOPs.\n"
                ),
            );
        }
    }

    // Initial daily note
    let daily_path = format!("Daily/{date}.md");
    add_file(
        vault_root,
        &mut files,
        &daily_path,
        format!(
            "---\ntype: daily-note\ndate: {date}\n---\n\n# {date}\n\n\
             ## Session\n\
             - **Focus**: Workspace setup and onboarding\n\
             - **Completed**: Initialized `{}` structure via 2nd Brain Setup\n\
             - **Next Steps**: Open [[CLAUDE]] and add your first active notes\n",
            state.os_mode
        ),
    );

    let conflicts = files.iter().filter(|f| f.exists).count();
    SetupPlan {
        os_mode: state.os_mode.clone(),
        folders,
        files,
        conflicts,
    }
}

/// Applies the setup plan safely: validates every path, creates missing folders,
/// skips existing files unless `overwrite_existing` is true (with trash backup),
/// updates SQLite indexes, and records an audit log entry.
pub fn apply_setup_plan(
    db: &mut Database,
    vault_root: &Path,
    mut state: SetupState,
    overwrite_existing: bool,
) -> Result<SetupApplyResult, String> {
    let plan = build_setup_plan(vault_root, &state);
    let mut created_folders = Vec::new();
    let mut created_files = Vec::new();
    let mut updated_files = Vec::new();
    let mut skipped_files = Vec::new();

    for rel_dir in &plan.folders {
        if is_protected_rel(rel_dir) {
            continue;
        }
        let abs = validate_rel_path(vault_root, rel_dir)?;
        if !abs.exists() {
            std::fs::create_dir_all(&abs)
                .map_err(|e| format!("failed to create folder {rel_dir}: {e}"))?;
            created_folders.push(rel_dir.clone());
        }
        index::upsert_folder_chain(db, rel_dir)?;
    }

    let setup_principal = crate::ai_runtime::AgentPrincipal {
        agent_id: "setup".to_string(),
        display_name: "Setup Wizard".to_string(),
        protocol: "desktop".to_string(),
        session_id: format!("setup-{}", now_ms()),
        permission_mode: crate::workspace_core::PermissionMode::Maintenance,
        allowed_folders: Vec::new(),
        read_folders: Vec::new(),
        write_folders: Vec::new(),
        allowed_operations: Vec::new(),
    };

    for file in &plan.files {
        if is_protected_rel(&file.rel_path) {
            skipped_files.push(file.rel_path.clone());
            continue;
        }
        let abs = validate_rel_path(vault_root, &file.rel_path)?;
        if abs.exists() && !overwrite_existing {
            skipped_files.push(file.rel_path.clone());
            continue;
        }
        let was_existing = abs.exists();
        let outcome = crate::knowledge_sync::write_vault_file_and_record(
            db,
            vault_root,
            &setup_principal,
            &file.rel_path,
            file.content.as_bytes(),
            true,
            &format!("Setup applied {}", file.rel_path),
        )?;
        if was_existing && outcome.operation == "update" {
            updated_files.push(file.rel_path.clone());
        } else {
            created_files.push(file.rel_path.clone());
        }
    }

    state.completed = true;
    save_setup_state(vault_root, state)?;

    let detail = format!(
        "folders={} created={} updated={} skipped={}",
        created_folders.len(),
        created_files.len(),
        updated_files.len(),
        skipped_files.len()
    );
    workspace_core::log_audit(
        db,
        "user",
        "setup",
        "apply_plan",
        Some("CLAUDE.md"),
        "allow",
        "ok",
        Some(&detail),
    )?;

    Ok(SetupApplyResult {
        created_folders,
        created_files,
        updated_files,
        skipped_files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn setup_plan_and_apply_preserve_existing_files_and_persist_state() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();

        // Pre-existing user note that must never be clobbered.
        let existing_me = tmp.path().join("Context/me.md");
        std::fs::create_dir_all(existing_me.parent().unwrap()).unwrap();
        std::fs::write(&existing_me, "# My Original Notes\n").unwrap();

        let mut state = SetupState {
            os_mode: "professional".into(),
            profile: "developer".into(),
            step: 2,
            ..Default::default()
        };
        state.answers.name = "Alex".into();
        state.answers.projects = "CLI Tool\nDocs Site".into();
        let saved = save_setup_state(tmp.path(), state.clone()).unwrap();
        assert_eq!(load_setup_state(tmp.path()).unwrap().step, 2);

        let plan = build_setup_plan(tmp.path(), &saved);
        assert!(plan.conflicts >= 1);
        assert!(plan.folders.contains(&"Projects/cli-tool".to_string()));
        assert!(!plan.files.iter().any(|f| f.rel_path == "Context/icp.md")); // omitted when empty

        let result = apply_setup_plan(&mut db, tmp.path(), saved, false).unwrap();
        assert!(result.skipped_files.contains(&"Context/me.md".to_string()));
        assert_eq!(
            std::fs::read_to_string(&existing_me).unwrap(),
            "# My Original Notes\n"
        );
        assert!(tmp.path().join("CLAUDE.md").is_file());
        assert!(tmp.path().join("Projects/cli-tool/README.md").is_file());
        assert!(load_setup_state(tmp.path()).unwrap().completed);

        let logs = workspace_core::list_audit_log(&db, 5).unwrap();
        assert_eq!(logs[0].module, "setup");
    }

    #[test]
    fn business_mode_adds_departments_team_and_onboarding() {
        let tmp = TempDir::new().unwrap();
        let mut state = SetupState {
            os_mode: "business".into(),
            profile: "business".into(),
            ..Default::default()
        };
        state.answers.company = "Acme Co".into();
        state.answers.departments = "Engineering\nMarketing".into();

        let plan = build_setup_plan(tmp.path(), &state);
        assert!(plan
            .folders
            .contains(&"Departments/engineering".to_string()));
        assert!(plan.folders.contains(&"Team".to_string()));
        assert!(plan.folders.contains(&"Onboarding".to_string()));
        assert!(plan
            .files
            .iter()
            .any(|f| f.rel_path == "Context/organization.md"));
        assert!(plan
            .files
            .iter()
            .any(|f| f.rel_path == "Departments/CLAUDE.md"));
    }
}
