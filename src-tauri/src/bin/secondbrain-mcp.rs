//! Stage 6.4 — Headless Universal MCP Server (`secondbrain-mcp`).
//!
//! Runs independently of the desktop UI over MCP stdio (JSON-RPC 2.0).
//! Uses ONLY the shared Knowledge API (`knowledge_api`), Project Intelligence (`projects`),
//! and Deterministic Context Engine (`context_engine`).
//!
//! Security defaults:
//! - Explicit `--vault <path>` is REQUIRED (never picks an arbitrary vault).
//! - Read-only by default; pass `--write-folders Daily,Projects` to grant scoped writes.
//! - Every tool call is attributed via `AgentPrincipal` and logged to `workspace_audit_log`.
//! - Never executes any AI model or accesses credentials.

use desktop_lib::ai_runtime::AgentPrincipal;
use desktop_lib::context_engine::{self, ContextOptions};
use desktop_lib::db::Database;
use desktop_lib::knowledge_api::KnowledgeService;
use desktop_lib::projects::{self, SessionHandoff};
use desktop_lib::workspace_core::validate_rel_folder;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

struct ServerConfig {
    vault_root: PathBuf,
    principal: AgentPrincipal,
}

fn parse_validated_folder_list(flag: &str, raw: &str) -> Result<Vec<String>, String> {
    if raw.trim().is_empty() {
        return Err(format!("{flag} cannot be empty"));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            return Err(format!("{flag} contains an empty folder entry"));
        }
        let clean = validate_rel_folder(trimmed)?;
        if !seen.insert(clean.clone()) {
            return Err(format!("{flag} contains duplicate folder \"{clean}\""));
        }
        out.push(clean);
    }
    Ok(out)
}

fn parse_args(args: &[String]) -> Result<ServerConfig, String> {
    let mut vault_path: Option<PathBuf> = None;
    let mut agent_id = "external-agent".to_string();
    let mut session_id = format!("mcp-{}", Uuid::new_v4());
    let mut write_folders: Option<Vec<String>> = None;
    let mut read_folders: Option<Vec<String>> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--vault" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "--vault requires a path argument".to_string())?;
                vault_path = Some(PathBuf::from(v));
            }
            "--agent-id" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "--agent-id requires a value".to_string())?;
                if v.trim().is_empty() {
                    return Err("--agent-id cannot be empty".to_string());
                }
                agent_id = v.trim().to_string();
            }
            "--session-id" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "--session-id requires a value".to_string())?;
                if v.trim().is_empty() {
                    return Err("--session-id cannot be empty".to_string());
                }
                session_id = v.trim().to_string();
            }
            "--write-folders" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "--write-folders requires a comma-separated list".to_string())?;
                write_folders = Some(parse_validated_folder_list("--write-folders", v)?);
            }
            "--read-folders" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "--read-folders requires a comma-separated list".to_string())?;
                read_folders = Some(parse_validated_folder_list("--read-folders", v)?);
            }
            other => {
                return Err(format!("unknown CLI argument \"{other}\""));
            }
        }
        i += 1;
    }

    let vault_root = vault_path.ok_or_else(|| {
        "usage: secondbrain-mcp --vault <path> [--agent-id <id>] [--read-folders f1,f2] [--write-folders f1,f2]"
            .to_string()
    })?;
    if !vault_root.is_dir() {
        return Err(format!(
            "vault path is not a directory: {}",
            vault_root.display()
        ));
    }

    let wf = write_folders.unwrap_or_default();
    let rf = match read_folders {
        Some(explicit_reads) => {
            // --write-folders MUST NOT silently bypass explicit --read-folders.
            for w in &wf {
                let covered = explicit_reads
                    .iter()
                    .any(|r| w == r || w.starts_with(&format!("{r}/")));
                if !covered {
                    return Err(format!(
                        "write folder \"{w}\" is outside explicit --read-folders scope"
                    ));
                }
            }
            explicit_reads
        }
        None => wf.clone(),
    };

    let principal = AgentPrincipal::with_independent_scopes(
        agent_id.clone(),
        agent_id,
        "mcp-stdio",
        session_id,
        rf,
        wf,
    );

    Ok(ServerConfig {
        vault_root,
        principal,
    })
}

fn tool_list_json() -> Value {
    let tools = json!([
        {
            "name": "secondbrain_get_capabilities",
            "description": "Discover Knowledge API version, supported operations, and security guarantees.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "secondbrain_search_notes",
            "description": "Search notes across authorized vault folders using FTS5.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "required": ["query"]
            }
        },
        {
            "name": "secondbrain_read_note",
            "description": "Read a note and return its content, doc_id, and SHA-256 hash.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        },
        {
            "name": "secondbrain_create_note",
            "description": "Create a new Markdown note (requires scoped write grant).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }
        },
        {
            "name": "secondbrain_update_note",
            "description": "Update an existing note with optional optimistic-concurrency SHA-256 check.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" },
                    "expectedSha256": { "type": "string" }
                },
                "required": ["path", "content"]
            }
        },
        {
            "name": "secondbrain_append_note",
            "description": "Safely append text to an existing note.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "text": { "type": "string" },
                    "expectedSha256": { "type": "string" }
                },
                "required": ["path", "text"]
            }
        },
        {
            "name": "secondbrain_list_projects",
            "description": "List structured projects accessible to this agent.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "secondbrain_get_project",
            "description": "Fetch a project record by ID or slug.",
            "inputSchema": {
                "type": "object",
                "properties": { "projectId": { "type": "string" } },
                "required": ["projectId"]
            }
        },
        {
            "name": "secondbrain_get_project_context",
            "description": "Retrieve bounded, provenance-annotated deterministic project context.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "projectId": { "type": "string" },
                    "mode": { "type": "string", "enum": ["summary", "detailed"] },
                    "maxBytes": { "type": "integer" }
                },
                "required": ["projectId"]
            }
        },
        {
            "name": "secondbrain_update_project",
            "description": "Update project status with optional optimistic concurrency version.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "projectId": { "type": "string" },
                    "status": { "type": "string" },
                    "expectedVersion": { "type": "integer" }
                },
                "required": ["projectId", "status"]
            }
        },
        {
            "name": "secondbrain_list_tasks",
            "description": "List tasks for a project.",
            "inputSchema": {
                "type": "object",
                "properties": { "projectId": { "type": "string" } },
                "required": ["projectId"]
            }
        },
        {
            "name": "secondbrain_update_task",
            "description": "Update task status (open, in_progress, blocked, done).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "taskId": { "type": "string" },
                    "status": { "type": "string" },
                    "expectedVersion": { "type": "integer" }
                },
                "required": ["taskId", "status"]
            }
        },
        {
            "name": "secondbrain_record_decision",
            "description": "Record an architecture or technical decision for a project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "projectId": { "type": "string" },
                    "title": { "type": "string" },
                    "decision": { "type": "string" },
                    "rationale": { "type": "string" },
                    "alternatives": { "type": "string" },
                    "consequences": { "type": "string" }
                },
                "required": ["projectId", "title", "decision", "rationale"]
            }
        },
        {
            "name": "secondbrain_record_progress",
            "description": "Append a progress event to a project's history.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "projectId": { "type": "string" },
                    "eventType": { "type": "string" },
                    "summary": { "type": "string" },
                    "detail": { "type": "string" }
                },
                "required": ["projectId", "eventType", "summary"]
            }
        },
        {
            "name": "secondbrain_create_handoff",
            "description": "Persist a structured session handoff for the next external agent.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "projectId": { "type": "string" },
                    "currentState": { "type": "string" },
                    "completedWork": { "type": "array", "items": { "type": "string" } },
                    "changedFiles": { "type": "array", "items": { "type": "string" } },
                    "tests": { "type": "string" },
                    "unresolvedIssues": { "type": "array", "items": { "type": "string" } },
                    "nextSteps": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["projectId", "currentState"]
            }
        },
        {
            "name": "secondbrain_get_latest_handoff",
            "description": "Fetch the most recent session handoff for a project.",
            "inputSchema": {
                "type": "object",
                "properties": { "projectId": { "type": "string" } },
                "required": ["projectId"]
            }
        },
        {
            "name": "secondbrain_sync_status",
            "description": "Get synchronization high-watermark, unresolved conflicts, and agent contributions.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "secondbrain_sync_changes",
            "description": "Retrieve permission-filtered incremental changes since a monotonic cursor.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "since": { "type": "string" },
                    "limit": { "type": "integer" },
                    "highWatermark": { "type": "integer" },
                    "projectId": { "type": "string" },
                    "entityType": { "type": "string" },
                    "operation": { "type": "string" }
                }
            }
        },
        {
            "name": "secondbrain_sync_list_conflicts",
            "description": "List persistent synchronization conflicts.",
            "inputSchema": {
                "type": "object",
                "properties": { "status": { "type": "string" }, "limit": { "type": "integer" } }
            }
        },
        {
            "name": "secondbrain_sync_get_conflict",
            "description": "Get details for a specific synchronization conflict.",
            "inputSchema": {
                "type": "object",
                "properties": { "conflictId": { "type": "string" } },
                "required": ["conflictId"]
            }
        },
        {
            "name": "secondbrain_sync_resolve_conflict",
            "description": "Explicitly resolve or dismiss a conflict with write permission.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "conflictId": { "type": "string" },
                    "strategy": { "type": "string" },
                    "expectedActualRev": { "type": "string" }
                },
                "required": ["conflictId", "strategy"]
            }
        }
    ]);
    json!({ "tools": tools })
}

fn prompts_list_json() -> Value {
    json!({
        "prompts": [
            { "name": "project_kickoff", "description": "Read project context and confirm objectives before starting work." },
            { "name": "resume_work", "description": "Load the latest session handoff and open tasks to continue seamlessly." },
            { "name": "implementation_handoff", "description": "Record completed work, test results, and next steps as a handoff." },
            { "name": "project_review", "description": "Review open tasks, blockers, milestones, and recent decisions." },
            { "name": "knowledge_maintenance", "description": "Review vault hygiene and propose non-destructive documentation updates." }
        ]
    })
}

fn get_str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required string argument \"{key}\""))
}

fn get_str_vec(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn call_tool(
    db: &mut Database,
    vault_root: &Path,
    principal: &AgentPrincipal,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    let out: Value = match name {
        "secondbrain_get_capabilities" => {
            let api = KnowledgeService::new(db, vault_root);
            serde_json::to_value(api.get_capabilities(principal).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
        }
        "secondbrain_search_notes" => {
            let q = get_str_arg(args, "query")?;
            let lim = args
                .get("limit")
                .and_then(Value::as_u64)
                .map(|n| n as usize);
            let api = KnowledgeService::new(db, vault_root);
            serde_json::to_value(
                api.search_notes(principal, q, lim)
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?
        }
        "secondbrain_read_note" => {
            let p = get_str_arg(args, "path")?;
            let api = KnowledgeService::new(db, vault_root);
            serde_json::to_value(api.read_note(principal, p).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
        }
        "secondbrain_create_note" => {
            let p = get_str_arg(args, "path")?;
            let c = get_str_arg(args, "content")?;
            let mut api = KnowledgeService::new(db, vault_root);
            serde_json::to_value(
                api.create_note(principal, p, c)
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?
        }
        "secondbrain_update_note" => {
            let p = get_str_arg(args, "path")?;
            let c = get_str_arg(args, "content")?;
            let sha = args.get("expectedSha256").and_then(Value::as_str);
            let mut api = KnowledgeService::new(db, vault_root);
            serde_json::to_value(
                api.update_note(principal, p, c, sha)
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?
        }
        "secondbrain_append_note" => {
            let p = get_str_arg(args, "path")?;
            let t = get_str_arg(args, "text")?;
            let sha = args.get("expectedSha256").and_then(Value::as_str);
            let mut api = KnowledgeService::new(db, vault_root);
            serde_json::to_value(
                api.append_note(principal, p, t, sha)
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?
        }
        "secondbrain_list_projects" => {
            serde_json::to_value(projects::list_projects(db, principal)?)
                .map_err(|e| e.to_string())?
        }
        "secondbrain_get_project" => {
            let pid = get_str_arg(args, "projectId")?;
            serde_json::to_value(projects::get_project(db, principal, pid)?)
                .map_err(|e| e.to_string())?
        }
        "secondbrain_get_project_context" => {
            let pid = get_str_arg(args, "projectId")?;
            let opts = ContextOptions {
                mode: args.get("mode").and_then(Value::as_str).map(str::to_string),
                max_bytes: args
                    .get("maxBytes")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize),
                ..Default::default()
            };
            serde_json::to_value(context_engine::get_project_context(
                db, vault_root, principal, pid, opts,
            )?)
            .map_err(|e| e.to_string())?
        }
        "secondbrain_update_project" => {
            let pid = get_str_arg(args, "projectId")?;
            let status = get_str_arg(args, "status")?;
            let ver = args.get("expectedVersion").and_then(Value::as_i64);
            serde_json::to_value(projects::update_project_status(
                db, vault_root, principal, pid, status, ver,
            )?)
            .map_err(|e| e.to_string())?
        }
        "secondbrain_list_tasks" => {
            let pid = get_str_arg(args, "projectId")?;
            serde_json::to_value(projects::list_project_tasks(db, principal, pid)?)
                .map_err(|e| e.to_string())?
        }
        "secondbrain_update_task" => {
            let tid = get_str_arg(args, "taskId")?;
            let status = get_str_arg(args, "status")?;
            let ver = args.get("expectedVersion").and_then(Value::as_i64);
            projects::update_task_status(db, principal, tid, status, ver)?;
            json!({ "ok": true, "taskId": tid, "status": status })
        }
        "secondbrain_record_decision" => {
            let pid = get_str_arg(args, "projectId")?;
            let title = get_str_arg(args, "title")?;
            let dec = get_str_arg(args, "decision")?;
            let rat = get_str_arg(args, "rationale")?;
            let alt = args
                .get("alternatives")
                .and_then(Value::as_str)
                .unwrap_or("");
            let cons = args
                .get("consequences")
                .and_then(Value::as_str)
                .unwrap_or("");
            serde_json::to_value(projects::record_decision(
                db, principal, pid, title, dec, rat, alt, cons,
            )?)
            .map_err(|e| e.to_string())?
        }
        "secondbrain_record_progress" => {
            let pid = get_str_arg(args, "projectId")?;
            let et = get_str_arg(args, "eventType")?;
            let sum = get_str_arg(args, "summary")?;
            let det = args.get("detail").and_then(Value::as_str);
            serde_json::to_value(projects::record_progress(db, principal, pid, et, sum, det)?)
                .map_err(|e| e.to_string())?
        }
        "secondbrain_create_handoff" => {
            let pid = get_str_arg(args, "projectId")?;
            let state = get_str_arg(args, "currentState")?;
            let handoff = SessionHandoff {
                id: String::new(),
                project_id: String::new(),
                completed_work: get_str_vec(args, "completedWork"),
                current_state: state.to_string(),
                changed_files: get_str_vec(args, "changedFiles"),
                tests: args
                    .get("tests")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                unresolved_issues: get_str_vec(args, "unresolvedIssues"),
                next_steps: get_str_vec(args, "nextSteps"),
                actor: String::new(),
                session_id: String::new(),
                ts_ms: 0,
            };
            serde_json::to_value(projects::create_session_handoff(
                db, principal, pid, handoff,
            )?)
            .map_err(|e| e.to_string())?
        }
        "secondbrain_get_latest_handoff" => {
            let pid = get_str_arg(args, "projectId")?;
            serde_json::to_value(projects::get_latest_handoff(db, principal, pid)?)
                .map_err(|e| e.to_string())?
        }
        "secondbrain_sync_status" => {
            serde_json::to_value(desktop_lib::knowledge_sync::get_sync_status(db, principal)?)
                .map_err(|e| e.to_string())?
        }
        "secondbrain_sync_changes" => {
            let opts = desktop_lib::knowledge_sync::ChangesOptions {
                limit: args
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize),
                high_watermark: args.get("highWatermark").and_then(|v| v.as_i64()),
                project_id: args
                    .get("projectId")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                entity_type: args
                    .get("entityType")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                operation: args
                    .get("operation")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
            };
            serde_json::to_value(desktop_lib::knowledge_sync::get_changes_since(
                db,
                principal,
                args.get("since").and_then(|v| v.as_str()),
                opts,
            )?)
            .map_err(|e| e.to_string())?
        }
        "secondbrain_sync_list_conflicts" => {
            serde_json::to_value(desktop_lib::knowledge_sync::list_conflicts(
                db,
                principal,
                args.get("status").and_then(|v| v.as_str()),
                args.get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .unwrap_or(50),
            )?)
            .map_err(|e| e.to_string())?
        }
        "secondbrain_sync_get_conflict" => {
            let cid = get_str_arg(args, "conflictId")?;
            serde_json::to_value(desktop_lib::knowledge_sync::get_conflict(
                db, principal, cid,
            )?)
            .map_err(|e| e.to_string())?
        }
        "secondbrain_sync_resolve_conflict" => {
            let cid = get_str_arg(args, "conflictId")?;
            let strategy = get_str_arg(args, "strategy")?;
            let exp_rev = args.get("expectedActualRev").and_then(|v| v.as_str());
            serde_json::to_value(desktop_lib::knowledge_sync::resolve_conflict(
                db, principal, cid, strategy, exp_rev,
            )?)
            .map_err(|e| e.to_string())?
        }
        other => return Err(format!("unknown MCP tool \"{other}\"")),
    };
    Ok(out)
}

fn handle_request_with_state(
    db: &mut Database,
    cfg: &ServerConfig,
    req: &Value,
    initialized: &mut bool,
) -> Option<Value> {
    let id = req.get("id").cloned();
    // Validate JSON-RPC 2.0 envelope.
    if req.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        let err_id = id.unwrap_or(Value::Null);
        return Some(json!({
            "jsonrpc": "2.0",
            "id": err_id,
            "error": { "code": -32600, "message": "invalid request: missing or unsupported jsonrpc version" }
        }));
    }
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);

    // Notifications (no id) require no response.
    let id = id?;

    if !*initialized && method != "initialize" && method != "ping" {
        return Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32002, "message": "server not initialized: call initialize first" }
        }));
    }

    let result = match method {
        "initialize" => {
            *initialized = true;
            Ok(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": {},
                    "resources": {},
                    "prompts": {}
                },
                "serverInfo": {
                    "name": "secondbrain-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tool_list_json()),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").unwrap_or(&Value::Null);
            if !args.is_null() && !args.is_object() {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32602, "message": "invalid params: tool arguments must be an object" }
                }));
            }
            match call_tool(db, &cfg.vault_root, &cfg.principal, name, args) {
                Ok(val) => Ok(json!({
                    "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val).unwrap_or_default() }],
                    "isError": false
                })),
                Err(err) => Ok(json!({
                    "content": [{ "type": "text", "text": err }],
                    "isError": true
                })),
            }
        }
        "resources/list" => Ok(json!({
            "resources": [
                { "uri": "secondbrain://vault/info", "name": "Vault Info", "mimeType": "application/json" },
                { "uri": "secondbrain://projects", "name": "Projects List", "mimeType": "application/json" }
            ]
        })),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            let read_res: Result<Value, String> = if uri == "secondbrain://vault/info" {
                let api = KnowledgeService::new(db, &cfg.vault_root);
                api.get_vault_info(&cfg.principal)
                    .map_err(|e| e.to_string())
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
            } else if uri == "secondbrain://projects" {
                projects::list_projects(db, &cfg.principal)
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
            } else if let Some(rel) = uri.strip_prefix("secondbrain://notes/") {
                let api = KnowledgeService::new(db, &cfg.vault_root);
                api.read_note(&cfg.principal, rel)
                    .map_err(|e| e.to_string())
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
            } else if let Some(rest) = uri.strip_prefix("secondbrain://projects/") {
                let pid = rest.strip_suffix("/context").unwrap_or(rest);
                context_engine::get_project_context(
                    db,
                    &cfg.vault_root,
                    &cfg.principal,
                    pid,
                    ContextOptions::default(),
                )
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
            } else {
                Err(format!("unknown resource URI: {uri}"))
            };
            read_res.map(|v| {
                json!({
                    "contents": [{
                        "uri": uri,
                        "mimeType": "application/json",
                        "text": serde_json::to_string_pretty(&v).unwrap_or_default()
                    }]
                })
            })
        }
        "prompts/list" => Ok(prompts_list_json()),
        "prompts/get" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            Ok(json!({
                "description": format!("2nd Brain prompt template: {name}"),
                "messages": [{
                    "role": "user",
                    "content": {
                        "type": "text",
                        "text": format!(
                            "Use the secondbrain_* MCP tools to perform the '{name}' workflow. \
                             Respect vault folder permissions and record progress or handoffs cleanly."
                        )
                    }
                }]
            }))
        }
        other => Err(format!("method not found: {other}")),
    };

    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err(msg) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": msg }
        }),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cfg = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("secondbrain-mcp error: {e}");
            std::process::exit(2);
        }
    };
    let mut db = match Database::open_vault(&cfg.vault_root) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("secondbrain-mcp failed to open vault: {e}");
            std::process::exit(1);
        }
    };

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut initialized = false;

    for line in stdin.lock().lines() {
        let Ok(raw) = line else {
            break;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            let err = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": "parse error" }
            });
            let _ = writeln!(out, "{err}");
            let _ = out.flush();
            continue;
        };
        if let Some(resp) = handle_request_with_state(&mut db, &cfg, &req, &mut initialized) {
            let _ = writeln!(out, "{resp}");
            let _ = out.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desktop_lib::workspace_core::PermissionMode;
    use tempfile::TempDir;

    #[test]
    fn mcp_stdio_lifecycle_tools_resources_prompts_and_permissions() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();

        // Malformed CLI arguments rejected.
        assert!(parse_args(&["--unknown".into()]).is_err());
        assert!(parse_args(&["--vault".into()]).is_err());
        assert!(parse_args(&[
            "--vault".into(),
            tmp.path().to_string_lossy().to_string(),
            "--write-folders".into(),
            "Daily,Daily".into(),
        ])
        .is_err());
        assert!(parse_args(&[
            "--vault".into(),
            tmp.path().to_string_lossy().to_string(),
            "--read-folders".into(),
            "Daily".into(),
            "--write-folders".into(),
            "Projects".into(),
        ])
        .is_err());

        // Read-only by default when --write-folders is omitted.
        let ro_cfg = parse_args(&[
            "--vault".into(),
            tmp.path().to_string_lossy().to_string(),
            "--agent-id".into(),
            "test-ro".into(),
        ])
        .unwrap();
        assert_eq!(ro_cfg.principal.permission_mode, PermissionMode::ReadOnly);

        let mut ro_init = false;
        // Request before initialize rejected (-32002).
        let uninit = handle_request_with_state(
            &mut db,
            &ro_cfg,
            &json!({"jsonrpc":"2.0","id":0,"method":"tools/list"}),
            &mut ro_init,
        )
        .unwrap();
        assert_eq!(uninit["error"]["code"], -32002);

        // Notification produces no response.
        assert!(handle_request_with_state(
            &mut db,
            &ro_cfg,
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            &mut ro_init,
        )
        .is_none());

        // Bad JSON-RPC envelope rejected (-32600).
        let bad_ver = handle_request_with_state(
            &mut db,
            &ro_cfg,
            &json!({"jsonrpc":"1.0","id":9,"method":"ping"}),
            &mut ro_init,
        )
        .unwrap();
        assert_eq!(bad_ver["error"]["code"], -32600);

        let init = handle_request_with_state(
            &mut db,
            &ro_cfg,
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            &mut ro_init,
        )
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "secondbrain-mcp");

        let tools = handle_request_with_state(
            &mut db,
            &ro_cfg,
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            &mut ro_init,
        )
        .unwrap();
        assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 21);

        let prompts = handle_request_with_state(
            &mut db,
            &ro_cfg,
            &json!({"jsonrpc":"2.0","id":3,"method":"prompts/list"}),
            &mut ro_init,
        )
        .unwrap();
        assert_eq!(prompts["result"]["prompts"].as_array().unwrap().len(), 5);

        // Read-only agent cannot create notes.
        let deny = handle_request_with_state(
            &mut db,
            &ro_cfg,
            &json!({
                "jsonrpc":"2.0","id":4,"method":"tools/call",
                "params":{"name":"secondbrain_create_note","arguments":{"path":"Daily/x.md","content":"hi"}}
            }),
            &mut ro_init,
        )
        .unwrap();
        assert_eq!(deny["result"]["isError"], true);

        // Resource URI traversal rejected.
        let trav = handle_request_with_state(
            &mut db,
            &ro_cfg,
            &json!({"jsonrpc":"2.0","id":7,"method":"resources/read","params":{"uri":"secondbrain://notes/../etc/passwd"}}),
            &mut ro_init,
        )
        .unwrap();
        assert!(trav.get("error").is_some());

        // Mixed independent scopes: read Daily + Projects, write ONLY Projects.
        let rw_cfg = parse_args(&[
            "--vault".into(),
            tmp.path().to_string_lossy().to_string(),
            "--agent-id".into(),
            "test-rw".into(),
            "--read-folders".into(),
            "Daily,Projects".into(),
            "--write-folders".into(),
            "Projects".into(),
        ])
        .unwrap();
        let mut rw_init = true;
        let ok = handle_request_with_state(
            &mut db,
            &rw_cfg,
            &json!({
                "jsonrpc":"2.0","id":5,"method":"tools/call",
                "params":{"name":"secondbrain_create_note","arguments":{"path":"Projects/hi.md","content":"# Hi"}}
            }),
            &mut rw_init,
        )
        .unwrap();
        assert_eq!(ok["result"]["isError"], false);

        let deny_daily_write = handle_request_with_state(
            &mut db,
            &rw_cfg,
            &json!({
                "jsonrpc":"2.0","id":8,"method":"tools/call",
                "params":{"name":"secondbrain_create_note","arguments":{"path":"Daily/nope.md","content":"# Nope"}}
            }),
            &mut rw_init,
        )
        .unwrap();
        assert_eq!(deny_daily_write["result"]["isError"], true);

        let info = handle_request_with_state(
            &mut db,
            &rw_cfg,
            &json!({"jsonrpc":"2.0","id":6,"method":"resources/read","params":{"uri":"secondbrain://vault/info"}}),
            &mut rw_init,
        )
        .unwrap();
        assert!(info["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("\"modelExecution\": false"));
    }
}
