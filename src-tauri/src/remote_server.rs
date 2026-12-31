//! Stage 6.8 — Versioned REST/OpenAPI Server + Authenticated MCP Streamable HTTP Server.
//!
//! Zero new external crate dependencies: built directly on `tokio::net::TcpListener`.
//! Security invariants:
//! - Disabled by default; started explicitly from desktop IPC or programmatic callers.
//! - Plain HTTP only; remote deployments MUST sit behind a TLS-terminating reverse proxy.
//! - Bearer authentication runs BEFORE any protected route or MCP message is processed.
//! - Every REST and MCP operation delegates directly to `KnowledgeService`, `projects`,
//!   and `context_engine` with the authenticated `AgentPrincipal`.
//! - Zero embedded LLM execution and zero arbitrary filesystem access.

use crate::ai_runtime::AgentPrincipal;
use crate::context_engine::{self, ContextOptions};
use crate::db::Database;
use crate::knowledge_api::{KnowledgeError, KnowledgeService};
use crate::projects::{self, CreateProjectInput, SessionHandoff};
use crate::remote_auth::{
    authenticate_bearer, RateLimiter, RemoteAccessConfig, DEFAULT_MAX_CONNECTIONS,
};
use crate::workspace_core::{log_audit, now_ms};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Semaphore};
use uuid::Uuid;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Streamable HTTP MCP transport revision (introduced in 2025-03-26).
const MCP_PROTOCOL_VERSION: &str = "2025-03-26";
const SUPPORTED_MCP_VERSIONS: &[&str] = &["2025-03-26"];
const MCP_SESSION_TTL_MS: i64 = 60 * 60 * 1_000; // 1 hour
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
struct McpSession {
    credential_id: String,
    expires_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteServerStatus {
    pub running: bool,
    pub bind_addr: String,
    pub port: u16,
    pub endpoint_url: String,
    pub rest_base_url: String,
    pub openapi_url: String,
    pub mcp_url: String,
    pub loopback_only: bool,
    pub tls_enabled: bool,
    pub active_connections: usize,
    pub active_mcp_sessions: usize,
    pub last_error: Option<String>,
}

struct ServerShared {
    vault_root: PathBuf,
    config: RemoteAccessConfig,
    rate_limiter: RateLimiter,
    active_connections: AtomicUsize,
    mcp_sessions: Mutex<HashMap<String, McpSession>>,
    /// Serializes SQLite operations per vault across concurrent HTTP tasks.
    db_lock: Mutex<()>,
}

#[derive(Default)]
pub struct RemoteServerState(pub Mutex<Option<RemoteServerHandle>>);

pub struct RemoteServerHandle {
    pub addr: SocketAddr,
    pub config: RemoteAccessConfig,
    shutdown_tx: watch::Sender<bool>,
    shared: Arc<ServerShared>,
}

impl RemoteServerHandle {
    pub fn status(&self) -> RemoteServerStatus {
        let base = format!("http://{}:{}", self.addr.ip(), self.addr.port());
        let now = now_ms();
        let sessions = self
            .shared
            .mcp_sessions
            .lock()
            .map(|mut s| {
                s.retain(|_, v| v.expires_ms > now);
                s.len()
            })
            .unwrap_or(0);
        RemoteServerStatus {
            running: true,
            bind_addr: self.addr.ip().to_string(),
            port: self.addr.port(),
            endpoint_url: base.clone(),
            rest_base_url: format!("{base}/api/v1"),
            openapi_url: format!("{base}/api/v1/openapi.json"),
            mcp_url: format!("{base}/mcp"),
            loopback_only: self.addr.ip().is_loopback(),
            tls_enabled: false,
            active_connections: self.shared.active_connections.load(Ordering::Relaxed),
            active_mcp_sessions: sessions,
            last_error: None,
        }
    }

    pub fn stop(&self) {
        let _ = self.shutdown_tx.send(true);
    }
}

/// Starts the remote interoperability server bound to `config.bind_addr:config.port`.
pub async fn start_server(
    vault_root: PathBuf,
    config: RemoteAccessConfig,
) -> Result<RemoteServerHandle, String> {
    config.validate()?;
    let bind_target = format!("{}:{}", config.bind_addr, config.port);
    let listener = TcpListener::bind(&bind_target)
        .await
        .map_err(|e| format!("failed to bind {bind_target}: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let shared = Arc::new(ServerShared {
        vault_root,
        config: config.clone(),
        rate_limiter: RateLimiter::new(),
        active_connections: AtomicUsize::new(0),
        mcp_sessions: Mutex::new(HashMap::new()),
        db_lock: Mutex::new(()),
    });
    let sem = Arc::new(Semaphore::new(DEFAULT_MAX_CONNECTIONS));

    let shared_loop = Arc::clone(&shared);
    let mut rx = shutdown_rx.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = rx.changed() => {
                    if *rx.borrow() {
                        break;
                    }
                }
                accept_res = listener.accept() => {
                    let Ok((stream, peer)) = accept_res else {
                        continue;
                    };
                    let Ok(permit) = Arc::clone(&sem).try_acquire_owned() else {
                        drop(stream);
                        continue;
                    };
                    let st = Arc::clone(&shared_loop);
                    tokio::spawn(async move {
                        st.active_connections.fetch_add(1, Ordering::Relaxed);
                        let _ = handle_connection(stream, peer, Arc::clone(&st)).await;
                        st.active_connections.fetch_sub(1, Ordering::Relaxed);
                        drop(permit);
                    });
                }
            }
        }
    });

    Ok(RemoteServerHandle {
        addr,
        config,
        shutdown_tx,
        shared,
    })
}

struct HttpRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct HttpResponse {
    status: u16,
    reason: &'static str,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpResponse {
    fn json(status: u16, reason: &'static str, value: Value) -> Self {
        let body = serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec());
        Self {
            status,
            reason,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body,
        }
    }

    fn empty(status: u16, reason: &'static str) -> Self {
        Self {
            status,
            reason,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    fn with_header(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.headers.push((k.into(), v.into()));
        self
    }

    fn error(status: u16, reason: &'static str, code: &str, message: &str) -> Self {
        Self::json(
            status,
            reason,
            json!({ "error": { "code": code, "message": message } }),
        )
    }
}

fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(h), Some(l)) = (
                    (bytes[i + 1] as char).to_digit(16),
                    (bytes[i + 2] as char).to_digit(16),
                ) {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_query(qs: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode(k), percent_decode(v));
    }
    map
}

async fn read_http_request(
    stream: &mut TcpStream,
    max_body_bytes: usize,
) -> Result<HttpRequest, HttpResponse> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        if buf.len() > 32 * 1024 {
            return Err(HttpResponse::error(
                431,
                "Request Header Fields Too Large",
                "headers_too_large",
                "HTTP headers exceed 32 KiB limit",
            ));
        }
        let n = match tokio::time::timeout(REQUEST_TIMEOUT, stream.read(&mut tmp)).await {
            Ok(Ok(0)) => {
                return Err(HttpResponse::error(
                    400,
                    "Bad Request",
                    "empty_request",
                    "connection closed before request",
                ))
            }
            Ok(Ok(n)) => n,
            _ => {
                return Err(HttpResponse::error(
                    408,
                    "Request Timeout",
                    "timeout",
                    "timed out reading request",
                ))
            }
        };
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
    };

    let head = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() != 3 {
        return Err(HttpResponse::error(
            400,
            "Bad Request",
            "bad_request_line",
            "malformed HTTP request line",
        ));
    }
    let (method, target, version) = (parts[0], parts[1], parts[2]);
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(HttpResponse::error(
            505,
            "HTTP Version Not Supported",
            "unsupported_http_version",
            "only HTTP/1.0 and HTTP/1.1 are supported",
        ));
    }

    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            return Err(HttpResponse::error(
                400,
                "Bad Request",
                "malformed_header",
                "malformed HTTP header line",
            ));
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim().to_string();
        if key.is_empty() {
            return Err(HttpResponse::error(
                400,
                "Bad Request",
                "malformed_header",
                "empty HTTP header name",
            ));
        }
        // Reject duplicate security-sensitive / framing headers to prevent request smuggling.
        if matches!(
            key.as_str(),
            "content-length"
                | "transfer-encoding"
                | "authorization"
                | "host"
                | "origin"
                | "mcp-session-id"
                | "mcp-protocol-version"
        ) && headers.contains_key(&key)
        {
            return Err(HttpResponse::error(
                400,
                "Bad Request",
                "duplicate_header",
                &format!("duplicate header \"{key}\" is not allowed"),
            ));
        }
        headers.insert(key, val);
    }

    if headers.contains_key("transfer-encoding") {
        return Err(HttpResponse::error(
            501,
            "Not Implemented",
            "unsupported_transfer_encoding",
            "Transfer-Encoding is not supported; send a fixed Content-Length",
        ));
    }

    let content_len = match headers.get("content-length") {
        None => 0usize,
        Some(raw) => {
            if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
                return Err(HttpResponse::error(
                    400,
                    "Bad Request",
                    "invalid_content_length",
                    "Content-Length must be a non-negative base-10 integer",
                ));
            }
            raw.parse::<usize>().map_err(|_| {
                HttpResponse::error(
                    400,
                    "Bad Request",
                    "invalid_content_length",
                    "Content-Length overflow",
                )
            })?
        }
    };
    if content_len > max_body_bytes {
        return Err(HttpResponse::error(
            413,
            "Payload Too Large",
            "payload_too_large",
            "request body exceeds configured maxBodyBytes limit",
        ));
    }

    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_len {
        let n = match tokio::time::timeout(REQUEST_TIMEOUT, stream.read(&mut tmp)).await {
            Ok(Ok(n)) if n > 0 => n,
            _ => {
                return Err(HttpResponse::error(
                    408,
                    "Request Timeout",
                    "timeout",
                    "timed out reading request body",
                ))
            }
        };
        body.extend_from_slice(&tmp[..n]);
        if body.len() > max_body_bytes {
            return Err(HttpResponse::error(
                413,
                "Payload Too Large",
                "payload_too_large",
                "request body exceeds configured maxBodyBytes limit",
            ));
        }
    }
    body.truncate(content_len);

    let (raw_path, qs) = target.split_once('?').unwrap_or((target, ""));
    Ok(HttpRequest {
        method: method.to_ascii_uppercase(),
        path: percent_decode(raw_path),
        query: parse_query(qs),
        headers,
        body,
    })
}

async fn write_http_response(stream: &mut TcpStream, resp: &HttpResponse) {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n",
        resp.status,
        resp.reason,
        resp.body.len()
    );
    for (k, v) in &resp.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(&resp.body).await;
    let _ = stream.flush().await;
    let _ = stream.shutdown().await;
}

fn check_origin(origin: Option<&str>, allowed: &[String]) -> bool {
    let Some(orig) = origin else {
        return true; // Non-browser clients omit Origin.
    };
    if allowed.is_empty() {
        return false;
    }
    allowed
        .iter()
        .any(|a| a == "*" || a.eq_ignore_ascii_case(orig))
}

fn apply_cors(mut resp: HttpResponse, origin: Option<&str>, allowed: &[String]) -> HttpResponse {
    if let Some(orig) = origin {
        if check_origin(Some(orig), allowed) {
            resp = resp
                .with_header("Access-Control-Allow-Origin", orig)
                .with_header("Vary", "Origin");
        }
    }
    resp
}

async fn handle_connection(
    mut stream: TcpStream,
    peer: SocketAddr,
    shared: Arc<ServerShared>,
) -> Result<(), ()> {
    let req = match read_http_request(&mut stream, shared.config.max_body_bytes).await {
        Ok(r) => r,
        Err(resp) => {
            write_http_response(&mut stream, &resp).await;
            return Ok(());
        }
    };

    let origin = req.headers.get("origin").map(String::as_str);
    if !check_origin(origin, &shared.config.allowed_origins) {
        let resp = HttpResponse::error(
            403,
            "Forbidden",
            "origin_denied",
            "Origin header is not in configured allowedOrigins",
        );
        write_http_response(&mut stream, &resp).await;
        return Ok(());
    }

    if req.method == "OPTIONS" {
        let mut resp = HttpResponse::empty(204, "No Content")
            .with_header(
                "Access-Control-Allow-Methods",
                "GET, POST, PUT, DELETE, OPTIONS",
            )
            .with_header(
                "Access-Control-Allow-Headers",
                "Authorization, Content-Type, Mcp-Session-Id, MCP-Protocol-Version",
            );
        resp = apply_cors(resp, origin, &shared.config.allowed_origins);
        write_http_response(&mut stream, &resp).await;
        return Ok(());
    }

    // Minimal unauthenticated liveness & OpenAPI discovery endpoints.
    if req.method == "GET" && req.path == "/api/v1/health" {
        let resp = apply_cors(
            HttpResponse::json(
                200,
                "OK",
                json!({
                    "status": "ok",
                    "version": SERVER_VERSION,
                    "tls": false,
                    "modelExecution": false
                }),
            ),
            origin,
            &shared.config.allowed_origins,
        );
        write_http_response(&mut stream, &resp).await;
        return Ok(());
    }
    if req.method == "GET" && req.path == "/api/v1/openapi.json" {
        let spec = openapi_spec(&shared.config.base_url());
        let resp = apply_cors(
            HttpResponse::json(200, "OK", spec),
            origin,
            &shared.config.allowed_origins,
        );
        write_http_response(&mut stream, &resp).await;
        return Ok(());
    }

    // Extract Bearer token before accessing the database for protected endpoints.
    let Some(token) = req
        .headers
        .get("authorization")
        .and_then(|v| {
            v.strip_prefix("Bearer ")
                .or_else(|| v.strip_prefix("bearer "))
        })
        .map(str::trim)
        .filter(|t| !t.is_empty())
    else {
        let resp = apply_cors(
            HttpResponse::error(
                401,
                "Unauthorized",
                "missing_token",
                "Authorization: Bearer <token> required",
            )
            .with_header("WWW-Authenticate", "Bearer realm=\"2nd-brain\""),
            origin,
            &shared.config.allowed_origins,
        );
        write_http_response(&mut stream, &resp).await;
        return Ok(());
    };

    let transport = if req.path == "/mcp" {
        "mcp-http"
    } else {
        "rest"
    };

    // Perform DB-backed auth, rate-limiting, and dispatch strictly synchronously (no `.await` under `db_lock`).
    let resp = {
        let _guard = shared.db_lock.lock().unwrap_or_else(|e| e.into_inner());
        match Database::open_vault(&shared.vault_root) {
            Err(e) => HttpResponse::error(500, "Internal Server Error", "vault_open_failed", &e),
            Ok(mut db) => match authenticate_bearer(&db, token, transport) {
                Err(_) => HttpResponse::error(
                    401,
                    "Unauthorized",
                    "unauthorized",
                    "invalid, expired, or revoked credential",
                )
                .with_header("WWW-Authenticate", "Bearer realm=\"2nd-brain\""),
                Ok((principal, cred)) => {
                    let rl_key = format!("{}:{}", cred.id, peer.ip());
                    if !shared.rate_limiter.allow(
                        &rl_key,
                        shared.config.max_requests_per_min,
                        now_ms(),
                    ) {
                        let _ = log_audit(
                            &db,
                            &principal.actor_label(),
                            "remote_auth",
                            "rate_limited",
                            None,
                            "deny",
                            "rate_limited",
                            Some(&format!("credentialId={} transport={transport}", cred.id)),
                        );
                        HttpResponse::error(
                            429,
                            "Too Many Requests",
                            "rate_limited",
                            "rate limit exceeded for credential",
                        )
                    } else if req.path == "/mcp" {
                        handle_mcp_http(&mut db, &shared, &principal, &cred.id, &req)
                    } else if req.path.starts_with("/api/v1/") {
                        handle_rest(&mut db, &shared, &principal, &req)
                    } else {
                        HttpResponse::error(404, "Not Found", "not_found", "unknown endpoint")
                    }
                }
            },
        }
    };

    let resp = apply_cors(resp, origin, &shared.config.allowed_origins);
    write_http_response(&mut stream, &resp).await;
    Ok(())
}

fn knowledge_err_response(err: KnowledgeError) -> HttpResponse {
    match err {
        KnowledgeError::PermissionDenied(m) => {
            HttpResponse::error(403, "Forbidden", "permission_denied", &m)
        }
        KnowledgeError::ApprovalRequired(m) => {
            HttpResponse::error(403, "Forbidden", "approval_required", &m)
        }
        KnowledgeError::Conflict {
            rel_path,
            expected_sha256,
            actual_sha256,
        } => HttpResponse::error(
            409,
            "Conflict",
            "conflict",
            &format!("conflict on \"{rel_path}\": expected sha256 {expected_sha256}, found {actual_sha256}"),
        ),
        KnowledgeError::NotFound(m) => HttpResponse::error(404, "Not Found", "not_found", &m),
        KnowledgeError::AlreadyExists(m) => {
            HttpResponse::error(409, "Conflict", "already_exists", &m)
        }
        KnowledgeError::InvalidPath(m) => {
            HttpResponse::error(400, "Bad Request", "invalid_path", &m)
        }
        KnowledgeError::InvalidInput(m) => {
            HttpResponse::error(400, "Bad Request", "invalid_input", &m)
        }
        KnowledgeError::Database(m) | KnowledgeError::Io(m) => {
            HttpResponse::error(500, "Internal Server Error", "internal_error", &m)
        }
    }
}

fn parse_body_json(req: &HttpRequest) -> Result<Value, HttpResponse> {
    serde_json::from_slice::<Value>(&req.body).map_err(|e| {
        HttpResponse::error(
            400,
            "Bad Request",
            "invalid_json",
            &format!("invalid JSON body: {e}"),
        )
    })
}

fn str_field<'a>(v: &'a Value, key: &str) -> Result<&'a str, HttpResponse> {
    v.get(key).and_then(|x| x.as_str()).ok_or_else(|| {
        HttpResponse::error(
            400,
            "Bad Request",
            "missing_field",
            &format!("missing required string field \"{key}\""),
        )
    })
}

fn map_svc_err(e: String) -> HttpResponse {
    let lower = e.to_ascii_lowercase();
    if lower.contains("permission denied") || lower.contains("outside authorized") {
        HttpResponse::error(403, "Forbidden", "permission_denied", &e)
    } else if lower.contains("conflict") {
        HttpResponse::error(409, "Conflict", "conflict", &e)
    } else if lower.contains("not found") {
        HttpResponse::error(404, "Not Found", "not_found", &e)
    } else {
        HttpResponse::error(400, "Bad Request", "invalid_request", &e)
    }
}

fn handle_rest(
    db: &mut Database,
    shared: &ServerShared,
    principal: &AgentPrincipal,
    req: &HttpRequest,
) -> HttpResponse {
    let rest = req.path.trim_start_matches("/api/v1");
    let method = req.method.as_str();

    // Workspace context & metadata
    if method == "GET" && rest == "/workspace/context" {
        return match context_engine::get_workspace_context(db, principal) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => map_svc_err(e),
        };
    }
    if method == "GET" && rest == "/folders" {
        let parent = req.query.get("parent").map(String::as_str);
        let svc = KnowledgeService::new(db, &shared.vault_root);
        return match svc.list_folders(principal, parent) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => knowledge_err_response(e),
        };
    }
    if method == "GET" && rest == "/tags" {
        let svc = KnowledgeService::new(db, &shared.vault_root);
        return match svc.list_tags(principal) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => knowledge_err_response(e),
        };
    }
    if method == "GET" && rest == "/audit" {
        let limit = req
            .query
            .get("limit")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(50)
            .clamp(1, 200);
        let svc = KnowledgeService::new(db, &shared.vault_root);
        return match svc.get_audit_history(principal, limit) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => knowledge_err_response(e),
        };
    }

    // Stage 6.9: Universal Synchronization endpoints
    if method == "GET" && rest == "/sync/status" {
        return match crate::knowledge_sync::get_sync_status(db, principal) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => map_svc_err(e),
        };
    }
    if method == "GET" && rest == "/sync/changes" {
        let cursor = req.query.get("since").map(String::as_str);
        let opts = crate::knowledge_sync::ChangesOptions {
            limit: req.query.get("limit").and_then(|s| s.parse().ok()),
            high_watermark: req.query.get("highWatermark").and_then(|s| s.parse().ok()),
            project_id: req.query.get("projectId").cloned(),
            entity_type: req.query.get("entityType").cloned(),
            operation: req.query.get("operation").cloned(),
        };
        return match crate::knowledge_sync::get_changes_since(db, principal, cursor, opts) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => map_svc_err(e),
        };
    }
    if method == "GET" && rest == "/sync/conflicts" {
        let status = req.query.get("status").map(String::as_str);
        let limit = req
            .query
            .get("limit")
            .and_then(|s| s.parse().ok())
            .unwrap_or(50);
        return match crate::knowledge_sync::list_conflicts(db, principal, status, limit) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => map_svc_err(e),
        };
    }
    if let Some(tail) = rest.strip_prefix("/sync/conflicts/") {
        let segs: Vec<&str> = tail.split('/').collect();
        let cid = segs[0];
        if segs.len() == 1 && method == "GET" {
            return match crate::knowledge_sync::get_conflict(db, principal, cid) {
                Ok(v) => HttpResponse::json(200, "OK", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "resolve" && method == "POST" {
            let body = match parse_body_json(req) {
                Ok(v) => v,
                Err(r) => return r,
            };
            let strategy = match str_field(&body, "strategy") {
                Ok(s) => s,
                Err(r) => return r,
            };
            let exp_rev = body.get("expectedActualRev").and_then(|x| x.as_str());
            return match crate::knowledge_sync::resolve_conflict(
                db, principal, cid, strategy, exp_rev,
            ) {
                Ok(v) => HttpResponse::json(200, "OK", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
    }

    // Notes
    if method == "GET" && rest == "/notes" {
        let folder = req.query.get("folder").map(String::as_str);
        let svc = KnowledgeService::new(db, &shared.vault_root);
        return match svc.list_notes(principal, folder) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => knowledge_err_response(e),
        };
    }
    if method == "GET" && rest == "/notes/search" {
        let q = req.query.get("q").map(String::as_str).unwrap_or("");
        let limit = req
            .query
            .get("limit")
            .and_then(|s| s.parse::<usize>().ok())
            .map(|n| n.clamp(1, 100));
        let svc = KnowledgeService::new(db, &shared.vault_root);
        return match svc.search_notes(principal, q, limit) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => knowledge_err_response(e),
        };
    }
    if method == "GET" && rest == "/notes/read" {
        let Some(rel_path) = req.query.get("path") else {
            return HttpResponse::error(
                400,
                "Bad Request",
                "missing_path",
                "query param 'path' is required",
            );
        };
        let svc = KnowledgeService::new(db, &shared.vault_root);
        return match svc.read_note(principal, rel_path) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => knowledge_err_response(e),
        };
    }
    if method == "POST" && rest == "/notes" {
        let body = match parse_body_json(req) {
            Ok(v) => v,
            Err(r) => return r,
        };
        let rel_path = match str_field(&body, "relPath") {
            Ok(s) => s,
            Err(r) => return r,
        };
        let content = match str_field(&body, "content") {
            Ok(s) => s,
            Err(r) => return r,
        };
        let mut svc = KnowledgeService::new(db, &shared.vault_root);
        return match svc.create_note(principal, rel_path, content) {
            Ok(v) => HttpResponse::json(201, "Created", json!(v)),
            Err(e) => knowledge_err_response(e),
        };
    }
    if method == "PUT" && rest == "/notes" {
        let body = match parse_body_json(req) {
            Ok(v) => v,
            Err(r) => return r,
        };
        let rel_path = match str_field(&body, "relPath") {
            Ok(s) => s,
            Err(r) => return r,
        };
        let content = match str_field(&body, "content") {
            Ok(s) => s,
            Err(r) => return r,
        };
        let expected_sha = body.get("expectedSha256").and_then(|x| x.as_str());
        let mut svc = KnowledgeService::new(db, &shared.vault_root);
        return match svc.update_note(principal, rel_path, content, expected_sha) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => knowledge_err_response(e),
        };
    }
    if method == "POST" && rest == "/notes/append" {
        let body = match parse_body_json(req) {
            Ok(v) => v,
            Err(r) => return r,
        };
        let rel_path = match str_field(&body, "relPath") {
            Ok(s) => s,
            Err(r) => return r,
        };
        let addition = match str_field(&body, "addition") {
            Ok(s) => s,
            Err(r) => return r,
        };
        let expected_sha = body.get("expectedSha256").and_then(|x| x.as_str());
        let mut svc = KnowledgeService::new(db, &shared.vault_root);
        return match svc.append_note(principal, rel_path, addition, expected_sha) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => knowledge_err_response(e),
        };
    }

    // Projects
    if method == "GET" && rest == "/projects" {
        return match projects::list_projects(db, principal) {
            Ok(v) => HttpResponse::json(200, "OK", json!(v)),
            Err(e) => map_svc_err(e),
        };
    }
    if method == "POST" && rest == "/projects" {
        let input: CreateProjectInput = match serde_json::from_slice(&req.body) {
            Ok(i) => i,
            Err(e) => {
                return HttpResponse::error(400, "Bad Request", "invalid_json", &e.to_string())
            }
        };
        return match projects::create_project(db, &shared.vault_root, principal, input) {
            Ok(v) => HttpResponse::json(201, "Created", json!(v)),
            Err(e) => map_svc_err(e),
        };
    }
    if let Some(tail) = rest.strip_prefix("/projects/") {
        let segs: Vec<&str> = tail.split('/').collect();
        let pid = segs[0];
        if segs.len() == 1 && method == "GET" {
            return match projects::get_project(db, principal, pid) {
                Ok(v) => HttpResponse::json(200, "OK", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "context" && method == "GET" {
            return match context_engine::get_project_context(
                db,
                &shared.vault_root,
                principal,
                pid,
                ContextOptions::default(),
            ) {
                Ok(v) => HttpResponse::json(200, "OK", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "status" && method == "PUT" {
            let body = match parse_body_json(req) {
                Ok(v) => v,
                Err(r) => return r,
            };
            let status = match str_field(&body, "status") {
                Ok(s) => s,
                Err(r) => return r,
            };
            let expected = body.get("expectedVersion").and_then(|x| x.as_i64());
            return match projects::update_project_status(
                db,
                &shared.vault_root,
                principal,
                pid,
                status,
                expected,
            ) {
                Ok(v) => HttpResponse::json(200, "OK", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "tasks" && method == "GET" {
            return match projects::list_project_tasks(db, principal, pid) {
                Ok(v) => HttpResponse::json(200, "OK", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "tasks" && method == "POST" {
            let body = match parse_body_json(req) {
                Ok(v) => v,
                Err(r) => return r,
            };
            let title = match str_field(&body, "title") {
                Ok(s) => s,
                Err(r) => return r,
            };
            let desc = body
                .get("description")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let milestone_id = body.get("milestoneId").and_then(|x| x.as_str());
            let priority = body.get("priority").and_then(|x| x.as_str());
            return match projects::run_mutation_with_snapshot(db, &shared.vault_root, pid, || {
                projects::create_task(db, principal, pid, title, desc, milestone_id, priority)
            }) {
                Ok(v) => HttpResponse::json(201, "Created", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 4 && segs[1] == "tasks" && segs[3] == "status" && method == "PUT" {
            let task_id = segs[2];
            let body = match parse_body_json(req) {
                Ok(v) => v,
                Err(r) => return r,
            };
            let status = match str_field(&body, "status") {
                Ok(s) => s,
                Err(r) => return r,
            };
            let expected = body.get("expectedVersion").and_then(|x| x.as_i64());
            let actual_pid = match projects::resolve_project_id_for_task(db, task_id) {
                Ok(id) => id,
                Err(e) => return map_svc_err(e),
            };
            if actual_pid != pid {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "project_mismatch",
                    "task does not belong to specified project",
                );
            }
            return match projects::run_mutation_with_snapshot(
                db,
                &shared.vault_root,
                &actual_pid,
                || projects::update_task_status(db, principal, task_id, status, expected),
            ) {
                Ok(()) => HttpResponse::json(200, "OK", json!({ "ok": true })),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "milestones" && method == "GET" {
            return match projects::list_milestones(db, principal, pid) {
                Ok(v) => HttpResponse::json(200, "OK", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "milestones" && method == "POST" {
            let body = match parse_body_json(req) {
                Ok(v) => v,
                Err(r) => return r,
            };
            let title = match str_field(&body, "title") {
                Ok(s) => s,
                Err(r) => return r,
            };
            let target_date = body.get("targetDate").and_then(|x| x.as_str());
            let criteria = body
                .get("completionCriteria")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            return match projects::run_mutation_with_snapshot(db, &shared.vault_root, pid, || {
                projects::create_milestone(db, principal, pid, title, target_date, criteria)
            }) {
                Ok(v) => HttpResponse::json(201, "Created", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "decisions" && method == "GET" {
            return match projects::list_decisions(db, principal, pid) {
                Ok(v) => HttpResponse::json(200, "OK", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "decisions" && method == "POST" {
            let body = match parse_body_json(req) {
                Ok(v) => v,
                Err(r) => return r,
            };
            let title = match str_field(&body, "title") {
                Ok(s) => s,
                Err(r) => return r,
            };
            let decision = match str_field(&body, "decision") {
                Ok(s) => s,
                Err(r) => return r,
            };
            let rationale = body.get("rationale").and_then(|x| x.as_str()).unwrap_or("");
            let alternatives = body
                .get("alternatives")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let consequences = body
                .get("consequences")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            return match projects::run_mutation_with_snapshot(db, &shared.vault_root, pid, || {
                projects::record_decision(
                    db,
                    principal,
                    pid,
                    title,
                    decision,
                    rationale,
                    alternatives,
                    consequences,
                )
            }) {
                Ok(v) => HttpResponse::json(201, "Created", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "activity" && method == "GET" {
            let limit = req
                .query
                .get("limit")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(50)
                .clamp(1, 200);
            return match projects::list_project_activity(db, principal, pid, limit) {
                Ok(v) => HttpResponse::json(200, "OK", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "progress" && method == "POST" {
            let body = match parse_body_json(req) {
                Ok(v) => v,
                Err(r) => return r,
            };
            let event_type = match str_field(&body, "eventType") {
                Ok(s) => s,
                Err(r) => return r,
            };
            let summary = match str_field(&body, "summary") {
                Ok(s) => s,
                Err(r) => return r,
            };
            let detail = body.get("detail").and_then(|x| x.as_str());
            return match projects::run_mutation_with_snapshot(db, &shared.vault_root, pid, || {
                projects::record_progress(db, principal, pid, event_type, summary, detail)
            }) {
                Ok(v) => HttpResponse::json(201, "Created", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "handoff" && method == "GET" {
            return match projects::get_latest_handoff(db, principal, pid) {
                Ok(v) => HttpResponse::json(200, "OK", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
        if segs.len() == 2 && segs[1] == "handoff" && method == "POST" {
            let handoff: SessionHandoff = match serde_json::from_slice(&req.body) {
                Ok(h) => h,
                Err(e) => {
                    return HttpResponse::error(400, "Bad Request", "invalid_json", &e.to_string())
                }
            };
            return match projects::run_mutation_with_snapshot(db, &shared.vault_root, pid, || {
                projects::create_session_handoff(db, principal, pid, handoff)
            }) {
                Ok(v) => HttpResponse::json(201, "Created", json!(v)),
                Err(e) => map_svc_err(e),
            };
        }
    }

    HttpResponse::error(404, "Not Found", "not_found", "unknown REST endpoint")
}

fn validate_mcp_session(
    shared: &ServerShared,
    credential_id: &str,
    req: &HttpRequest,
    remove: bool,
) -> Result<(), HttpResponse> {
    let Some(sid) = req.headers.get("mcp-session-id") else {
        return Err(HttpResponse::error(
            400,
            "Bad Request",
            "missing_session_id",
            "Mcp-Session-Id header is required for established MCP sessions",
        ));
    };
    let now = now_ms();
    let mut map = shared.mcp_sessions.lock().map_err(|_| {
        HttpResponse::error(
            500,
            "Internal Server Error",
            "lock_error",
            "session lock error",
        )
    })?;
    map.retain(|_, s| s.expires_ms > now);
    let Some(sess) = map.get_mut(sid) else {
        return Err(HttpResponse::error(
            404,
            "Not Found",
            "session_not_found",
            "MCP session not found, expired, or terminated",
        ));
    };
    if sess.credential_id != credential_id {
        return Err(HttpResponse::error(
            403,
            "Forbidden",
            "session_forbidden",
            "MCP session does not belong to the authenticated credential",
        ));
    }
    if remove {
        map.remove(sid);
    } else {
        sess.expires_ms = now + MCP_SESSION_TTL_MS;
    }
    Ok(())
}

fn handle_mcp_http(
    db: &mut Database,
    shared: &ServerShared,
    principal: &AgentPrincipal,
    credential_id: &str,
    req: &HttpRequest,
) -> HttpResponse {
    if let Some(proto) = req.headers.get("mcp-protocol-version") {
        if !SUPPORTED_MCP_VERSIONS.contains(&proto.as_str()) {
            return HttpResponse::error(
                400,
                "Bad Request",
                "unsupported_protocol_version",
                &format!(
                    "unsupported MCP-Protocol-Version \"{proto}\"; supported: {}",
                    SUPPORTED_MCP_VERSIONS.join(", ")
                ),
            );
        }
    }

    if req.method == "DELETE" {
        return match validate_mcp_session(shared, credential_id, req, true) {
            Ok(()) => HttpResponse::empty(204, "No Content"),
            Err(resp) => resp,
        };
    }
    if req.method == "GET" {
        return HttpResponse::error(
            405,
            "Method Not Allowed",
            "sse_not_enabled",
            "Use HTTP POST for Streamable HTTP JSON-RPC requests",
        );
    }
    if req.method != "POST" {
        return HttpResponse::error(
            405,
            "Method Not Allowed",
            "method_not_allowed",
            "Only POST and DELETE are supported on /mcp",
        );
    }

    let msg: Value = match serde_json::from_slice(&req.body) {
        Ok(v) => v,
        Err(e) => {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                }),
            )
        }
    };
    if msg.get("jsonrpc").and_then(|v| v.as_str()) != Some("2.0") {
        return HttpResponse::json(
            400,
            "Bad Request",
            json!({
                "jsonrpc": "2.0",
                "id": msg.get("id").cloned().unwrap_or(Value::Null),
                "error": { "code": -32600, "message": "Invalid Request: expected jsonrpc 2.0" }
            }),
        );
    }
    let Some(method) = msg.get("method").and_then(|v| v.as_str()) else {
        return HttpResponse::json(
            400,
            "Bad Request",
            json!({
                "jsonrpc": "2.0",
                "id": msg.get("id").cloned().unwrap_or(Value::Null),
                "error": { "code": -32600, "message": "Invalid Request: missing method" }
            }),
        );
    };

    if method != "initialize" {
        if let Err(resp) = validate_mcp_session(shared, credential_id, req, false) {
            return resp;
        }
    }

    let id = msg.get("id").cloned();
    // Notifications have no id -> 202 Accepted with empty body.
    if id.is_none() || method.starts_with("notifications/") {
        return HttpResponse::empty(202, "Accepted");
    }
    let id = id.unwrap();

    if method == "initialize" {
        let sid = format!("mcp_{}", Uuid::new_v4().simple());
        if let Ok(mut s) = shared.mcp_sessions.lock() {
            s.insert(
                sid.clone(),
                McpSession {
                    credential_id: credential_id.to_string(),
                    expires_ms: now_ms() + MCP_SESSION_TTL_MS,
                },
            );
        }
        return HttpResponse::json(
            200,
            "OK",
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": MCP_PROTOCOL_VERSION,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "listChanged": false },
                        "prompts": { "listChanged": false }
                    },
                    "serverInfo": {
                        "name": "2nd-brain",
                        "version": SERVER_VERSION
                    }
                }
            }),
        )
        .with_header("Mcp-Session-Id", sid)
        .with_header("MCP-Protocol-Version", MCP_PROTOCOL_VERSION);
    }
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

    let result = match method {
        "ping" => Ok(json!({})),
        "tools/list" => Ok(mcp_tools_list()),
        "resources/list" => Ok(json!({
            "resources": [
                {
                    "uri": "secondbrain://workspace/context",
                    "name": "Workspace Context",
                    "mimeType": "application/json"
                }
            ]
        })),
        "resources/read" => {
            let uri = params.get("uri").and_then(|v| v.as_str()).unwrap_or("");
            if uri == "secondbrain://workspace/context" {
                context_engine::get_workspace_context(db, principal).map(|ctx| {
                    json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": serde_json::to_string(&ctx).unwrap_or_else(|_| "{}".into())
                        }]
                    })
                })
            } else {
                Err(format!("unknown resource URI: {uri}"))
            }
        }
        "prompts/list" => Ok(json!({
            "prompts": [{
                "name": "project_briefing",
                "description": "Fetch canonical project context and prepare a status summary."
            }]
        })),
        "prompts/get" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if name == "project_briefing" {
                Ok(json!({
                    "description": "Project briefing prompt",
                    "messages": [{
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": "Use secondbrain_get_project_context to inspect objectives, blockers, decisions, and latest handoff."
                        }
                    }]
                }))
            } else {
                Err(format!("unknown prompt: {name}"))
            }
        }
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match mcp_call_tool(db, shared, principal, name, &args) {
                Ok(val) => Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": serde_json::to_string(&val).unwrap_or_else(|_| "{}".into())
                    }],
                    "isError": false
                })),
                Err(err_msg) => Ok(json!({
                    "content": [{ "type": "text", "text": err_msg }],
                    "isError": true
                })),
            }
        }
        _ => {
            return HttpResponse::json(
                200,
                "OK",
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": format!("Method not found: {method}") }
                }),
            )
        }
    };

    match result {
        Ok(res) => HttpResponse::json(
            200,
            "OK",
            json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        ),
        Err(msg) => HttpResponse::json(
            200,
            "OK",
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": msg } }),
        ),
    }
}

fn mcp_tools_list() -> Value {
    json!({
        "tools": [
            { "name": "secondbrain_get_capabilities", "description": "Discover Knowledge API version and security guarantees.", "inputSchema": { "type": "object", "properties": {} } },
            { "name": "secondbrain_search_notes", "description": "Search authorized notes via FTS5.", "inputSchema": { "type": "object", "properties": { "query": { "type": "string" }, "folder": { "type": "string" }, "limit": { "type": "integer" } } } },
            { "name": "secondbrain_read_note", "description": "Read a note and return its SHA-256 hash.", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" } }, "required": ["relPath"] } },
            { "name": "secondbrain_create_note", "description": "Create a note inside an authorized write folder.", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" }, "content": { "type": "string" } }, "required": ["relPath", "content"] } },
            { "name": "secondbrain_update_note", "description": "Update a note with SHA-256 optimistic concurrency.", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" }, "content": { "type": "string" }, "expectedSha256": { "type": "string" } }, "required": ["relPath", "content"] } },
            { "name": "secondbrain_append_note", "description": "Append text to an authorized note.", "inputSchema": { "type": "object", "properties": { "relPath": { "type": "string" }, "addition": { "type": "string" }, "expectedSha256": { "type": "string" } }, "required": ["relPath", "addition"] } },
            { "name": "secondbrain_list_projects", "description": "List accessible projects.", "inputSchema": { "type": "object", "properties": {} } },
            { "name": "secondbrain_get_project", "description": "Get project details by ID or slug.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" } }, "required": ["projectId"] } },
            { "name": "secondbrain_get_project_context", "description": "Assemble bounded provenance-annotated project context.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" } }, "required": ["projectId"] } },
            { "name": "secondbrain_update_project_status", "description": "Update project status with version check.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "status": { "type": "string" }, "expectedVersion": { "type": "integer" } }, "required": ["projectId", "status"] } },
            { "name": "secondbrain_list_tasks", "description": "List project tasks.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" } }, "required": ["projectId"] } },
            { "name": "secondbrain_update_task_status", "description": "Update task status with version check.", "inputSchema": { "type": "object", "properties": { "taskId": { "type": "string" }, "status": { "type": "string" }, "expectedVersion": { "type": "integer" } }, "required": ["taskId", "status"] } },
            { "name": "secondbrain_record_decision", "description": "Record an architectural decision.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "title": { "type": "string" }, "decision": { "type": "string" }, "rationale": { "type": "string" } }, "required": ["projectId", "title", "decision"] } },
            { "name": "secondbrain_record_progress", "description": "Append a project progress event.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "eventType": { "type": "string" }, "summary": { "type": "string" } }, "required": ["projectId", "eventType", "summary"] } },
            { "name": "secondbrain_create_session_handoff", "description": "Record a session handoff.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" }, "currentState": { "type": "string" }, "nextSteps": { "type": "array", "items": { "type": "string" } } }, "required": ["projectId", "currentState"] } },
            { "name": "secondbrain_get_latest_handoff", "description": "Get latest session handoff for a project.", "inputSchema": { "type": "object", "properties": { "projectId": { "type": "string" } }, "required": ["projectId"] } },
            { "name": "secondbrain_sync_status", "description": "Get synchronization high-watermark, unresolved conflicts, and agent contributions.", "inputSchema": { "type": "object", "properties": {} } },
            { "name": "secondbrain_sync_changes", "description": "Retrieve permission-filtered incremental changes since a monotonic cursor.", "inputSchema": { "type": "object", "properties": { "since": { "type": "string" }, "limit": { "type": "integer" }, "highWatermark": { "type": "integer" }, "projectId": { "type": "string" }, "entityType": { "type": "string" }, "operation": { "type": "string" } } } },
            { "name": "secondbrain_sync_list_conflicts", "description": "List persistent synchronization conflicts.", "inputSchema": { "type": "object", "properties": { "status": { "type": "string" }, "limit": { "type": "integer" } } } },
            { "name": "secondbrain_sync_get_conflict", "description": "Get details for a specific synchronization conflict.", "inputSchema": { "type": "object", "properties": { "conflictId": { "type": "string" } }, "required": ["conflictId"] } },
            { "name": "secondbrain_sync_resolve_conflict", "description": "Explicitly resolve or dismiss a conflict with write permission.", "inputSchema": { "type": "object", "properties": { "conflictId": { "type": "string" }, "strategy": { "type": "string" }, "expectedActualRev": { "type": "string" } }, "required": ["conflictId", "strategy"] } }
        ]
    })
}

fn mcp_call_tool(
    db: &mut Database,
    shared: &ServerShared,
    principal: &AgentPrincipal,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    let req_str = |k: &str| {
        args.get(k)
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("missing required argument \"{k}\""))
    };
    match name {
        "secondbrain_get_capabilities" => {
            let svc = KnowledgeService::new(db, &shared.vault_root);
            Ok(json!(svc.get_capabilities(principal)))
        }
        "secondbrain_search_notes" => {
            let svc = KnowledgeService::new(db, &shared.vault_root);
            let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);
            svc.search_notes(principal, q, limit)
                .map(|v| json!(v))
                .map_err(|e| format!("{e:?}"))
        }
        "secondbrain_read_note" => {
            let svc = KnowledgeService::new(db, &shared.vault_root);
            let rel = req_str("relPath").or_else(|_| req_str("path"))?;
            svc.read_note(principal, rel)
                .map(|v| json!(v))
                .map_err(|e| format!("{e:?}"))
        }
        "secondbrain_create_note" => {
            let mut svc = KnowledgeService::new(db, &shared.vault_root);
            let rel = req_str("relPath").or_else(|_| req_str("path"))?;
            svc.create_note(principal, rel, req_str("content")?)
                .map(|v| json!(v))
                .map_err(|e| format!("{e:?}"))
        }
        "secondbrain_update_note" => {
            let mut svc = KnowledgeService::new(db, &shared.vault_root);
            let rel = req_str("relPath").or_else(|_| req_str("path"))?;
            svc.update_note(
                principal,
                rel,
                req_str("content")?,
                args.get("expectedSha256").and_then(|v| v.as_str()),
            )
            .map(|v| json!(v))
            .map_err(|e| format!("{e:?}"))
        }
        "secondbrain_append_note" => {
            let mut svc = KnowledgeService::new(db, &shared.vault_root);
            let rel = req_str("relPath").or_else(|_| req_str("path"))?;
            svc.append_note(
                principal,
                rel,
                req_str("addition")?,
                args.get("expectedSha256").and_then(|v| v.as_str()),
            )
            .map(|v| json!(v))
            .map_err(|e| format!("{e:?}"))
        }
        "secondbrain_list_projects" => projects::list_projects(db, principal).map(|v| json!(v)),
        "secondbrain_get_project" => {
            projects::get_project(db, principal, req_str("projectId")?).map(|v| json!(v))
        }
        "secondbrain_get_project_context" => context_engine::get_project_context(
            db,
            &shared.vault_root,
            principal,
            req_str("projectId")?,
            ContextOptions::default(),
        )
        .map(|v| json!(v)),
        "secondbrain_update_project_status" => projects::update_project_status(
            db,
            &shared.vault_root,
            principal,
            req_str("projectId")?,
            req_str("status")?,
            args.get("expectedVersion").and_then(|v| v.as_i64()),
        )
        .map(|v| json!(v)),
        "secondbrain_list_tasks" => {
            projects::list_project_tasks(db, principal, req_str("projectId")?).map(|v| json!(v))
        }
        "secondbrain_update_task_status" => {
            let task_id = req_str("taskId")?;
            let actual_pid = projects::resolve_project_id_for_task(db, task_id)?;
            projects::run_mutation_with_snapshot(db, &shared.vault_root, &actual_pid, || {
                projects::update_task_status(
                    db,
                    principal,
                    task_id,
                    req_str("status")?,
                    args.get("expectedVersion").and_then(|v| v.as_i64()),
                )
            })
            .map(|()| json!({ "ok": true }))
        }
        "secondbrain_record_decision" => {
            let pid = req_str("projectId")?;
            projects::run_mutation_with_snapshot(db, &shared.vault_root, pid, || {
                projects::record_decision(
                    db,
                    principal,
                    pid,
                    req_str("title")?,
                    req_str("decision")?,
                    args.get("rationale").and_then(|v| v.as_str()).unwrap_or(""),
                    args.get("alternatives")
                        .and_then(|v| v.as_str())
                        .unwrap_or(""),
                    args.get("consequences")
                        .and_then(|v| v.as_str())
                        .unwrap_or(""),
                )
            })
            .map(|v| json!(v))
        }
        "secondbrain_record_progress" => {
            let pid = req_str("projectId")?;
            projects::run_mutation_with_snapshot(db, &shared.vault_root, pid, || {
                projects::record_progress(
                    db,
                    principal,
                    pid,
                    req_str("eventType")?,
                    req_str("summary")?,
                    args.get("detail").and_then(|v| v.as_str()),
                )
            })
            .map(|v| json!(v))
        }
        "secondbrain_create_session_handoff" => {
            let pid = req_str("projectId")?;
            let next_steps = args
                .get("nextSteps")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let handoff = SessionHandoff {
                id: String::new(),
                project_id: pid.to_string(),
                completed_work: Vec::new(),
                current_state: req_str("currentState")?.to_string(),
                changed_files: Vec::new(),
                tests: String::new(),
                unresolved_issues: Vec::new(),
                next_steps,
                actor: String::new(),
                session_id: String::new(),
                ts_ms: 0,
            };
            projects::run_mutation_with_snapshot(db, &shared.vault_root, pid, || {
                projects::create_session_handoff(db, principal, pid, handoff)
            })
            .map(|v| json!(v))
        }
        "secondbrain_get_latest_handoff" => {
            projects::get_latest_handoff(db, principal, req_str("projectId")?).map(|v| json!(v))
        }
        "secondbrain_sync_status" => {
            crate::knowledge_sync::get_sync_status(db, principal).map(|v| json!(v))
        }
        "secondbrain_sync_changes" => {
            let opts = crate::knowledge_sync::ChangesOptions {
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
            crate::knowledge_sync::get_changes_since(
                db,
                principal,
                args.get("since").and_then(|v| v.as_str()),
                opts,
            )
            .map(|v| json!(v))
        }
        "secondbrain_sync_list_conflicts" => crate::knowledge_sync::list_conflicts(
            db,
            principal,
            args.get("status").and_then(|v| v.as_str()),
            args.get("limit")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize)
                .unwrap_or(50),
        )
        .map(|v| json!(v)),
        "secondbrain_sync_get_conflict" => {
            crate::knowledge_sync::get_conflict(db, principal, req_str("conflictId")?)
                .map(|v| json!(v))
        }
        "secondbrain_sync_resolve_conflict" => crate::knowledge_sync::resolve_conflict(
            db,
            principal,
            req_str("conflictId")?,
            req_str("strategy")?,
            args.get("expectedActualRev").and_then(|v| v.as_str()),
        )
        .map(|v| json!(v)),
        other => Err(format!("unknown tool: {other}")),
    }
}

/// Generates the OpenAPI 3.1.0 specification for `/api/v1`.
pub fn openapi_spec(server_url: &str) -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "2nd Brain Knowledge API",
            "version": SERVER_VERSION,
            "description": "Local-first, scoped knowledge interoperability API. 2nd Brain owns knowledge; external agents own reasoning and execution."
        },
        "servers": [{ "url": format!("{server_url}/api/v1") }],
        "components": {
            "securitySchemes": {
                "bearerAuth": {
                    "type": "http",
                    "scheme": "bearer",
                    "description": "Scoped agent credential secret (sb_...)."
                }
            }
        },
        "security": [{ "bearerAuth": [] }],
        "paths": {
            "/health": { "get": { "security": [], "summary": "Liveness check" } },
            "/openapi.json": { "get": { "security": [], "summary": "OpenAPI 3.1 specification" } },
            "/workspace/context": { "get": { "summary": "Workspace summary and backend-derived task aggregates" } },
            "/folders": { "get": { "summary": "List authorized folders" } },
            "/tags": { "get": { "summary": "List vault tags" } },
            "/audit": { "get": { "summary": "Scoped audit history (never contains secrets)" } },
            "/notes": {
                "get": { "summary": "List authorized notes" },
                "post": { "summary": "Create a note inside an authorized write folder" },
                "put": { "summary": "Update a note with optional expectedSha256 concurrency check" }
            },
            "/notes/search": { "get": { "summary": "FTS5 search across authorized notes" } },
            "/notes/read": { "get": { "summary": "Read a note with content and SHA-256 hash" } },
            "/notes/append": { "post": { "summary": "Append text to an authorized note" } },
            "/projects": {
                "get": { "summary": "List accessible projects" },
                "post": { "summary": "Create a canonical project" }
            },
            "/projects/{id}": { "get": { "summary": "Get project details" } },
            "/projects/{id}/context": { "get": { "summary": "Get bounded provenance-annotated project context" } },
            "/projects/{id}/status": { "put": { "summary": "Update project status with expectedVersion" } },
            "/projects/{id}/tasks": {
                "get": { "summary": "List project tasks" },
                "post": { "summary": "Create project task" }
            },
            "/projects/{id}/tasks/{taskId}/status": { "put": { "summary": "Update task status with expectedVersion" } },
            "/projects/{id}/milestones": {
                "get": { "summary": "List milestones" },
                "post": { "summary": "Create milestone" }
            },
            "/projects/{id}/decisions": {
                "get": { "summary": "List decisions" },
                "post": { "summary": "Record decision" }
            },
            "/projects/{id}/activity": { "get": { "summary": "List project progress events" } },
            "/projects/{id}/progress": { "post": { "summary": "Record progress event" } },
            "/projects/{id}/handoff": {
                "get": { "summary": "Get latest session handoff" },
                "post": { "summary": "Create session handoff" }
            },
            "/sync/status": { "get": { "summary": "Get synchronization status, high-watermark, and agent contributions" } },
            "/sync/changes": { "get": { "summary": "Get permission-filtered incremental changes since cursor" } },
            "/sync/conflicts": { "get": { "summary": "List persistent synchronization conflicts" } },
            "/sync/conflicts/{conflictId}": { "get": { "summary": "Get conflict details" } },
            "/sync/conflicts/{conflictId}/resolve": { "post": { "summary": "Resolve or dismiss a conflict with explicit strategy" } }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote_auth::{create_credential, revoke_credential, CreateCredentialInput};
    use tempfile::TempDir;

    async fn send_raw(
        addr: SocketAddr,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (u16, String, String) {
        let mut s = TcpStream::connect(addr).await.unwrap();
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n");
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ));
        let _ = s.write_all(req.as_bytes()).await;
        let mut resp = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            match s.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => resp.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset && !resp.is_empty() => {
                    break
                }
                Err(e) => panic!("unexpected read error: {e}"),
            }
        }
        let text = String::from_utf8_lossy(&resp).to_string();
        let (head, body_out) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let status = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|c| c.parse::<u16>().ok())
            .unwrap_or(0);
        (status, head.to_string(), body_out.to_string())
    }

    #[tokio::test]
    async fn rest_openapi_and_mcp_http_end_to_end_security_and_interop() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();

        let rw = create_credential(
            &db,
            CreateCredentialInput {
                agent_id: "rw-agent".into(),
                display_name: "RW Agent".into(),
                read_folders: vec!["Projects".into()],
                write_folders: vec!["Projects".into()],
                expires_in_days: Some(7),
            },
        )
        .unwrap();
        let ro = create_credential(
            &db,
            CreateCredentialInput {
                agent_id: "ro-agent".into(),
                display_name: "RO Agent".into(),
                read_folders: vec!["Projects".into()],
                write_folders: vec![],
                expires_in_days: Some(7),
            },
        )
        .unwrap();
        drop(db);

        let free_port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let cfg = RemoteAccessConfig {
            enabled: true,
            bind_addr: "127.0.0.1".into(),
            port: free_port,
            allow_network_exposure: false,
            allowed_origins: vec!["http://localhost:5173".into()],
            max_requests_per_min: 100,
            max_body_bytes: 64 * 1024,
            updated_ms: 0,
        };
        let handle = start_server(tmp.path().to_path_buf(), cfg).await.unwrap();
        let addr = handle.addr;

        // 1. Health & OpenAPI are reachable unauthenticated.
        let (st, _, body) = send_raw(addr, "GET", "/api/v1/health", &[], "").await;
        assert_eq!(st, 200);
        assert!(body.contains("\"modelExecution\":false"));

        let (st, _, spec) = send_raw(addr, "GET", "/api/v1/openapi.json", &[], "").await;
        assert_eq!(st, 200);
        assert!(spec.contains("\"openapi\":\"3.1.0\""));

        // 2. Protected route rejects missing/invalid tokens.
        let (st, _, _) = send_raw(addr, "GET", "/api/v1/projects", &[], "").await;
        assert_eq!(st, 401);
        let (st, _, _) = send_raw(
            addr,
            "GET",
            "/api/v1/projects",
            &[("Authorization", "Bearer sb_invalid_token_value_1234567890")],
            "",
        )
        .await;
        assert_eq!(st, 401);

        // 3. Disallowed browser Origin rejected.
        let (st, _, _) = send_raw(
            addr,
            "GET",
            "/api/v1/health",
            &[("Origin", "https://evil.example")],
            "",
        )
        .await;
        assert_eq!(st, 403);

        // 4. RW credential creates note via REST.
        let auth_rw = format!("Bearer {}", rw.secret);
        let (st, _, body) = send_raw(
            addr,
            "POST",
            "/api/v1/notes",
            &[
                ("Authorization", &auth_rw),
                ("Content-Type", "application/json"),
            ],
            r##"{"relPath":"Projects/hello.md","content":"# Hello Remote"}"##,
        )
        .await;
        assert_eq!(st, 201, "body: {body}");

        // 5. Cross-folder write denied (Daily is outside Projects scope).
        let (st, _, _) = send_raw(
            addr,
            "POST",
            "/api/v1/notes",
            &[
                ("Authorization", &auth_rw),
                ("Content-Type", "application/json"),
            ],
            r#"{"relPath":"Daily/nope.md","content":"blocked"}"#,
        )
        .await;
        assert_eq!(st, 403);

        // 6. RO credential initializes Streamable HTTP MCP (2025-03-26) and gets a credential-bound session ID.
        let auth_ro = format!("Bearer {}", ro.secret);
        let (st, head, init_body) = send_raw(
            addr,
            "POST",
            "/mcp",
            &[
                ("Authorization", &auth_ro),
                ("Content-Type", "application/json"),
            ],
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
        )
        .await;
        assert_eq!(st, 200, "body: {init_body}");
        assert!(init_body.contains("\"protocolVersion\":\"2025-03-26\""));
        let session_id = head
            .lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case("mcp-session-id")
                    .then(|| v.trim().to_string())
            })
            .expect("missing Mcp-Session-Id header");

        // Unsupported MCP-Protocol-Version header is rejected.
        let (st, _, _) = send_raw(
            addr,
            "POST",
            "/mcp",
            &[
                ("Authorization", &auth_ro),
                ("Content-Type", "application/json"),
                ("Mcp-Session-Id", &session_id),
                ("MCP-Protocol-Version", "1999-01-01"),
            ],
            r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#,
        )
        .await;
        assert_eq!(st, 400);

        // Missing Mcp-Session-Id on non-initialize call is rejected.
        let (st, _, _) = send_raw(
            addr,
            "POST",
            "/mcp",
            &[
                ("Authorization", &auth_ro),
                ("Content-Type", "application/json"),
            ],
            r#"{"jsonrpc":"2.0","id":10,"method":"ping"}"#,
        )
        .await;
        assert_eq!(st, 400);

        // Cross-credential session use & deletion are denied with 403.
        let (st, _, _) = send_raw(
            addr,
            "POST",
            "/mcp",
            &[
                ("Authorization", &auth_rw),
                ("Content-Type", "application/json"),
                ("Mcp-Session-Id", &session_id),
            ],
            r#"{"jsonrpc":"2.0","id":11,"method":"ping"}"#,
        )
        .await;
        assert_eq!(st, 403);
        let (st, _, _) = send_raw(
            addr,
            "DELETE",
            "/mcp",
            &[("Authorization", &auth_rw), ("Mcp-Session-Id", &session_id)],
            "",
        )
        .await;
        assert_eq!(st, 403);

        let (st, _, read_body) = send_raw(
            addr,
            "POST",
            "/mcp",
            &[
                ("Authorization", &auth_ro),
                ("Content-Type", "application/json"),
                ("Mcp-Session-Id", &session_id),
                ("MCP-Protocol-Version", "2025-03-26"),
            ],
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"secondbrain_read_note","arguments":{"relPath":"Projects/hello.md"}}}"#,
        )
        .await;
        assert_eq!(st, 200);
        assert!(read_body.contains("Hello Remote"), "body: {read_body}");

        let (st, _, write_body) = send_raw(
            addr,
            "POST",
            "/mcp",
            &[
                ("Authorization", &auth_ro),
                ("Content-Type", "application/json"),
                ("Mcp-Session-Id", &session_id),
            ],
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"secondbrain_create_note","arguments":{"relPath":"Projects/ro.md","content":"no"}}}"#,
        )
        .await;
        assert_eq!(st, 200);
        assert!(
            write_body.contains("\"isError\":true"),
            "body: {write_body}"
        );

        // Owning credential DELETE terminates session; subsequent calls return 404.
        let (st, _, _) = send_raw(
            addr,
            "DELETE",
            "/mcp",
            &[("Authorization", &auth_ro), ("Mcp-Session-Id", &session_id)],
            "",
        )
        .await;
        assert_eq!(st, 204);
        let (st, _, _) = send_raw(
            addr,
            "POST",
            "/mcp",
            &[
                ("Authorization", &auth_ro),
                ("Content-Type", "application/json"),
                ("Mcp-Session-Id", &session_id),
            ],
            r#"{"jsonrpc":"2.0","id":12,"method":"ping"}"#,
        )
        .await;
        assert_eq!(st, 404);

        // 7. Strict HTTP framing / smuggling guards.
        let (st, _, _) = send_raw(
            addr,
            "GET",
            "/api/v1/health",
            &[("Transfer-Encoding", "chunked")],
            "",
        )
        .await;
        assert_eq!(st, 501);

        let mut dup_cl = TcpStream::connect(addr).await.unwrap();
        dup_cl
            .write_all(b"GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nContent-Length: 5\r\n\r\n")
            .await
            .unwrap();
        let mut raw_buf = Vec::new();
        dup_cl.read_to_end(&mut raw_buf).await.unwrap();
        assert!(String::from_utf8_lossy(&raw_buf).starts_with("HTTP/1.1 400 "));

        let mut bad_cl = TcpStream::connect(addr).await.unwrap();
        bad_cl
            .write_all(
                b"GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: abc\r\n\r\n",
            )
            .await
            .unwrap();
        raw_buf.clear();
        bad_cl.read_to_end(&mut raw_buf).await.unwrap();
        assert!(String::from_utf8_lossy(&raw_buf).starts_with("HTTP/1.1 400 "));

        let mut bad_ver = TcpStream::connect(addr).await.unwrap();
        bad_ver
            .write_all(b"GET /api/v1/health HTTP/2.0\r\nHost: 127.0.0.1\r\n\r\n")
            .await
            .unwrap();
        raw_buf.clear();
        bad_ver.read_to_end(&mut raw_buf).await.unwrap();
        assert!(String::from_utf8_lossy(&raw_buf).starts_with("HTTP/1.1 505 "));

        // 8. Revoking RO immediately blocks access.
        let db = Database::open_vault(tmp.path()).unwrap();
        revoke_credential(&db, &ro.metadata.id).unwrap();
        drop(db);
        let (st, _, _) = send_raw(
            addr,
            "GET",
            "/api/v1/notes/read?path=Projects/hello.md",
            &[("Authorization", &auth_ro)],
            "",
        )
        .await;
        assert_eq!(st, 401);

        // 8. Oversized payload rejected with 413.
        let big = "a".repeat(70 * 1024);
        let (st, _, _) = send_raw(
            addr,
            "POST",
            "/api/v1/notes",
            &[
                ("Authorization", &auth_rw),
                ("Content-Type", "application/json"),
            ],
            &big,
        )
        .await;
        assert_eq!(st, 413);

        handle.stop();
    }

    #[tokio::test]
    async fn concurrent_multi_agent_sync_and_conflict_integrity() {
        use std::collections::BTreeSet;

        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();
        let alpha = create_credential(
            &db,
            CreateCredentialInput {
                agent_id: "agent-alpha".into(),
                display_name: "Alpha".into(),
                read_folders: vec!["Shared".into(), "Private".into()],
                write_folders: vec!["Shared".into(), "Private".into()],
                expires_in_days: Some(7),
            },
        )
        .unwrap();
        let beta = create_credential(
            &db,
            CreateCredentialInput {
                agent_id: "agent-beta".into(),
                display_name: "Beta".into(),
                read_folders: vec!["Shared".into()],
                write_folders: vec!["Shared".into()],
                expires_in_days: Some(7),
            },
        )
        .unwrap();
        drop(db);

        let free_port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let cfg = RemoteAccessConfig {
            enabled: true,
            bind_addr: "127.0.0.1".into(),
            port: free_port,
            allowed_origins: vec![],
            allow_network_exposure: false,
            max_requests_per_min: 1_000,
            max_body_bytes: 128 * 1024,
            updated_ms: now_ms(),
        };
        let handle = start_server(tmp.path().to_path_buf(), cfg).await.unwrap();
        let addr = handle.addr;
        let auth_a = format!("Bearer {}", alpha.secret);
        let auth_b = format!("Bearer {}", beta.secret);

        // Concurrent REST writes (Alpha) + MCP Streamable HTTP writes (Beta) + Private write (Alpha).
        let mut tasks = Vec::new();
        for i in 0..6 {
            let auth = auth_a.clone();
            tasks.push(tokio::spawn(async move {
                let body = serde_json::to_string(&json!({
                    "relPath": format!("Shared/alpha-{i}.md"),
                    "content": format!("# Alpha {i}")
                }))
                .unwrap();
                let (st, _, _) = send_raw(
                    addr,
                    "POST",
                    "/api/v1/notes",
                    &[
                        ("Authorization", &auth),
                        ("Content-Type", "application/json"),
                    ],
                    &body,
                )
                .await;
                assert_eq!(st, 201, "alpha REST create {i} failed");
            }));
        }
        // Beta writes through MCP Streamable HTTP.
        let (st, h, _) = send_raw(
            addr,
            "POST",
            "/mcp",
            &[
                ("Authorization", &auth_b),
                ("Content-Type", "application/json"),
            ],
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}).to_string(),
        )
        .await;
        assert_eq!(st, 200);
        let beta_sid = h
            .lines()
            .find_map(|l| {
                l.strip_prefix("Mcp-Session-Id: ")
                    .or_else(|| l.strip_prefix("mcp-session-id: "))
            })
            .unwrap()
            .trim()
            .to_string();

        for i in 0..6 {
            let auth = auth_b.clone();
            let sid = beta_sid.clone();
            tasks.push(tokio::spawn(async move {
                let body = json!({
                    "jsonrpc": "2.0",
                    "id": i + 10,
                    "method": "tools/call",
                    "params": {
                        "name": "secondbrain_create_note",
                        "arguments": {
                            "path": format!("Shared/beta-{i}.md"),
                            "content": format!("# Beta {i}")
                        }
                    }
                })
                .to_string();
                let (st, _, resp) = send_raw(
                    addr,
                    "POST",
                    "/mcp",
                    &[
                        ("Authorization", &auth),
                        ("Content-Type", "application/json"),
                        ("Mcp-Session-Id", &sid),
                        ("MCP-Protocol-Version", "2025-03-26"),
                    ],
                    &body,
                )
                .await;
                assert_eq!(st, 200, "beta MCP create {i} failed: {resp}");
                let v: Value = serde_json::from_str(&resp).unwrap();
                assert!(v.get("error").is_none(), "beta MCP error: {v}");
                assert_ne!(
                    v["result"]["isError"].as_bool(),
                    Some(true),
                    "beta MCP tool error: {v}"
                );
            }));
        }
        // Alpha writes a Private note that Beta MUST NOT see in sync/changes.
        let (st, _, _) = send_raw(
            addr,
            "POST",
            "/api/v1/notes",
            &[
                ("Authorization", &auth_a),
                ("Content-Type", "application/json"),
            ],
            &json!({"relPath": "Private/secret.md", "content": "# Secret"}).to_string(),
        )
        .await;
        assert_eq!(st, 201);

        for t in tasks {
            t.await.unwrap();
        }

        // Paginate /api/v1/sync/changes with small limit=3 for both Alpha and Beta.
        async fn collect_changes(addr: SocketAddr, auth: &str) -> (Vec<Value>, Vec<i64>) {
            let mut cursor: Option<String> = None;
            let mut all = Vec::new();
            let mut seqs = Vec::new();
            for _ in 0..20 {
                let path = match &cursor {
                    None => "/api/v1/sync/changes?limit=3".to_string(),
                    Some(c) => format!("/api/v1/sync/changes?since={c}&limit=3"),
                };
                let (st, _, body) =
                    send_raw(addr, "GET", &path, &[("Authorization", auth)], "").await;
                assert_eq!(st, 200, "sync/changes failed: {body}");
                let v: Value = serde_json::from_str(&body).unwrap();
                let changes = v["changes"].as_array().unwrap();
                for ch in changes {
                    seqs.push(ch["seq"].as_i64().unwrap());
                    all.push(ch.clone());
                }
                if !v["hasMore"].as_bool().unwrap_or(false) {
                    break;
                }
                cursor = v["nextCursor"].as_str().map(|s| s.to_string());
            }
            (all, seqs)
        }

        let (alpha_changes, alpha_seqs) = collect_changes(addr, &auth_a).await;
        let (beta_changes, beta_seqs) = collect_changes(addr, &auth_b).await;

        // Strictly increasing sequence numbers with zero duplicates.
        assert_eq!(alpha_changes.len(), 13, "alpha must see all 13 events");
        assert_eq!(
            beta_changes.len(),
            12,
            "beta must see only 12 Shared events"
        );
        assert!(alpha_seqs.windows(2).all(|w| w[0] < w[1]));
        assert!(beta_seqs.windows(2).all(|w| w[0] < w[1]));
        let alpha_paths: BTreeSet<_> = alpha_changes
            .iter()
            .filter_map(|c| c["relPath"].as_str())
            .collect();
        let beta_paths: BTreeSet<_> = beta_changes
            .iter()
            .filter_map(|c| c["relPath"].as_str())
            .collect();
        assert!(alpha_paths.contains("Private/secret.md"));
        assert!(!beta_paths.contains("Private/secret.md"));

        // Stale concurrent update produces 409 Conflict, persists conflict record, and resolves explicitly.
        let (st, _, _) = send_raw(
            addr,
            "PUT",
            "/api/v1/notes",
            &[
                ("Authorization", &auth_b),
                ("Content-Type", "application/json"),
            ],
            &json!({
                "relPath": "Shared/alpha-0.md",
                "content": "# Stale overwrite",
                "expectedSha256": "deadbeef"
            })
            .to_string(),
        )
        .await;
        assert_eq!(st, 409);

        let (st, _, conflicts_body) = send_raw(
            addr,
            "GET",
            "/api/v1/sync/conflicts",
            &[("Authorization", &auth_a)],
            "",
        )
        .await;
        assert_eq!(st, 200);
        let conflicts_val: Value = serde_json::from_str(&conflicts_body).unwrap();
        let conflict_id = conflicts_val
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|c| c["conflictId"].as_str())
            .unwrap()
            .to_string();

        let (st, _, _) = send_raw(
            addr,
            "POST",
            &format!("/api/v1/sync/conflicts/{conflict_id}/resolve"),
            &[
                ("Authorization", &auth_a),
                ("Content-Type", "application/json"),
            ],
            &json!({"strategy": "accept_canonical"}).to_string(),
        )
        .await;
        assert_eq!(st, 200);

        handle.stop();
    }

    #[tokio::test]
    async fn tls_reverse_proxy_and_forwarded_header_trust_boundaries() {
        use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
        use tokio_rustls::{TlsAcceptor, TlsConnector};

        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();

        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();
        let cred = create_credential(
            &db,
            CreateCredentialInput {
                agent_id: "tls-agent".into(),
                display_name: "TLS Agent".into(),
                read_folders: vec!["Projects".into()],
                write_folders: vec!["Projects".into()],
                expires_in_days: Some(7),
            },
        )
        .unwrap();
        drop(db);

        let free_port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let cfg = RemoteAccessConfig {
            enabled: true,
            bind_addr: "127.0.0.1".into(),
            port: free_port,
            allowed_origins: vec!["https://trusted.example".into()],
            allow_network_exposure: false,
            max_requests_per_min: 4,
            max_body_bytes: 64 * 1024,
            updated_ms: now_ms(),
        };
        let handle = start_server(tmp.path().to_path_buf(), cfg).await.unwrap();
        let backend_addr = handle.addr;
        let auth = format!("Bearer {}", cred.secret);

        // 1. CORS preflight advertises MCP-Protocol-Version.
        let (st, head, _) = send_raw(
            backend_addr,
            "OPTIONS",
            "/mcp",
            &[("Origin", "https://trusted.example")],
            "",
        )
        .await;
        assert_eq!(st, 204);
        assert!(head.contains("MCP-Protocol-Version"));

        // 2. Spoofed forwarded headers MUST NOT alter /health tls=false or bypass rate limiting.
        let (st, _, health_body) = send_raw(
            backend_addr,
            "GET",
            "/api/v1/health",
            &[
                ("X-Forwarded-Proto", "https"),
                ("X-Forwarded-For", "203.0.113.10"),
                ("Forwarded", "for=203.0.113.10;proto=https"),
            ],
            "",
        )
        .await;
        assert_eq!(st, 200);
        let hv: Value = serde_json::from_str(&health_body).unwrap();
        assert_eq!(hv["tls"], false);

        // 3. Spin up a local TLS-terminating reverse proxy in front of backend_addr using rcgen + tokio-rustls.
        let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let cert_der = CertificateDer::from(cert.cert.der().to_vec());
        let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()));
        #[allow(deprecated)]
        let server_cfg = Arc::new(
            rustls::ServerConfig::builder()
                .with_no_client_auth()
                .with_single_cert(vec![cert_der.clone()], key_der)
                .unwrap(),
        );
        let acceptor = TlsAcceptor::from(server_cfg);
        let proxy_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy_addr = proxy_listener.local_addr().unwrap();
        let proxy_task = tokio::spawn(async move {
            for _ in 0..8 {
                let Ok((client, _)) = proxy_listener.accept().await else {
                    break;
                };
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    if let Ok(mut tls_stream) = acceptor.accept(client).await {
                        if let Ok(mut upstream) = TcpStream::connect(backend_addr).await {
                            let _ =
                                tokio::io::copy_bidirectional(&mut tls_stream, &mut upstream).await;
                        }
                    }
                });
            }
        });

        let mut roots = rustls::RootCertStore::empty();
        roots.add(cert_der).unwrap();
        #[allow(deprecated)]
        let client_cfg = Arc::new(
            rustls::ClientConfig::builder()
                .with_root_certificates(roots)
                .with_no_client_auth(),
        );
        let connector = TlsConnector::from(client_cfg);

        async fn send_tls(
            proxy_addr: SocketAddr,
            connector: &TlsConnector,
            method: &str,
            path: &str,
            headers: &[(&str, &str)],
            body: &str,
        ) -> (u16, String, String) {
            let tcp = TcpStream::connect(proxy_addr).await.unwrap();
            let server_name = ServerName::try_from("localhost").unwrap();
            let mut tls = connector.connect(server_name, tcp).await.unwrap();
            let mut req = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\n");
            for (k, v) in headers {
                req.push_str(&format!("{k}: {v}\r\n"));
            }
            req.push_str(&format!(
                "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ));
            tls.write_all(req.as_bytes()).await.unwrap();
            let mut resp = Vec::new();
            tls.read_to_end(&mut resp).await.unwrap();
            let text = String::from_utf8_lossy(&resp).to_string();
            let (head, b) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
            let st = head
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|c| c.parse::<u16>().ok())
                .unwrap_or(0);
            (st, head.to_string(), b.to_string())
        }

        // Bearer auth & MCP initialize survive TLS termination.
        let (st, h, _) = send_tls(
            proxy_addr,
            &connector,
            "POST",
            "/mcp",
            &[
                ("Authorization", &auth),
                ("Content-Type", "application/json"),
                ("X-Forwarded-For", "198.51.100.1"),
            ],
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}).to_string(),
        )
        .await;
        assert_eq!(st, 200);
        let sid = h
            .lines()
            .find_map(|l| {
                l.strip_prefix("Mcp-Session-Id: ")
                    .or_else(|| l.strip_prefix("mcp-session-id: "))
            })
            .unwrap()
            .trim()
            .to_string();

        // Session routing survives TLS termination.
        let (st, _, _) = send_tls(
            proxy_addr,
            &connector,
            "POST",
            "/mcp",
            &[
                ("Authorization", &auth),
                ("Content-Type", "application/json"),
                ("Mcp-Session-Id", &sid),
                ("MCP-Protocol-Version", "2025-03-26"),
                ("X-Forwarded-For", "198.51.100.2"),
            ],
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}).to_string(),
        )
        .await;
        assert_eq!(st, 200);

        // Rotating spoofed X-Forwarded-For headers MUST NOT bypass rate_limit_per_min=4.
        let mut saw_429 = false;
        for i in 3..8 {
            let spoof = format!("198.51.100.{i}");
            let (st, _, _) = send_tls(
                proxy_addr,
                &connector,
                "GET",
                "/api/v1/notes",
                &[("Authorization", &auth), ("X-Forwarded-For", &spoof)],
                "",
            )
            .await;
            if st == 429 {
                saw_429 = true;
                break;
            }
        }
        assert!(
            saw_429,
            "spoofed X-Forwarded-For must not bypass rate limit"
        );

        proxy_task.abort();
        handle.stop();
    }

    #[tokio::test]
    async fn external_python_client_validates_all_rest_openapi_and_mcp_http_endpoints() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();
        let cred = create_credential(
            &db,
            CreateCredentialInput {
                agent_id: "py-http-validator".into(),
                display_name: "Python External Validator".into(),
                read_folders: vec!["Projects".into()],
                write_folders: vec!["Projects".into()],
                expires_in_days: Some(7),
            },
        )
        .unwrap();
        drop(db);

        let free_port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let cfg = RemoteAccessConfig {
            enabled: true,
            bind_addr: "127.0.0.1".into(),
            port: free_port,
            allowed_origins: vec![],
            allow_network_exposure: false,
            max_requests_per_min: 1_000,
            max_body_bytes: 128 * 1024,
            updated_ms: now_ms(),
        };
        let handle = start_server(tmp.path().to_path_buf(), cfg).await.unwrap();
        let base_url = format!("http://127.0.0.1:{}", handle.addr.port());
        let token = cred.secret.clone();

        let status = tokio::task::spawn_blocking(move || {
            std::process::Command::new("python3")
                .args([
                    "../scripts/validate_interop.py",
                    "--skip-stdio",
                    "--base-url",
                    &base_url,
                    "--token",
                    &token,
                ])
                .output()
                .expect("failed to run python3 scripts/validate_interop.py")
        })
        .await
        .unwrap();

        handle.stop();
        assert!(
            status.status.success(),
            "python external validator failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&status.stdout),
            String::from_utf8_lossy(&status.stderr)
        );
    }
}
