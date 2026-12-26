//! Stage 5.2 / 5.3 — Skills Discovery, Parsing, Synchronization & Managed-File Lifecycle (`src/skills_sync.rs`).
//!
//! Target discovery, path/size validation, scanning, folder/ZIP reading, device inspection,
//! plus atomic managed installation/replacement/rollback, ownership-checked removal/release,
//! and ZIP export backed by recovered `.rodata` strings and `index-DmslMJJJ.js` contracts.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::ZipArchive;

pub const MAX_SKILL_BYTES: u64 = 25 * 1024 * 1024;
pub const MAX_REL_PATH_LEN: usize = 240;
pub const MAX_COMPONENT_LEN: usize = 100;
pub const SKILL_MD_FILE: &str = "SKILL.md";
pub const MANAGED_MARKER_FILE: &str = ".benaios-managed.json";
pub const STAGING_PREFIX: &str = ".benaios-staging-";
pub const OLD_PREFIX: &str = ".benaios-old-";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillTarget {
    pub target: String,
    pub path: String,
    pub exists: bool,
    pub verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScannedSkill {
    pub name: String,
    pub path: String,
    pub target: String,
    pub has_skill_md: bool,
    pub description: Option<String>,
    pub managed: bool,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillFileEntry {
    pub rel_path: String,
    pub content: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ParsedSkillPackage {
    pub name: String,
    pub description: Option<String>,
    pub total_bytes: u64,
    pub files: Vec<SkillFileEntry>,
}

fn is_reserved_windows_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Enforces verified path-validation rules from `desktop` `.rodata` (`0x1bb0460`–`0x1bb0720`).
pub fn validate_skill_rel_path(rel: &str) -> Result<String, String> {
    if rel.is_empty() || rel.chars().count() > MAX_REL_PATH_LEN {
        return Err("path must be 1..=240 characters".to_string());
    }
    if rel.contains('\\') {
        return Err("backslash in path".to_string());
    }
    if rel.starts_with('/') {
        return Err("absolute path".to_string());
    }
    if rel.contains('\0') {
        return Err("character not allowed on every system".to_string());
    }

    let mut normalized = Vec::new();
    for comp in rel.split('/') {
        if comp.is_empty() {
            return Err("empty path component".to_string());
        }
        if comp == "." || comp == ".." {
            return Err("relative path component".to_string());
        }
        if comp.chars().count() > MAX_COMPONENT_LEN {
            return Err("path component over 100 characters".to_string());
        }
        if comp.starts_with('.') {
            return Err("hidden file or folder".to_string());
        }
        if comp.ends_with('.') || comp.ends_with(' ') {
            return Err("name ends in a dot or space".to_string());
        }
        if is_reserved_windows_name(comp) {
            return Err("reserved Windows device name".to_string());
        }
        if comp
            .chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        {
            return Err("character not allowed on every system".to_string());
        }
        normalized.push(comp);
    }

    Ok(normalized.join("/"))
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn real_non_symlink_dir_exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| !m.file_type().is_symlink() && m.is_dir())
        .unwrap_or(false)
}

/// Verified managed sync targets (`claude`, `agents`) from `index-DmslMJJJ.js` `Yme`/`Gme`.
pub fn skills_targets_for_home(home: &Path) -> Vec<SkillTarget> {
    let entries = [
        ("claude", ".claude/skills", true),
        ("agents", ".agents/skills", true),
    ];
    entries
        .into_iter()
        .map(|(target, rel, verified)| {
            let p = home.join(rel);
            SkillTarget {
                target: target.to_string(),
                path: p.to_string_lossy().to_string(),
                exists: real_non_symlink_dir_exists(&p),
                verified,
            }
        })
        .collect()
}

/// Device-wide scan roots including additional `.rodata` observed directories (marked inferred).
pub fn device_skill_roots_for_home(home: &Path) -> Vec<SkillTarget> {
    let entries = [
        ("claude", ".claude/skills", true),
        ("agents", ".agents/skills", true),
        ("codex", ".codex/skills", false),
        ("cursor", ".cursor/skills", false),
        ("gemini", ".gemini/skills", false),
        ("copilot", ".config/copilot/skills", false),
    ];
    entries
        .into_iter()
        .map(|(target, rel, verified)| {
            let p = home.join(rel);
            SkillTarget {
                target: target.to_string(),
                path: p.to_string_lossy().to_string(),
                exists: real_non_symlink_dir_exists(&p),
                verified,
            }
        })
        .collect()
}

pub fn skills_targets() -> Vec<SkillTarget> {
    home_dir()
        .map(|h| skills_targets_for_home(&h))
        .unwrap_or_default()
}

fn parse_skill_frontmatter(md: &str) -> Result<(Option<String>, Option<String>), String> {
    let trimmed = md.strip_prefix('\u{feff}').unwrap_or(md);
    if !trimmed.starts_with("---\n") && !trimmed.starts_with("---\r\n") {
        return Err("no_frontmatter".to_string());
    }
    let after = if let Some(r) = trimmed.strip_prefix("---\r\n") {
        r
    } else if let Some(r) = trimmed.strip_prefix("---\n") {
        r
    } else {
        return Err("no_frontmatter".to_string());
    };
    let end = after
        .find("\n---\n")
        .or_else(|| after.find("\n---\r\n"))
        .or_else(|| after.strip_suffix("\n---").map(|s| s.len()))
        .ok_or_else(|| "no_frontmatter".to_string())?;
    let yaml_src = &after[..end];
    let val: serde_yaml::Value = serde_yaml::from_str(yaml_src).map_err(|_| "bad_yaml")?;
    let name = val
        .get("name")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let description = val
        .get("description")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    Ok((name, description))
}

fn dir_total_bytes(dir: &Path) -> u64 {
    WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .map(|e| e.metadata().map(|m| m.len()).unwrap_or(0))
        .sum()
}

pub fn scan_target_root(target: &str, root: &Path) -> Result<Vec<ScannedSkill>, String> {
    match std::fs::symlink_metadata(root) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err("skills root is a symlink".to_string());
            }
            if !meta.is_dir() {
                return Ok(Vec::new());
            }
        }
        Err(_) => return Ok(Vec::new()),
    }

    let mut out = Vec::new();
    let rd = std::fs::read_dir(root).map_err(|e| format!("failed to scan skills root: {e}"))?;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == ".system" {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        let skill_md = path.join(SKILL_MD_FILE);
        let has_skill_md = skill_md.is_file();
        let description = if has_skill_md {
            std::fs::read_to_string(&skill_md)
                .ok()
                .and_then(|s| parse_skill_frontmatter(&s).ok())
                .and_then(|(_, d)| d)
        } else {
            None
        };
        let managed = path.join(MANAGED_MARKER_FILE).is_file();
        let total_bytes = dir_total_bytes(&path);
        out.push(ScannedSkill {
            name,
            path: path.to_string_lossy().to_string(),
            target: target.to_string(),
            has_skill_md,
            description,
            managed,
            total_bytes,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn skills_scan(target: &str) -> Result<Vec<ScannedSkill>, String> {
    let Some(home) = home_dir() else {
        return Ok(Vec::new());
    };
    let targets = skills_targets_for_home(&home);
    let found = targets
        .into_iter()
        .find(|t| t.target == target)
        .ok_or_else(|| format!("unknown skills target: {target}"))?;
    scan_target_root(target, Path::new(&found.path))
}

pub fn scan_device_roots_for_home(home: &Path) -> Result<Vec<ScannedSkill>, String> {
    let mut out = Vec::new();
    for t in device_skill_roots_for_home(home) {
        let mut items = scan_target_root(&t.target, Path::new(&t.path))?;
        out.append(&mut items);
    }
    Ok(out)
}

pub fn skills_scan_device() -> Result<Vec<ScannedSkill>, String> {
    let Some(home) = home_dir() else {
        return Ok(Vec::new());
    };
    scan_device_roots_for_home(&home)
}

pub fn skills_read_folder(folder: &Path) -> Result<ParsedSkillPackage, String> {
    let meta = std::fs::symlink_metadata(folder)
        .map_err(|e| format!("failed to inspect skill folder: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("skills root is a symlink".to_string());
    }
    if !meta.is_dir() {
        return Err("SKILL.md not found at the top of the folder".to_string());
    }
    if !folder.join(SKILL_MD_FILE).is_file() {
        return Err("SKILL.md not found at the top of the folder".to_string());
    }

    let mut files = Vec::new();
    let mut total_bytes = 0u64;
    let mut skill_md_text = None;

    for entry in WalkDir::new(folder)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(folder) else {
            continue;
        };
        let raw_rel = rel.to_string_lossy().replace('\\', "/");
        if raw_rel == MANAGED_MARKER_FILE {
            continue;
        }
        let rel_path = validate_skill_rel_path(&raw_rel)?;
        let fmeta = entry
            .metadata()
            .map_err(|e| format!("failed to stat skill file: {e}"))?;
        let remaining = MAX_SKILL_BYTES.saturating_sub(total_bytes);
        if fmeta.len() > remaining {
            return Err("skill too large (max 25 MiB)".to_string());
        }
        let file = std::fs::File::open(entry.path())
            .map_err(|e| format!("failed to open skill file: {e}"))?;
        let mut bytes = Vec::new();
        file.take(remaining.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| format!("failed to read skill file: {e}"))?;
        total_bytes = total_bytes
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| "skill too large (max 25 MiB)".to_string())?;
        if total_bytes > MAX_SKILL_BYTES {
            return Err("skill too large (max 25 MiB)".to_string());
        }
        let content =
            String::from_utf8(bytes).map_err(|_| format!("invalid UTF-8 in {rel_path}"))?;
        if rel_path == SKILL_MD_FILE {
            skill_md_text = Some(content.clone());
        }
        files.push(SkillFileEntry {
            rel_path,
            size: content.len() as u64,
            content,
        });
    }

    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    let md = skill_md_text.ok_or("SKILL.md not found at the top of the folder")?;
    let (fm_name, description) = parse_skill_frontmatter(&md)?;
    let fallback_name = folder
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("skill")
        .to_string();

    Ok(ParsedSkillPackage {
        name: fm_name.unwrap_or(fallback_name),
        description,
        total_bytes,
        files,
    })
}

pub fn skills_read_zip(zip_path: &Path) -> Result<ParsedSkillPackage, String> {
    let file =
        std::fs::File::open(zip_path).map_err(|e| format!("failed to open skill zip: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("invalid skill zip: {e}"))?;

    let mut raw_names = Vec::new();
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("invalid zip entry: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        raw_names.push(entry.name().replace('\\', "/"));
    }

    // Strip a single common top-level wrapper folder when present.
    let first_segments: HashSet<&str> = raw_names
        .iter()
        .filter_map(|n| n.split('/').next())
        .collect();
    let strip_prefix = if first_segments.len() == 1 && raw_names.iter().all(|n| n.contains('/')) {
        first_segments.into_iter().next().map(ToString::to_string)
    } else {
        None
    };

    let mut seen = HashSet::new();
    let mut files = Vec::new();
    let mut total_bytes = 0u64;
    let mut skill_md_text = None;

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("invalid zip entry: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let raw_name = entry.name().replace('\\', "/");
        let stripped = match &strip_prefix {
            Some(prefix) => raw_name
                .strip_prefix(&format!("{prefix}/"))
                .unwrap_or(&raw_name),
            None => &raw_name,
        };
        if stripped == MANAGED_MARKER_FILE {
            continue;
        }
        let rel_path = validate_skill_rel_path(stripped)?;
        if !seen.insert(rel_path.clone()) {
            return Err(format!("duplicate path in zip: {rel_path}"));
        }

        // Guard against zip bombs while reading.
        let remaining = MAX_SKILL_BYTES.saturating_sub(total_bytes);
        let mut limited = entry.take(remaining.saturating_add(1));
        let mut buf = Vec::new();
        limited
            .read_to_end(&mut buf)
            .map_err(|e| format!("failed to read zip entry: {e}"))?;
        total_bytes = total_bytes
            .checked_add(buf.len() as u64)
            .ok_or_else(|| "skill too large (max 25 MiB)".to_string())?;
        if total_bytes > MAX_SKILL_BYTES {
            return Err("skill too large (max 25 MiB)".to_string());
        }

        let content = String::from_utf8(buf).map_err(|_| format!("invalid UTF-8 in {rel_path}"))?;
        if rel_path == SKILL_MD_FILE {
            skill_md_text = Some(content.clone());
        }
        files.push(SkillFileEntry {
            rel_path,
            size: content.len() as u64,
            content,
        });
    }

    let md = skill_md_text.ok_or_else(|| "SKILL.md not found".to_string())?;
    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    let (fm_name, description) = parse_skill_frontmatter(&md)?;
    let fallback_name = strip_prefix.unwrap_or_else(|| {
        zip_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("skill")
            .to_string()
    });

    Ok(ParsedSkillPackage {
        name: fm_name.unwrap_or(fallback_name),
        description,
        total_bytes,
        files,
    })
}

pub fn skills_list_device_skill_files(skill_dir: &Path) -> Result<Vec<String>, String> {
    let meta = std::fs::symlink_metadata(skill_dir)
        .map_err(|e| format!("failed to inspect skill folder: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("skills root is a symlink".to_string());
    }
    if !meta.is_dir() {
        return Err("SKILL.md not found at the top of the folder".to_string());
    }
    let mut out = Vec::new();
    for entry in WalkDir::new(skill_dir)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(skill_dir) else {
            continue;
        };
        let raw = rel.to_string_lossy().replace('\\', "/");
        if raw == MANAGED_MARKER_FILE {
            continue;
        }
        if let Ok(valid) = validate_skill_rel_path(&raw) {
            out.push(valid);
        }
    }
    out.sort();
    Ok(out)
}

pub fn skills_read_device_skill_file(skill_dir: &Path, rel_path: &str) -> Result<String, String> {
    let valid_rel = validate_skill_rel_path(rel_path)?;
    let root_meta = std::fs::symlink_metadata(skill_dir)
        .map_err(|e| format!("failed to inspect skill folder: {e}"))?;
    if root_meta.file_type().is_symlink() {
        return Err("skills root is a symlink".to_string());
    }
    if !root_meta.is_dir() {
        return Err("SKILL.md not found at the top of the folder".to_string());
    }

    // Reject symlinks on EVERY intermediate component as well as the final target.
    let mut cur = skill_dir.to_path_buf();
    for seg in valid_rel.split('/') {
        cur.push(seg);
        let seg_meta = std::fs::symlink_metadata(&cur)
            .map_err(|e| format!("failed to stat skill file: {e}"))?;
        if seg_meta.file_type().is_symlink() {
            return Err("skills root is a symlink".to_string());
        }
    }

    let meta =
        std::fs::symlink_metadata(&cur).map_err(|e| format!("failed to stat skill file: {e}"))?;
    if !meta.is_file() {
        return Err("SKILL.md not found".to_string());
    }
    if meta.len() > MAX_SKILL_BYTES {
        return Err("skill too large (max 25 MiB)".to_string());
    }

    let canon_root = std::fs::canonicalize(skill_dir)
        .map_err(|e| format!("failed to inspect skill folder: {e}"))?;
    let canon_target =
        std::fs::canonicalize(&cur).map_err(|e| format!("failed to resolve skill file: {e}"))?;
    if !canon_target.starts_with(&canon_root) {
        return Err("relative path component".to_string());
    }
    let file = std::fs::File::open(&cur).map_err(|e| format!("failed to open skill file: {e}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_SKILL_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| format!("failed to read skill file: {e}"))?;
    if bytes.len() as u64 > MAX_SKILL_BYTES {
        return Err("skill too large (max 25 MiB)".to_string());
    }
    String::from_utf8(bytes).map_err(|_| format!("invalid UTF-8 in {valid_rel}"))
}

// ---------------------------------------------------------------------------
// Stage 5.3 — Managed-File Lifecycle, Atomic Install/Remove & ZIP Export
// ---------------------------------------------------------------------------

/// Verified `.benaios-managed.json` marker schema from `index-DmslMJJJ.js` `uM()`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillMarker {
    pub skill_id: String,
    pub org_id: String,
    pub server_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    pub name: String,
    pub version: String,
    pub bundle_sha256: String,
    pub files: BTreeMap<String, String>,
}

/// Verified owner descriptor passed to `skills_remove` (`index-DmslMJJJ.js`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillOwner {
    pub skill_id: String,
    pub org_id: String,
    pub server_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}

/// Verified install file payload from `index-DmslMJJJ.js` `cM()`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstallSkillFile {
    pub path: String,
    pub content_base64: String,
    pub sha256: String,
    #[serde(default)]
    pub executable: bool,
}

/// Status returned by `skills_install` (matched against `_Se` and `Qte` in `index-DmslMJJJ.js`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstallSkillResult {
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Status returned by `skills_remove` (`index-DmslMJJJ.js` checks `"removed"` / `"released"`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoveSkillResult {
    pub status: String,
}

/// File entry accepted by `skills_export_zip`.
/// Accepts either UTF-8 `content` or `contentBase64` so callers using either shape remain compatible.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportSkillFile {
    pub path: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub content_base64: Option<String>,
    #[serde(default)]
    pub executable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstallStageHook {
    BeforeSwapIn,
    AfterBackupBeforeSwapIn,
    AfterSwapInBeforeRemoveOld,
}

fn normalize_server_url(url: &str) -> String {
    url.trim().trim_end_matches('/').to_ascii_lowercase()
}

fn owner_matches(marker: &SkillMarker, owner: &SkillOwner) -> bool {
    if marker.skill_id != owner.skill_id || marker.org_id != owner.org_id {
        return false;
    }
    if normalize_server_url(&marker.server_url) != normalize_server_url(&owner.server_url) {
        return false;
    }
    match marker.user_id.as_deref().filter(|s| !s.is_empty()) {
        None => true,
        Some(mu) => owner.user_id.as_deref() == Some(mu),
    }
}

fn validate_skill_name(name: &str) -> Result<String, String> {
    let valid = validate_skill_rel_path(name)?;
    if valid.contains('/') {
        return Err("skill name must be a single path component".to_string());
    }
    Ok(valid)
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Strict RFC 4648 base64 decoder (no external crate needed).
fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.len() % 4 != 0 {
        return Err("invalid base64 length".to_string());
    }
    fn val(b: u8) -> Result<u8, String> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("invalid base64 character".to_string()),
        }
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for (idx, chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let is_last = idx + 1 == bytes.len() / 4;
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        match (chunk[2], chunk[3]) {
            (b'=', b'=') if is_last => {
                if (b & 0x0f) != 0 {
                    return Err("invalid base64 padding".to_string());
                }
                out.push((a << 2) | (b >> 4));
            }
            (b'=', _) => return Err("invalid base64 padding".to_string()),
            (c, b'=') if is_last => {
                let c = val(c)?;
                if (c & 0x03) != 0 {
                    return Err("invalid base64 padding".to_string());
                }
                out.push((a << 2) | (b >> 4));
                out.push((b << 4) | (c >> 2));
            }
            (c, d) => {
                let c = val(c)?;
                let d = val(d)?;
                out.push((a << 2) | (b >> 4));
                out.push((b << 4) | (c >> 2));
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

/// Validates that `root` and every ancestor component between `home` and `root`
/// is a real (non-symlink) directory. Rejects symlinked ancestors (e.g., `~/.claude`
/// or `~/.agents`) before installing or removing skills.
pub fn ensure_safe_target_ancestry(
    home: &Path,
    root: &Path,
    create_if_missing: bool,
) -> Result<(), String> {
    let rel = root
        .strip_prefix(home)
        .map_err(|_| "skills root is outside HOME".to_string())?;
    if rel.as_os_str().is_empty() {
        return Err("skills root cannot be HOME".to_string());
    }

    let mut cur = home.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err("skills root is a symlink".to_string());
                }
                if !meta.is_dir() {
                    return Err("skills root is not a directory".to_string());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if create_if_missing {
                    std::fs::create_dir(&cur)
                        .map_err(|err| format!("failed to create skills root: {err}"))?;
                    let meta = std::fs::symlink_metadata(&cur)
                        .map_err(|err| format!("failed to inspect skills root: {err}"))?;
                    if meta.file_type().is_symlink() || !meta.is_dir() {
                        return Err("skills root is a symlink".to_string());
                    }
                } else {
                    return Ok(());
                }
            }
            Err(e) => return Err(format!("failed to inspect skills root: {e}")),
        }
    }
    Ok(())
}

fn ensure_non_symlink_root_dir(root: &Path, create_if_missing: bool) -> Result<(), String> {
    match std::fs::symlink_metadata(root) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err("skills root is a symlink".to_string());
            }
            if !meta.is_dir() {
                return Err("skills root is not a directory".to_string());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if create_if_missing {
                std::fs::create_dir_all(root)
                    .map_err(|err| format!("failed to create skills root: {err}"))?;
                let meta = std::fs::symlink_metadata(root)
                    .map_err(|err| format!("failed to inspect skills root: {err}"))?;
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    return Err("skills root is a symlink".to_string());
                }
            }
        }
        Err(e) => return Err(format!("failed to inspect skills root: {e}")),
    }
    Ok(())
}

fn resolve_managed_target_root_for_home(
    home: &Path,
    target: &str,
    create_if_missing: bool,
) -> Result<PathBuf, String> {
    let targets = skills_targets_for_home(home);
    let found = targets
        .into_iter()
        .find(|t| t.target == target)
        .ok_or_else(|| format!("unknown skills target: {target}"))?;
    let root = PathBuf::from(found.path);
    ensure_safe_target_ancestry(home, &root, create_if_missing)?;
    Ok(root)
}

fn rollback_backup(old: &Path, dest: &Path, orig_err: String) -> String {
    match std::fs::rename(old, dest) {
        Ok(()) => orig_err,
        Err(rb_err) => format!(
            "{orig_err}; rollback failed (previous skill preserved at {}): {rb_err}",
            old.display()
        ),
    }
}

fn read_marker_if_valid(skill_dir: &Path) -> Option<SkillMarker> {
    let marker_path = skill_dir.join(MANAGED_MARKER_FILE);
    let meta = std::fs::symlink_metadata(&marker_path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&marker_path).ok()?;
    serde_json::from_str::<SkillMarker>(&text).ok()
}

/// Computes `rel_path -> sha256` for all non-marker files under `skill_dir`.
/// Returns `Err(())` if any symlink or non-regular file is found.
fn hash_skill_dir_files(skill_dir: &Path) -> Result<BTreeMap<String, String>, ()> {
    let mut map = BTreeMap::new();
    for entry in WalkDir::new(skill_dir).follow_links(false) {
        let entry = entry.map_err(|_| ())?;
        if entry.path() == skill_dir {
            continue;
        }
        let ft = entry.file_type();
        if ft.is_symlink() {
            return Err(());
        }
        if ft.is_dir() {
            continue;
        }
        if !ft.is_file() {
            return Err(());
        }
        let rel = entry
            .path()
            .strip_prefix(skill_dir)
            .map_err(|_| ())?
            .to_string_lossy()
            .replace('\\', "/");
        if rel == MANAGED_MARKER_FILE {
            continue;
        }
        let file = std::fs::File::open(entry.path()).map_err(|_| ())?;
        let mut buf = Vec::new();
        file.take(MAX_SKILL_BYTES.saturating_add(1))
            .read_to_end(&mut buf)
            .map_err(|_| ())?;
        if buf.len() as u64 > MAX_SKILL_BYTES {
            return Err(());
        }
        map.insert(rel, sha256_hex(&buf));
    }
    Ok(map)
}

type DecodedSkillFile = (String, Vec<u8>, bool);

fn validate_install_payload(
    name: &str,
    marker: &SkillMarker,
    files: &[InstallSkillFile],
) -> Result<(String, Vec<DecodedSkillFile>), String> {
    let valid_name = validate_skill_name(name)?;
    if marker.skill_id.trim().is_empty()
        || marker.org_id.trim().is_empty()
        || marker.server_url.trim().is_empty()
    {
        return Err("marker is missing its owner".to_string());
    }
    if marker.name != valid_name {
        return Err("marker name does not match the skill name".to_string());
    }

    let mut seen = HashSet::new();
    let mut total_bytes = 0u64;
    let mut has_skill_md = false;
    let mut payload_hashes = BTreeMap::new();
    let mut decoded_files = Vec::with_capacity(files.len());

    for f in files {
        let rel = validate_skill_rel_path(&f.path)?;
        if !seen.insert(rel.clone()) {
            return Err(format!("duplicate path in payload: {rel}"));
        }
        if rel == SKILL_MD_FILE {
            has_skill_md = true;
        }
        let bytes = decode_base64(&f.content_base64)?;
        total_bytes = total_bytes
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| "skill too large (max 25 MiB)".to_string())?;
        if total_bytes > MAX_SKILL_BYTES {
            return Err("skill too large (max 25 MiB)".to_string());
        }
        let actual_sha = sha256_hex(&bytes);
        if !actual_sha.eq_ignore_ascii_case(&f.sha256) {
            return Err(format!("sha256 mismatch for {rel}"));
        }
        payload_hashes.insert(rel.clone(), f.sha256.clone());
        decoded_files.push((rel, bytes, f.executable));
    }

    if !has_skill_md {
        return Err("SKILL.md not found".to_string());
    }

    if marker.files.len() != payload_hashes.len() {
        return Err("marker files do not match the payload".to_string());
    }
    for (k, v) in &marker.files {
        match payload_hashes.get(k) {
            Some(pv) if pv.eq_ignore_ascii_case(v) => {}
            _ => return Err("marker files do not match the payload".to_string()),
        }
    }

    Ok((valid_name, decoded_files))
}

fn write_staging_dir(
    staging: &Path,
    marker: &SkillMarker,
    files: &[DecodedSkillFile],
) -> Result<(), String> {
    std::fs::create_dir(staging).map_err(|e| format!("failed to create staging dir: {e}"))?;
    for (rel, bytes, executable) in files {
        let dest = staging.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create skill subdirectory: {e}"))?;
        }
        let mut f = std::fs::File::create(&dest)
            .map_err(|e| format!("failed to create staged file {rel}: {e}"))?;
        f.write_all(bytes)
            .map_err(|e| format!("failed to write staged file {rel}: {e}"))?;
        #[cfg(unix)]
        if *executable {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(&dest, perms)
                .map_err(|e| format!("failed to set executable bit on {rel}: {e}"))?;
        }
        #[cfg(not(unix))]
        let _ = executable;
    }
    let marker_json = serde_json::to_vec_pretty(marker)
        .map_err(|e| format!("failed to serialize marker: {e}"))?;
    let mut mf = std::fs::File::create(staging.join(MANAGED_MARKER_FILE))
        .map_err(|e| format!("failed to create marker file: {e}"))?;
    mf.write_all(&marker_json)
        .map_err(|e| format!("failed to write marker file: {e}"))?;
    Ok(())
}

fn install_skill_in_root_with_hook<F>(
    root: &Path,
    name: &str,
    marker: &SkillMarker,
    files: &[InstallSkillFile],
    force: bool,
    replace_unmanaged: bool,
    mut hook: F,
) -> Result<InstallSkillResult, String>
where
    F: FnMut(InstallStageHook, &Path, &Path, &Path) -> Result<(), String>,
{
    let (valid_name, decoded_files) = validate_install_payload(name, marker, files)?;
    ensure_non_symlink_root_dir(root, true)?;

    let dest = root.join(&valid_name);
    let existing_meta = match std::fs::symlink_metadata(&dest) {
        Ok(m) => {
            if m.file_type().is_symlink() {
                return Err("skills root is a symlink".to_string());
            }
            Some(m)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("failed to inspect destination: {e}")),
    };

    if existing_meta.is_some() {
        match read_marker_if_valid(&dest) {
            None => {
                if !replace_unmanaged {
                    return Ok(InstallSkillResult {
                        status: "conflict".to_string(),
                        detail: Some("unmanaged".to_string()),
                    });
                }
            }
            Some(existing_marker) => {
                let target_owner = SkillOwner {
                    skill_id: marker.skill_id.clone(),
                    org_id: marker.org_id.clone(),
                    server_url: marker.server_url.clone(),
                    user_id: marker.user_id.clone(),
                };
                if !owner_matches(&existing_marker, &target_owner) {
                    return Ok(InstallSkillResult {
                        status: "conflict".to_string(),
                        detail: Some("other_owner".to_string()),
                    });
                }

                // Detect local edits against the currently recorded marker.
                let disk_hashes = hash_skill_dir_files(&dest);
                let normalized_existing: BTreeMap<String, String> = existing_marker
                    .files
                    .iter()
                    .map(|(k, v)| (k.clone(), v.to_ascii_lowercase()))
                    .collect();
                let normalized_new: BTreeMap<String, String> = marker
                    .files
                    .iter()
                    .map(|(k, v)| (k.clone(), v.to_ascii_lowercase()))
                    .collect();
                let matches_existing = disk_hashes.as_ref().ok() == Some(&normalized_existing);
                let matches_new = disk_hashes.as_ref().ok() == Some(&normalized_new)
                    && existing_marker
                        .bundle_sha256
                        .eq_ignore_ascii_case(&marker.bundle_sha256)
                    && existing_marker.version == marker.version;

                if matches_new {
                    return Ok(InstallSkillResult {
                        status: "unchanged".to_string(),
                        detail: None,
                    });
                }
                if !matches_existing && !force {
                    return Ok(InstallSkillResult {
                        status: "edited".to_string(),
                        detail: None,
                    });
                }
            }
        }
    }

    let id = Uuid::new_v4().simple().to_string();
    let staging = root.join(format!("{STAGING_PREFIX}{id}"));
    let old = root.join(format!("{OLD_PREFIX}{id}"));

    if let Err(e) = write_staging_dir(&staging, marker, &decoded_files) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    if let Err(e) = hook(InstallStageHook::BeforeSwapIn, &staging, &dest, &old) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    if existing_meta.is_some() {
        if let Err(e) = std::fs::rename(&dest, &old) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(format!("failed to back up existing skill: {e}"));
        }

        if let Err(e) = hook(
            InstallStageHook::AfterBackupBeforeSwapIn,
            &staging,
            &dest,
            &old,
        ) {
            let msg = rollback_backup(&old, &dest, e);
            let _ = std::fs::remove_dir_all(&staging);
            return Err(msg);
        }

        // COMMIT POINT: renaming `staging` into `dest` activates the new skill version.
        if let Err(e) = std::fs::rename(&staging, &dest) {
            let msg = rollback_backup(&old, &dest, format!("failed to activate staged skill: {e}"));
            let _ = std::fs::remove_dir_all(&staging);
            return Err(msg);
        }

        // Post-commit: the new version is live. Never delete `&old` on hook failure,
        // and never imply rollback occurred.
        if let Err(e) = hook(
            InstallStageHook::AfterSwapInBeforeRemoveOld,
            &staging,
            &dest,
            &old,
        ) {
            return Err(format!(
                "installed, post-commit cleanup pending (backup preserved at {}): {e}",
                old.display()
            ));
        }

        std::fs::remove_dir_all(&old).map_err(|e| {
            format!(
                "installed, failed to remove backup directory {}: {e}",
                old.display()
            )
        })?;
    } else if let Err(e) = std::fs::rename(&staging, &dest) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("failed to activate staged skill: {e}"));
    }

    Ok(InstallSkillResult {
        status: "installed".to_string(),
        detail: None,
    })
}

pub fn install_skill_in_root(
    root: &Path,
    name: &str,
    marker: &SkillMarker,
    files: &[InstallSkillFile],
    force: bool,
    replace_unmanaged: bool,
) -> Result<InstallSkillResult, String> {
    install_skill_in_root_with_hook(
        root,
        name,
        marker,
        files,
        force,
        replace_unmanaged,
        |_, _, _, _| Ok(()),
    )
}

pub fn skills_install(
    target: &str,
    name: &str,
    marker: &SkillMarker,
    files: &[InstallSkillFile],
    force: bool,
    replace_unmanaged: bool,
) -> Result<InstallSkillResult, String> {
    let home = home_dir().ok_or_else(|| "HOME directory is not set".to_string())?;
    let root = resolve_managed_target_root_for_home(&home, target, true)?;
    install_skill_in_root(&root, name, marker, files, force, replace_unmanaged)
}

pub fn remove_skill_in_root(
    root: &Path,
    name: &str,
    owner: &SkillOwner,
    mode: &str,
) -> Result<RemoveSkillResult, String> {
    let valid_name = validate_skill_name(name)?;
    if mode != "delete" && mode != "release" {
        return Err(format!("invalid skills_remove mode: {mode}"));
    }
    ensure_non_symlink_root_dir(root, false)?;

    let dest = root.join(&valid_name);
    match std::fs::symlink_metadata(&dest) {
        Ok(m) => {
            if m.file_type().is_symlink() {
                return Err("skills root is a symlink".to_string());
            }
            if !m.is_dir() {
                return Ok(RemoveSkillResult {
                    status: "skipped".to_string(),
                });
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(RemoveSkillResult {
                status: "missing".to_string(),
            });
        }
        Err(e) => return Err(format!("failed to inspect skill directory: {e}")),
    }

    let Some(marker) = read_marker_if_valid(&dest) else {
        return Ok(RemoveSkillResult {
            status: "skipped".to_string(),
        });
    };
    if !owner_matches(&marker, owner) {
        return Ok(RemoveSkillResult {
            status: "skipped".to_string(),
        });
    }

    if mode == "release" {
        let marker_path = dest.join(MANAGED_MARKER_FILE);
        std::fs::remove_file(&marker_path)
            .map_err(|e| format!("failed to release managed marker: {e}"))?;
        return Ok(RemoveSkillResult {
            status: "released".to_string(),
        });
    }

    let old = root.join(format!("{OLD_PREFIX}{}", Uuid::new_v4().simple()));
    std::fs::rename(&dest, &old).map_err(|e| format!("failed to remove skill: {e}"))?;
    std::fs::remove_dir_all(&old).map_err(|e| format!("failed to delete skill backup: {e}"))?;
    Ok(RemoveSkillResult {
        status: "removed".to_string(),
    })
}

pub fn skills_remove(
    target: &str,
    name: &str,
    owner: &SkillOwner,
    mode: &str,
) -> Result<RemoveSkillResult, String> {
    let home = home_dir().ok_or_else(|| "HOME directory is not set".to_string())?;
    let root = resolve_managed_target_root_for_home(&home, target, false)?;
    remove_skill_in_root(&root, name, owner, mode)
}

/// Exports skill files to a `.zip` archive at an absolute destination path.
/// Enforces verified `.rodata` errors: `"export path must be absolute"` and `"export path must end in .zip"`.
///
/// Replacement semantics: writes to a sibling temporary file and moves it into `dest`.
/// On Unix, `std::fs::rename` atomically replaces an existing regular file at `dest`.
/// On any failure (including rename over a directory or cross-platform replace error),
/// the temporary file is removed and the existing destination is left untouched.
pub fn skills_export_zip(dest: &Path, name: &str, files: &[ExportSkillFile]) -> Result<(), String> {
    export_zip_with_rename(dest, name, files, |tmp, dst| {
        std::fs::rename(tmp, dst).map_err(|e| format!("failed to move export zip into place: {e}"))
    })
}

fn export_zip_with_rename<F>(
    dest: &Path,
    name: &str,
    files: &[ExportSkillFile],
    rename_fn: F,
) -> Result<(), String>
where
    F: FnOnce(&Path, &Path) -> Result<(), String>,
{
    if !dest.is_absolute() {
        return Err("export path must be absolute".to_string());
    }
    if !dest
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".zip")
    {
        return Err("export path must end in .zip".to_string());
    }
    let valid_name = validate_skill_name(name)?;

    let mut seen = HashSet::new();
    let mut total_bytes = 0u64;
    let mut entries = Vec::with_capacity(files.len());
    for f in files {
        let rel = validate_skill_rel_path(&f.path)?;
        if !seen.insert(rel.clone()) {
            return Err(format!("duplicate path in export: {rel}"));
        }
        let bytes = match (&f.content_base64, &f.content) {
            (Some(b64), _) => decode_base64(b64)?,
            (None, Some(text)) => text.as_bytes().to_vec(),
            (None, None) => return Err(format!("missing content for {rel}")),
        };
        total_bytes = total_bytes
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| "skill too large (max 25 MiB)".to_string())?;
        if total_bytes > MAX_SKILL_BYTES {
            return Err("skill too large (max 25 MiB)".to_string());
        }
        entries.push((rel, bytes, f.executable));
    }

    let parent = dest
        .parent()
        .ok_or_else(|| "export path has no parent directory".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("failed to create export directory: {e}"))?;
    let tmp_path = parent.join(format!("{STAGING_PREFIX}{}.zip", Uuid::new_v4().simple()));

    let write_res = (|| -> Result<(), String> {
        let f = std::fs::File::create(&tmp_path)
            .map_err(|e| format!("failed to create export zip: {e}"))?;
        let mut zw = zip::ZipWriter::new(f);
        for (rel, bytes, executable) in entries {
            let mut opts = SimpleFileOptions::default();
            if executable {
                opts = opts.unix_permissions(0o755);
            }
            let entry_name = format!("{valid_name}/{rel}");
            zw.start_file(entry_name, opts)
                .map_err(|e| format!("failed to start zip entry: {e}"))?;
            zw.write_all(&bytes)
                .map_err(|e| format!("failed to write zip entry: {e}"))?;
        }
        zw.finish()
            .map_err(|e| format!("failed to finalize export zip: {e}"))?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }

    if let Err(e) = rename_fn(&tmp_path, dest) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let f = std::fs::File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = SimpleFileOptions::default();
        for (name, body) in entries {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(body).unwrap();
        }
        zw.finish().unwrap();
    }

    #[test]
    fn validates_skill_rel_paths_against_recovered_rules() {
        assert_eq!(validate_skill_rel_path("SKILL.md").unwrap(), "SKILL.md");
        assert_eq!(
            validate_skill_rel_path("refs/guide.md").unwrap(),
            "refs/guide.md"
        );
        assert_eq!(
            validate_skill_rel_path("").unwrap_err(),
            "path must be 1..=240 characters"
        );
        assert_eq!(
            validate_skill_rel_path("a\\b.md").unwrap_err(),
            "backslash in path"
        );
        assert_eq!(
            validate_skill_rel_path("/etc/passwd").unwrap_err(),
            "absolute path"
        );
        assert_eq!(
            validate_skill_rel_path("../escape.md").unwrap_err(),
            "relative path component"
        );
        assert_eq!(
            validate_skill_rel_path(".hidden/file.md").unwrap_err(),
            "hidden file or folder"
        );
        assert_eq!(
            validate_skill_rel_path("CON.txt").unwrap_err(),
            "reserved Windows device name"
        );
        assert_eq!(
            validate_skill_rel_path("bad ").unwrap_err(),
            "name ends in a dot or space"
        );
        assert_eq!(
            validate_skill_rel_path(&"a".repeat(101)).unwrap_err(),
            "path component over 100 characters"
        );
    }

    #[test]
    fn scans_targets_and_reads_valid_and_invalid_folders() {
        let home = TempDir::new().unwrap();
        let skill_dir = home.path().join(".claude/skills/demo");
        std::fs::create_dir_all(skill_dir.join("notes")).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: demo-skill\ndescription: A demo\n---\n# Demo\n",
        )
        .unwrap();
        std::fs::write(skill_dir.join("notes/help.md"), "Help text").unwrap();

        let targets = skills_targets_for_home(home.path());
        assert_eq!(targets.len(), 2);
        assert!(targets[0].exists && targets[0].verified);

        let scanned = scan_target_root("claude", &home.path().join(".claude/skills")).unwrap();
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].description.as_deref(), Some("A demo"));

        let pkg = skills_read_folder(&skill_dir).unwrap();
        assert_eq!(pkg.name, "demo-skill");
        assert_eq!(pkg.files.len(), 2);

        let listed = skills_list_device_skill_files(&skill_dir).unwrap();
        assert_eq!(listed, vec!["SKILL.md", "notes/help.md"]);
        assert_eq!(
            skills_read_device_skill_file(&skill_dir, "notes/help.md").unwrap(),
            "Help text"
        );

        let missing = TempDir::new().unwrap();
        assert_eq!(
            skills_read_folder(missing.path()).unwrap_err(),
            "SKILL.md not found at the top of the folder"
        );
    }

    #[test]
    fn reads_valid_zip_and_rejects_malformed_duplicate_traversal_and_invalid_utf8() {
        let tmp = TempDir::new().unwrap();

        let good = tmp.path().join("good.zip");
        make_zip(
            &good,
            &[
                (
                    "my-skill/SKILL.md",
                    b"---\nname: zip-skill\ndescription: From zip\n---\nBody",
                ),
                ("my-skill/extra.md", b"Extra"),
            ],
        );
        let pkg = skills_read_zip(&good).unwrap();
        assert_eq!(pkg.name, "zip-skill");
        assert_eq!(pkg.files.len(), 2);

        let bad_zip = tmp.path().join("bad.zip");
        std::fs::write(&bad_zip, b"not a zip").unwrap();
        assert!(skills_read_zip(&bad_zip).is_err());

        let no_md = tmp.path().join("nomd.zip");
        make_zip(&no_md, &[("README.md", b"hi")]);
        assert_eq!(skills_read_zip(&no_md).unwrap_err(), "SKILL.md not found");

        let traversal = tmp.path().join("trav.zip");
        make_zip(&traversal, &[("SKILL.md", b"ok"), ("../evil.md", b"nope")]);
        assert_eq!(
            skills_read_zip(&traversal).unwrap_err(),
            "relative path component"
        );

        // Crafted raw ZIP containing two distinct raw entry names that normalize
        // to the same `rel_path` (`SKILL.md`), bypassing ZipWriter's duplicate
        // check so `skills_read_zip`'s own duplicate-path rejection is exercised.
        let dup = tmp.path().join("dup.zip");
        std::fs::write(
            &dup,
            craft_duplicate_entry_zip(
                "my-skill/SKILL.md",
                "my-skill\\SKILL.md",
                b"---\nname: dup\n---\na",
                b"---\nname: dup\n---\nb",
            ),
        )
        .unwrap();
        assert_eq!(
            skills_read_zip(&dup).unwrap_err(),
            "duplicate path in zip: SKILL.md"
        );

        let bad_utf8 = tmp.path().join("utf8.zip");
        make_zip(&bad_utf8, &[("SKILL.md", &[0xff, 0xfe])]);
        assert!(skills_read_zip(&bad_utf8)
            .unwrap_err()
            .contains("invalid UTF-8"));
    }

    fn craft_duplicate_entry_zip(name1: &str, name2: &str, body1: &[u8], body2: &[u8]) -> Vec<u8> {
        let entries = [(name1.as_bytes(), body1), (name2.as_bytes(), body2)];
        let mut out = Vec::new();
        let mut offsets = Vec::new();
        for (name_b, body) in entries {
            offsets.push(out.len() as u32);
            out.extend_from_slice(&0x04034b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&crc32(body).to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name_b);
            out.extend_from_slice(body);
        }
        let cd_start = out.len() as u32;
        for ((name_b, body), off) in entries.into_iter().zip(offsets) {
            out.extend_from_slice(&0x02014b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&crc32(body).to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&off.to_le_bytes());
            out.extend_from_slice(name_b);
        }
        let cd_size = out.len() as u32 - cd_start;
        out.extend_from_slice(&0x06054b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_start.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc: u32 = 0xffff_ffff;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if (crc & 1) != 0 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinked_skills_root_intermediate_and_reports_frontmatter_and_scan_errors() {
        let tmp = TempDir::new().unwrap();
        let target = TempDir::new().unwrap();
        let link = tmp.path().join("skills-link");
        std::os::unix::fs::symlink(target.path(), &link).unwrap();
        assert_eq!(
            scan_target_root("claude", &link).unwrap_err(),
            "skills root is a symlink"
        );
        std::fs::write(target.path().join("SKILL.md"), "ok").unwrap();
        assert_eq!(
            skills_read_device_skill_file(&link, "SKILL.md").unwrap_err(),
            "skills root is a symlink"
        );

        let real_dir = tmp.path().join("real_sub");
        std::fs::create_dir_all(&real_dir).unwrap();
        std::fs::write(real_dir.join("guide.md"), "inside").unwrap();
        std::os::unix::fs::symlink(&real_dir, tmp.path().join("link_sub")).unwrap();
        assert_eq!(
            skills_read_device_skill_file(tmp.path(), "link_sub/guide.md").unwrap_err(),
            "skills root is a symlink"
        );

        let no_fm = TempDir::new().unwrap();
        std::fs::write(no_fm.path().join("SKILL.md"), "# No frontmatter\n").unwrap();
        assert_eq!(
            skills_read_folder(no_fm.path()).unwrap_err(),
            "no_frontmatter"
        );

        let bad_yaml = TempDir::new().unwrap();
        std::fs::write(
            bad_yaml.path().join("SKILL.md"),
            "---\nname: [unclosed\n---\nbody\n",
        )
        .unwrap();
        assert_eq!(skills_read_folder(bad_yaml.path()).unwrap_err(), "bad_yaml");

        let home = TempDir::new().unwrap();
        std::fs::create_dir_all(home.path().join(".claude")).unwrap();
        std::os::unix::fs::symlink(target.path(), home.path().join(".claude/skills")).unwrap();
        let targets = skills_targets_for_home(home.path());
        assert!(
            !targets
                .iter()
                .find(|t| t.target == "claude")
                .unwrap()
                .exists
        );

        assert_eq!(
            scan_device_roots_for_home(home.path()).unwrap_err(),
            "skills root is a symlink"
        );
    }

    fn encode_base64(input: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
            let n = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((n >> 18) & 63) as usize] as char);
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
            out.push(if chunk.len() > 1 {
                TABLE[((n >> 6) & 63) as usize] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[(n & 63) as usize] as char
            } else {
                '='
            });
        }
        out
    }

    fn make_payload(
        skill_id: &str,
        org_id: &str,
        server_url: &str,
        user_id: Option<&str>,
        name: &str,
        version: &str,
        raw_files: &[(&str, &[u8], bool)],
    ) -> (SkillMarker, Vec<InstallSkillFile>) {
        let mut marker_files = BTreeMap::new();
        let mut files = Vec::new();
        for (path, bytes, executable) in raw_files {
            let sha = sha256_hex(bytes);
            marker_files.insert((*path).to_string(), sha.clone());
            files.push(InstallSkillFile {
                path: (*path).to_string(),
                content_base64: encode_base64(bytes),
                sha256: sha,
                executable: *executable,
            });
        }
        let bundle_sha256 = sha256_hex(
            marker_files
                .iter()
                .map(|(k, v)| format!("{k}:{v}"))
                .collect::<Vec<_>>()
                .join("\n")
                .as_bytes(),
        );
        let marker = SkillMarker {
            skill_id: skill_id.to_string(),
            org_id: org_id.to_string(),
            server_url: server_url.to_string(),
            user_id: user_id.map(ToString::to_string),
            name: name.to_string(),
            version: version.to_string(),
            bundle_sha256,
            files: marker_files,
        };
        (marker, files)
    }

    #[test]
    fn install_validates_marker_enforces_ownership_and_detects_edits() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("skills");
        let md_v1 = b"---\nname: demo\ndescription: v1\n---\nHello v1\n";
        let md_v2 = b"---\nname: demo\ndescription: v2\n---\nHello v2\n";
        let script = b"#!/bin/sh\necho ok\n";

        let (mut bad_owner, files_v1) = make_payload(
            "",
            "org-1",
            "https://api.example.com/",
            Some("u-1"),
            "demo",
            "1.0.0",
            &[("SKILL.md", md_v1, false)],
        );
        assert_eq!(
            install_skill_in_root(&root, "demo", &bad_owner, &files_v1, false, false).unwrap_err(),
            "marker is missing its owner"
        );
        bad_owner.skill_id = "sk-1".to_string();
        bad_owner.name = "other".to_string();
        assert_eq!(
            install_skill_in_root(&root, "demo", &bad_owner, &files_v1, false, false).unwrap_err(),
            "marker name does not match the skill name"
        );
        bad_owner.name = "demo".to_string();
        bad_owner
            .files
            .insert("extra.md".to_string(), "00".repeat(32));
        assert_eq!(
            install_skill_in_root(&root, "demo", &bad_owner, &files_v1, false, false).unwrap_err(),
            "marker files do not match the payload"
        );

        let (m1, f1) = make_payload(
            "sk-1",
            "org-1",
            "https://api.example.com/",
            Some("u-1"),
            "demo",
            "1.0.0",
            &[("SKILL.md", md_v1, false), ("bin/run.sh", script, true)],
        );
        let res = install_skill_in_root(&root, "demo", &m1, &f1, false, false).unwrap();
        assert_eq!(res.status, "installed");
        assert!(root.join("demo").join(MANAGED_MARKER_FILE).is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(root.join("demo/bin/run.sh"))
                .unwrap()
                .permissions()
                .mode();
            assert_ne!(mode & 0o111, 0);
        }

        // Repeat install with identical payload reports unchanged.
        let again = install_skill_in_root(&root, "demo", &m1, &f1, false, false).unwrap();
        assert_eq!(again.status, "unchanged");

        // Different owner returns conflict / other_owner.
        let (other_m, other_f) = make_payload(
            "sk-2",
            "org-1",
            "https://api.example.com",
            Some("u-1"),
            "demo",
            "1.0.0",
            &[("SKILL.md", md_v1, false)],
        );
        let conflict =
            install_skill_in_root(&root, "demo", &other_m, &other_f, true, true).unwrap();
        assert_eq!(conflict.status, "conflict");
        assert_eq!(conflict.detail.as_deref(), Some("other_owner"));

        // Local edit blocks non-forced update, force=true replaces.
        std::fs::write(root.join("demo/SKILL.md"), b"local edit").unwrap();
        let (m2, f2) = make_payload(
            "sk-1",
            "org-1",
            "https://api.example.com",
            Some("u-1"),
            "demo",
            "2.0.0",
            &[("SKILL.md", md_v2, false)],
        );
        let edited = install_skill_in_root(&root, "demo", &m2, &f2, false, false).unwrap();
        assert_eq!(edited.status, "edited");
        let forced = install_skill_in_root(&root, "demo", &m2, &f2, true, false).unwrap();
        assert_eq!(forced.status, "installed");
        assert_eq!(std::fs::read(root.join("demo/SKILL.md")).unwrap(), md_v2);
    }

    #[test]
    fn install_handles_unmanaged_conflicts_and_rolls_back_on_swap_failures() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("skills");
        let unmanaged = root.join("mine");
        std::fs::create_dir_all(&unmanaged).unwrap();
        std::fs::write(unmanaged.join("SKILL.md"), b"user skill").unwrap();

        let md = b"---\nname: mine\ndescription: managed\n---\nNew\n";
        let (m, f) = make_payload(
            "sk-m",
            "org-1",
            "https://api.example.com",
            Some("u-1"),
            "mine",
            "1.0.0",
            &[("SKILL.md", md, false)],
        );

        let c = install_skill_in_root(&root, "mine", &m, &f, false, false).unwrap();
        assert_eq!(c.status, "conflict");
        assert_eq!(c.detail.as_deref(), Some("unmanaged"));
        assert_eq!(
            std::fs::read_to_string(unmanaged.join("SKILL.md")).unwrap(),
            "user skill"
        );

        // Failure before swap leaves original untouched and removes staging dir.
        let err =
            install_skill_in_root_with_hook(&root, "mine", &m, &f, false, true, |h, _, _, _| {
                if h == InstallStageHook::BeforeSwapIn {
                    return Err("injected before swap".to_string());
                }
                Ok(())
            })
            .unwrap_err();
        assert_eq!(err, "injected before swap");
        assert_eq!(
            std::fs::read_to_string(unmanaged.join("SKILL.md")).unwrap(),
            "user skill"
        );

        // Failure after backup restores `.benaios-old-` and removes staging dir.
        let err =
            install_skill_in_root_with_hook(&root, "mine", &m, &f, false, true, |h, _, _, _| {
                if h == InstallStageHook::AfterBackupBeforeSwapIn {
                    return Err("injected after backup".to_string());
                }
                Ok(())
            })
            .unwrap_err();
        assert_eq!(err, "injected after backup");
        assert_eq!(
            std::fs::read_to_string(unmanaged.join("SKILL.md")).unwrap(),
            "user skill"
        );

        // Replace unmanaged succeeds cleanly and leaves no staging/old dirs behind.
        let ok = install_skill_in_root(&root, "mine", &m, &f, false, true).unwrap();
        assert_eq!(ok.status, "installed");
        assert_eq!(std::fs::read(root.join("mine/SKILL.md")).unwrap(), md);
        let leftovers: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with(STAGING_PREFIX) || n.starts_with(OLD_PREFIX))
            .collect();
        assert!(leftovers.is_empty());

        // Ownership-checked release and delete.
        let wrong_owner = SkillOwner {
            skill_id: "sk-other".to_string(),
            org_id: "org-1".to_string(),
            server_url: "https://api.example.com".to_string(),
            user_id: Some("u-1".to_string()),
        };
        let right_owner = SkillOwner {
            skill_id: "sk-m".to_string(),
            org_id: "org-1".to_string(),
            server_url: "https://api.example.com/".to_string(),
            user_id: Some("u-1".to_string()),
        };
        assert_eq!(
            remove_skill_in_root(&root, "mine", &wrong_owner, "delete")
                .unwrap()
                .status,
            "skipped"
        );
        assert_eq!(
            remove_skill_in_root(&root, "mine", &right_owner, "release")
                .unwrap()
                .status,
            "released"
        );
        assert!(!root.join("mine").join(MANAGED_MARKER_FILE).exists());
        assert!(root.join("mine/SKILL.md").is_file());

        // Re-adopt with replace_unmanaged, then delete cleanly.
        assert_eq!(
            install_skill_in_root(&root, "mine", &m, &f, false, true)
                .unwrap()
                .status,
            "installed"
        );
        assert_eq!(
            remove_skill_in_root(&root, "mine", &right_owner, "delete")
                .unwrap()
                .status,
            "removed"
        );
        assert!(!root.join("mine").exists());
        assert_eq!(
            remove_skill_in_root(&root, "mine", &right_owner, "delete")
                .unwrap()
                .status,
            "missing"
        );
        assert!(remove_skill_in_root(&root, "mine", &right_owner, "nuke").is_err());
    }

    #[test]
    fn export_zip_validates_paths_and_round_trips() {
        let tmp = TempDir::new().unwrap();
        let files = vec![
            ExportSkillFile {
                path: "SKILL.md".to_string(),
                content: Some("---\nname: exported\ndescription: demo\n---\nBody\n".to_string()),
                content_base64: None,
                executable: false,
            },
            ExportSkillFile {
                path: "refs/note.md".to_string(),
                content: None,
                content_base64: Some(encode_base64(b"Note body")),
                executable: false,
            },
        ];

        assert_eq!(
            skills_export_zip(Path::new("relative.zip"), "exported", &files).unwrap_err(),
            "export path must be absolute"
        );
        assert_eq!(
            skills_export_zip(&tmp.path().join("out.tar"), "exported", &files).unwrap_err(),
            "export path must end in .zip"
        );

        let dest = tmp.path().join("exported.zip");
        skills_export_zip(&dest, "exported", &files).unwrap();
        let parsed = skills_read_zip(&dest).unwrap();
        assert_eq!(parsed.name, "exported");
        assert_eq!(parsed.files.len(), 2);
        assert_eq!(parsed.files[0].rel_path, "SKILL.md");
        assert_eq!(parsed.files[1].content, "Note body");

        let dup_files = vec![files[0].clone(), files[0].clone()];
        assert!(skills_export_zip(&tmp.path().join("dup.zip"), "exported", &dup_files).is_err());
    }

    #[test]
    fn install_post_commit_cleanup_and_rollback_failure_preserve_backups() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("skills");
        let dest = root.join("mine");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("SKILL.md"), b"original v0").unwrap();

        let md_v1 = b"---\nname: mine\ndescription: v1\n---\nNew v1\n";
        let (m1, f1) = make_payload(
            "sk-m",
            "org-1",
            "https://api.example.com",
            Some("u-1"),
            "mine",
            "1.0.0",
            &[("SKILL.md", md_v1, false)],
        );

        // 1. Post-commit hook failure preserves `.benaios-old-*` and reports live commit.
        let mut preserved_old = None;
        let err = install_skill_in_root_with_hook(
            &root,
            "mine",
            &m1,
            &f1,
            false,
            true,
            |h, _, _, old| {
                if h == InstallStageHook::AfterSwapInBeforeRemoveOld {
                    preserved_old = Some(old.to_path_buf());
                    return Err("injected post-commit".to_string());
                }
                Ok(())
            },
        )
        .unwrap_err();
        assert!(err.contains("installed, post-commit cleanup pending"));
        assert!(err.contains("injected post-commit"));
        assert_eq!(std::fs::read(dest.join("SKILL.md")).unwrap(), md_v1);
        let old_dir = preserved_old.unwrap();
        assert!(old_dir.is_dir());
        assert_eq!(
            std::fs::read_to_string(old_dir.join("SKILL.md")).unwrap(),
            "original v0"
        );
        std::fs::remove_dir_all(&old_dir).unwrap();

        // 2. Backup removal failure is surfaced explicitly instead of swallowed.
        let md_v2 = b"---\nname: mine\ndescription: v2\n---\nNew v2\n";
        let (m2, f2) = make_payload(
            "sk-m",
            "org-1",
            "https://api.example.com",
            Some("u-1"),
            "mine",
            "2.0.0",
            &[("SKILL.md", md_v2, false)],
        );
        let cleanup_err = install_skill_in_root_with_hook(
            &root,
            "mine",
            &m2,
            &f2,
            false,
            true,
            |h, _, _, old| {
                if h == InstallStageHook::AfterSwapInBeforeRemoveOld {
                    // Remove backup early so `remove_dir_all(&old)` returns an error.
                    std::fs::remove_dir_all(old).unwrap();
                }
                Ok(())
            },
        )
        .unwrap_err();
        assert!(cleanup_err.contains("installed, failed to remove backup directory"));
        assert_eq!(std::fs::read(dest.join("SKILL.md")).unwrap(), md_v2);

        // 3. Rollback failure reports BOTH errors and leaves `.benaios-old-*` recoverable.
        let md_v3 = b"---\nname: mine\ndescription: v3\n---\nNew v3\n";
        let (m3, f3) = make_payload(
            "sk-m",
            "org-1",
            "https://api.example.com",
            Some("u-1"),
            "mine",
            "3.0.0",
            &[("SKILL.md", md_v3, false)],
        );
        let mut failed_rb_old = None;
        let rb_err = install_skill_in_root_with_hook(
            &root,
            "mine",
            &m3,
            &f3,
            false,
            true,
            |h, _, dst, old| {
                if h == InstallStageHook::AfterBackupBeforeSwapIn {
                    // Place a non-empty directory at `dst` so `rename(old, dst)` fails.
                    std::fs::create_dir(dst).unwrap();
                    std::fs::write(dst.join("blocker"), b"x").unwrap();
                    failed_rb_old = Some(old.to_path_buf());
                    return Err("injected pre-commit".to_string());
                }
                Ok(())
            },
        )
        .unwrap_err();
        assert!(rb_err.contains("injected pre-commit"));
        assert!(rb_err.contains("rollback failed"));
        let rb_old_dir = failed_rb_old.unwrap();
        assert!(rb_old_dir.is_dir());
        assert_eq!(std::fs::read(rb_old_dir.join("SKILL.md")).unwrap(), md_v2);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinked_target_ancestors_for_claude_and_agents() {
        let home = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();

        for (target, parent) in [("claude", ".claude"), ("agents", ".agents")] {
            std::os::unix::fs::symlink(outside.path(), home.path().join(parent)).unwrap();
            assert_eq!(
                resolve_managed_target_root_for_home(home.path(), target, true).unwrap_err(),
                "skills root is a symlink"
            );
            assert_eq!(
                resolve_managed_target_root_for_home(home.path(), target, false).unwrap_err(),
                "skills root is a symlink"
            );
        }
    }

    #[test]
    fn export_zip_replaces_existing_and_cleans_temp_on_rename_failure() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().join("archive.zip");
        let v1 = vec![ExportSkillFile {
            path: "SKILL.md".to_string(),
            content: Some("---\nname: exp\ndescription: v1\n---\nv1\n".to_string()),
            content_base64: None,
            executable: false,
        }];
        let v2 = vec![ExportSkillFile {
            path: "SKILL.md".to_string(),
            content: Some("---\nname: exp\ndescription: v2\n---\nv2\n".to_string()),
            content_base64: None,
            executable: false,
        }];

        skills_export_zip(&dest, "exp", &v1).unwrap();
        // Existing destination is replaced atomically with v2.
        skills_export_zip(&dest, "exp", &v2).unwrap();
        let parsed = skills_read_zip(&dest).unwrap();
        assert_eq!(
            parsed.files[0].content,
            "---\nname: exp\ndescription: v2\n---\nv2\n"
        );

        // Injected rename failure leaves existing destination intact and removes temp file.
        let err = export_zip_with_rename(&dest, "exp", &v1, |_, _| {
            Err("injected rename failure".to_string())
        })
        .unwrap_err();
        assert_eq!(err, "injected rename failure");
        let parsed_after = skills_read_zip(&dest).unwrap();
        assert_eq!(
            parsed_after.files[0].content,
            "---\nname: exp\ndescription: v2\n---\nv2\n"
        );
        let leftovers: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with(STAGING_PREFIX))
            .collect();
        assert!(leftovers.is_empty());

        // Attempting to export onto an existing directory fails cleanly with no temp file.
        let dir_dest = tmp.path().join("folder.zip");
        std::fs::create_dir(&dir_dest).unwrap();
        assert!(skills_export_zip(&dir_dest, "exp", &v1).is_err());
        let leftovers2: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with(STAGING_PREFIX))
            .collect();
        assert!(leftovers2.is_empty());
    }
}
