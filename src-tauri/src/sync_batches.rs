//! Stage 7.3 — Sync Batches & Cloud Attachments (`src/sync_batches.rs`).
//!
//! Final 5 IPC commands completing all 125/125 reconstructed handlers:
//! - `delete_files_batch({ items, expectedEpoch, allowExcluded })`
//!   - Verified `.rodata` error (`0x1473af`): `"inbound removal batch exceeds 64 files"`
//!   - Verified `.rodata` error (`0xd98a0`): `"This path is excluded by the vault's sync rules."`
//!   - Verified caller (`index-DmslMJJJ.js` `@1062119`): passes `{ allowExcluded: true }` when
//!     removing rule-hidden files after access ends. Default (`false`/`null`) refuses paths matched
//!     by `.benaiosignore` (basic matcher; full original globset parity remains **Partial**).
//! - `materialize_notes_batch({ items, expectedEpoch, indexOnly })`
//!   - Verified callers (`index-DmslMJJJ.js` `@1167672`, `@1168341`): pass `{ indexOnly: true }`
//!     after rename/revert-move to re-index already-existing files on disk.
//!   - Default (`false`, `@1053763`) receives only `{ relPath, docId }` with no content payload;
//!     whether the original native handler additionally writes from `yjs_snapshot` when
//!     `indexOnly == false` remains **Partial/Unknown** (not fabricated here).
//! - `apply_bootstrap_batch` (`G1` binary frame matching `index-DmslMJJJ.js` `HL`):
//!   `{ expectedEpoch, entries: [{ docId, relPath, contentLen, snapshotLen, stateVectorLen }] }`
//!   + concatenated `[contentBytes, snapshot, stateVector]` per entry.
//!   - Original frontend (`rQ` `@807197`, `@887453`, `pOe` `@1110674`) consumes per-entry statuses
//!     (`"written" | "unchanged" | "rejected"`), proving per-entry (non-atomic) application rather
//!     than all-or-nothing rollback. Returning `{ applied }` instead of per-entry status objects
//!     remains **Partial**.
//! - `upload_attachment({ relPath, url, method, headers, range, expectedSha256, expectedSize, expectedEpoch })`
//!   - Verified `.rodata` error (`0x1528f5`): `"file changed during upload"`
//! - `download_attachment({ url, relPath, headers, expectedSha256, tree, expectedEpoch })`
//!   - Verified `.rodata` error (`0xe3b4b`): `"download failed: HTTP {status} ..."`
//!   - Verified `.rodata` error (`0x1bb03c3`): `"invalid attachment path segment"`
//!   - Verified SHA mismatch regex (`index-DmslMJJJ.js` `vwe` `@811041`):
//!     `"downloaded bytes hash to {actual}, expected {expected}"`
//!   - Verified `tree` flag (`Ut()` `@811041`, `fetchToFile` `@849995–@850477`):
//!     `tree = !Ut(relPath)` where `Ut(p) = (p === "attachments" || p.startsWith("attachments/"))`.
//!     When `tree == false`, `relPath` must lie under `attachments/`; when `tree == true`, it is
//!     a vault-tree binary path.
//!
//! Stage 8.1.1 — Attachment HTTPS/TLS Transport (`reqwest 0.13.4` + `rustls` + `ring` + `rustls-platform-verifier`).
//!
//! Reconstruction decisions where original `reqwest::ClientBuilder` configuration remains **Unknown**:
//! - Redirect policy: `reqwest` default (`Policy::limited(10)`)
//! - Timeouts: `connect_timeout(15s)`, request `timeout(60s)`
//! - Retry policy: none inside Rust (caller handles retries)
//! - Response size cap: `MAX_HTTP_RESPONSE_BYTES = 64 MiB` (reconstruction safety guard)
//! - Separate fallible `build_attachment_client()` call per operation (does not assume upload and
//!   download share a client instance)

use crate::db::Database;
use crate::index;
use crate::notefile::{atomic_write_bytes, validate_rel_path};
use crate::yjs::decode_g1_frame;
use futures_util::{stream, StreamExt};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::{redirect::Policy, Body, Client, Method};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

pub const MAX_DELETE_BATCH: usize = 64;
pub const MSG_DELETE_BATCH_TOO_LARGE: &str = "inbound removal batch exceeds 64 files";
pub const MSG_FILE_CHANGED_DURING_UPLOAD: &str = "file changed during upload";
pub const MSG_PATH_EXCLUDED_BY_RULES: &str = "This path is excluded by the vault's sync rules.";
pub const MSG_INVALID_ATTACHMENT_SEGMENT: &str = "invalid attachment path segment";
/// Reconstruction safety bound for attachment download responses (not a recovered original constant).
pub const MAX_HTTP_RESPONSE_BYTES: usize = 64 * 1024 * 1024;
/// Chunk size used for incremental streaming upload tracking.
const UPLOAD_STREAM_CHUNK_BYTES: usize = 64 * 1024;
/// Reconstruction default timeouts (exact original values remain Unknown).
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const HTTP_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteFileItem {
    pub path: String,
    #[serde(default)]
    pub doc_id: Option<String>,
    #[serde(default)]
    pub if_at_base_of: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BatchItemResult {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterializeNoteItem {
    pub rel_path: String,
    #[serde(default)]
    pub doc_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterializeItemResult {
    pub rel_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapEntryHeader {
    pub doc_id: String,
    pub rel_path: String,
    pub content_len: usize,
    pub snapshot_len: usize,
    pub state_vector_len: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapBatchHeader {
    #[serde(default)]
    pub expected_epoch: Option<u64>,
    pub entries: Vec<BootstrapEntryHeader>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapBatchResult {
    pub applied: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadAttachmentRequest {
    pub rel_path: String,
    pub url: String,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub range: Option<(u64, u64)>,
    #[serde(default)]
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub expected_size: Option<u64>,
    #[serde(default)]
    pub expected_epoch: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UploadAttachmentResult {
    pub status: u16,
    pub bytes_sent: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadAttachmentRequest {
    pub url: String,
    pub rel_path: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub tree: bool,
    #[serde(default)]
    pub expected_epoch: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadAttachmentResult {
    pub bytes_written: u64,
    pub sha256: String,
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn current_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Basic `.benaiosignore` pattern check (Stage 7.3.2 — fail-closed; **Partial** because full
/// original `globset` parity is not yet recovered). Supports blank lines, `#` comments, trailing
/// `/` directory prefixes, exact paths, `*` wildcard, and `**/` prefix matching.
///
/// Fails closed on any non-`NotFound` inspection error, symlink/non-plain file, I/O failure, or
/// invalid UTF-8 so a corrupted or inaccessible rules file cannot permit deleting a hidden file.
fn is_path_excluded_by_ignore(vault_root: &Path, rel_path: &str) -> Result<bool, String> {
    let ignore_path = vault_root.join(".benaiosignore");
    let meta = match std::fs::symlink_metadata(&ignore_path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("failed to inspect .benaiosignore: {e}")),
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(".benaiosignore is not a plain file".to_string());
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(0x20000); // O_NOFOLLOW on Linux x86_64
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(0x8000); // O_NOFOLLOW on Linux aarch64
    }
    let mut file = opts.open(&ignore_path).map_err(|e| {
        #[cfg(target_os = "linux")]
        if e.raw_os_error() == Some(40) {
            return ".benaiosignore is not a plain file".to_string();
        }
        format!("failed to read .benaiosignore: {e}")
    })?;
    let opened_meta = file
        .metadata()
        .map_err(|e| format!("failed to inspect .benaiosignore: {e}"))?;
    if !opened_meta.is_file() {
        return Err(".benaiosignore is not a plain file".to_string());
    }
    let mut raw = String::new();
    file.read_to_string(&mut raw)
        .map_err(|e| format!("failed to read .benaiosignore: {e}"))?;
    let norm = rel_path.replace('\\', "/");
    for line in raw.lines() {
        let pat = line.trim();
        if pat.is_empty() || pat.starts_with('#') || pat.starts_with('!') {
            continue;
        }
        let pat = pat.trim_start_matches('/');
        if let Some(dir) = pat.strip_suffix('/') {
            if norm == dir || norm.starts_with(&format!("{dir}/")) {
                return Ok(true);
            }
            continue;
        }
        if simple_glob_match(pat, &norm)
            || (!pat.contains('/')
                && norm
                    .rsplit('/')
                    .next()
                    .is_some_and(|name| simple_glob_match(pat, name)))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn simple_glob_match(pattern: &str, text: &str) -> bool {
    if let Some(rest) = pattern.strip_prefix("**/") {
        if simple_glob_match(rest, text) {
            return true;
        }
        return text
            .match_indices('/')
            .any(|(idx, _)| simple_glob_match(rest, &text[idx + 1..]));
    }
    let mut p = pattern.as_bytes();
    let mut t = text.as_bytes();
    let mut star: Option<(&[u8], &[u8])> = None;
    while !t.is_empty() {
        if !p.is_empty() && (p[0] == b'?' || p[0] == t[0]) {
            p = &p[1..];
            t = &t[1..];
        } else if !p.is_empty() && p[0] == b'*' {
            star = Some((p, t));
            p = &p[1..];
        } else if let Some((sp, st)) = star {
            p = &sp[1..];
            t = &st[1..];
            star = Some((sp, t));
        } else {
            return false;
        }
    }
    while !p.is_empty() && p[0] == b'*' {
        p = &p[1..];
    }
    p.is_empty()
}

pub fn delete_files_batch(
    vault_root: &Path,
    db: &mut Database,
    items: &[DeleteFileItem],
    allow_excluded: bool,
) -> Result<Vec<BatchItemResult>, String> {
    if items.len() > MAX_DELETE_BATCH {
        return Err(MSG_DELETE_BATCH_TOO_LARGE.to_string());
    }

    let mut results = Vec::with_capacity(items.len());
    for item in items {
        let res = (|| -> Result<(), String> {
            let full = validate_rel_path(vault_root, &item.path)?;
            if !allow_excluded && is_path_excluded_by_ignore(vault_root, &item.path)? {
                return Err(format!("{MSG_PATH_EXCLUDED_BY_RULES} ({})", item.path));
            }
            let meta = match std::fs::symlink_metadata(&full) {
                Ok(m) => m,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(format!("failed to inspect {}: {e}", item.path)),
            };
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err("refusing to delete non-plain file".to_string());
            }

            if let Some(base_doc_id) = item.if_at_base_of.as_deref() {
                let base_sha: Option<String> = db
                    .conn()
                    .query_row(
                        "SELECT sha256 FROM yjs_disk_base WHERE doc_id = ?1",
                        params![base_doc_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?;
                let bytes = std::fs::read(&full)
                    .map_err(|e| format!("failed to read {}: {e}", item.path))?;
                let disk_sha = sha256_hex(&bytes);
                if base_sha.as_deref() != Some(disk_sha.as_str()) {
                    return Err("file changed since base".to_string());
                }
            }

            std::fs::remove_file(&full)
                .map_err(|e| format!("failed to delete {}: {e}", item.path))?;
            let _ = db
                .conn()
                .execute("DELETE FROM notes WHERE path = ?1", params![item.path]);
            if let Some(doc_id) = item.doc_id.as_deref() {
                let _ = db.conn().execute(
                    "DELETE FROM yjs_disk_base WHERE doc_id = ?1",
                    params![doc_id],
                );
            }
            Ok(())
        })();

        results.push(BatchItemResult {
            path: item.path.clone(),
            error: res.err(),
        });
    }
    Ok(results)
}

/// Re-indexes existing note files in batch.
///
/// When `index_only == true` (verified callers `@1167672`, `@1168341`), strictly re-indexes
/// existing plain files on disk without creating missing files. Because the IPC payload carries
/// only `{ relPath, docId }`, any additional original `index_only == false` materialization
/// behavior (such as synthesizing missing files from `yjs_snapshot`) remains **Partial/Unknown**.
pub fn materialize_notes_batch(
    vault_root: &Path,
    db: &mut Database,
    items: &[MaterializeNoteItem],
    index_only: bool,
) -> Result<Vec<MaterializeItemResult>, String> {
    let _ = index_only;
    let mut results = Vec::with_capacity(items.len());
    for item in items {
        let res = (|| -> Result<(), String> {
            let full = validate_rel_path(vault_root, &item.rel_path)?;
            let meta = std::fs::symlink_metadata(&full)
                .map_err(|e| format!("failed to inspect {}: {e}", item.rel_path))?;
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err("note is not a plain file".to_string());
            }
            let _ = std::fs::read_to_string(&full)
                .map_err(|e| format!("failed to read {}: {e}", item.rel_path))?;
            index::index_single_note(db, vault_root, &item.rel_path, item.doc_id.as_deref())?;
            Ok(())
        })();

        results.push(MaterializeItemResult {
            rel_path: item.rel_path.clone(),
            error: res.err(),
        });
    }
    Ok(results)
}

pub type DecodedBootstrapEntry = (BootstrapEntryHeader, Vec<u8>, Vec<u8>, Vec<u8>);

/// Decodes a `G1` bootstrap batch frame matching `index-DmslMJJJ.js` (`HL`).
pub fn decode_bootstrap_frame(
    frame: &[u8],
) -> Result<(BootstrapBatchHeader, Vec<DecodedBootstrapEntry>), String> {
    let (header, payload): (BootstrapBatchHeader, &[u8]) = decode_g1_frame(frame)?;

    let mut offset = 0usize;
    let mut decoded = Vec::with_capacity(header.entries.len());
    for entry in &header.entries {
        let total = entry
            .content_len
            .checked_add(entry.snapshot_len)
            .and_then(|v| v.checked_add(entry.state_vector_len))
            .ok_or_else(|| "binary ipc: bootstrap entry length overflow".to_string())?;
        let end = offset
            .checked_add(total)
            .ok_or_else(|| "binary ipc: bootstrap payload overflow".to_string())?;
        if end > payload.len() {
            return Err("binary ipc: truncated frame".to_string());
        }
        let content = payload[offset..offset + entry.content_len].to_vec();
        offset += entry.content_len;
        let snapshot = payload[offset..offset + entry.snapshot_len].to_vec();
        offset += entry.snapshot_len;
        let state_vector = payload[offset..offset + entry.state_vector_len].to_vec();
        offset += entry.state_vector_len;
        decoded.push((entry.clone(), content, snapshot, state_vector));
    }
    if offset != payload.len() {
        return Err("binary ipc: unexpected trailing bytes in bootstrap frame".to_string());
    }
    Ok((header, decoded))
}

pub fn apply_bootstrap_batch(
    vault_root: &Path,
    db: &mut Database,
    entries: &[DecodedBootstrapEntry],
) -> Result<BootstrapBatchResult, String> {
    let now = current_unix_ms();
    let mut applied = 0usize;
    for (entry, content_bytes, snapshot, state_vector) in entries {
        std::str::from_utf8(content_bytes)
            .map_err(|_| "binary ipc: note content is not valid utf-8".to_string())?;
        let abs = validate_rel_path(vault_root, &entry.rel_path)?;
        atomic_write_bytes(&abs, content_bytes)?;
        let sha = sha256_hex(content_bytes);

        index::index_single_note(db, vault_root, &entry.rel_path, Some(&entry.doc_id))?;
        db.conn()
            .execute(
                "INSERT INTO yjs_snapshot (doc_id, snapshot, state_vector, seq)
                 VALUES (?1, ?2, ?3, 0)
                 ON CONFLICT(doc_id) DO UPDATE SET
                    snapshot = excluded.snapshot,
                    state_vector = excluded.state_vector",
                params![entry.doc_id, snapshot, state_vector],
            )
            .map_err(|e| format!("failed to persist bootstrap snapshot: {e}"))?;
        db.conn()
            .execute(
                "INSERT INTO yjs_disk_base (doc_id, sha256, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(doc_id) DO UPDATE SET sha256 = excluded.sha256, updated_at = excluded.updated_at",
                params![entry.doc_id, sha, now],
            )
            .map_err(|e| format!("failed to persist bootstrap disk base: {e}"))?;
        applied += 1;
    }
    Ok(BootstrapBatchResult { applied })
}

#[allow(deprecated)]
fn ensure_ring_provider() {
    // Original Agent Brain 0.1.127 binary bundles `ring-0.17.14` (no `aws-lc-rs`).
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// Builds a fresh `reqwest::Client` using `rustls` + `ring` + `rustls-platform-verifier`.
/// Redirect policy (`Policy::limited(10)`), connect/request timeouts, and lack of retries are
/// explicit reconstruction defaults because the original `ClientBuilder` settings are Unknown.
pub fn build_attachment_client() -> Result<Client, String> {
    ensure_ring_provider();
    Client::builder()
        .redirect(Policy::limited(10))
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .timeout(HTTP_REQUEST_TIMEOUT)
        .build()
        .map_err(|e| format!("HTTP client unavailable: {e}"))
}

fn validate_http_url(url: &str) -> Result<(), String> {
    if url.starts_with("http://") || url.starts_with("https://") {
        Ok(())
    } else {
        Err("unsupported URL scheme".to_string())
    }
}

fn build_header_map(headers: &HashMap<String, String>, prefix: &str) -> Result<HeaderMap, String> {
    let mut map = HeaderMap::new();
    for (k, v) in headers {
        let name = HeaderName::from_bytes(k.as_bytes())
            .map_err(|e| format!("{prefix}: invalid header name {k}: {e}"))?;
        let val = HeaderValue::from_str(v)
            .map_err(|e| format!("{prefix}: invalid header value for {k}: {e}"))?;
        map.insert(name, val);
    }
    Ok(map)
}

fn run_blocking_async<F, T>(fut: F) -> Result<T, String>
where
    F: std::future::Future<Output = Result<T, String>>,
{
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("HTTP client unavailable: {e}"))?;
    rt.block_on(fut)
}

pub fn upload_attachment(
    vault_root: &Path,
    req: &UploadAttachmentRequest,
) -> Result<UploadAttachmentResult, String> {
    run_blocking_async(upload_attachment_async(vault_root, req))
}

pub async fn upload_attachment_async(
    vault_root: &Path,
    req: &UploadAttachmentRequest,
) -> Result<UploadAttachmentResult, String> {
    let client = build_attachment_client()?;
    upload_attachment_with_client(&client, vault_root, req).await
}

struct TempSnapshotGuard {
    path: std::path::PathBuf,
}

impl Drop for TempSnapshotGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Copies `source` into a private temporary snapshot file in `std::env::temp_dir()` using
/// bounded `64 KiB` chunks while computing `(file_len, sha256_hex)` in a single pass.
/// Ensures the HTTP upload streams from an immutable snapshot rather than reopening a mutable path.
fn snapshot_and_hash_file_streaming(
    source: &Path,
) -> Result<(TempSnapshotGuard, u64, String), String> {
    let mut src = std::fs::File::open(source).map_err(|e| format!("upload failed: {e}"))?;
    let snap_path = std::env::temp_dir().join(format!(".upload-snap-{}", Uuid::new_v4().simple()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut dst = opts
        .open(&snap_path)
        .map_err(|e| format!("upload failed: {e}"))?;
    // Construct the cleanup guard only after `create_new` succeeds so a failed open
    // can never delete a pre-existing file on a name collision.
    let guard = TempSnapshotGuard { path: snap_path };

    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; UPLOAD_STREAM_CHUNK_BYTES];
    let mut total: u64 = 0;
    loop {
        let n = src
            .read(&mut buf)
            .map_err(|e| format!("upload failed: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        dst.write_all(&buf[..n])
            .map_err(|e| format!("upload failed: {e}"))?;
        total = total.saturating_add(n as u64);
    }
    dst.flush().map_err(|e| format!("upload failed: {e}"))?;
    Ok((guard, total, hex::encode(hasher.finalize())))
}

/// Computes `(file_len, sha256_hex)` by streaming the file in bounded `64 KiB` chunks
/// without loading the entire attachment into memory.
fn hash_file_streaming(path: &Path) -> Result<(u64, String), String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("upload failed: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; UPLOAD_STREAM_CHUNK_BYTES];
    let mut total: u64 = 0;
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("upload failed: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total = total.saturating_add(n as u64);
    }
    Ok((total, hex::encode(hasher.finalize())))
}

pub async fn upload_attachment_with_client(
    client: &Client,
    vault_root: &Path,
    req: &UploadAttachmentRequest,
) -> Result<UploadAttachmentResult, String> {
    upload_attachment_with_client_and_hook(client, vault_root, req, || {}).await
}

async fn upload_attachment_with_client_and_hook<F>(
    client: &Client,
    vault_root: &Path,
    req: &UploadAttachmentRequest,
    before_send_hook: F,
) -> Result<UploadAttachmentResult, String>
where
    F: FnOnce(),
{
    let full = validate_rel_path(vault_root, &req.rel_path)?;
    let meta_before =
        std::fs::symlink_metadata(&full).map_err(|e| format!("upload failed: {e}"))?;
    if meta_before.file_type().is_symlink() || !meta_before.is_file() {
        return Err("upload failed: source is not a plain file".to_string());
    }
    let (snapshot, file_len, full_sha) = snapshot_and_hash_file_streaming(&full)?;
    if let Some(exp_size) = req.expected_size {
        if file_len == 0 && exp_size > 0 {
            return Err(format!("file is empty, intent declared {exp_size}"));
        }
        if file_len != exp_size {
            return Err(format!(
                "size is {file_len} bytes, intent declared {exp_size}"
            ));
        }
    }
    if let Some(exp_sha) = req.expected_sha256.as_deref() {
        if !full_sha.eq_ignore_ascii_case(exp_sha) {
            return Err(MSG_FILE_CHANGED_DURING_UPLOAD.to_string());
        }
    }

    let (range_start, total_len) = match req.range {
        Some((start, end)) => {
            if start > end || end > file_len {
                return Err(format!(
                    "range {start}..{end} is outside {} ({file_len} bytes)",
                    req.rel_path
                ));
            }
            (start, end - start)
        }
        None => (0u64, file_len),
    };

    validate_http_url(&req.url)?;
    let method_str = req.method.as_deref().unwrap_or("PUT");
    let method = Method::from_bytes(method_str.as_bytes())
        .map_err(|_| format!("invalid HTTP method: {method_str}"))?;
    let headers = build_header_map(&req.headers, "upload failed")?;

    before_send_hook();

    // Stream from the immutable snapshot file in bounded 64 KiB chunks starting at `range_start`.
    // Note: `yielded` tracks bytes yielded from the snapshot stream to the HTTP transport, not
    // kernel/socket-acknowledged transmission.
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let mut async_file = tokio::fs::File::open(&snapshot.path)
        .await
        .map_err(|e| format!("upload failed: {e}"))?;
    if range_start > 0 {
        async_file
            .seek(std::io::SeekFrom::Start(range_start))
            .await
            .map_err(|e| format!("upload failed: {e}"))?;
    }

    let yielded = Arc::new(AtomicU64::new(0));
    let yielded_counter = Arc::clone(&yielded);
    let body_stream = stream::unfold(
        (async_file, total_len, yielded_counter),
        |(mut file, remaining, counter)| async move {
            if remaining == 0 {
                return None;
            }
            let to_read = (UPLOAD_STREAM_CHUNK_BYTES as u64).min(remaining) as usize;
            let mut buf = vec![0u8; to_read];
            match file.read(&mut buf).await {
                Ok(0) => None,
                Ok(n) => {
                    buf.truncate(n);
                    counter.fetch_add(n as u64, Ordering::SeqCst);
                    Some((
                        Ok::<Vec<u8>, std::io::Error>(buf),
                        (file, remaining - n as u64, counter),
                    ))
                }
                Err(e) => Some((Err(e), (file, 0, counter))),
            }
        },
    );

    let resp = client
        .request(method, &req.url)
        .headers(headers)
        .header(reqwest::header::CONTENT_LENGTH, total_len)
        .body(Body::wrap_stream(body_stream))
        .send()
        .await
        .map_err(|e| format!("upload failed: {e}"))?;

    let bytes_yielded = yielded.load(Ordering::SeqCst);
    if bytes_yielded < total_len {
        return Err(format!(
            "upload failed: the server answered before all {total_len} bytes of {} were sent",
            req.rel_path
        ));
    }

    let status = resp.status();
    if !status.is_success() {
        let reason = status.canonical_reason().unwrap_or("");
        return Err(format!("upload failed: HTTP {} {reason}", status.as_u16()));
    }

    // Re-verify source file length and full-file SHA-256 (streaming) after upload so even a
    // same-size edit between validation and transmission is rejected as `file changed during upload`.
    let meta_after =
        std::fs::symlink_metadata(&full).map_err(|_| MSG_FILE_CHANGED_DURING_UPLOAD.to_string())?;
    if meta_after.file_type().is_symlink()
        || !meta_after.is_file()
        || meta_after.len() != meta_before.len()
    {
        return Err(MSG_FILE_CHANGED_DURING_UPLOAD.to_string());
    }
    let (after_len, after_sha) =
        hash_file_streaming(&full).map_err(|_| MSG_FILE_CHANGED_DURING_UPLOAD.to_string())?;
    if after_len != file_len || !after_sha.eq_ignore_ascii_case(&full_sha) {
        return Err(MSG_FILE_CHANGED_DURING_UPLOAD.to_string());
    }

    Ok(UploadAttachmentResult {
        status: status.as_u16(),
        bytes_sent: total_len,
        sha256: full_sha,
    })
}

/// Matches original `Ut(p)` (`index-DmslMJJJ.js` `@811041`).
fn is_attachments_path(rel_path: &str) -> bool {
    rel_path == "attachments" || rel_path.starts_with("attachments/")
}

pub fn download_attachment(
    vault_root: &Path,
    req: &DownloadAttachmentRequest,
) -> Result<DownloadAttachmentResult, String> {
    run_blocking_async(download_attachment_async(vault_root, req))
}

pub async fn download_attachment_async(
    vault_root: &Path,
    req: &DownloadAttachmentRequest,
) -> Result<DownloadAttachmentResult, String> {
    let client = build_attachment_client()?;
    download_attachment_with_client(&client, vault_root, req).await
}

pub async fn download_attachment_with_client(
    client: &Client,
    vault_root: &Path,
    req: &DownloadAttachmentRequest,
) -> Result<DownloadAttachmentResult, String> {
    let norm = req.rel_path.replace('\\', "/");
    if !req.tree {
        // When `tree == false`, original caller enforces `attachments/...` scope.
        if !is_attachments_path(&norm) || norm == "attachments" {
            return Err(MSG_INVALID_ATTACHMENT_SEGMENT.to_string());
        }
    }
    let full = validate_rel_path(vault_root, &req.rel_path)?;
    if let Ok(meta) = std::fs::symlink_metadata(&full) {
        if meta.file_type().is_symlink() {
            return Err("refusing to write attachment through a symlink".to_string());
        }
    }

    validate_http_url(&req.url)?;
    let headers = build_header_map(&req.headers, "download failed")?;
    let resp = client
        .get(&req.url)
        .headers(headers)
        .send()
        .await
        .map_err(|e| format!("download failed: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        let reason = status.canonical_reason().unwrap_or("");
        return Err(format!(
            "download failed: HTTP {} {reason}",
            status.as_u16()
        ));
    }

    let parent = full
        .parent()
        .ok_or_else(|| "download failed: target has no parent directory".to_string())?;
    std::fs::create_dir_all(parent).map_err(|e| format!("download failed: {e}"))?;
    let tmp = parent.join(format!(".dl-tmp-{}", Uuid::new_v4().simple()));

    let stream_res = async {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| format!("download failed: {e}"))?;
        let mut hasher = Sha256::new();
        let mut written: u64 = 0;
        let mut body_stream = resp.bytes_stream();
        while let Some(chunk_res) = body_stream.next().await {
            let chunk = chunk_res.map_err(|e| format!("download failed: {e}"))?;
            written = written.saturating_add(chunk.len() as u64);
            if written > MAX_HTTP_RESPONSE_BYTES as u64 {
                return Err(
                    "download failed: HTTP response exceeds maximum allowed size".to_string(),
                );
            }
            hasher.update(&chunk);
            f.write_all(&chunk)
                .map_err(|e| format!("download failed: {e}"))?;
        }
        f.sync_all().map_err(|e| format!("download failed: {e}"))?;
        let actual_sha = hex::encode(hasher.finalize());
        if let Some(exp_sha) = req.expected_sha256.as_deref() {
            if !actual_sha.eq_ignore_ascii_case(exp_sha) {
                return Err(format!(
                    "download failed: downloaded bytes hash to {actual_sha}, expected {exp_sha}"
                ));
            }
        }
        Ok((written, actual_sha))
    }
    .await;

    let (bytes_written, actual_sha) = match stream_res {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };

    if let Err(e) = std::fs::rename(&tmp, &full) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("download failed: {e}"));
    }

    Ok(DownloadAttachmentResult {
        bytes_written,
        sha256: actual_sha,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use tempfile::TempDir;

    fn build_g1_frame(header_json: &[u8], chunks: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(header_json.len() as u32).to_le_bytes());
        out.extend_from_slice(header_json);
        for c in chunks {
            out.extend_from_slice(c);
        }
        out
    }

    #[test]
    fn delete_files_batch_enforces_64_cap_and_base_sha_guard() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_path(&tmp.path().join("idx.db")).unwrap();

        let too_many: Vec<_> = (0..65)
            .map(|i| DeleteFileItem {
                path: format!("f{i}.md"),
                doc_id: None,
                if_at_base_of: None,
            })
            .collect();
        assert_eq!(
            delete_files_batch(tmp.path(), &mut db, &too_many, false).unwrap_err(),
            MSG_DELETE_BATCH_TOO_LARGE
        );

        std::fs::write(tmp.path().join("ok.md"), b"clean").unwrap();
        std::fs::write(tmp.path().join("edited.md"), b"local edit").unwrap();
        let clean_sha = sha256_hex(b"clean");
        let old_sha = sha256_hex(b"server base");
        db.conn()
            .execute(
                "INSERT INTO yjs_disk_base (doc_id, sha256, updated_at) VALUES ('d1', ?1, 1), ('d2', ?2, 1)",
                params![clean_sha, old_sha],
            )
            .unwrap();

        let res = delete_files_batch(
            tmp.path(),
            &mut db,
            &[
                DeleteFileItem {
                    path: "ok.md".to_string(),
                    doc_id: Some("d1".to_string()),
                    if_at_base_of: Some("d1".to_string()),
                },
                DeleteFileItem {
                    path: "edited.md".to_string(),
                    doc_id: Some("d2".to_string()),
                    if_at_base_of: Some("d2".to_string()),
                },
            ],
            false,
        )
        .unwrap();
        assert_eq!(res[0].error, None);
        assert!(!tmp.path().join("ok.md").exists());
        assert!(res[1].error.is_some());
        assert!(tmp.path().join("edited.md").exists());
    }

    #[test]
    fn bootstrap_g1_frame_decodes_writes_and_indexes() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_path(&tmp.path().join("idx.db")).unwrap();

        let content = b"# Bootstrapped\n";
        let snap = b"\x00\x01\x02";
        let sv = b"\x03\x04";
        let hdr = serde_json::json!({
            "expectedEpoch": 1,
            "entries": [{
                "docId": "boot-1",
                "relPath": "boot.md",
                "contentLen": content.len(),
                "snapshotLen": snap.len(),
                "stateVectorLen": sv.len(),
            }]
        });
        let frame = build_g1_frame(
            serde_json::to_vec(&hdr).unwrap().as_slice(),
            &[content, snap, sv],
        );
        let (_parsed_hdr, decoded) = decode_bootstrap_frame(&frame).unwrap();
        let res = apply_bootstrap_batch(tmp.path(), &mut db, &decoded).unwrap();
        assert_eq!(res.applied, 1);
        assert_eq!(std::fs::read(tmp.path().join("boot.md")).unwrap(), content);

        // Truncated frame is rejected.
        assert!(decode_bootstrap_frame(&frame[..frame.len() - 1]).is_err());
    }

    #[test]
    fn upload_and_download_attachment_work_against_local_http_fixture() {
        let tmp = TempDir::new().unwrap();
        let att_dir = tmp.path().join("attachments");
        std::fs::create_dir_all(&att_dir).unwrap();
        let body = b"hello attachment";
        let sha = sha256_hex(body);
        std::fs::write(att_dir.join("a.bin"), body).unwrap();

        // Rejects SHA mismatch before network transfer.
        assert_eq!(
            upload_attachment(
                tmp.path(),
                &UploadAttachmentRequest {
                    rel_path: "attachments/a.bin".to_string(),
                    url: "http://127.0.0.1:1/put".to_string(),
                    method: Some("PUT".to_string()),
                    headers: HashMap::new(),
                    range: None,
                    expected_sha256: Some("00".repeat(32)),
                    expected_size: Some(body.len() as u64),
                    expected_epoch: None,
                },
            )
            .unwrap_err(),
            MSG_FILE_CHANGED_DURING_UPLOAD
        );

        // Mock HTTP server for upload (200) and download (200 + 404).
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            for idx in 0..2 {
                let (mut s, _) = listener.accept().unwrap();
                // Drain full HTTP request head + Content-Length body before responding
                // so Linux does not send TCP RST on close (os error 104).
                let mut req = Vec::new();
                let mut chunk = [0u8; 4096];
                let mut content_len = 0usize;
                let mut header_end = None;
                loop {
                    let n = s.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&chunk[..n]);
                    if header_end.is_none() {
                        if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = Some(pos + 4);
                            let head = String::from_utf8_lossy(&req[..pos]);
                            for line in head.lines() {
                                if let Some(v) = line.strip_prefix("Content-Length: ") {
                                    content_len = v.trim().parse::<usize>().unwrap_or(0);
                                }
                            }
                        }
                    }
                    if let Some(end) = header_end {
                        if req.len() >= end + content_len {
                            break;
                        }
                    }
                }
                if idx == 0 {
                    s.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .unwrap();
                } else {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    s.write_all(resp.as_bytes()).unwrap();
                    s.write_all(body).unwrap();
                }
                let _ = s.flush();
                let _ = s.shutdown(std::net::Shutdown::Write);
            }
        });

        let up = upload_attachment(
            tmp.path(),
            &UploadAttachmentRequest {
                rel_path: "attachments/a.bin".to_string(),
                url: format!("http://127.0.0.1:{port}/up"),
                method: Some("PUT".to_string()),
                headers: HashMap::new(),
                range: Some((0, body.len() as u64)),
                expected_sha256: Some(sha.clone()),
                expected_size: Some(body.len() as u64),
                expected_epoch: None,
            },
        )
        .unwrap();
        assert_eq!(up.status, 200);
        assert_eq!(up.bytes_sent, body.len() as u64);

        let dl = download_attachment(
            tmp.path(),
            &DownloadAttachmentRequest {
                url: format!("http://127.0.0.1:{port}/dl"),
                rel_path: "attachments/b.bin".to_string(),
                headers: HashMap::new(),
                expected_sha256: Some(sha.clone()),
                tree: false,
                expected_epoch: None,
            },
        )
        .unwrap();
        assert_eq!(dl.bytes_written, body.len() as u64);
        assert_eq!(
            std::fs::read(tmp.path().join("attachments/b.bin")).unwrap(),
            body
        );
        server.join().unwrap();
    }

    #[test]
    fn delete_files_batch_respects_allow_excluded_against_benaiosignore() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_path(&tmp.path().join("idx.db")).unwrap();
        std::fs::write(tmp.path().join(".benaiosignore"), "private/\n*.secret\n").unwrap();
        std::fs::create_dir_all(tmp.path().join("private")).unwrap();
        std::fs::write(tmp.path().join("private/a.md"), b"hidden").unwrap();
        std::fs::write(tmp.path().join("note.secret"), b"secret").unwrap();

        let items = vec![
            DeleteFileItem {
                path: "private/a.md".to_string(),
                doc_id: None,
                if_at_base_of: None,
            },
            DeleteFileItem {
                path: "note.secret".to_string(),
                doc_id: None,
                if_at_base_of: None,
            },
        ];

        // allowExcluded = false must refuse excluded paths.
        let blocked = delete_files_batch(tmp.path(), &mut db, &items, false).unwrap();
        assert!(blocked[0]
            .error
            .as_deref()
            .unwrap()
            .starts_with(MSG_PATH_EXCLUDED_BY_RULES));
        assert!(blocked[1]
            .error
            .as_deref()
            .unwrap()
            .starts_with(MSG_PATH_EXCLUDED_BY_RULES));
        assert!(tmp.path().join("private/a.md").exists());
        assert!(tmp.path().join("note.secret").exists());

        // allowExcluded = true deletes them.
        let allowed = delete_files_batch(tmp.path(), &mut db, &items, true).unwrap();
        assert_eq!(allowed[0].error, None);
        assert_eq!(allowed[1].error, None);
        assert!(!tmp.path().join("private/a.md").exists());
        assert!(!tmp.path().join("note.secret").exists());
    }

    #[test]
    fn materialize_notes_batch_index_only_reindexes_existing_and_errors_on_missing() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_path(&tmp.path().join("idx.db")).unwrap();
        std::fs::write(tmp.path().join("existing.md"), b"# Renamed Note\n").unwrap();

        let res = materialize_notes_batch(
            tmp.path(),
            &mut db,
            &[
                MaterializeNoteItem {
                    rel_path: "existing.md".to_string(),
                    doc_id: Some("doc-1".to_string()),
                },
                MaterializeNoteItem {
                    rel_path: "missing.md".to_string(),
                    doc_id: Some("doc-2".to_string()),
                },
            ],
            true,
        )
        .unwrap();
        assert_eq!(res[0].error, None);
        assert!(res[1].error.is_some());
        assert!(!tmp.path().join("missing.md").exists());
    }

    #[test]
    fn download_attachment_enforces_tree_scope_and_original_sha_error_format() {
        let tmp = TempDir::new().unwrap();
        // tree == false rejects paths outside attachments/.
        assert_eq!(
            download_attachment(
                tmp.path(),
                &DownloadAttachmentRequest {
                    url: "http://127.0.0.1:1/x".to_string(),
                    rel_path: "notes/diagram.png".to_string(),
                    headers: HashMap::new(),
                    expected_sha256: None,
                    tree: false,
                    expected_epoch: None,
                },
            )
            .unwrap_err(),
            MSG_INVALID_ATTACHMENT_SEGMENT
        );

        // tree == true allows vault-tree path, and SHA mismatch uses exact original format.
        let body = b"tree-bytes";
        let expected = "aa".repeat(32);
        let actual = sha256_hex(body);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut req = [0u8; 1024];
            let _ = s.read(&mut req);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            s.write_all(resp.as_bytes()).unwrap();
            s.write_all(body).unwrap();
            let _ = s.flush();
            let _ = s.shutdown(std::net::Shutdown::Write);
        });

        let err = download_attachment(
            tmp.path(),
            &DownloadAttachmentRequest {
                url: format!("http://127.0.0.1:{port}/tree"),
                rel_path: "assets/diagram.png".to_string(),
                headers: HashMap::new(),
                expected_sha256: Some(expected.clone()),
                tree: true,
                expected_epoch: None,
            },
        )
        .unwrap_err();
        assert_eq!(
            err,
            format!("download failed: downloaded bytes hash to {actual}, expected {expected}")
        );
        assert!(!tmp.path().join("assets/diagram.png").exists());
        server.join().unwrap();
    }

    #[test]
    fn download_attachment_handles_chunked_and_redirects() {
        let tmp = TempDir::new().unwrap();
        let body = b"hello world";
        let sha = sha256_hex(body);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            // 1. 302 redirect to /final
            let (mut s1, _) = listener.accept().unwrap();
            let mut req = [0u8; 2048];
            let _ = s1.read(&mut req);
            let redir = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/final\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            s1.write_all(redir.as_bytes()).unwrap();
            let _ = s1.flush();
            let _ = s1.shutdown(std::net::Shutdown::Write);

            // 2. Chunked final response
            let (mut s2, _) = listener.accept().unwrap();
            let _ = s2.read(&mut req);
            s2.write_all(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
            )
            .unwrap();
            let _ = s2.flush();
            let _ = s2.shutdown(std::net::Shutdown::Write);
        });

        let dl = download_attachment(
            tmp.path(),
            &DownloadAttachmentRequest {
                url: format!("http://127.0.0.1:{port}/start"),
                rel_path: "attachments/redir.txt".to_string(),
                headers: HashMap::new(),
                expected_sha256: Some(sha),
                tree: false,
                expected_epoch: None,
            },
        )
        .unwrap();
        assert_eq!(dl.bytes_written, body.len() as u64);
        assert_eq!(
            std::fs::read(tmp.path().join("attachments/redir.txt")).unwrap(),
            body
        );
        server.join().unwrap();
    }

    #[test]
    fn upload_attachment_enforces_recovered_validation_errors() {
        let tmp = TempDir::new().unwrap();
        let att_dir = tmp.path().join("attachments");
        std::fs::create_dir_all(&att_dir).unwrap();
        std::fs::write(att_dir.join("empty.bin"), b"").unwrap();
        std::fs::write(att_dir.join("data.bin"), b"abcdef").unwrap();

        let empty_err = upload_attachment(
            tmp.path(),
            &UploadAttachmentRequest {
                rel_path: "attachments/empty.bin".to_string(),
                url: "http://127.0.0.1:1/put".to_string(),
                method: Some("PUT".to_string()),
                headers: HashMap::new(),
                range: None,
                expected_sha256: None,
                expected_size: Some(10),
                expected_epoch: None,
            },
        )
        .unwrap_err();
        assert_eq!(empty_err, "file is empty, intent declared 10");

        let size_err = upload_attachment(
            tmp.path(),
            &UploadAttachmentRequest {
                rel_path: "attachments/data.bin".to_string(),
                url: "http://127.0.0.1:1/put".to_string(),
                method: Some("PUT".to_string()),
                headers: HashMap::new(),
                range: None,
                expected_sha256: None,
                expected_size: Some(99),
                expected_epoch: None,
            },
        )
        .unwrap_err();
        assert_eq!(size_err, "size is 6 bytes, intent declared 99");

        let range_err = upload_attachment(
            tmp.path(),
            &UploadAttachmentRequest {
                rel_path: "attachments/data.bin".to_string(),
                url: "http://127.0.0.1:1/put".to_string(),
                method: Some("PUT".to_string()),
                headers: HashMap::new(),
                range: Some((2, 10)),
                expected_sha256: None,
                expected_size: Some(6),
                expected_epoch: None,
            },
        )
        .unwrap_err();
        assert_eq!(
            range_err,
            "range 2..10 is outside attachments/data.bin (6 bytes)"
        );

        let method_err = upload_attachment(
            tmp.path(),
            &UploadAttachmentRequest {
                rel_path: "attachments/data.bin".to_string(),
                url: "http://127.0.0.1:1/put".to_string(),
                method: Some("BAD METHOD".to_string()),
                headers: HashMap::new(),
                range: None,
                expected_sha256: None,
                expected_size: None,
                expected_epoch: None,
            },
        )
        .unwrap_err();
        assert_eq!(method_err, "invalid HTTP method: BAD METHOD");
    }

    #[tokio::test]
    async fn upload_and_download_attachment_work_over_local_https_tls() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio_rustls::TlsAcceptor;

        ensure_ring_provider();
        let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
        let cert_der = certified.cert.der().clone();
        let key_der =
            rustls::pki_types::PrivateKeyDer::Pkcs8(certified.key_pair.serialize_der().into());
        #[allow(deprecated)]
        let server_cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert_der.clone()], key_der)
        .unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(server_cfg));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let payload = b"tls-secret-attachment".to_vec();
        let sha = sha256_hex(&payload);
        let dl_payload = payload.clone();

        let server_task = tokio::spawn(async move {
            for idx in 0..2 {
                let (tcp, _) = listener.accept().await.unwrap();
                let mut tls = acceptor.accept(tcp).await.unwrap();
                let mut buf = vec![0u8; 4096];
                let _ = tls.read(&mut buf).await;
                if idx == 0 {
                    tls.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await
                    .unwrap();
                } else {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        dl_payload.len()
                    );
                    tls.write_all(hdr.as_bytes()).await.unwrap();
                    tls.write_all(&dl_payload).await.unwrap();
                }
                let _ = tls.shutdown().await;
            }
        });

        let root_cert = reqwest::Certificate::from_der(cert_der.as_ref()).unwrap();
        let client = Client::builder()
            .add_root_certificate(root_cert)
            .resolve("localhost", format!("127.0.0.1:{port}").parse().unwrap())
            .build()
            .unwrap();

        let tmp = TempDir::new().unwrap();
        let att_dir = tmp.path().join("attachments");
        std::fs::create_dir_all(&att_dir).unwrap();
        std::fs::write(att_dir.join("tls.bin"), &payload).unwrap();

        let up = upload_attachment_with_client(
            &client,
            tmp.path(),
            &UploadAttachmentRequest {
                rel_path: "attachments/tls.bin".to_string(),
                url: format!("https://localhost:{port}/up"),
                method: Some("PUT".to_string()),
                headers: HashMap::new(),
                range: None,
                expected_sha256: Some(sha.clone()),
                expected_size: Some(payload.len() as u64),
                expected_epoch: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(up.status, 200);
        assert_eq!(up.bytes_sent, payload.len() as u64);

        let dl = download_attachment_with_client(
            &client,
            tmp.path(),
            &DownloadAttachmentRequest {
                url: format!("https://localhost:{port}/dl"),
                rel_path: "attachments/tls-out.bin".to_string(),
                headers: HashMap::new(),
                expected_sha256: Some(sha),
                tree: false,
                expected_epoch: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(dl.bytes_written, payload.len() as u64);
        assert_eq!(
            std::fs::read(tmp.path().join("attachments/tls-out.bin")).unwrap(),
            payload
        );
        server_task.await.unwrap();
    }

    #[tokio::test]
    async fn upload_attachment_streams_multiple_chunks_with_range_and_sha() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let tmp = TempDir::new().unwrap();
        let att_dir = tmp.path().join("attachments");
        std::fs::create_dir_all(&att_dir).unwrap();
        let full_data: Vec<u8> = (0u32..160_000).map(|i| (i % 251) as u8).collect();
        let full_sha = sha256_hex(&full_data);
        std::fs::write(att_dir.join("multi.bin"), &full_data).unwrap();

        let start = 10_000usize;
        let end = 150_000usize;
        let expected_slice = full_data[start..end].to_vec();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server_task = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 8192];
            let mut header_end = None;
            let mut content_len = 0usize;
            loop {
                let n = s.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
                if header_end.is_none() {
                    if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        let head = String::from_utf8_lossy(&req[..pos]);
                        for line in head.lines() {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    content_len = v.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                    }
                }
                if let Some(he) = header_end {
                    if req.len() >= he + content_len {
                        break;
                    }
                }
            }
            let he = header_end.unwrap();
            let body = req[he..he + content_len].to_vec();
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
            let _ = s.shutdown().await;
            body
        });

        let client = build_attachment_client().unwrap();
        let res = upload_attachment_with_client(
            &client,
            tmp.path(),
            &UploadAttachmentRequest {
                rel_path: "attachments/multi.bin".to_string(),
                url: format!("http://127.0.0.1:{port}/range-put"),
                method: Some("PUT".to_string()),
                headers: HashMap::new(),
                range: Some((start as u64, end as u64)),
                expected_sha256: Some(full_sha.clone()),
                expected_size: Some(full_data.len() as u64),
                expected_epoch: None,
            },
        )
        .await
        .unwrap();

        let received = server_task.await.unwrap();
        assert_eq!(res.status, 200);
        assert_eq!(res.bytes_sent, (end - start) as u64);
        assert_eq!(res.sha256, full_sha);
        assert_eq!(received, expected_slice);
    }

    #[tokio::test]
    async fn upload_attachment_detects_early_server_response_before_full_body() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let tmp = TempDir::new().unwrap();
        let att_dir = tmp.path().join("attachments");
        std::fs::create_dir_all(&att_dir).unwrap();
        // Use a multi-megabyte payload so the server reliably replies while chunks remain.
        let large_len = 8 * 1024 * 1024usize;
        let large_data = vec![b'X'; large_len];
        std::fs::write(att_dir.join("large.bin"), &large_data).unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server_task = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let mut head = Vec::new();
            loop {
                let n = s.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                head.extend_from_slice(&buf[..n]);
                if head.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            // Reply immediately before consuming the rest of the 8 MiB request body.
            // Hold the socket open briefly without draining so Linux does not emit TCP RST
            // before hyper finishes reading the early 200 OK response header.
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
            let _ = s.flush().await;
            tokio::time::sleep(Duration::from_millis(250)).await;
        });

        let client = build_attachment_client().unwrap();
        let err = upload_attachment_with_client(
            &client,
            tmp.path(),
            &UploadAttachmentRequest {
                rel_path: "attachments/large.bin".to_string(),
                url: format!("http://127.0.0.1:{port}/early"),
                method: Some("PUT".to_string()),
                headers: HashMap::new(),
                range: None,
                expected_sha256: None,
                expected_size: Some(large_len as u64),
                expected_epoch: None,
            },
        )
        .await
        .unwrap_err();
        server_task.await.unwrap();
        assert_eq!(
            err,
            format!(
                "upload failed: the server answered before all {large_len} bytes of attachments/large.bin were sent"
            )
        );
    }

    #[tokio::test]
    async fn upload_attachment_rejects_same_size_mutation_and_sends_snapshot_bytes() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let tmp = TempDir::new().unwrap();
        let att_dir = tmp.path().join("attachments");
        std::fs::create_dir_all(&att_dir).unwrap();
        let target = att_dir.join("race.bin");
        let original = b"ORIGINAL_BYTES_12345".to_vec();
        let mutated = b"MUTATED__BYTES_12345".to_vec();
        assert_eq!(original.len(), mutated.len());
        let original_sha = sha256_hex(&original);
        std::fs::write(&target, &original).unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server_task = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            let mut header_end = None;
            let mut content_len = 0usize;
            loop {
                let n = s.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
                if header_end.is_none() {
                    if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        let head = String::from_utf8_lossy(&req[..pos]);
                        for line in head.lines() {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    content_len = v.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                    }
                }
                if let Some(he) = header_end {
                    if req.len() >= he + content_len {
                        break;
                    }
                }
            }
            let he = header_end.unwrap();
            let body = req[he..he + content_len].to_vec();
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
            let _ = s.shutdown().await;
            body
        });

        let client = build_attachment_client().unwrap();
        let target_for_hook = target.clone();
        let mutated_for_hook = mutated.clone();
        let err = upload_attachment_with_client_and_hook(
            &client,
            tmp.path(),
            &UploadAttachmentRequest {
                rel_path: "attachments/race.bin".to_string(),
                url: format!("http://127.0.0.1:{port}/race"),
                method: Some("PUT".to_string()),
                headers: HashMap::new(),
                range: None,
                expected_sha256: Some(original_sha),
                expected_size: Some(original.len() as u64),
                expected_epoch: None,
            },
            move || {
                // Same-size 1-byte/content mutation after snapshot validation, before send.
                std::fs::write(&target_for_hook, &mutated_for_hook).unwrap();
            },
        )
        .await
        .unwrap_err();

        let received = server_task.await.unwrap();
        assert_eq!(err, MSG_FILE_CHANGED_DURING_UPLOAD);
        // Because streaming reads from the immutable snapshot, the server never saw mutated bytes.
        assert_eq!(received, original);
    }

    #[cfg(unix)]
    #[test]
    fn snapshot_and_hash_creates_owner_only_temp_file_and_cleans_up_on_drop() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("private.bin");
        let data = b"sensitive attachment bytes";
        std::fs::write(&src, data).unwrap();

        let (guard, len, sha) = snapshot_and_hash_file_streaming(&src).unwrap();
        let snap_path = guard.path.clone();
        assert_eq!(len, data.len() as u64);
        assert_eq!(sha, sha256_hex(data));
        let mode = std::fs::metadata(&snap_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        drop(guard);
        assert!(!snap_path.exists());
    }

    #[test]
    fn delete_files_batch_fails_closed_on_invalid_utf8_ignore_file() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_path(&tmp.path().join("idx.db")).unwrap();
        std::fs::write(tmp.path().join(".benaiosignore"), [0xff, 0xfe, 0x80]).unwrap();
        std::fs::write(tmp.path().join("keep.md"), b"do not delete").unwrap();

        let res = delete_files_batch(
            tmp.path(),
            &mut db,
            &[DeleteFileItem {
                path: "keep.md".to_string(),
                doc_id: None,
                if_at_base_of: None,
            }],
            false,
        )
        .unwrap();
        assert!(res[0]
            .error
            .as_deref()
            .unwrap()
            .contains("failed to read .benaiosignore"));
        assert!(tmp.path().join("keep.md").exists());
    }

    #[cfg(unix)]
    #[test]
    fn delete_files_batch_fails_closed_on_symlinked_ignore_file() {
        let tmp = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let mut db = Database::open_path(&tmp.path().join("idx.db")).unwrap();
        let ext_ignore = outside.path().join("rules");
        std::fs::write(&ext_ignore, b"").unwrap();
        std::os::unix::fs::symlink(&ext_ignore, tmp.path().join(".benaiosignore")).unwrap();
        std::fs::write(tmp.path().join("keep.md"), b"do not delete").unwrap();

        let res = delete_files_batch(
            tmp.path(),
            &mut db,
            &[DeleteFileItem {
                path: "keep.md".to_string(),
                doc_id: None,
                if_at_base_of: None,
            }],
            false,
        )
        .unwrap();
        assert_eq!(
            res[0].error.as_deref(),
            Some(".benaiosignore is not a plain file")
        );
        assert!(tmp.path().join("keep.md").exists());

        // allowExcluded = true bypasses the rules file check.
        let allowed = delete_files_batch(
            tmp.path(),
            &mut db,
            &[DeleteFileItem {
                path: "keep.md".to_string(),
                doc_id: None,
                if_at_base_of: None,
            }],
            true,
        )
        .unwrap();
        assert_eq!(allowed[0].error, None);
        assert!(!tmp.path().join("keep.md").exists());
    }
}
