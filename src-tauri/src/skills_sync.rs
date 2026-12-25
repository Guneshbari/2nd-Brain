//! Stage 5.2 — Skills Discovery & Parsing (`src/skills_sync.rs`).
//!
//! Strictly limited to target discovery, path/size validation, scanning,
//! folder/ZIP reading, and device skill-file inspection.
//! Installation, removal, managed-file writes, and ZIP export belong to Stage 5.3.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use zip::ZipArchive;

pub const MAX_SKILL_BYTES: u64 = 25 * 1024 * 1024;
pub const MAX_REL_PATH_LEN: usize = 240;
pub const MAX_COMPONENT_LEN: usize = 100;
pub const SKILL_MD_FILE: &str = "SKILL.md";
pub const MANAGED_MARKER_FILE: &str = ".benaios-managed.json";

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
}
