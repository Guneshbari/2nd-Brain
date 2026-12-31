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
use desktop_lib::projects;
use desktop_lib::workspace_core::validate_rel_folder;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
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
        "tools/list" => Ok(desktop_lib::mcp_contract::canonical_tools_list()),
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
            match desktop_lib::mcp_contract::dispatch_canonical_tool(
                db,
                &cfg.vault_root,
                &cfg.principal,
                name,
                args,
            ) {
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
        assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 40);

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
