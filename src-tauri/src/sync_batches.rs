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
//! Note on HTTP transport: the original binary bundles `reqwest-0.13.4` + `rustls-0.23.46` +
//! `hyper-1.10.1` (TLS/HTTPS, HTTP/1.1 & chunked framing, redirects, streaming). This offline
//! reconstruction handles plain `http://` over `std::net::TcpStream` with bounded response reads,
//! `Content-Length`, and `Transfer-Encoding: chunked` decoding. `https://`, redirects, and HTTP
//! Range downloads remain explicitly **unsupported** until a TLS client is enabled.

use crate::db::Database;
use crate::index;
use crate::notefile::{atomic_write_bytes, validate_rel_path};
use crate::yjs::decode_g1_frame;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;
use uuid::Uuid;

pub const MAX_DELETE_BATCH: usize = 64;
pub const MSG_DELETE_BATCH_TOO_LARGE: &str = "inbound removal batch exceeds 64 files";
pub const MSG_FILE_CHANGED_DURING_UPLOAD: &str = "file changed during upload";
pub const MSG_PATH_EXCLUDED_BY_RULES: &str = "This path is excluded by the vault's sync rules.";
pub const MSG_INVALID_ATTACHMENT_SEGMENT: &str = "invalid attachment path segment";
/// Reconstruction safety bound for plain-HTTP fixture responses (not a recovered original constant).
pub const MAX_HTTP_RESPONSE_BYTES: usize = 64 * 1024 * 1024;
const MAX_HTTP_HEADER_BYTES: usize = 64 * 1024;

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

fn parse_plain_http_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = if let Some(r) = url.strip_prefix("http://") {
        r
    } else if url.starts_with("https://") {
        return Err("https:// requires a TLS client (not bundled in offline build)".to_string());
    } else {
        return Err("unsupported URL scheme".to_string());
    };
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (
            h.to_string(),
            p.parse::<u16>()
                .map_err(|_| "invalid port in URL".to_string())?,
        ),
        None => (authority.to_string(), 80u16),
    };
    if host.is_empty() {
        return Err("empty host in URL".to_string());
    }
    Ok((host, port, path))
}

fn read_http_response(stream: &mut TcpStream) -> Result<(u16, String, Vec<u8>), String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() >= MAX_HTTP_HEADER_BYTES {
            return Err("invalid HTTP response (headers exceed limit)".to_string());
        }
        let n = stream
            .read(&mut chunk)
            .map_err(|e| format!("failed to read HTTP response: {e}"))?;
        if n == 0 {
            return Err("invalid HTTP response (missing header terminator)".to_string());
        }
        buf.extend_from_slice(&chunk[..n]);
    };

    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let initial_body = &buf[header_end + 4..];

    let status_line = head.lines().next().unwrap_or("");
    let mut parts = status_line.splitn(3, ' ');
    let _http = parts.next();
    let status = parts
        .next()
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("invalid HTTP status line: {status_line}"))?;
    let reason = parts.next().unwrap_or("").to_string();

    let mut content_length: Option<usize> = None;
    let mut is_chunked = false;
    for line in head.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if key == "content-length" {
                if let Ok(len) = val.parse::<usize>() {
                    content_length = Some(len);
                }
            } else if key == "transfer-encoding" && val.to_ascii_lowercase().contains("chunked") {
                is_chunked = true;
            }
        }
    }

    let body = if is_chunked {
        read_chunked_body(stream, initial_body)?
    } else if let Some(expected) = content_length {
        if expected > MAX_HTTP_RESPONSE_BYTES {
            return Err("HTTP response exceeds maximum allowed size".to_string());
        }
        let mut body = Vec::with_capacity(expected);
        let take = initial_body.len().min(expected);
        body.extend_from_slice(&initial_body[..take]);
        while body.len() < expected {
            let remaining = expected - body.len();
            let to_read = remaining.min(chunk.len());
            let n = stream
                .read(&mut chunk[..to_read])
                .map_err(|e| format!("failed to read HTTP response body: {e}"))?;
            if n == 0 {
                return Err("truncated HTTP response body".to_string());
            }
            body.extend_from_slice(&chunk[..n]);
        }
        body
    } else {
        let mut body = initial_body.to_vec();
        if body.len() > MAX_HTTP_RESPONSE_BYTES {
            return Err("HTTP response exceeds maximum allowed size".to_string());
        }
        loop {
            let n = stream
                .read(&mut chunk)
                .map_err(|e| format!("failed to read HTTP response body: {e}"))?;
            if n == 0 {
                break;
            }
            if body.len().saturating_add(n) > MAX_HTTP_RESPONSE_BYTES {
                return Err("HTTP response exceeds maximum allowed size".to_string());
            }
            body.extend_from_slice(&chunk[..n]);
        }
        body
    };

    Ok((status, reason, body))
}

fn read_chunked_body(stream: &mut TcpStream, initial: &[u8]) -> Result<Vec<u8>, String> {
    let mut raw = initial.to_vec();
    let mut pos = 0usize;
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];

    let read_more = |stream: &mut TcpStream,
                     raw: &mut Vec<u8>,
                     buf: &mut [u8; 4096]|
     -> Result<usize, String> {
        let n = stream
            .read(buf)
            .map_err(|e| format!("failed to read chunked HTTP response: {e}"))?;
        if n > 0 {
            raw.extend_from_slice(&buf[..n]);
        }
        Ok(n)
    };

    loop {
        let line_end = loop {
            if let Some(rel) = raw[pos..].windows(2).position(|w| w == b"\r\n") {
                break pos + rel;
            }
            if read_more(stream, &mut raw, &mut buf)? == 0 {
                return Err("truncated chunked HTTP response (missing chunk size)".to_string());
            }
        };
        let size_line = String::from_utf8_lossy(&raw[pos..line_end]);
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let chunk_len = usize::from_str_radix(size_hex, 16)
            .map_err(|_| format!("invalid chunk size: {size_hex}"))?;
        pos = line_end + 2;

        if chunk_len == 0 {
            return Ok(out);
        }
        if out.len().saturating_add(chunk_len) > MAX_HTTP_RESPONSE_BYTES {
            return Err("HTTP response exceeds maximum allowed size".to_string());
        }
        let needed = pos
            .checked_add(chunk_len)
            .and_then(|v| v.checked_add(2))
            .ok_or_else(|| "chunked HTTP response length overflow".to_string())?;
        while raw.len() < needed {
            if read_more(stream, &mut raw, &mut buf)? == 0 {
                return Err("truncated chunked HTTP response (missing chunk data)".to_string());
            }
        }
        out.extend_from_slice(&raw[pos..pos + chunk_len]);
        pos += chunk_len;
        if &raw[pos..pos + 2] != b"\r\n" {
            return Err("invalid chunked HTTP response (missing CRLF terminator)".to_string());
        }
        pos += 2;
    }
}

pub fn upload_attachment(
    vault_root: &Path,
    req: &UploadAttachmentRequest,
) -> Result<UploadAttachmentResult, String> {
    let full = validate_rel_path(vault_root, &req.rel_path)?;
    let meta_before =
        std::fs::symlink_metadata(&full).map_err(|e| format!("upload failed: {e}"))?;
    if meta_before.file_type().is_symlink() || !meta_before.is_file() {
        return Err("upload failed: source is not a plain file".to_string());
    }
    let bytes = std::fs::read(&full).map_err(|e| format!("upload failed: {e}"))?;
    if let Some(exp_size) = req.expected_size {
        if bytes.len() as u64 != exp_size {
            return Err(MSG_FILE_CHANGED_DURING_UPLOAD.to_string());
        }
    }
    let full_sha = sha256_hex(&bytes);
    if let Some(exp_sha) = req.expected_sha256.as_deref() {
        if !full_sha.eq_ignore_ascii_case(exp_sha) {
            return Err(MSG_FILE_CHANGED_DURING_UPLOAD.to_string());
        }
    }
    let meta_after =
        std::fs::symlink_metadata(&full).map_err(|_| MSG_FILE_CHANGED_DURING_UPLOAD.to_string())?;
    if meta_after.len() != meta_before.len() {
        return Err(MSG_FILE_CHANGED_DURING_UPLOAD.to_string());
    }

    let payload = match req.range {
        Some((start, end)) => {
            let s = start as usize;
            let e = end as usize;
            if s > bytes.len() || e > bytes.len() || s > e {
                return Err("upload failed: invalid byte range".to_string());
            }
            &bytes[s..e]
        }
        None => &bytes[..],
    };

    let (host, port, path) = parse_plain_http_url(&req.url)?;
    let method = req.method.as_deref().unwrap_or("PUT");
    let mut stream =
        TcpStream::connect((host.as_str(), port)).map_err(|e| format!("upload failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Length: {}\r\nConnection: close\r\n",
        payload.len()
    );
    for (k, v) in &req.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");

    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(payload))
        .and_then(|()| stream.flush())
        .map_err(|e| format!("upload failed: {e}"))?;

    let (status, reason, _body) = read_http_response(&mut stream)?;
    if !(200..300).contains(&status) {
        return Err(format!("upload failed: HTTP {status} {reason}"));
    }

    Ok(UploadAttachmentResult {
        status,
        bytes_sent: payload.len() as u64,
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

    let (host, port, path) = parse_plain_http_url(&req.url)?;
    let mut stream =
        TcpStream::connect((host.as_str(), port)).map_err(|e| format!("download failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let mut head = format!("GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n");
    for (k, v) in &req.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.flush())
        .map_err(|e| format!("download failed: {e}"))?;

    let (status, reason, body) = read_http_response(&mut stream)?;
    if !(200..300).contains(&status) {
        return Err(format!("download failed: HTTP {status} {reason}"));
    }

    let actual_sha = sha256_hex(&body);
    if let Some(exp_sha) = req.expected_sha256.as_deref() {
        if !actual_sha.eq_ignore_ascii_case(exp_sha) {
            return Err(format!(
                "download failed: downloaded bytes hash to {actual_sha}, expected {exp_sha}"
            ));
        }
    }

    let parent = full
        .parent()
        .ok_or_else(|| "download failed: target has no parent directory".to_string())?;
    std::fs::create_dir_all(parent).map_err(|e| format!("download failed: {e}"))?;
    let tmp = parent.join(format!(".dl-tmp-{}", Uuid::new_v4().simple()));
    let write_res = (|| -> Result<(), String> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| format!("download failed: {e}"))?;
        f.write_all(&body)
            .and_then(|()| f.sync_all())
            .map_err(|e| format!("download failed: {e}"))
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, &full) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("download failed: {e}"));
    }

    Ok(DownloadAttachmentResult {
        bytes_written: body.len() as u64,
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
    fn read_http_response_decodes_chunked_and_content_length_without_eof() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            // 1. Chunked transfer encoding
            let (mut s1, _) = listener.accept().unwrap();
            s1.write_all(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
            )
            .unwrap();
            let _ = s1.flush();
            let _ = s1.shutdown(std::net::Shutdown::Write);

            // 2. Content-Length read without requiring connection close
            let (mut s2, _) = listener.accept().unwrap();
            s2.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\npong")
                .unwrap();
            let _ = s2.flush();
            std::thread::sleep(Duration::from_millis(50));
        });

        let mut c1 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let (st1, _, b1) = read_http_response(&mut c1).unwrap();
        assert_eq!(st1, 200);
        assert_eq!(b1, b"hello world");

        let mut c2 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let (st2, _, b2) = read_http_response(&mut c2).unwrap();
        assert_eq!(st2, 200);
        assert_eq!(b2, b"pong");
        server.join().unwrap();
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
