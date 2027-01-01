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

fn global_profile_path() -> Option<PathBuf> {
    crate::state::app_config_dir().map(|dir| dir.join("global-profile.json"))
}

/// Global user identity defaults captured once per app install and inherited
/// by every newly created vault (overridable per vault in setup-state.json).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalProfile {
    pub os_mode: String,
    pub profile: String,
    pub name: String,
    pub role: String,
    pub location: String,
    pub voice: String,
    pub stack: String,
    pub completed: bool,
    pub updated_ms: i64,
}

impl Default for GlobalProfile {
    fn default() -> Self {
        Self {
            os_mode: "professional".to_string(),
            profile: "professional".to_string(),
            name: String::new(),
            role: String::new(),
            location: String::new(),
            voice: String::new(),
            stack: String::new(),
            completed: false,
            updated_ms: 0,
        }
    }
}

impl GlobalProfile {
    pub fn has_data(&self) -> bool {
        self.completed
            || !self.name.trim().is_empty()
            || !self.role.trim().is_empty()
            || !self.location.trim().is_empty()
            || !self.voice.trim().is_empty()
            || !self.stack.trim().is_empty()
    }
}

pub fn load_global_profile() -> Result<GlobalProfile, String> {
    let Some(p) = global_profile_path() else {
        return Ok(GlobalProfile::default());
    };
    if !p.is_file() {
        return Ok(GlobalProfile::default());
    }
    let raw =
        std::fs::read_to_string(&p).map_err(|e| format!("failed to read global profile: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("invalid global profile: {e}"))
}

pub fn save_global_profile(mut profile: GlobalProfile) -> Result<GlobalProfile, String> {
    let p = global_profile_path()
        .ok_or_else(|| "could not determine app config directory".to_string())?;
    if profile.os_mode != "business" {
        profile.os_mode = "professional".to_string();
    }
    profile.updated_ms = now_ms();
    let json = serde_json::to_string_pretty(&profile)
        .map_err(|e| format!("failed to serialize global profile: {e}"))?;
    atomic_write_bytes(&p, json.as_bytes())?;
    Ok(profile)
}

pub fn seed_state_from_global(global: &GlobalProfile) -> SetupState {
    let mut state = SetupState {
        os_mode: if global.os_mode == "business" {
            "business".to_string()
        } else {
            "professional".to_string()
        },
        profile: if global.profile.trim().is_empty() {
            "professional".to_string()
        } else {
            global.profile.clone()
        },
        step: 0,
        completed: false,
        updated_ms: 0,
        answers: SetupAnswers::default(),
        custom_folders: Vec::new(),
    };
    state.answers.name = global.name.clone();
    state.answers.role = global.role.clone();
    state.answers.location = global.location.clone();
    state.answers.voice = global.voice.clone();
    state.answers.stack = global.stack.clone();
    state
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
        let global = load_global_profile().unwrap_or_default();
        if global.has_data() {
            return Ok(seed_state_from_global(&global));
        }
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
         Core context:\n\
         - Start here: [[Welcome]]\n\
         - Agent instructions: [[AGENTS]]\n\n\
         ## Ground Rules\n\n\
         - Keep `.context/` and `attachments/` untouched; they are managed by the app.\n\
         - Prefer `[[wikilinks]]` over brittle relative paths so links survive moves.\n\
         - Keep notes atomic and update folder indexes when adding major topics.\n\n\
         ## Knowledge Routing\n\n\
         {routing}{voice_section}",
        state.os_mode, state.profile
    )
}

fn build_root_agents_md(state: &SetupState, date: &str) -> String {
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
         | Working templates (weekly review, meetings, inbox) | `Examples/` | `Examples/AGENTS.md` |\n\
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

    let mut owner_block = String::new();
    if let Some(name) = non_empty(&state.answers.name) {
        let role_suffix = non_empty(&state.answers.role)
            .map(|r| format!(" ({r})"))
            .unwrap_or_default();
        owner_block.push_str(&format!("- Owner: {name}{role_suffix}\n"));
    }
    if let Some(voice) = non_empty(&state.answers.voice) {
        owner_block.push_str(&format!("- Communication style: {voice}\n"));
    }
    if let Some(stack) = non_empty(&state.answers.stack) {
        owner_block.push_str(&format!("- Core tools & stack: {stack}\n"));
    }
    if !owner_block.is_empty() {
        owner_block = format!("\n## Workspace Context\n\n{owner_block}");
    }

    format!(
        "---\n\
         type: guide\n\
         status: active\n\
         tags: [meta, routing, guide]\n\
         os-mode: {}\n\
         profile: {}\n\
         updated: {date}\n\
         ---\n\n\
         # {org_line} — Agent & Workspace Guide\n\n\
         You are working in a **2nd Brain** vault: a folder of plain Markdown files that people and external AI assistants read and edit together.\n\n\
         - Start here: [[Welcome]]\n\
         - Weekly ritual: [[Weekly review]]\n\
         - Capture inbox: [[Ideas inbox]]\n\
         {owner_block}\n\
         ## Knowledge Routing\n\n\
         {routing}\n\
         ## Working Conventions\n\n\
         1. Search before creating so you extend existing notes rather than creating duplicates.\n\
         2. Connect related notes with `[[wikilinks]]` so the graph stays meaningful.\n\
         3. Put filterable metadata (`tags`, `status`, `date`, `type`) in YAML frontmatter.\n\
         4. Never invent numbers, dates, names, or quotes.\n",
        state.os_mode, state.profile
    )
}

fn parse_list_lines(raw: &str) -> Vec<String> {
    raw.lines()
        .flat_map(|line| {
            let t = line.trim().trim_start_matches('-').trim();
            if t.is_empty() {
                Vec::new()
            } else {
                vec![t.to_string()]
            }
        })
        .collect()
}

fn split_csv_or_lines(raw: &str) -> Vec<String> {
    let items: Vec<String> = raw
        .lines()
        .flat_map(|line| line.split(','))
        .map(|s| s.trim().trim_start_matches('-').trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    items
}

fn build_welcome_md(state: &SetupState, date: &str, project_links: &[(String, String)]) -> String {
    let is_business = state.os_mode == "business";
    let a = &state.answers;
    let greeting_name = non_empty(&a.name).unwrap_or("there");
    let workspace_label = if is_business {
        non_empty(&a.company).unwrap_or("Your Team Workspace")
    } else if let Some(n) = non_empty(&a.name) {
        n
    } else {
        "Your 2nd Brain"
    };

    let mut out = format!(
        "---\n\
         type: home\n\
         status: active\n\
         tags: [home, welcome]\n\
         profile: {}\n\
         updated: {date}\n\
         ---\n\n\
         # Welcome to {workspace_label}\n\n\
         Hi {greeting_name} — this workspace is your local-first knowledge base of plain Markdown files.\n",
        state.profile
    );

    if let Some(role) = non_empty(&a.role) {
        let loc = non_empty(&a.location)
            .map(|l| format!(" · {l}"))
            .unwrap_or_default();
        out.push_str(&format!("\n**{role}**{loc}\n"));
    }

    if let Some(pov) = non_empty(&a.pov) {
        out.push_str(&format!("\n> {pov}\n"));
    }

    let priorities = parse_list_lines(&a.priorities);
    if !priorities.is_empty() {
        out.push_str("\n## Current Priorities\n\n");
        for p in &priorities {
            out.push_str(&format!("- [ ] {p}\n"));
        }
    }

    if !project_links.is_empty() {
        out.push_str("\n## Active Projects\n\n");
        for (title, rel) in project_links {
            out.push_str(&format!("- [[{rel}|{title}]]\n"));
        }
    }

    out.push_str(&format!(
        "\n## Start Here\n\n\
         - 📅 [[Daily/{date}|Today's Note ({date})]] — capture focus and progress\n\
         - 🔁 [[Weekly review]] — five-minute ritual to keep notes and projects connected\n\
         - 💡 [[Ideas inbox]] — drop quick thoughts here to sort later\n\
         - 🗒️ [[Meeting notes]] — structured notes for calls and check-ins\n\
         - 📚 [[Reading list]] — books, articles, and references\n\
         - 🤖 [[AGENTS]] — workspace routing rules for you and external AI assistants\n"
    ));

    if is_business {
        out.push_str("- 🏢 [[Context/organization|Organization Profile]] — mission, market, and stakeholders\n");
    } else {
        out.push_str("- 👤 [[Context/me|About Me]] — role, context, and point of view\n");
    }

    out
}

fn build_weekly_review_md(
    state: &SetupState,
    date: &str,
    project_links: &[(String, String)],
) -> String {
    let priorities = parse_list_lines(&state.answers.priorities);
    let mut out = format!(
        "---\n\
         type: ritual\n\
         status: active\n\
         tags: [review, workflow]\n\
         updated: {date}\n\
         ---\n\n\
         # Weekly Review\n\n\
         A quick ritual to keep your workspace clear, linked, and aligned with what matters.\n\n\
         ## Checklist\n\n\
         - [ ] Triage quick captures in [[Ideas inbox]]\n\
         - [ ] Skim recent notes in [[Daily/{date}|Daily notes]]\n\
         - [ ] Review decisions and follow-ups from [[Meeting notes]]\n\
         - [ ] Check [[Reading list]] for notes worth turning into evergreen ideas\n"
    );

    if !project_links.is_empty() {
        out.push_str("\n## Project Check-in\n\n");
        for (title, rel) in project_links {
            out.push_str(&format!(
                "- [ ] Update [[{rel}|{title}]] status and next action\n"
            ));
        }
    }

    if !priorities.is_empty() {
        out.push_str("\n## Priority Check-in\n\n");
        for p in &priorities {
            out.push_str(&format!("- [ ] Progress check: {p}\n"));
        }
    }

    out.push_str("\nStart from [[Welcome]] and follow the links.\n");
    out
}

fn build_ideas_inbox_md(state: &SetupState, date: &str) -> String {
    let mut out = format!(
        "---\n\
         type: inbox\n\
         status: active\n\
         tags: [inbox, ideas]\n\
         updated: {date}\n\
         ---\n\n\
         # Ideas Inbox\n\n\
         Capture raw thoughts here without worrying about structure. Sort them during your [[Weekly review]].\n\n\
         ## Quick Captures\n\n"
    );

    if let Some(products) = non_empty(&state.answers.products) {
        out.push_str(&format!("- [ ] Explore improvements for: {products}\n"));
    }
    if let Some(drains) = non_empty(&state.answers.drains) {
        out.push_str(&format!("- [ ] Design a simpler workflow for: {drains}\n"));
    }
    if let Some(promise) = non_empty(&state.answers.promise) {
        out.push_str(&format!(
            "- [ ] Write a short note on core promise: {promise}\n"
        ));
    }
    if non_empty(&state.answers.products).is_none()
        && non_empty(&state.answers.drains).is_none()
        && non_empty(&state.answers.promise).is_none()
    {
        out.push_str("- [ ] Drop your first rough idea here\n");
    }

    out.push_str("\nBack to [[Welcome]].\n");
    out
}

fn build_meeting_notes_md(
    state: &SetupState,
    date: &str,
    project_links: &[(String, String)],
) -> String {
    let people = split_csv_or_lines(&state.answers.people);
    let stakeholders = split_csv_or_lines(&state.answers.stakeholders);
    let mut attendee_list = people;
    for s in stakeholders {
        if !attendee_list.contains(&s) {
            attendee_list.push(s);
        }
    }

    let attendees_line = if attendee_list.is_empty() {
        "Add attendees here".to_string()
    } else {
        attendee_list.join(", ")
    };

    let related_projects = if project_links.is_empty() {
        "[[Welcome]]".to_string()
    } else {
        project_links
            .iter()
            .map(|(title, rel)| format!("[[{rel}|{title}]]"))
            .collect::<Vec<_>>()
            .join(", ")
    };

    format!(
        "---\n\
         type: template\n\
         status: active\n\
         tags: [meetings, template]\n\
         updated: {date}\n\
         ---\n\n\
         # Meeting Notes\n\n\
         Copy this structure into `Intelligence/meetings/` for calls, check-ins, and reviews.\n\n\
         - **Date:** {date}\n\
         - **People:** {attendees_line}\n\
         - **Related:** {related_projects}\n\n\
         ## Agenda\n\n\
         - [ ] Key update or decision to make\n\
         - [ ] Open blockers or questions\n\n\
         ## Notes\n\n\
         -\n\n\
         ## Decisions & Next Actions\n\n\
         - [ ] Capture follow-up tasks and review in [[Weekly review]]\n"
    )
}

fn build_reading_list_md(state: &SetupState, date: &str) -> String {
    let mut out = format!(
        "---\n\
         type: reference\n\
         status: active\n\
         tags: [reading, learning]\n\
         updated: {date}\n\
         ---\n\n\
         # Reading List\n\n\
         Track books, articles, talks, and documentation worth revisiting.\n\n\
         ## To Read\n\n"
    );
    if let Some(market) = non_empty(&state.answers.market) {
        out.push_str(&format!("- [ ] Research landscape & trends in: {market}\n"));
    }
    if let Some(stack) = non_empty(&state.answers.stack) {
        out.push_str(&format!(
            "- [ ] Bookmark key docs & patterns for: {stack}\n"
        ));
    }
    if non_empty(&state.answers.market).is_none() && non_empty(&state.answers.stack).is_none() {
        out.push_str("- [ ] Add a book, paper, or article you want to summarize\n");
    }
    out.push_str("\n## Completed\n\n-\n\nLinked from [[Welcome]] and [[Weekly review]].\n");
    out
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
        "Examples".to_string(),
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

    // Pre-compute project folders & wikilink targets so Welcome, Weekly Review,
    // Meeting Notes, and Daily notes cross-link into the actual user projects.
    let mut project_entries: Vec<(String, String, String)> = Vec::new();
    for line in parse_list_lines(&a.projects) {
        let mut parts = line.splitn(2, ':');
        let title = parts.next().unwrap_or(&line).trim().to_string();
        let desc = parts
            .next()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let slug = slugify(&title);
        let proj_dir = format!("Projects/{slug}");
        if !folders.contains(&proj_dir) {
            folders.push(proj_dir.clone());
        }
        project_entries.push((title, format!("{proj_dir}/README"), desc));
    }
    let project_links: Vec<(String, String)> = project_entries
        .iter()
        .map(|(t, r, _)| (t.clone(), r.clone()))
        .collect();

    let mut files = Vec::new();
    add_file(
        vault_root,
        &mut files,
        "Welcome.md",
        build_welcome_md(state, &date, &project_links),
    );
    add_file(
        vault_root,
        &mut files,
        "AGENTS.md",
        build_root_agents_md(state, &date),
    );
    add_file(
        vault_root,
        &mut files,
        "CLAUDE.md",
        build_root_claude_md(state, &date),
    );
    add_file(
        vault_root,
        &mut files,
        "Examples/AGENTS.md",
        format!(
            "---\n\
             type: folder-index\n\
             folder: Examples\n\
             updated: {date}\n\
             ---\n\n\
             # Examples\n\n\
             Personalized starter workflows generated during workspace setup.\n\n\
             | Note | Purpose |\n\
             | --- | --- |\n\
             | [[Weekly review]] | Five-minute weekly review with your priorities & projects |\n\
             | [[Ideas inbox]] | Quick capture inbox for rough ideas |\n\
             | [[Meeting notes]] | Reusable call & check-in template |\n\
             | [[Reading list]] | Track books, articles, and reference docs |\n"
        ),
    );
    add_file(
        vault_root,
        &mut files,
        "Examples/Weekly review.md",
        build_weekly_review_md(state, &date, &project_links),
    );
    add_file(
        vault_root,
        &mut files,
        "Examples/Ideas inbox.md",
        build_ideas_inbox_md(state, &date),
    );
    add_file(
        vault_root,
        &mut files,
        "Examples/Meeting notes.md",
        build_meeting_notes_md(state, &date, &project_links),
    );
    add_file(
        vault_root,
        &mut files,
        "Examples/Reading list.md",
        build_reading_list_md(state, &date),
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
    for (title, rel_no_ext, desc) in &project_entries {
        let mut readme = format!(
            "---\n\
             type: project\n\
             status: active\n\
             tags: [project]\n\
             created: {date}\n\
             updated: {date}\n\
             ---\n\n\
             # {title}\n"
        );
        if !desc.is_empty() {
            readme.push_str(&format!("\n{desc}\n"));
        }
        if let Some(people) = non_empty(&a.people) {
            readme.push_str(&format!("\n- **People:** {people}\n"));
        }
        if let Some(stack) = non_empty(&a.stack) {
            readme.push_str(&format!("- **Tools & Stack:** {stack}\n"));
        }
        readme.push_str(&format!(
            "\n## Next Steps\n\n\
             - [ ] Capture initial notes and link related context.\n\
             - [ ] Add meeting updates in [[Meeting notes]].\n\
             - [ ] Review progress during your [[Weekly review]].\n\n\
             Linked from [[Welcome]] and [[Daily/{date}]].\n"
        ));
        add_file(vault_root, &mut files, &format!("{rel_no_ext}.md"), readme);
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
                     Charter and links to department SOPs.\n\n\
                     Linked from [[Welcome]] and [[AGENTS]].\n"
                ),
            );
        }
    }

    // Initial daily note personalized with priorities & active projects
    let daily_path = format!("Daily/{date}.md");
    let mut daily_body = format!(
        "---\ntype: daily-note\ndate: {date}\ntags: [daily]\n---\n\n# {date}\n\n\
         ## Session\n\
         - **Focus**: Workspace setup and onboarding\n\
         - **Completed**: Initialized `{}` structure via 2nd Brain Setup\n\
         - **Next Steps**: Open [[Welcome]] and [[Weekly review]]\n",
        state.os_mode
    );
    let priorities = parse_list_lines(&a.priorities);
    if !priorities.is_empty() {
        daily_body.push_str("\n## Today's Priorities\n\n");
        for p in &priorities {
            daily_body.push_str(&format!("- [ ] {p}\n"));
        }
    }
    if !project_links.is_empty() {
        daily_body.push_str("\n## Active Projects\n\n");
        for (title, rel) in &project_links {
            daily_body.push_str(&format!("- [[{rel}|{title}]]\n"));
        }
    }
    add_file(vault_root, &mut files, &daily_path, daily_body);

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
        assert!(tmp.path().join("AGENTS.md").is_file());
        assert!(tmp.path().join("Welcome.md").is_file());
        assert!(tmp.path().join("Examples/Weekly review.md").is_file());
        assert!(tmp.path().join("Examples/Ideas inbox.md").is_file());
        assert!(tmp.path().join("Examples/Meeting notes.md").is_file());
        assert!(tmp.path().join("Examples/Reading list.md").is_file());
        assert!(tmp.path().join("Projects/cli-tool/README.md").is_file());
        let welcome = std::fs::read_to_string(tmp.path().join("Welcome.md")).unwrap();
        assert!(welcome.contains("Alex"));
        assert!(welcome.contains("[[Projects/cli-tool/README|CLI Tool]]"));
        let weekly = std::fs::read_to_string(tmp.path().join("Examples/Weekly review.md")).unwrap();
        assert!(weekly.contains("[[Projects/cli-tool/README|CLI Tool]]"));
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

    #[test]
    fn seed_state_from_global_inherits_identity_fields() {
        let empty = GlobalProfile::default();
        assert!(!empty.has_data());

        let global = GlobalProfile {
            os_mode: "business".into(),
            profile: "business".into(),
            name: "Gunesh".into(),
            role: "Engineer".into(),
            location: "Mumbai".into(),
            voice: "Direct and practical".into(),
            stack: "Rust, React, SQLite".into(),
            completed: true,
            updated_ms: 1234,
        };
        assert!(global.has_data());

        let seeded = seed_state_from_global(&global);
        assert_eq!(seeded.os_mode, "business");
        assert_eq!(seeded.profile, "business");
        assert!(!seeded.completed);
        assert_eq!(seeded.answers.name, "Gunesh");
        assert_eq!(seeded.answers.role, "Engineer");
        assert_eq!(seeded.answers.location, "Mumbai");
        assert_eq!(seeded.answers.voice, "Direct and practical");
        assert_eq!(seeded.answers.stack, "Rust, React, SQLite");
    }
}
