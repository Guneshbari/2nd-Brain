//! Stage 6.12A — Shared Canonical MCP Tool Contract & Alias Resolution.
//!
//! Single source of truth for tool names, descriptions, and JSON input schemas
//! shared identically by BOTH stdio MCP (`secondbrain-mcp`) and Streamable HTTP
//! MCP (`remote_server`).

use crate::ai_runtime::AgentPrincipal;
use crate::context_engine::{self, ContextOptions};
use crate::db::Database;
use crate::knowledge_api::KnowledgeService;
use crate::knowledge_sync::{self, ChangesOptions};
use crate::projects::{self, CreateProjectInput, SessionHandoff};
use serde_json::{json, Value};
use std::path::Path;

/// Maps legacy transport-specific tool names to their canonical name.
pub fn resolve_canonical_tool_name(name: &str) -> &str {
    match name {
        "secondbrain_update_project" => "secondbrain_update_project_status",
        "secondbrain_update_task" => "secondbrain_update_task_status",
        "secondbrain_create_handoff" => "secondbrain_create_session_handoff",
        other => other,
    }
}

/// Extracts a note relative path accepting canonical `relPath` or legacy `path`.
pub fn arg_note_path(args: &Value) -> Result<&str, String> {
    args.get("relPath")
        .or_else(|| args.get("path"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing required argument \"relPath\" (or alias \"path\")".to_string())
}

/// Returns the canonical MCP `tools/list` payload shared by stdio and HTTP MCP.
pub fn canonical_tools_list() -> Value {
    let mut tools = vec![
        json!({ "name": "secondbrain_get_capabilities", "description": "Discover Knowledge API version and security guarantees.", "inputSchema": { "type": "object", "properties": {} } }),
        json!({ "name": "secondbrain_get_vault_info", "description": "Get accessible vault summary counts (notes, folders, version).", "inputSchema": { "type": "object", "properties": {} } }),
        json!({ "name": "secondbrain_list_folders", "description": "List authorized folders inside the vault.", "inputSchema": { "type": "object", "properties": { "parent": { "type": "string" } } } }),
        json!({ "name": "secondbrain_create_folder", "description": "Create a folder inside an authorized write scope.", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" } }, "required": ["relPath"] } }),
        json!({ "name": "secondbrain_list_notes", "description": "List authorized notes, optionally scoped to a folder.", "inputSchema": { "type": "object", "properties": { "folder": { "type": "string" } } } }),
        json!({ "name": "secondbrain_search_notes", "description": "Search authorized notes via FTS5.", "inputSchema": { "type": "object", "properties": { "query": { "type": "string" }, "folder": { "type": "string" }, "limit": { "type": "integer" } } } }),
        json!({ "name": "secondbrain_read_note", "description": "Read a note and return its SHA-256 hash. Accepts relPath (canonical) or path (alias).", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" }, "path": { "type": "string" } } } }),
        json!({ "name": "secondbrain_create_note", "description": "Create a note inside an authorized write folder. Accepts relPath (canonical) or path (alias).", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" }, "path": { "type": "string" }, "content": { "type": "string" } }, "required": ["content"] } }),
        json!({ "name": "secondbrain_update_note", "description": "Update a note with optional SHA-256 optimistic concurrency. Accepts relPath (canonical) or path (alias).", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" }, "path": { "type": "string" }, "content": { "type": "string" }, "expectedSha256": { "type": "string" } }, "required": ["content"] } }),
        json!({ "name": "secondbrain_append_note", "description": "Append text to an authorized note. Accepts relPath (canonical) or path (alias).", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" }, "path": { "type": "string" }, "addition": { "type": "string" }, "text": { "type": "string" }, "expectedSha256": { "type": "string" } } } }),
        json!({ "name": "secondbrain_move_note", "description": "Move a note within authorized write folders.", "inputSchema": { "type": "object", "properties": { "srcRelPath": { "type": "string" }, "dstRelPath": { "type": "string" } }, "required": ["srcRelPath", "dstRelPath"] } }),
        json!({ "name": "secondbrain_rename_note", "description": "Rename a note within authorized write folders.", "inputSchema": { "type": "object", "properties": { "srcRelPath": { "type": "string" }, "dstRelPath": { "type": "string" } }, "required": ["srcRelPath", "dstRelPath"] } }),
        json!({ "name": "secondbrain_delete_note", "description": "Move a note to Trash recovery and delete it (requires approved=true).", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" }, "path": { "type": "string" }, "approved": { "type": "boolean" } } } }),
        json!({ "name": "secondbrain_get_note_metadata", "description": "Get indexed metadata and SHA-256 for a note.", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" }, "path": { "type": "string" } } } }),
        json!({ "name": "secondbrain_list_tags", "description": "List vault tags.", "inputSchema": { "type": "object", "properties": {} } }),
        json!({ "name": "secondbrain_get_backlinks", "description": "Get notes linking to the specified note.", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" }, "path": { "type": "string" } } } }),
        json!({ "name": "secondbrain_get_graph_context", "description": "Get authorized graph nodes, edges, and backlinks for a note.", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" }, "path": { "type": "string" } } } }),
        json!({ "name": "secondbrain_get_audit_history", "description": "Retrieve scoped audit history (never contains secrets).", "inputSchema": { "type": "object", "properties": { "limit": { "type": "integer" } } } }),
        json!({ "name": "secondbrain_list_projects", "description": "List accessible projects.", "inputSchema": { "type": "object", "properties": {} } }),
        json!({ "name": "secondbrain_create_project", "description": "Create a canonical project.", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "description": { "type": "string" }, "status": { "type": "string" }, "priority": { "type": "string" }, "owner": { "type": "string" }, "goals": { "type": "array", "items": { "type": "string" } }, "repoLinks": { "type": "array", "items": { "type": "string" } }, "stack": { "type": "array", "items": { "type": "string" } } }, "required": ["name", "description"] } }),
    ];
    tools.extend([
        json!({ "name": "secondbrain_get_project", "description": "Get project details by ID or slug.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" } }, "required": ["projectId"] } }),
        json!({ "name": "secondbrain_get_project_context", "description": "Assemble bounded provenance-annotated project context.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "maxBytes": { "type": "integer" }, "maxNotes": { "type": "integer" } }, "required": ["projectId"] } }),
        json!({ "name": "secondbrain_update_project_status", "description": "Update project status with version check.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "status": { "type": "string" }, "expectedVersion": { "type": "integer" } }, "required": ["projectId", "status"] } }),
        json!({ "name": "secondbrain_archive_project", "description": "Archive a project (preserves history and Markdown snapshot).", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" } }, "required": ["projectId"] } }),
        json!({ "name": "secondbrain_list_tasks", "description": "List project tasks.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" } }, "required": ["projectId"] } }),
        json!({ "name": "secondbrain_create_task", "description": "Create a task in a project.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "title": { "type": "string" }, "priority": { "type": "string" } }, "required": ["projectId", "title"] } }),
        json!({ "name": "secondbrain_update_task_status", "description": "Update task status with version check.", "inputSchema": { "type": "object", "properties": { "taskId": { "type": "string" }, "status": { "type": "string" }, "expectedVersion": { "type": "integer" } }, "required": ["taskId", "status"] } }),
        json!({ "name": "secondbrain_list_milestones", "description": "List project milestones.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" } }, "required": ["projectId"] } }),
        json!({ "name": "secondbrain_create_milestone", "description": "Create a milestone in a project.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "title": { "type": "string" } }, "required": ["projectId", "title"] } }),
        json!({ "name": "secondbrain_record_decision", "description": "Record an architectural decision.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "title": { "type": "string" }, "decision": { "type": "string" }, "rationale": { "type": "string" } }, "required": ["projectId", "title", "decision"] } }),
        json!({ "name": "secondbrain_list_decisions", "description": "List architectural decisions for a project.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" } }, "required": ["projectId"] } }),
        json!({ "name": "secondbrain_record_progress", "description": "Append a project progress event.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "eventType": { "type": "string" }, "summary": { "type": "string" } }, "required": ["projectId", "eventType", "summary"] } }),
        json!({ "name": "secondbrain_list_project_activity", "description": "List progress events for a project.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" } }, "required": ["projectId"] } }),
        json!({ "name": "secondbrain_create_session_handoff", "description": "Record a session handoff.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "currentState": { "type": "string" }, "nextSteps": { "type": "array", "items": { "type": "string" } } }, "required": ["projectId", "currentState"] } }),
        json!({ "name": "secondbrain_get_latest_handoff", "description": "Get latest session handoff for a project.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" } }, "required": ["projectId"] } }),
        json!({ "name": "secondbrain_sync_status", "description": "Get synchronization high-watermark, unresolved conflicts, and agent contributions.", "inputSchema": { "type": "object", "properties": {} } }),
        json!({ "name": "secondbrain_sync_changes", "description": "Retrieve permission-filtered incremental changes since a monotonic cursor.", "inputSchema": { "type": "object", "properties": { "since": { "type": "string" }, "limit": { "type": "integer" }, "highWatermark": { "type": "integer" }, "projectId": { "type": "string" }, "entityType": { "type": "string" }, "operation": { "type": "string" } } } }),
        json!({ "name": "secondbrain_sync_list_conflicts", "description": "List persistent synchronization conflicts.", "inputSchema": { "type": "object", "properties": { "status": { "type": "string" }, "limit": { "type": "integer" } } } }),
        json!({ "name": "secondbrain_sync_get_conflict", "description": "Get details for a specific synchronization conflict.", "inputSchema": { "type": "object", "properties": { "conflictId": { "type": "string" } }, "required": ["conflictId"] } }),
        json!({ "name": "secondbrain_sync_resolve_conflict", "description": "Explicitly resolve or dismiss a conflict with write permission.", "inputSchema": { "type": "object", "properties": { "conflictId": { "type": "string" }, "strategy": { "type": "string" }, "expectedActualRev": { "type": "string" } }, "required": ["conflictId", "strategy"] } }),
        json!({ "name": "secondbrain_update_task_details", "description": "Edit a task's title, description, priority, or milestone assignment with optimistic concurrency.", "inputSchema": { "type": "object", "properties": { "taskId": { "type": "string" }, "title": { "type": "string" }, "description": { "type": "string" }, "priority": { "type": "string" }, "milestoneId": { "type": "string" }, "expectedVersion": { "type": "integer" } }, "required": ["taskId"] } }),
        json!({ "name": "secondbrain_delete_task", "description": "Delete a project task (requires approved=true).", "inputSchema": { "type": "object", "properties": { "taskId": { "type": "string" }, "expectedVersion": { "type": "integer" }, "approved": { "type": "boolean" } }, "required": ["taskId"] } }),
        json!({ "name": "secondbrain_update_milestone_status", "description": "Transition a milestone status (planned|in_progress|completed|cancelled).", "inputSchema": { "type": "object", "properties": { "milestoneId": { "type": "string" }, "status": { "type": "string" } }, "required": ["milestoneId", "status"] } }),
        json!({ "name": "secondbrain_supersede_decision", "description": "Supersede an active decision with a new linked decision record.", "inputSchema": { "type": "object", "properties": { "decisionId": { "type": "string" }, "title": { "type": "string" }, "decision": { "type": "string" }, "rationale": { "type": "string" } }, "required": ["decisionId", "title", "decision"] } }),
        json!({ "name": "secondbrain_list_handoffs", "description": "List session handoff history for a project (newest first).", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "limit": { "type": "integer" } }, "required": ["projectId"] } }),
    ]);
    json!({ "tools": tools })
}

/// Executes any canonical (or legacy-aliased) MCP tool against the shared
/// `KnowledgeService`, `projects`, `context_engine`, and `knowledge_sync` layer.
pub fn dispatch_canonical_tool(
    db: &mut Database,
    vault_root: &Path,
    principal: &AgentPrincipal,
    raw_name: &str,
    args: &Value,
) -> Result<Value, String> {
    let name = resolve_canonical_tool_name(raw_name);
    let req_str = |k: &str| {
        args.get(k)
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("missing required argument \"{k}\""))
    };
    let str_vec = |k: &str| -> Vec<String> {
        args.get(k)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };

    match name {
        "secondbrain_get_capabilities" => {
            let svc = KnowledgeService::new(db, vault_root);
            svc.get_capabilities(principal)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_get_vault_info" => {
            let svc = KnowledgeService::new(db, vault_root);
            svc.get_vault_info(principal)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_list_folders" => {
            let svc = KnowledgeService::new(db, vault_root);
            svc.list_folders(principal, args.get("parent").and_then(Value::as_str))
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_create_folder" => {
            let mut svc = KnowledgeService::new(db, vault_root);
            let rel = arg_note_path(args)?;
            svc.create_folder(principal, rel)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_list_notes" => {
            let svc = KnowledgeService::new(db, vault_root);
            svc.list_notes(principal, args.get("folder").and_then(Value::as_str))
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_search_notes" => {
            let svc = KnowledgeService::new(db, vault_root);
            let q = args.get("query").and_then(Value::as_str).unwrap_or("");
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .map(|n| n as usize);
            svc.search_notes(principal, q, limit)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_read_note" => {
            let svc = KnowledgeService::new(db, vault_root);
            svc.read_note(principal, arg_note_path(args)?)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_create_note" => {
            let mut svc = KnowledgeService::new(db, vault_root);
            svc.create_note(principal, arg_note_path(args)?, req_str("content")?)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_update_note" => {
            let mut svc = KnowledgeService::new(db, vault_root);
            svc.update_note(
                principal,
                arg_note_path(args)?,
                req_str("content")?,
                args.get("expectedSha256").and_then(Value::as_str),
            )
            .map(|v| json!(v))
            .map_err(|e| e.to_string())
        }
        "secondbrain_append_note" => {
            let mut svc = KnowledgeService::new(db, vault_root);
            let addition = args
                .get("addition")
                .or_else(|| args.get("text"))
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    "missing required argument \"addition\" (or alias \"text\")".to_string()
                })?;
            svc.append_note(
                principal,
                arg_note_path(args)?,
                addition,
                args.get("expectedSha256").and_then(Value::as_str),
            )
            .map(|v| json!(v))
            .map_err(|e| e.to_string())
        }
        "secondbrain_move_note" => {
            let mut svc = KnowledgeService::new(db, vault_root);
            svc.move_note(principal, req_str("srcRelPath")?, req_str("dstRelPath")?)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_rename_note" => {
            let mut svc = KnowledgeService::new(db, vault_root);
            svc.rename_note(principal, req_str("srcRelPath")?, req_str("dstRelPath")?)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_delete_note" => {
            let mut svc = KnowledgeService::new(db, vault_root);
            let approved = args
                .get("approved")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            svc.delete_note(principal, arg_note_path(args)?, approved)
                .map(|()| json!({ "ok": true }))
                .map_err(|e| e.to_string())
        }
        "secondbrain_get_note_metadata" => {
            let svc = KnowledgeService::new(db, vault_root);
            svc.get_note_metadata(principal, arg_note_path(args)?)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_list_tags" => {
            let svc = KnowledgeService::new(db, vault_root);
            svc.list_tags(principal)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_get_backlinks" => {
            let svc = KnowledgeService::new(db, vault_root);
            svc.get_backlinks(principal, arg_note_path(args)?)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_get_graph_context" => {
            let svc = KnowledgeService::new(db, vault_root);
            let rel = args
                .get("relPath")
                .or_else(|| args.get("path"))
                .and_then(Value::as_str);
            svc.get_graph_context(principal, rel)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_get_audit_history" => {
            let svc = KnowledgeService::new(db, vault_root);
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .unwrap_or(50);
            svc.get_audit_history(principal, limit)
                .map(|v| json!(v))
                .map_err(|e| e.to_string())
        }
        "secondbrain_list_projects" => projects::list_projects(db, principal).map(|v| json!(v)),
        "secondbrain_create_project" => projects::create_project(
            db,
            vault_root,
            principal,
            CreateProjectInput {
                name: req_str("name")?.to_string(),
                description: req_str("description")?.to_string(),
                status: args.get("status").and_then(Value::as_str).map(String::from),
                priority: args
                    .get("priority")
                    .and_then(Value::as_str)
                    .map(String::from),
                owner: args.get("owner").and_then(Value::as_str).map(String::from),
                goals: str_vec("goals"),
                repo_links: str_vec("repoLinks"),
                stack: str_vec("stack"),
            },
        )
        .map(|v| json!(v)),
        "secondbrain_get_project" => {
            projects::get_project(db, principal, req_str("projectId")?).map(|v| json!(v))
        }
        "secondbrain_get_project_context" => {
            let opts = ContextOptions {
                max_bytes: args
                    .get("maxBytes")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize),
                max_notes: args
                    .get("maxNotes")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize),
                ..ContextOptions::default()
            };
            context_engine::get_project_context(
                db,
                vault_root,
                principal,
                req_str("projectId")?,
                opts,
            )
            .map(|v| json!(v))
        }
        "secondbrain_update_project_status" => projects::update_project_status(
            db,
            vault_root,
            principal,
            req_str("projectId")?,
            req_str("status")?,
            args.get("expectedVersion").and_then(Value::as_i64),
        )
        .map(|v| json!(v)),
        "secondbrain_archive_project" => {
            let pid = req_str("projectId")?;
            projects::archive_project(db, vault_root, principal, pid).map(|v| json!(v))
        }
        "secondbrain_list_tasks" => {
            projects::list_project_tasks(db, principal, req_str("projectId")?).map(|v| json!(v))
        }
        "secondbrain_create_task" => {
            let pid = req_str("projectId")?;
            let title = req_str("title")?;
            let priority = args.get("priority").and_then(Value::as_str);
            projects::run_mutation_with_snapshot(db, vault_root, pid, || {
                projects::create_task(db, principal, pid, title, "", None, priority)
            })
            .map(|v| json!(v))
        }
        "secondbrain_update_task_status" => {
            let task_id = req_str("taskId")?;
            let actual_pid = projects::resolve_project_id_for_task(db, task_id)?;
            projects::run_mutation_with_snapshot(db, vault_root, &actual_pid, || {
                projects::update_task_status(
                    db,
                    principal,
                    task_id,
                    req_str("status")?,
                    args.get("expectedVersion").and_then(Value::as_i64),
                )
            })
            .map(|()| json!({ "ok": true }))
        }
        "secondbrain_list_milestones" => {
            projects::list_milestones(db, principal, req_str("projectId")?).map(|v| json!(v))
        }
        "secondbrain_create_milestone" => {
            let pid = req_str("projectId")?;
            let title = req_str("title")?;
            projects::run_mutation_with_snapshot(db, vault_root, pid, || {
                projects::create_milestone(db, principal, pid, title, None, "")
            })
            .map(|v| json!(v))
        }
        "secondbrain_record_decision" => {
            let pid = req_str("projectId")?;
            projects::run_mutation_with_snapshot(db, vault_root, pid, || {
                projects::record_decision(
                    db,
                    principal,
                    pid,
                    req_str("title")?,
                    req_str("decision")?,
                    args.get("rationale").and_then(Value::as_str).unwrap_or(""),
                    "",
                    "",
                )
            })
            .map(|v| json!(v))
        }
        "secondbrain_list_decisions" => {
            projects::list_decisions(db, principal, req_str("projectId")?).map(|v| json!(v))
        }
        "secondbrain_record_progress" => {
            let pid = req_str("projectId")?;
            projects::run_mutation_with_snapshot(db, vault_root, pid, || {
                projects::record_progress(
                    db,
                    principal,
                    pid,
                    req_str("eventType")?,
                    req_str("summary")?,
                    args.get("detail").and_then(Value::as_str),
                )
            })
            .map(|v| json!(v))
        }
        "secondbrain_list_project_activity" => {
            projects::list_project_activity(db, principal, req_str("projectId")?, 50)
                .map(|v| json!(v))
        }
        "secondbrain_create_session_handoff" => {
            let pid = req_str("projectId")?;
            let handoff = SessionHandoff {
                id: String::new(),
                project_id: pid.to_string(),
                completed_work: str_vec("completedWork"),
                current_state: req_str("currentState")?.to_string(),
                changed_files: str_vec("changedFiles"),
                tests: args
                    .get("tests")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                unresolved_issues: str_vec("unresolvedIssues"),
                next_steps: str_vec("nextSteps"),
                actor: principal.actor_label(),
                session_id: principal.session_id.clone(),
                ts_ms: 0,
            };
            projects::run_mutation_with_snapshot(db, vault_root, pid, || {
                projects::create_session_handoff(db, principal, pid, handoff)
            })
            .map(|v| json!(v))
        }
        "secondbrain_get_latest_handoff" => {
            projects::get_latest_handoff(db, principal, req_str("projectId")?).map(|v| json!(v))
        }
        "secondbrain_sync_status" => {
            knowledge_sync::get_sync_status(db, principal).map(|v| json!(v))
        }
        "secondbrain_sync_changes" => {
            let opts = ChangesOptions {
                limit: args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize),
                high_watermark: args.get("highWatermark").and_then(Value::as_i64),
                project_id: args
                    .get("projectId")
                    .and_then(Value::as_str)
                    .map(String::from),
                entity_type: args
                    .get("entityType")
                    .and_then(Value::as_str)
                    .map(String::from),
                operation: args
                    .get("operation")
                    .and_then(Value::as_str)
                    .map(String::from),
            };
            knowledge_sync::get_changes_since(
                db,
                principal,
                args.get("since").and_then(Value::as_str),
                opts,
            )
            .map(|v| json!(v))
        }
        "secondbrain_sync_list_conflicts" => knowledge_sync::list_conflicts(
            db,
            principal,
            args.get("status").and_then(Value::as_str),
            args.get("limit")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .unwrap_or(50),
        )
        .map(|v| json!(v)),
        "secondbrain_sync_get_conflict" => {
            knowledge_sync::get_conflict(db, principal, req_str("conflictId")?).map(|v| json!(v))
        }
        "secondbrain_sync_resolve_conflict" => knowledge_sync::resolve_conflict(
            db,
            principal,
            req_str("conflictId")?,
            req_str("strategy")?,
            args.get("expectedActualRev").and_then(Value::as_str),
        )
        .map(|v| json!(v)),
        "secondbrain_update_task_details" => {
            let task_id = req_str("taskId")?;
            let actual_pid = projects::resolve_project_id_for_task(db, task_id)?;
            let input = projects::UpdateTaskInput {
                title: args.get("title").and_then(Value::as_str).map(String::from),
                description: args
                    .get("description")
                    .and_then(Value::as_str)
                    .map(String::from),
                priority: args
                    .get("priority")
                    .and_then(Value::as_str)
                    .map(String::from),
                milestone_id: args
                    .get("milestoneId")
                    .map(|v| v.as_str().map(String::from)),
                expected_version: args.get("expectedVersion").and_then(Value::as_i64),
            };
            projects::run_mutation_with_snapshot(db, vault_root, &actual_pid, || {
                projects::update_task(db, principal, task_id, input)
            })
            .map(|v| json!(v))
        }
        "secondbrain_delete_task" => {
            let task_id = req_str("taskId")?;
            let approved = args
                .get("approved")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let actual_pid = projects::resolve_project_id_for_task(db, task_id)?;
            projects::run_mutation_with_snapshot(db, vault_root, &actual_pid, || {
                projects::delete_task(
                    db,
                    principal,
                    task_id,
                    args.get("expectedVersion").and_then(Value::as_i64),
                    approved,
                )
            })
            .map(|()| json!({ "ok": true }))
        }
        "secondbrain_update_milestone_status" => {
            let ms_id = req_str("milestoneId")?;
            let status = req_str("status")?;
            let actual_pid = projects::resolve_project_id_for_milestone(db, ms_id)?;
            projects::run_mutation_with_snapshot(db, vault_root, &actual_pid, || {
                projects::update_milestone_status(db, principal, ms_id, status)
            })
            .map(|v| json!(v))
        }
        "secondbrain_supersede_decision" => {
            let old_id = req_str("decisionId")?;
            let actual_pid = projects::resolve_project_id_for_decision(db, old_id)?;
            projects::run_mutation_with_snapshot(db, vault_root, &actual_pid, || {
                projects::supersede_decision(
                    db,
                    principal,
                    old_id,
                    req_str("title")?,
                    req_str("decision")?,
                    args.get("rationale").and_then(Value::as_str).unwrap_or(""),
                    args.get("alternatives")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                    args.get("consequences")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                )
            })
            .map(|v| json!(v))
        }
        "secondbrain_list_handoffs" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .unwrap_or(50);
            projects::list_session_handoffs(db, principal, req_str("projectId")?, limit)
                .map(|v| json!(v))
        }
        other => Err(format!("unknown tool \"{other}\"")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn canonical_tool_list_has_unique_names_and_valid_aliases() {
        let list = canonical_tools_list();
        let tools = list["tools"].as_array().expect("tools must be an array");
        assert_eq!(tools.len(), 45);
        let mut names = BTreeSet::new();
        for t in tools {
            let name = t["name"].as_str().unwrap();
            assert!(names.insert(name.to_string()), "duplicate tool: {name}");
            assert!(t["inputSchema"].is_object());
        }
        assert_eq!(
            resolve_canonical_tool_name("secondbrain_update_project"),
            "secondbrain_update_project_status"
        );
        assert_eq!(
            resolve_canonical_tool_name("secondbrain_update_task"),
            "secondbrain_update_task_status"
        );
        assert_eq!(
            resolve_canonical_tool_name("secondbrain_create_handoff"),
            "secondbrain_create_session_handoff"
        );
        assert!(names.contains("secondbrain_get_project_context"));
        let ctx_tool = tools
            .iter()
            .find(|t| t["name"] == "secondbrain_get_project_context")
            .unwrap();
        assert!(ctx_tool["inputSchema"]["properties"]["maxBytes"].is_object());
        assert!(ctx_tool["inputSchema"]["properties"]["maxNotes"].is_object());
    }
}
