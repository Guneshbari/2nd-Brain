//! Stage 6.8 — Remote Access Configuration, Scoped Agent Credentials, Rate Limiting & Auth.
//!
//! Security invariants:
//! - Remote access is DISABLED by default and binds to `127.0.0.1` unless explicitly opted in.
//! - Corrupt or missing configuration always falls back safely to disabled / localhost-only.
//! - Raw credential secrets are generated with OS CSPRNG entropy (two UUID v4s), returned ONCE
//!   on creation or rotation, and NEVER persisted or logged. Only their SHA-256 hash is stored.
//! - Independent `read_folders` and `write_folders` scopes are enforced; write scope must be a
//!   subset of read scope.
//! - Failed authentication never reveals whether a credential ID exists.

use crate::ai_runtime::AgentPrincipal;
use crate::db::Database;
use crate::workspace_core::{log_audit, now_ms, sha256_bytes, validate_rel_folder};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use uuid::Uuid;

pub const DEFAULT_BIND_ADDR: &str = "127.0.0.1";
pub const DEFAULT_PORT: u16 = 47821;
pub const DEFAULT_MAX_BODY_BYTES: usize = 1_048_576; // 1 MiB
pub const DEFAULT_MAX_REQUESTS_PER_MIN: u32 = 120;
pub const DEFAULT_MAX_CONNECTIONS: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAccessConfig {
    pub enabled: bool,
    pub bind_addr: String,
    pub port: u16,
    pub allow_network_exposure: bool,
    pub allowed_origins: Vec<String>,
    pub max_requests_per_min: u32,
    pub max_body_bytes: usize,
    pub updated_ms: i64,
}

impl Default for RemoteAccessConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bind_addr: DEFAULT_BIND_ADDR.to_string(),
            port: DEFAULT_PORT,
            allow_network_exposure: false,
            allowed_origins: Vec::new(),
            max_requests_per_min: DEFAULT_MAX_REQUESTS_PER_MIN,
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
            updated_ms: 0,
        }
    }
}

impl RemoteAccessConfig {
    pub fn is_loopback(&self) -> bool {
        if self.bind_addr.eq_ignore_ascii_case("localhost") {
            return true;
        }
        self.bind_addr
            .parse::<IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.port == 0 {
            return Err("port must be between 1 and 65535".to_string());
        }
        let is_ip = self.bind_addr.parse::<IpAddr>().is_ok();
        let is_localhost = self.bind_addr.eq_ignore_ascii_case("localhost");
        if !is_ip && !is_localhost {
            return Err(format!(
                "invalid bind address \"{}\": expected IPv4/IPv6 literal or localhost",
                self.bind_addr
            ));
        }
        if !self.is_loopback() && !self.allow_network_exposure {
            return Err(
                "non-loopback bind address requires explicit allowNetworkExposure confirmation"
                    .to_string(),
            );
        }
        if self.max_requests_per_min == 0 || self.max_requests_per_min > 10_000 {
            return Err("maxRequestsPerMin must be between 1 and 10000".to_string());
        }
        if self.max_body_bytes < 4_096 || self.max_body_bytes > 16 * 1_048_576 {
            return Err("maxBodyBytes must be between 4096 and 16777216".to_string());
        }
        for origin in &self.allowed_origins {
            let t = origin.trim();
            if t.is_empty() || t.contains('\r') || t.contains('\n') {
                return Err(format!("invalid allowed origin \"{origin}\""));
            }
        }
        Ok(())
    }

    pub fn base_url(&self) -> String {
        let host = match self.bind_addr.parse::<IpAddr>() {
            Ok(IpAddr::V6(v6)) => format!("[{v6}]"),
            _ => self.bind_addr.clone(),
        };
        format!("http://{host}:{}", self.port)
    }
}

/// Public credential metadata (NEVER includes the secret hash or raw token).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CredentialMetadata {
    pub id: String,
    pub agent_id: String,
    pub display_name: String,
    pub created_ms: i64,
    pub last_used_ms: Option<i64>,
    pub expires_ms: Option<i64>,
    pub read_folders: Vec<String>,
    pub write_folders: Vec<String>,
    pub revoked: bool,
    pub revoked_ms: Option<i64>,
    pub status: String, // "active" | "expired" | "revoked"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssuedCredential {
    pub metadata: CredentialMetadata,
    /// Raw bearer token returned ONCE at creation or rotation. Never stored.
    pub secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCredentialInput {
    pub agent_id: String,
    pub display_name: String,
    pub read_folders: Vec<String>,
    pub write_folders: Vec<String>,
    pub expires_in_days: Option<u32>,
}

pub fn ensure_remote_tables(db: &Database) -> Result<(), String> {
    db.conn()
        .execute_batch(
            "
            CREATE TABLE IF NOT EXISTS remote_access_config (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                enabled INTEGER NOT NULL DEFAULT 0,
                bind_addr TEXT NOT NULL DEFAULT '127.0.0.1',
                port INTEGER NOT NULL DEFAULT 47821,
                allow_network_exposure INTEGER NOT NULL DEFAULT 0,
                allowed_origins_json TEXT NOT NULL DEFAULT '[]',
                max_requests_per_min INTEGER NOT NULL DEFAULT 120,
                max_body_bytes INTEGER NOT NULL DEFAULT 1048576,
                updated_ms INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS agent_credentials (
                id TEXT PRIMARY KEY,
                agent_id TEXT NOT NULL,
                display_name TEXT NOT NULL,
                secret_hash TEXT NOT NULL UNIQUE,
                created_ms INTEGER NOT NULL,
                last_used_ms INTEGER,
                expires_ms INTEGER,
                read_folders_json TEXT NOT NULL DEFAULT '[]',
                write_folders_json TEXT NOT NULL DEFAULT '[]',
                revoked INTEGER NOT NULL DEFAULT 0,
                revoked_ms INTEGER,
                updated_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_agent_credentials_agent
                ON agent_credentials (agent_id);
            ",
        )
        .map_err(|e| format!("failed to initialize remote access tables: {e}"))
}

/// Loads persisted remote access config. If missing or corrupt, safely returns disabled defaults.
pub fn load_config(db: &Database) -> Result<RemoteAccessConfig, String> {
    ensure_remote_tables(db)?;
    let row = db.conn().query_row(
        "SELECT enabled, bind_addr, port, allow_network_exposure, allowed_origins_json, max_requests_per_min, max_body_bytes, updated_ms
         FROM remote_access_config WHERE id = 1",
        [],
        |r| {
            let enabled: i64 = r.get(0)?;
            let bind_addr: String = r.get(1)?;
            let port: i64 = r.get(2)?;
            let expose: i64 = r.get(3)?;
            let origins_s: String = r.get(4)?;
            let rpm: i64 = r.get(5)?;
            let max_body: i64 = r.get(6)?;
            let updated_ms: i64 = r.get(7)?;
            Ok((
                enabled != 0,
                bind_addr,
                port,
                expose != 0,
                origins_s,
                rpm,
                max_body,
                updated_ms,
            ))
        },
    );
    match row {
        Ok((enabled, bind_addr, port, expose, origins_s, rpm, max_body, updated_ms)) => {
            let Ok(allowed_origins) = serde_json::from_str::<Vec<String>>(&origins_s) else {
                return Ok(RemoteAccessConfig::default());
            };
            let cfg = RemoteAccessConfig {
                enabled,
                bind_addr,
                port: u16::try_from(port).unwrap_or(DEFAULT_PORT),
                allow_network_exposure: expose,
                allowed_origins,
                max_requests_per_min: u32::try_from(rpm).unwrap_or(DEFAULT_MAX_REQUESTS_PER_MIN),
                max_body_bytes: usize::try_from(max_body).unwrap_or(DEFAULT_MAX_BODY_BYTES),
                updated_ms,
            };
            if cfg.validate().is_err() {
                // Safe fallback: never silently keep an invalid or unsafe config enabled.
                return Ok(RemoteAccessConfig::default());
            }
            Ok(cfg)
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(RemoteAccessConfig::default()),
        Err(_) => Ok(RemoteAccessConfig::default()),
    }
}

pub fn save_config(
    db: &Database,
    mut cfg: RemoteAccessConfig,
) -> Result<RemoteAccessConfig, String> {
    ensure_remote_tables(db)?;
    cfg.bind_addr = cfg.bind_addr.trim().to_string();
    cfg.allowed_origins = cfg
        .allowed_origins
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    cfg.validate()?;
    cfg.updated_ms = now_ms();
    let origins_json = serde_json::to_string(&cfg.allowed_origins).map_err(|e| e.to_string())?;
    db.conn()
        .execute(
            "INSERT OR REPLACE INTO remote_access_config
                (id, enabled, bind_addr, port, allow_network_exposure, allowed_origins_json, max_requests_per_min, max_body_bytes, updated_ms)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                i64::from(cfg.enabled),
                cfg.bind_addr,
                i64::from(cfg.port),
                i64::from(cfg.allow_network_exposure),
                origins_json,
                i64::from(cfg.max_requests_per_min),
                cfg.max_body_bytes as i64,
                cfg.updated_ms
            ],
        )
        .map_err(|e| format!("failed to save remote access config: {e}"))?;
    let _ = log_audit(
        db,
        "desktop:desktop-user",
        "remote_auth",
        "save_config",
        None,
        "allow",
        "ok",
        Some(&format!(
            "enabled={} bind={} port={} networkExposure={}",
            cfg.enabled, cfg.bind_addr, cfg.port, cfg.allow_network_exposure
        )),
    );
    Ok(cfg)
}

fn generate_secret() -> String {
    format!("sb_{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn hash_secret(secret: &str) -> String {
    sha256_bytes(secret.as_bytes())
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn validate_scopes(
    read_folders: &[String],
    write_folders: &[String],
) -> Result<(Vec<String>, Vec<String>), String> {
    let mut clean_reads = Vec::new();
    for f in read_folders {
        let c = validate_rel_folder(f)?;
        if !clean_reads.iter().any(|x| x == &c) {
            clean_reads.push(c);
        }
    }
    if clean_reads.is_empty() {
        return Err("at least one authorized read folder is required".to_string());
    }
    let mut clean_writes = Vec::new();
    for f in write_folders {
        let c = validate_rel_folder(f)?;
        let covered = clean_reads
            .iter()
            .any(|r| &c == r || c.starts_with(&format!("{r}/")));
        if !covered {
            return Err(format!(
                "write folder \"{c}\" must be within the credential's authorized read folders"
            ));
        }
        if !clean_writes.iter().any(|x| x == &c) {
            clean_writes.push(c);
        }
    }
    Ok((clean_reads, clean_writes))
}

fn compute_status(revoked: bool, expires_ms: Option<i64>, now: i64) -> String {
    if revoked {
        "revoked".to_string()
    } else if expires_ms.is_some_and(|exp| now >= exp) {
        "expired".to_string()
    } else {
        "active".to_string()
    }
}

pub fn create_credential(
    db: &Database,
    input: CreateCredentialInput,
) -> Result<IssuedCredential, String> {
    ensure_remote_tables(db)?;
    let agent_id = input.agent_id.trim();
    if agent_id.is_empty()
        || agent_id.len() > 64
        || !agent_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err("invalid agentId: use 1-64 alphanumeric, '-', '_', or '.' characters".into());
    }
    let display_name = input.display_name.trim();
    if display_name.is_empty() || display_name.len() > 100 {
        return Err("displayName must be between 1 and 100 characters".into());
    }
    let (read_folders, write_folders) = validate_scopes(&input.read_folders, &input.write_folders)?;
    let now = now_ms();
    let expires_ms = input
        .expires_in_days
        .filter(|&d| d > 0)
        .map(|d| now + i64::from(d) * 86_400_000);
    let id = format!("cred_{}", Uuid::new_v4().simple());
    let secret = generate_secret();
    let secret_hash = hash_secret(&secret);
    let rf_json = serde_json::to_string(&read_folders).map_err(|e| e.to_string())?;
    let wf_json = serde_json::to_string(&write_folders).map_err(|e| e.to_string())?;

    db.conn()
        .execute(
            "INSERT INTO agent_credentials
                (id, agent_id, display_name, secret_hash, created_ms, last_used_ms, expires_ms, read_folders_json, write_folders_json, revoked, revoked_ms, updated_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7, ?8, 0, NULL, ?5)",
            params![
                id,
                agent_id,
                display_name,
                secret_hash,
                now,
                expires_ms,
                rf_json,
                wf_json
            ],
        )
        .map_err(|e| format!("failed to create credential: {e}"))?;

    let _ = log_audit(
        db,
        "desktop:desktop-user",
        "remote_auth",
        "credential_created",
        None,
        "allow",
        "ok",
        Some(&format!(
            "credentialId={id} agentId={agent_id} reads={} writes={}",
            read_folders.join(","),
            write_folders.join(",")
        )),
    );

    Ok(IssuedCredential {
        metadata: CredentialMetadata {
            id,
            agent_id: agent_id.to_string(),
            display_name: display_name.to_string(),
            created_ms: now,
            last_used_ms: None,
            expires_ms,
            read_folders,
            write_folders,
            revoked: false,
            revoked_ms: None,
            status: "active".to_string(),
        },
        secret,
    })
}

pub fn list_credentials(db: &Database) -> Result<Vec<CredentialMetadata>, String> {
    ensure_remote_tables(db)?;
    let now = now_ms();
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, agent_id, display_name, created_ms, last_used_ms, expires_ms, read_folders_json, write_folders_json, revoked, revoked_ms
             FROM agent_credentials ORDER BY created_ms DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            let rf_s: String = r.get(6)?;
            let wf_s: String = r.get(7)?;
            let revoked = r.get::<_, i64>(8)? != 0;
            let expires_ms: Option<i64> = r.get(5)?;
            Ok(CredentialMetadata {
                id: r.get(0)?,
                agent_id: r.get(1)?,
                display_name: r.get(2)?,
                created_ms: r.get(3)?,
                last_used_ms: r.get(4)?,
                expires_ms,
                read_folders: serde_json::from_str(&rf_s).unwrap_or_default(),
                write_folders: serde_json::from_str(&wf_s).unwrap_or_default(),
                revoked,
                revoked_ms: r.get(9)?,
                status: compute_status(revoked, expires_ms, now),
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn revoke_credential(db: &Database, credential_id: &str) -> Result<CredentialMetadata, String> {
    ensure_remote_tables(db)?;
    let now = now_ms();
    let updated = db
        .conn()
        .execute(
            "UPDATE agent_credentials SET revoked = 1, revoked_ms = ?1, updated_ms = ?1 WHERE id = ?2",
            params![now, credential_id],
        )
        .map_err(|e| e.to_string())?;
    if updated == 0 {
        return Err("credential not found".to_string());
    }
    let _ = log_audit(
        db,
        "desktop:desktop-user",
        "remote_auth",
        "credential_revoked",
        None,
        "allow",
        "ok",
        Some(&format!("credentialId={credential_id}")),
    );
    list_credentials(db)?
        .into_iter()
        .find(|c| c.id == credential_id)
        .ok_or_else(|| "credential not found".to_string())
}

pub fn rotate_credential(db: &Database, credential_id: &str) -> Result<IssuedCredential, String> {
    ensure_remote_tables(db)?;
    let existing = list_credentials(db)?
        .into_iter()
        .find(|c| c.id == credential_id)
        .ok_or_else(|| "credential not found".to_string())?;
    if existing.revoked {
        return Err("cannot rotate a revoked credential".to_string());
    }
    let secret = generate_secret();
    let secret_hash = hash_secret(&secret);
    let now = now_ms();
    db.conn()
        .execute(
            "UPDATE agent_credentials SET secret_hash = ?1, updated_ms = ?2 WHERE id = ?3",
            params![secret_hash, now, credential_id],
        )
        .map_err(|e| e.to_string())?;
    let _ = log_audit(
        db,
        "desktop:desktop-user",
        "remote_auth",
        "credential_rotated",
        None,
        "allow",
        "ok",
        Some(&format!(
            "credentialId={credential_id} agentId={}",
            existing.agent_id
        )),
    );
    Ok(IssuedCredential {
        metadata: existing,
        secret,
    })
}

/// Validates a bearer secret against active, non-expired, non-revoked stored hashes.
/// Never reveals whether a credential ID exists on failure.
pub fn authenticate_bearer(
    db: &Database,
    bearer_token: &str,
    transport: &str,
) -> Result<(AgentPrincipal, CredentialMetadata), String> {
    ensure_remote_tables(db)?;
    let trimmed = bearer_token.trim();
    if !trimmed.starts_with("sb_") || trimmed.len() < 32 {
        let _ = log_audit(
            db,
            "unknown:unauthenticated",
            "remote_auth",
            "auth_failed",
            None,
            "deny",
            "malformed_token",
            Some(&format!("transport={transport}")),
        );
        return Err("unauthorized".to_string());
    }
    let candidate_hash = hash_secret(trimmed);
    let now = now_ms();
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, agent_id, display_name, secret_hash, created_ms, last_used_ms, expires_ms, read_folders_json, write_folders_json, revoked, revoked_ms
             FROM agent_credentials",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, Option<i64>>(5)?,
                r.get::<_, Option<i64>>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, String>(8)?,
                r.get::<_, i64>(9)? != 0,
                r.get::<_, Option<i64>>(10)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut matched = None;
    for r in rows.flatten() {
        if constant_time_eq(&r.3, &candidate_hash) {
            matched = Some(r);
        }
    }
    let Some((
        id,
        agent_id,
        display_name,
        _,
        created_ms,
        _,
        expires_ms,
        rf_s,
        wf_s,
        revoked,
        revoked_ms,
    )) = matched
    else {
        let _ = log_audit(
            db,
            "unknown:unauthenticated",
            "remote_auth",
            "auth_failed",
            None,
            "deny",
            "invalid_token",
            Some(&format!("transport={transport}")),
        );
        return Err("unauthorized".to_string());
    };
    if revoked {
        let _ = log_audit(
            db,
            &format!("{transport}:{agent_id}"),
            "remote_auth",
            "auth_failed",
            None,
            "deny",
            "revoked",
            Some(&format!("credentialId={id} transport={transport}")),
        );
        return Err("unauthorized".to_string());
    }
    if expires_ms.is_some_and(|exp| now >= exp) {
        let _ = log_audit(
            db,
            &format!("{transport}:{agent_id}"),
            "remote_auth",
            "auth_failed",
            None,
            "deny",
            "expired",
            Some(&format!("credentialId={id} transport={transport}")),
        );
        return Err("unauthorized".to_string());
    }

    let Ok(read_folders) = serde_json::from_str::<Vec<String>>(&rf_s) else {
        return Err("unauthorized".to_string());
    };
    let Ok(write_folders) = serde_json::from_str::<Vec<String>>(&wf_s) else {
        return Err("unauthorized".to_string());
    };
    let Ok((clean_reads, clean_writes)) = validate_scopes(&read_folders, &write_folders) else {
        return Err("unauthorized".to_string());
    };

    let _ = db.conn().execute(
        "UPDATE agent_credentials SET last_used_ms = ?1 WHERE id = ?2",
        params![now, id],
    );
    let session_id = format!("{id}:{transport}");
    let principal = AgentPrincipal::with_independent_scopes(
        agent_id.clone(),
        display_name.clone(),
        transport.to_string(),
        session_id,
        clean_reads.clone(),
        clean_writes.clone(),
    );
    let meta = CredentialMetadata {
        id,
        agent_id,
        display_name,
        created_ms,
        last_used_ms: Some(now),
        expires_ms,
        read_folders: clean_reads,
        write_folders: clean_writes,
        revoked: false,
        revoked_ms,
        status: "active".to_string(),
    };
    Ok((principal, meta))
}

/// Simple fixed-window per-key rate limiter.
pub struct RateLimiter {
    buckets: Mutex<HashMap<String, (i64, u32)>>,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn allow(&self, key: &str, max_per_min: u32, now: i64) -> bool {
        let window = now / 60_000;
        let Ok(mut map) = self.buckets.lock() else {
            return false;
        };
        if map.len() > 2_048 {
            map.retain(|_, (w, _)| *w == window);
        }
        let entry = map.entry(key.to_string()).or_insert((window, 0));
        if entry.0 != window {
            *entry = (window, 0);
        }
        if entry.1 >= max_per_min {
            return false;
        }
        entry.1 += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn config_defaults_disabled_and_rejects_unconfirmed_network_exposure() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();
        let def = load_config(&db).unwrap();
        assert!(!def.enabled);
        assert!(def.is_loopback());

        let mut unsafe_cfg = def.clone();
        unsafe_cfg.bind_addr = "0.0.0.0".to_string();
        unsafe_cfg.allow_network_exposure = false;
        assert!(save_config(&db, unsafe_cfg.clone()).is_err());

        unsafe_cfg.allow_network_exposure = true;
        unsafe_cfg.enabled = true;
        let saved = save_config(&db, unsafe_cfg).unwrap();
        assert!(saved.enabled);
        assert!(!saved.is_loopback());

        // Corrupt JSON in DB safely falls back to disabled defaults.
        db.conn()
            .execute(
                "UPDATE remote_access_config SET allowed_origins_json = 'not-json' WHERE id = 1",
                [],
            )
            .unwrap();
        let recovered = load_config(&db).unwrap();
        assert!(!recovered.enabled);
        assert!(recovered.is_loopback());
    }

    #[test]
    fn credential_lifecycle_scopes_rotation_revocation_and_expiration() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();

        // Write folder outside read folder must be rejected.
        assert!(create_credential(
            &db,
            CreateCredentialInput {
                agent_id: "bad-agent".into(),
                display_name: "Bad".into(),
                read_folders: vec!["Daily".into()],
                write_folders: vec!["Projects".into()],
                expires_in_days: Some(30),
            },
        )
        .is_err());

        let issued = create_credential(
            &db,
            CreateCredentialInput {
                agent_id: "claude-remote".into(),
                display_name: "Claude Remote".into(),
                read_folders: vec!["Projects".into(), "Daily".into()],
                write_folders: vec!["Projects/alpha".into()],
                expires_in_days: Some(30),
            },
        )
        .unwrap();
        assert!(issued.secret.starts_with("sb_"));

        // Authenticate works and preserves independent scopes.
        let (principal, meta) = authenticate_bearer(&db, &issued.secret, "mcp-http").unwrap();
        assert_eq!(principal.agent_id, "claude-remote");
        assert_eq!(principal.effective_read_folders(), &["Projects", "Daily"]);
        assert_eq!(principal.effective_write_folders(), &["Projects/alpha"]);
        assert_eq!(meta.status, "active");

        // Rotate invalidates old secret and accepts new secret.
        let rotated = rotate_credential(&db, &issued.metadata.id).unwrap();
        assert_ne!(rotated.secret, issued.secret);
        assert!(authenticate_bearer(&db, &issued.secret, "rest").is_err());
        assert!(authenticate_bearer(&db, &rotated.secret, "rest").is_ok());

        // Expired credential is rejected.
        db.conn()
            .execute(
                "UPDATE agent_credentials SET expires_ms = ?1 WHERE id = ?2",
                params![now_ms() - 1000, issued.metadata.id],
            )
            .unwrap();
        assert!(authenticate_bearer(&db, &rotated.secret, "rest").is_err());

        // Revoke rejects even if expiry is cleared.
        db.conn()
            .execute(
                "UPDATE agent_credentials SET expires_ms = NULL WHERE id = ?1",
                params![issued.metadata.id],
            )
            .unwrap();
        let revoked = revoke_credential(&db, &issued.metadata.id).unwrap();
        assert_eq!(revoked.status, "revoked");
        assert!(authenticate_bearer(&db, &rotated.secret, "rest").is_err());

        // Malformed token rejected.
        assert!(authenticate_bearer(&db, "invalid", "rest").is_err());
    }

    #[test]
    fn rate_limiter_enforces_per_minute_quota() {
        let rl = RateLimiter::new();
        assert!(rl.allow("k1", 2, 120_000));
        assert!(rl.allow("k1", 2, 120_500));
        assert!(!rl.allow("k1", 2, 121_000));
        assert!(rl.allow("k1", 2, 180_000)); // Next minute window resets
    }
}
