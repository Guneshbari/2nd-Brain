//! Stage 6.5 — Standalone headless `secondbrain` CLI.
//!
//! Uses ONLY the shared Knowledge API (`knowledge_api`), Project Intelligence (`projects`),
//! and Deterministic Context Engine (`context_engine`).
//! Never launches the desktop UI, executes an AI model, or reads API keys.

use desktop_lib::ai_runtime::AgentPrincipal;
use desktop_lib::context_engine::{self, ContextOptions};
use desktop_lib::db::Database;
use desktop_lib::knowledge_api::{KnowledgeError, KnowledgeService};
use desktop_lib::projects::{self, SessionHandoff};
use desktop_lib::workspace_core::validate_rel_folder;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug)]
struct CliError {
    exit_code: i32,
    code: &'static str,
    message: String,
}

impl CliError {
    fn usage(msg: impl Into<String>) -> Self {
        Self {
            exit_code: 2,
            code: "usage_error",
            message: msg.into(),
        }
    }

    fn from_knowledge(err: KnowledgeError) -> Self {
        let (exit_code, code) = match err {
            KnowledgeError::PermissionDenied(_) | KnowledgeError::ApprovalRequired(_) => {
                (3, "permission_denied")
            }
            KnowledgeError::Conflict { .. } => (4, "conflict"),
            KnowledgeError::NotFound(_) => (5, "not_found"),
            KnowledgeError::InvalidPath(_) | KnowledgeError::InvalidInput(_) => {
                (2, "invalid_input")
            }
            _ => (1, "internal_error"),
        };
        Self {
            exit_code,
            code,
            message: err.to_string(),
        }
    }

    fn from_str_err(msg: String) -> Self {
        let lower = msg.to_ascii_lowercase();
        let (exit_code, code) = if lower.contains("permission denied") {
            (3, "permission_denied")
        } else if lower.contains("conflict") {
            (4, "conflict")
        } else if lower.contains("not found") {
            (5, "not_found")
        } else if lower.contains("invalid") {
            (2, "invalid_input")
        } else {
            (1, "internal_error")
        };
        Self {
            exit_code,
            code,
            message: msg,
        }
    }
}

struct GlobalOpts {
    vault: Option<PathBuf>,
    agent_id: String,
    session_id: String,
    read_folders: Option<Vec<String>>,
    write_folders: Option<Vec<String>>,
    json: bool,
    help: bool,
    version: bool,
    positional: Vec<String>,
    flags: Vec<(String, String)>,
}

fn parse_folder_list(flag: &str, raw: &str) -> Result<Vec<String>, CliError> {
    if raw.trim().is_empty() {
        return Err(CliError::usage(format!("{flag} cannot be empty")));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            return Err(CliError::usage(format!(
                "{flag} contains an empty folder entry"
            )));
        }
        let clean = validate_rel_folder(trimmed).map_err(CliError::usage)?;
        if !seen.insert(clean.clone()) {
            return Err(CliError::usage(format!(
                "{flag} contains duplicate folder \"{clean}\""
            )));
        }
        out.push(clean);
    }
    Ok(out)
}

fn parse_global(args: &[String]) -> Result<GlobalOpts, CliError> {
    let mut opts = GlobalOpts {
        vault: None,
        agent_id: "cli-agent".to_string(),
        session_id: format!("cli-{}", Uuid::new_v4()),
        read_folders: None,
        write_folders: None,
        json: false,
        help: false,
        version: false,
        positional: Vec::new(),
        flags: Vec::new(),
    };

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--help" | "-h" => opts.help = true,
            "--version" | "-V" => opts.version = true,
            "--json" => opts.json = true,
            "--approved" => opts
                .flags
                .push(("--approved".to_string(), "true".to_string())),
            "--vault" => {
                if opts.vault.is_some() {
                    return Err(CliError::usage("duplicate flag \"--vault\""));
                }
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| CliError::usage("--vault requires a path"))?;
                opts.vault = Some(PathBuf::from(v));
            }
            "--agent-id" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| CliError::usage("--agent-id requires a value"))?;
                if v.trim().is_empty() {
                    return Err(CliError::usage("--agent-id cannot be empty"));
                }
                opts.agent_id = v.trim().to_string();
            }
            "--session-id" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| CliError::usage("--session-id requires a value"))?;
                if v.trim().is_empty() {
                    return Err(CliError::usage("--session-id cannot be empty"));
                }
                opts.session_id = v.trim().to_string();
            }
            "--read-folders" => {
                if opts.read_folders.is_some() {
                    return Err(CliError::usage("duplicate flag \"--read-folders\""));
                }
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| CliError::usage("--read-folders requires a list"))?;
                opts.read_folders = Some(parse_folder_list("--read-folders", v)?);
            }
            "--write-folders" => {
                if opts.write_folders.is_some() {
                    return Err(CliError::usage("duplicate flag \"--write-folders\""));
                }
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| CliError::usage("--write-folders requires a list"))?;
                opts.write_folders = Some(parse_folder_list("--write-folders", v)?);
            }
            "--content"
            | "--text"
            | "--expected-sha256"
            | "--expected-version"
            | "--mode"
            | "--max-bytes"
            | "--limit"
            | "--folder"
            | "--title"
            | "--decision"
            | "--rationale"
            | "--alternatives"
            | "--consequences"
            | "--type"
            | "--summary"
            | "--detail"
            | "--state"
            | "--completed"
            | "--files"
            | "--tests"
            | "--unresolved"
            | "--next"
            | "--since"
            | "--status"
            | "--strategy"
            | "--expected-actual-rev"
            | "--parent"
            | "--dst"
            | "--name"
            | "--description"
            | "--priority" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| CliError::usage(format!("{a} requires a value")))?;
                if opts.flags.iter().any(|(k, _)| k == a) {
                    return Err(CliError::usage(format!("duplicate flag \"{a}\"")));
                }
                opts.flags.push((a.to_string(), v.clone()));
            }
            other if other.starts_with('-') => {
                return Err(CliError::usage(format!("unknown flag \"{other}\"")));
            }
            pos => opts.positional.push(pos.to_string()),
        }
        i += 1;
    }
    Ok(opts)
}

fn flag_val<'a>(opts: &'a GlobalOpts, name: &str) -> Option<&'a str> {
    opts.flags
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn parse_opt_usize(opts: &GlobalOpts, name: &str) -> Result<Option<usize>, CliError> {
    let Some(raw) = flag_val(opts, name) else {
        return Ok(None);
    };
    let n = raw.parse::<usize>().map_err(|_| {
        CliError::usage(format!("{name} must be a positive integer, got \"{raw}\""))
    })?;
    if n == 0 {
        return Err(CliError::usage(format!("{name} must be >= 1")));
    }
    Ok(Some(n))
}

fn parse_opt_i64(opts: &GlobalOpts, name: &str) -> Result<Option<i64>, CliError> {
    let Some(raw) = flag_val(opts, name) else {
        return Ok(None);
    };
    let n = raw.parse::<i64>().map_err(|_| {
        CliError::usage(format!("{name} must be a positive integer, got \"{raw}\""))
    })?;
    if n < 1 {
        return Err(CliError::usage(format!("{name} must be >= 1")));
    }
    Ok(Some(n))
}

fn expect_exact_args(opts: &GlobalOpts, expected: usize, cmd: &str) -> Result<(), CliError> {
    if opts.positional.len() > expected {
        return Err(CliError::usage(format!(
            "unexpected extra argument \"{}\" for \"{cmd}\"",
            opts.positional[expected]
        )));
    }
    Ok(())
}

fn flag_csv(opts: &GlobalOpts, name: &str) -> Vec<String> {
    flag_val(opts, name)
        .map(|raw| {
            raw.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn build_principal(opts: &GlobalOpts) -> Result<AgentPrincipal, CliError> {
    let wf = opts.write_folders.clone().unwrap_or_default();
    let rf = match opts.read_folders.clone() {
        Some(explicit_reads) => {
            for w in &wf {
                let covered = explicit_reads
                    .iter()
                    .any(|r| w == r || w.starts_with(&format!("{r}/")));
                if !covered {
                    return Err(CliError::usage(format!(
                        "write folder \"{w}\" is outside explicit --read-folders scope"
                    )));
                }
            }
            explicit_reads
        }
        None => wf.clone(),
    };
    Ok(AgentPrincipal::with_independent_scopes(
        opts.agent_id.clone(),
        opts.agent_id.clone(),
        "cli",
        opts.session_id.clone(),
        rf,
        wf,
    ))
}

fn print_help() {
    println!(
        "secondbrain {} — headless CLI for 2nd Brain vaults\n\n\
         OPTIONS:\n\
           --vault <path>              Vault directory (required)\n\
           --agent-id <id>             Agent attribution ID (default: cli-agent)\n\
           --session-id <id>           Session attribution ID\n\
           --read-folders f1,f2        Authorized read folders (read-only by default)\n\
           --write-folders f1,f2       Authorized write folders (subset of read scope)\n\
           --json                      Emit machine-readable JSON on stdout\n\
           -h, --help                  Show help\n\
           -V, --version               Show version\n\n\
         COMMANDS:\n\
           capabilities | permissions\n\
           workspace info | context\n\
           notes list | search <q> | read <path> | create <path> --content <c> | update <path> --content <c> | append <path> --text <t>\n\
           projects list | get <id> | context <id>\n\
           tasks list <project-id> | update <task-id> <status>\n\
           decisions record <project-id> --title <t> --decision <d> --rationale <r>\n\
           progress record <project-id> --type <t> --summary <s>\n\
           handoffs create <project-id> --state <s> | latest <project-id>\n\
           sync status | changes [--since <c>] [--limit <n>] | conflicts [--status <s>] | conflict <id> | resolve <id> --strategy <s>",
        env!("CARGO_PKG_VERSION")
    );
}

fn execute(opts: &GlobalOpts) -> Result<Value, CliError> {
    let vault_root = opts
        .vault
        .as_ref()
        .ok_or_else(|| CliError::usage("--vault <path> is required"))?;
    if !vault_root.is_dir() {
        return Err(CliError::usage(format!(
            "vault path is not a directory: {}",
            vault_root.display()
        )));
    }
    let principal = build_principal(opts)?;
    let mut db = Database::open_vault(vault_root).map_err(CliError::from_str_err)?;

    let p0 = opts.positional.first().map(String::as_str).unwrap_or("");
    let p1 = opts.positional.get(1).map(String::as_str).unwrap_or("");
    let p2 = opts.positional.get(2).map(String::as_str);
    let p3 = opts.positional.get(3).map(String::as_str);

    match (p0, p1) {
        ("capabilities", "") => {
            let api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.get_capabilities(&principal)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("permissions", "") => {
            serde_json::to_value(&principal).map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("workspace", "info") => {
            let api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.get_vault_info(&principal)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("workspace", "context") => serde_json::to_value(
            context_engine::get_workspace_context(&db, &principal)
                .map_err(CliError::from_str_err)?,
        )
        .map_err(|e| CliError::from_str_err(e.to_string())),
        ("notes", "list") => {
            let api = KnowledgeService::new(&mut db, vault_root);
            let folder = flag_val(opts, "--folder");
            serde_json::to_value(
                api.list_notes(&principal, folder)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("notes", "search") => {
            expect_exact_args(opts, 3, "notes search")?;
            let q = p2.ok_or_else(|| CliError::usage("notes search requires <query>"))?;
            let lim = parse_opt_usize(opts, "--limit")?;
            let api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.search_notes(&principal, q, lim)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("notes", "read") => {
            let path = p2.ok_or_else(|| CliError::usage("notes read requires <path>"))?;
            let api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.read_note(&principal, path)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("notes", "create") => {
            let path = p2.ok_or_else(|| CliError::usage("notes create requires <path>"))?;
            let content = flag_val(opts, "--content")
                .ok_or_else(|| CliError::usage("notes create requires --content"))?;
            let mut api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.create_note(&principal, path, content)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("notes", "update") => {
            let path = p2.ok_or_else(|| CliError::usage("notes update requires <path>"))?;
            let content = flag_val(opts, "--content")
                .ok_or_else(|| CliError::usage("notes update requires --content"))?;
            let exp = flag_val(opts, "--expected-sha256");
            let mut api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.update_note(&principal, path, content, exp)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("notes", "append") => {
            let path = p2.ok_or_else(|| CliError::usage("notes append requires <path>"))?;
            let text = flag_val(opts, "--text")
                .ok_or_else(|| CliError::usage("notes append requires --text"))?;
            let exp = flag_val(opts, "--expected-sha256");
            let mut api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.append_note(&principal, path, text, exp)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("projects", "list") => serde_json::to_value(
            projects::list_projects(&db, &principal).map_err(CliError::from_str_err)?,
        )
        .map_err(|e| CliError::from_str_err(e.to_string())),
        ("projects", "get") => {
            let id = p2.ok_or_else(|| CliError::usage("projects get requires <project-id>"))?;
            serde_json::to_value(
                projects::get_project(&db, &principal, id).map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("projects", "context") => {
            expect_exact_args(opts, 3, "projects context")?;
            let id = p2.ok_or_else(|| CliError::usage("projects context requires <project-id>"))?;
            let co = ContextOptions {
                mode: flag_val(opts, "--mode").map(str::to_string),
                max_bytes: parse_opt_usize(opts, "--max-bytes")?,
                ..Default::default()
            };
            serde_json::to_value(
                context_engine::get_project_context(&db, vault_root, &principal, id, co)
                    .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("tasks", "list") => {
            let id = p2.ok_or_else(|| CliError::usage("tasks list requires <project-id>"))?;
            serde_json::to_value(
                projects::list_project_tasks(&db, &principal, id)
                    .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("tasks", "update") => {
            expect_exact_args(opts, 4, "tasks update")?;
            let tid = p2.ok_or_else(|| CliError::usage("tasks update requires <task-id>"))?;
            let status = p3.ok_or_else(|| CliError::usage("tasks update requires <status>"))?;
            let ver = parse_opt_i64(opts, "--expected-version")?;
            projects::update_task_status(&db, &principal, tid, status, ver)
                .map_err(CliError::from_str_err)?;
            Ok(json!({ "ok": true, "taskId": tid, "status": status }))
        }
        ("decisions", "record") => {
            let id = p2.ok_or_else(|| CliError::usage("decisions record requires <project-id>"))?;
            let title = flag_val(opts, "--title")
                .ok_or_else(|| CliError::usage("decisions record requires --title"))?;
            let dec = flag_val(opts, "--decision")
                .ok_or_else(|| CliError::usage("decisions record requires --decision"))?;
            let rat = flag_val(opts, "--rationale")
                .ok_or_else(|| CliError::usage("decisions record requires --rationale"))?;
            let alt = flag_val(opts, "--alternatives").unwrap_or("");
            let cons = flag_val(opts, "--consequences").unwrap_or("");
            serde_json::to_value(
                projects::record_decision(&db, &principal, id, title, dec, rat, alt, cons)
                    .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("progress", "record") => {
            let id = p2.ok_or_else(|| CliError::usage("progress record requires <project-id>"))?;
            let ty = flag_val(opts, "--type")
                .ok_or_else(|| CliError::usage("progress record requires --type"))?;
            let sum = flag_val(opts, "--summary")
                .ok_or_else(|| CliError::usage("progress record requires --summary"))?;
            let det = flag_val(opts, "--detail");
            serde_json::to_value(
                projects::record_progress(&db, &principal, id, ty, sum, det)
                    .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("handoffs", "create") => {
            let id = p2.ok_or_else(|| CliError::usage("handoffs create requires <project-id>"))?;
            let state = flag_val(opts, "--state")
                .ok_or_else(|| CliError::usage("handoffs create requires --state"))?;
            let h = SessionHandoff {
                id: String::new(),
                project_id: String::new(),
                completed_work: flag_csv(opts, "--completed"),
                current_state: state.to_string(),
                changed_files: flag_csv(opts, "--files"),
                tests: flag_val(opts, "--tests").unwrap_or("").to_string(),
                unresolved_issues: flag_csv(opts, "--unresolved"),
                next_steps: flag_csv(opts, "--next"),
                actor: String::new(),
                session_id: String::new(),
                ts_ms: 0,
            };
            serde_json::to_value(
                projects::create_session_handoff(&db, &principal, id, h)
                    .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("handoffs", "latest") => {
            let id = p2.ok_or_else(|| CliError::usage("handoffs latest requires <project-id>"))?;
            serde_json::to_value(
                projects::get_latest_handoff(&db, &principal, id)
                    .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("sync", "status") => serde_json::to_value(
            desktop_lib::knowledge_sync::get_sync_status(&db, &principal)
                .map_err(CliError::from_str_err)?,
        )
        .map_err(|e| CliError::from_str_err(e.to_string())),
        ("sync", "changes") => {
            let opts_sync = desktop_lib::knowledge_sync::ChangesOptions {
                limit: parse_opt_usize(opts, "--limit")?,
                high_watermark: None,
                project_id: None,
                entity_type: None,
                operation: None,
            };
            serde_json::to_value(
                desktop_lib::knowledge_sync::get_changes_since(
                    &db,
                    &principal,
                    flag_val(opts, "--since"),
                    opts_sync,
                )
                .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("sync", "conflicts") => {
            let limit = parse_opt_usize(opts, "--limit")?.unwrap_or(50);
            serde_json::to_value(
                desktop_lib::knowledge_sync::list_conflicts(
                    &db,
                    &principal,
                    flag_val(opts, "--status"),
                    limit,
                )
                .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("sync", "conflict") => {
            let cid = p2.ok_or_else(|| CliError::usage("sync conflict requires <conflict-id>"))?;
            serde_json::to_value(
                desktop_lib::knowledge_sync::get_conflict(&db, &principal, cid)
                    .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("sync", "resolve") => {
            let cid = p2.ok_or_else(|| CliError::usage("sync resolve requires <conflict-id>"))?;
            let strategy = flag_val(opts, "--strategy")
                .ok_or_else(|| CliError::usage("sync resolve requires --strategy"))?;
            serde_json::to_value(
                desktop_lib::knowledge_sync::resolve_conflict(
                    &db,
                    &principal,
                    cid,
                    strategy,
                    flag_val(opts, "--expected-actual-rev"),
                )
                .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("folders", "list") => {
            let api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.list_folders(&principal, flag_val(opts, "--parent"))
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("folders", "create") => {
            let rel = p2.ok_or_else(|| CliError::usage("folders create requires <rel-path>"))?;
            let mut api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.create_folder(&principal, rel)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("tags", "list") => {
            let api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.list_tags(&principal)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("audit", "list") => {
            let limit = parse_opt_usize(opts, "--limit")?.unwrap_or(50);
            let api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.get_audit_history(&principal, limit)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("notes", "metadata") => {
            let rel = p2.ok_or_else(|| CliError::usage("notes metadata requires <rel-path>"))?;
            let api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.get_note_metadata(&principal, rel)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("notes", "backlinks") => {
            let rel = p2.ok_or_else(|| CliError::usage("notes backlinks requires <rel-path>"))?;
            let api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.get_backlinks(&principal, rel)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("notes", "graph") => {
            let api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.get_graph_context(&principal, p2)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("notes", "move") => {
            let src = p2.ok_or_else(|| CliError::usage("notes move requires <src-rel-path>"))?;
            let dst = flag_val(opts, "--dst")
                .ok_or_else(|| CliError::usage("notes move requires --dst <dst-rel-path>"))?;
            let mut api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.move_note(&principal, src, dst)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("notes", "rename") => {
            let src = p2.ok_or_else(|| CliError::usage("notes rename requires <src-rel-path>"))?;
            let dst = flag_val(opts, "--dst")
                .ok_or_else(|| CliError::usage("notes rename requires --dst <dst-rel-path>"))?;
            let mut api = KnowledgeService::new(&mut db, vault_root);
            serde_json::to_value(
                api.rename_note(&principal, src, dst)
                    .map_err(CliError::from_knowledge)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("notes", "delete") => {
            let rel = p2.ok_or_else(|| CliError::usage("notes delete requires <rel-path>"))?;
            let approved = flag_val(opts, "--approved").is_some();
            let mut api = KnowledgeService::new(&mut db, vault_root);
            api.delete_note(&principal, rel, approved)
                .map_err(CliError::from_knowledge)?;
            Ok(json!({ "ok": true }))
        }
        ("projects", "create") => {
            let name = flag_val(opts, "--name")
                .ok_or_else(|| CliError::usage("projects create requires --name"))?;
            let description = flag_val(opts, "--description").unwrap_or("");
            serde_json::to_value(
                projects::create_project(
                    &mut db,
                    vault_root,
                    &principal,
                    projects::CreateProjectInput {
                        name: name.to_string(),
                        description: description.to_string(),
                        status: flag_val(opts, "--status").map(String::from),
                        priority: flag_val(opts, "--priority").map(String::from),
                        owner: None,
                        goals: Vec::new(),
                        repo_links: Vec::new(),
                        stack: Vec::new(),
                    },
                )
                .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("projects", "archive") => {
            let pid =
                p2.ok_or_else(|| CliError::usage("projects archive requires <project-id>"))?;
            serde_json::to_value(
                projects::archive_project(&mut db, vault_root, &principal, pid)
                    .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("tasks", "create") => {
            let pid = p2.ok_or_else(|| CliError::usage("tasks create requires <project-id>"))?;
            let title = flag_val(opts, "--title")
                .ok_or_else(|| CliError::usage("tasks create requires --title"))?;
            serde_json::to_value(
                projects::run_mutation_with_snapshot(&db, vault_root, pid, || {
                    projects::create_task(
                        &db,
                        &principal,
                        pid,
                        title,
                        flag_val(opts, "--description").unwrap_or(""),
                        None,
                        flag_val(opts, "--priority"),
                    )
                })
                .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("milestones", "list") => {
            let pid = p2.ok_or_else(|| CliError::usage("milestones list requires <project-id>"))?;
            serde_json::to_value(
                projects::list_milestones(&db, &principal, pid).map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("milestones", "create") => {
            let pid =
                p2.ok_or_else(|| CliError::usage("milestones create requires <project-id>"))?;
            let title = flag_val(opts, "--title")
                .ok_or_else(|| CliError::usage("milestones create requires --title"))?;
            serde_json::to_value(
                projects::run_mutation_with_snapshot(&db, vault_root, pid, || {
                    projects::create_milestone(
                        &db,
                        &principal,
                        pid,
                        title,
                        None,
                        flag_val(opts, "--description").unwrap_or(""),
                    )
                })
                .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("decisions", "list") => {
            let pid = p2.ok_or_else(|| CliError::usage("decisions list requires <project-id>"))?;
            serde_json::to_value(
                projects::list_decisions(&db, &principal, pid).map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("activity", "list") => {
            let pid = p2.ok_or_else(|| CliError::usage("activity list requires <project-id>"))?;
            let limit = parse_opt_usize(opts, "--limit")?.unwrap_or(50);
            serde_json::to_value(
                projects::list_project_activity(&db, &principal, pid, limit)
                    .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("tasks", "edit") => {
            let task_id = p2.ok_or_else(|| CliError::usage("tasks edit requires <task-id>"))?;
            let pid = projects::resolve_project_id_for_task(&db, task_id)
                .map_err(CliError::from_str_err)?;
            let input = projects::UpdateTaskInput {
                title: flag_val(opts, "--title").map(String::from),
                description: flag_val(opts, "--description").map(String::from),
                priority: flag_val(opts, "--priority").map(String::from),
                milestone_id: None,
                expected_version: parse_opt_i64(opts, "--expected-version")?,
            };
            serde_json::to_value(
                projects::run_mutation_with_snapshot(&db, vault_root, &pid, || {
                    projects::update_task(&db, &principal, task_id, input)
                })
                .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("tasks", "delete") => {
            let task_id = p2.ok_or_else(|| CliError::usage("tasks delete requires <task-id>"))?;
            let approved = flag_val(opts, "--approved").is_some();
            let exp_ver = parse_opt_i64(opts, "--expected-version")?;
            let pid = projects::resolve_project_id_for_task(&db, task_id)
                .map_err(CliError::from_str_err)?;
            projects::run_mutation_with_snapshot(&db, vault_root, &pid, || {
                projects::delete_task(&db, &principal, task_id, exp_ver, approved)
            })
            .map_err(CliError::from_str_err)?;
            Ok(json!({ "ok": true }))
        }
        ("milestones", "status") => {
            let ms_id =
                p2.ok_or_else(|| CliError::usage("milestones status requires <milestone-id>"))?;
            let status = flag_val(opts, "--status")
                .ok_or_else(|| CliError::usage("milestones status requires --status"))?;
            let pid = projects::resolve_project_id_for_milestone(&db, ms_id)
                .map_err(CliError::from_str_err)?;
            serde_json::to_value(
                projects::run_mutation_with_snapshot(&db, vault_root, &pid, || {
                    projects::update_milestone_status(&db, &principal, ms_id, status)
                })
                .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("decisions", "supersede") => {
            let old_id =
                p2.ok_or_else(|| CliError::usage("decisions supersede requires <decision-id>"))?;
            let title = flag_val(opts, "--title")
                .ok_or_else(|| CliError::usage("decisions supersede requires --title"))?;
            let decision = flag_val(opts, "--decision")
                .ok_or_else(|| CliError::usage("decisions supersede requires --decision"))?;
            let pid = projects::resolve_project_id_for_decision(&db, old_id)
                .map_err(CliError::from_str_err)?;
            serde_json::to_value(
                projects::run_mutation_with_snapshot(&db, vault_root, &pid, || {
                    projects::supersede_decision(
                        &db,
                        &principal,
                        old_id,
                        title,
                        decision,
                        flag_val(opts, "--rationale").unwrap_or(""),
                        "",
                        "",
                    )
                })
                .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        ("handoffs", "list") => {
            let pid = p2.ok_or_else(|| CliError::usage("handoffs list requires <project-id>"))?;
            let limit = parse_opt_usize(opts, "--limit")?.unwrap_or(50);
            serde_json::to_value(
                projects::list_session_handoffs(&db, &principal, pid, limit)
                    .map_err(CliError::from_str_err)?,
            )
            .map_err(|e| CliError::from_str_err(e.to_string()))
        }
        _ => Err(CliError::usage(format!(
            "unknown command \"{} {}\" (run --help for usage)",
            p0, p1
        ))),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse_global(&args) {
        Ok(o) => o,
        Err(e) => {
            let err_json = json!({ "error": { "code": e.code, "message": e.message } });
            eprintln!("{err_json}");
            std::process::exit(e.exit_code);
        }
    };
    if opts.help {
        print_help();
        return;
    }
    if opts.version {
        println!("secondbrain {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    match execute(&opts) {
        Ok(val) => {
            if opts.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string())
                );
            } else {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string())
                );
            }
        }
        Err(e) => {
            if opts.json {
                println!(
                    "{}",
                    json!({ "error": { "code": e.code, "message": e.message } })
                );
            } else {
                eprintln!("error [{}]: {}", e.code, e.message);
            }
            std::process::exit(e.exit_code);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn cli_enforces_independent_scopes_json_output_and_conflicts() {
        let tmp = TempDir::new().unwrap();
        let v = tmp.path().to_string_lossy().to_string();

        // Unknown flag rejected.
        assert!(parse_global(&["--bogus".into()]).is_err());

        // Write folder outside explicit read scope rejected.
        let bad = parse_global(&[
            "--vault".into(),
            v.clone(),
            "--read-folders".into(),
            "Daily".into(),
            "--write-folders".into(),
            "Projects".into(),
            "capabilities".into(),
        ])
        .unwrap();
        assert!(build_principal(&bad).is_err());

        // Read-only default cannot create note (exit code 3 = permission_denied).
        let ro = parse_global(&[
            "--vault".into(),
            v.clone(),
            "notes".into(),
            "create".into(),
            "Daily/a.md".into(),
            "--content".into(),
            "hi".into(),
        ])
        .unwrap();
        let err = execute(&ro).unwrap_err();
        assert_eq!(err.exit_code, 3);

        // Mixed independent scopes: read Daily+Projects, write ONLY Projects.
        let rw = parse_global(&[
            "--vault".into(),
            v.clone(),
            "--agent-id".into(),
            "cli-tester".into(),
            "--read-folders".into(),
            "Daily,Projects".into(),
            "--write-folders".into(),
            "Projects".into(),
            "--json".into(),
            "notes".into(),
            "create".into(),
            "Projects/p.md".into(),
            "--content".into(),
            "# Project Note".into(),
        ])
        .unwrap();
        let created = execute(&rw).unwrap();
        assert_eq!(created["relPath"], "Projects/p.md");

        // Writing to read-only Daily is denied.
        let deny_daily = parse_global(&[
            "--vault".into(),
            v.clone(),
            "--read-folders".into(),
            "Daily,Projects".into(),
            "--write-folders".into(),
            "Projects".into(),
            "notes".into(),
            "create".into(),
            "Daily/no.md".into(),
            "--content".into(),
            "no".into(),
        ])
        .unwrap();
        assert_eq!(execute(&deny_daily).unwrap_err().exit_code, 3);

        // Stale SHA update returns conflict (exit code 4).
        let conflict = parse_global(&[
            "--vault".into(),
            v.clone(),
            "--write-folders".into(),
            "Projects".into(),
            "notes".into(),
            "update".into(),
            "Projects/p.md".into(),
            "--content".into(),
            "new".into(),
            "--expected-sha256".into(),
            "deadbeef".into(),
        ])
        .unwrap();
        assert_eq!(execute(&conflict).unwrap_err().exit_code, 4);

        // Malformed numeric flags, duplicate flags, and extra positional args must fail with exit 2.
        let bad_ver = parse_global(&[
            "--vault".into(),
            v.clone(),
            "--write-folders".into(),
            "Projects".into(),
            "tasks".into(),
            "update".into(),
            "task-1".into(),
            "done".into(),
            "--expected-version".into(),
            "not-a-number".into(),
        ])
        .unwrap();
        assert_eq!(execute(&bad_ver).unwrap_err().exit_code, 2);

        assert!(parse_global(&[
            "--vault".into(),
            v.clone(),
            "--vault".into(),
            v.clone(),
            "capabilities".into(),
        ])
        .is_err());

        let extra_pos = parse_global(&[
            "--vault".into(),
            v,
            "notes".into(),
            "search".into(),
            "hello".into(),
            "unexpected".into(),
        ])
        .unwrap();
        assert_eq!(execute(&extra_pos).unwrap_err().exit_code, 2);
    }
}
