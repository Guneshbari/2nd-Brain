//! Knowledge Health & Optimizer — deterministic Rust implementation of all 10 source frameworks.
//!
//! Preserves exact source framework numbering & names:
//! - F1: Anthropic CLAUDE.md
//! - F2: Karpathy LLM Wiki
//! - F3: Caveman Compression
//! - F4: Chroma Context Rot
//! - F5: Anthropic Memory
//! - F6: Progressive Disclosure
//! - G7: General Hygiene
//! - F8: Reflection (Anthropic Dreams)
//! - F9: Architecture & Discoverability
//! - F10: Claude 5 Rule Rewriting

use crate::db::Database;
use crate::notefile::validate_rel_path;
use crate::workspace_core::{
    self, check_read_permission, ensure_workspace_tables, file_sha256, is_protected_rel, now_ms,
    sha256_bytes, PermissionMode,
};
use regex::Regex;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use uuid::Uuid;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameworkSummary {
    pub code: String,
    pub name: String,
    pub fail: usize,
    pub warn: usize,
    pub info: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizerFinding {
    pub id: String,
    pub framework: String,
    pub framework_name: String,
    pub severity: String, // "fail" | "warn" | "info"
    pub rel_path: String,
    pub line: Option<usize>,
    pub title: String,
    pub evidence: String,
    pub proposed_fix: String,
    pub deterministic: bool,
    pub can_auto_apply: bool,
    pub expected_sha256: Option<String>,
    pub proposed_content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizerRunSummary {
    pub id: String,
    pub ts_ms: i64,
    pub scope: String,
    pub total_files: usize,
    pub total_bytes: u64,
    pub fail_count: usize,
    pub warn_count: usize,
    pub info_count: usize,
    pub score: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizerAuditReport {
    pub run: OptimizerRunSummary,
    pub frameworks: Vec<FrameworkSummary>,
    pub findings: Vec<OptimizerFinding>,
}

const FRAMEWORKS: &[(&str, &str)] = &[
    ("F1", "Anthropic CLAUDE.md"),
    ("F2", "Karpathy LLM Wiki"),
    ("F3", "Caveman Compression"),
    ("F4", "Chroma Context Rot"),
    ("F5", "Anthropic Memory"),
    ("F6", "Progressive Disclosure"),
    ("G7", "General Hygiene"),
    ("F8", "Reflection (Anthropic Dreams)"),
    ("F9", "Architecture & Discoverability"),
    ("F10", "Claude 5 Rule Rewriting"),
];

fn framework_name(code: &str) -> &'static str {
    FRAMEWORKS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| *n)
        .unwrap_or("Unknown")
}

struct ScannedNote {
    rel_path: String,
    file_name: String,
    stem_lower: String,
    content: String,
    bytes: u64,
    sha256: String,
    is_claude_md: bool,
    is_skill_md: bool,
    is_index: bool,
}

fn scan_markdown_files_scoped(
    db: &Database,
    vault_root: &Path,
    scope: Option<&str>,
    allowed_folders: Option<&[String]>,
    max_reads: Option<u32>,
    actor: &str,
) -> Result<(Vec<ScannedNote>, u32), String> {
    let scope_norm = scope
        .map(|s| s.replace('\\', "/").trim_matches('/').to_string())
        .filter(|s| !s.is_empty());

    if let (Some(ref sc), Some(folders)) = (&scope_norm, allowed_folders) {
        if let Err(err) = check_read_permission(PermissionMode::ReadWriteScoped, folders, sc) {
            let _ = workspace_core::log_audit(
                db,
                actor,
                "optimizer",
                "read",
                Some(sc),
                "deny",
                "denied",
                Some(&err),
            );
            return Err(err);
        }
    }

    let mut notes = Vec::new();
    let mut denied_count = 0u32;
    let max_r = max_reads.unwrap_or(u32::MAX);
    for entry in WalkDir::new(vault_root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if (notes.len() as u32) >= max_r {
            break;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(vault_root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if is_protected_rel(&rel_str) || !rel_str.to_ascii_lowercase().ends_with(".md") {
            continue;
        }
        if let Some(ref sc) = scope_norm {
            if !(rel_str == *sc || rel_str.starts_with(&format!("{sc}/"))) {
                continue;
            }
        }
        if let Some(folders) = allowed_folders {
            if let Err(err) =
                check_read_permission(PermissionMode::ReadWriteScoped, folders, &rel_str)
            {
                denied_count += 1;
                if denied_count <= 20 {
                    let _ = workspace_core::log_audit(
                        db,
                        actor,
                        "optimizer",
                        "read",
                        Some(&rel_str),
                        "deny",
                        "denied",
                        Some(&err),
                    );
                }
                continue;
            }
        }
        let Ok(bytes_vec) = std::fs::read(entry.path()) else {
            continue;
        };
        let bytes = bytes_vec.len() as u64;
        let Ok(content) = String::from_utf8(bytes_vec.clone()) else {
            continue;
        };
        let file_name = entry.file_name().to_string_lossy().to_string();
        let lower = file_name.to_ascii_lowercase();
        let stem_lower = entry
            .path()
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        notes.push(ScannedNote {
            rel_path: rel_str,
            file_name,
            stem_lower,
            content,
            bytes,
            sha256: sha256_bytes(&bytes_vec),
            is_claude_md: lower == "claude.md",
            is_skill_md: lower == "skill.md",
            is_index: matches!(
                lower.as_str(),
                "index.md" | "readme.md" | "plot.md" | "claude.md"
            ),
        });
    }
    notes.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok((notes, denied_count))
}

#[allow(clippy::too_many_arguments)]
fn push_finding(
    out: &mut Vec<OptimizerFinding>,
    framework: &str,
    severity: &str,
    rel_path: &str,
    line: Option<usize>,
    title: String,
    evidence: String,
    proposed_fix: String,
    deterministic: bool,
    expected_sha256: Option<String>,
    proposed_content: Option<String>,
) {
    let can_auto_apply = expected_sha256.is_some() && proposed_content.is_some();
    out.push(OptimizerFinding {
        id: format!("{framework}-{}", out.len() + 1),
        framework: framework.to_string(),
        framework_name: framework_name(framework).to_string(),
        severity: severity.to_string(),
        rel_path: rel_path.to_string(),
        line,
        title,
        evidence,
        proposed_fix,
        deterministic,
        can_auto_apply,
        expected_sha256,
        proposed_content,
    });
}

fn strip_obsidian_comments(content: &str) -> String {
    let re = Regex::new(r"(?s)%%.*?%%").unwrap();
    re.replace_all(content, "").to_string()
}

fn normalize_frontmatter(content: &str, rel_path: &str) -> String {
    let stem = Path::new(rel_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Note");
    format!("---\ntitle: \"{stem}\"\ntype: note\n---\n\n{content}")
}

/// Runs all 10 optimizer frameworks against the vault (or optional folder scope),
/// persists the audit run in SQLite, and returns the structured report.
pub fn run_optimizer_audit(
    db: &Database,
    vault_root: &Path,
    scope: Option<&str>,
) -> Result<OptimizerAuditReport, String> {
    run_optimizer_audit_scoped(db, vault_root, scope, None, None, "user")
}

/// Runs all 10 optimizer frameworks while enforcing optional folder-scoped read permissions
/// and read budget caps (used when invoked by an Autonomous Operator).
pub fn run_optimizer_audit_scoped(
    db: &Database,
    vault_root: &Path,
    scope: Option<&str>,
    allowed_folders: Option<&[String]>,
    max_reads: Option<u32>,
    actor: &str,
) -> Result<OptimizerAuditReport, String> {
    ensure_workspace_tables(db)?;
    let (notes, _denied) =
        scan_markdown_files_scoped(db, vault_root, scope, allowed_folders, max_reads, actor)?;
    let total_bytes: u64 = notes.iter().map(|n| n.bytes).sum();

    let wikilink_re = Regex::new(r"\[\[([^\]|#]+)(?:[|#][^\]]*)?\]\]").unwrap();
    let comment_re = Regex::new(r"%%[^%]+%%").unwrap();
    let callout_re = Regex::new(r"(?m)^>\s*\[![a-zA-Z]+\]").unwrap();
    let embed_re = Regex::new(r"!\[\[[^\]]+\]\]").unwrap();
    let highlight_re = Regex::new(r"==[^=\n]+==").unwrap();
    let bare_prohibition_re =
        Regex::new(r"(?im)^\s*[-*]?\s*(?:never|do not|don't|must not)\s+.{6,}$").unwrap();
    let filler_re = Regex::new(
        r"(?i)\b(please note that|it is important to note that|in order to|as a matter of fact|make sure to always|just|really|basically|simply|actually|definitely|literally)\b",
    )
    .unwrap();
    let vague_rule_re = Regex::new(
        r"(?i)\b(properly|correctly|appropriate|reasonable|sensible|nicely|carefully|thoughtfully|as needed|when appropriate|as you see fit|follow best practices|write clean code)\b",
    )
    .unwrap();
    let hedge_re = Regex::new(
        r"(?i)\b(I think|I believe|maybe|perhaps|might be|could be|kind of|sort of|seems like|appears to)\b",
    )
    .unwrap();
    let preamble_re = Regex::new(
        r"(?im)^\s*(?:This document explains|In this guide|Welcome to|The purpose of this|Below you will find|We will cover|This file describes)\b",
    )
    .unwrap();
    let bad_filename_re = Regex::new(
        r"(?i)^(?:notes-?\d*|untitled.*|temp.*|file-?\d+|new[-\s]?document.*|draft\d*|document\d*|copy.*|final-?(?:final-?)*.*|\d+)\.md$",
    )
    .unwrap();
    let retired_instr_re = Regex::new(
        r"(?i)\b(double[- ]?check|think step[- ]?by[- ]?step|be thorough|take your time|carefully consider|don't rush)\b",
    )
    .unwrap();
    let aggressive_caps_re =
        Regex::new(r"\b(?:CRITICAL|YOU MUST|ALWAYS|NEVER|MANDATORY|REQUIRED|DO NOT)\b").unwrap();
    let win_path_re = Regex::new(r"[A-Za-z0-9_.-]+\\[A-Za-z0-9_.-]+").unwrap();
    let code_span_re = Regex::new(r"`[^`]*`").unwrap();

    // Build lookup indexes for F2 (wikilinks / orphans) and F8 (duplicate titles)
    let mut name_set: HashSet<String> = HashSet::new();
    let mut title_groups: HashMap<String, Vec<String>> = HashMap::new();
    let mut inbound_counts: HashMap<String, usize> = HashMap::new();
    let mut top_folders: HashSet<String> = HashSet::new();
    let mut folders_with_index: HashSet<String> = HashSet::new();

    for n in &notes {
        name_set.insert(n.stem_lower.clone());
        name_set.insert(n.rel_path.to_ascii_lowercase());
        name_set.insert(
            n.rel_path
                .trim_end_matches(".md")
                .trim_end_matches(".MD")
                .to_ascii_lowercase(),
        );
        title_groups
            .entry(n.stem_lower.clone())
            .or_default()
            .push(n.rel_path.clone());
        if let Some((top, _)) = n.rel_path.split_once('/') {
            top_folders.insert(top.to_string());
            if n.is_index {
                folders_with_index.insert(top.to_string());
            }
        }
    }

    let mut findings = Vec::new();
    let mut has_root_claude = false;
    let mut root_claude_text = String::new();

    for n in &notes {
        let lines: Vec<&str> = n.content.lines().collect();

        // F1: Anthropic CLAUDE.md
        if n.is_claude_md {
            let is_root = n.rel_path.eq_ignore_ascii_case("CLAUDE.md");
            if is_root {
                has_root_claude = true;
                root_claude_text = n.content.clone();
                if !n.content.to_ascii_lowercase().contains("routing") {
                    push_finding(
                        &mut findings,
                        "F1",
                        "warn",
                        &n.rel_path,
                        None,
                        "Root CLAUDE.md missing routing section".to_string(),
                        "No \"routing\" table/section found to guide readers and agents.".to_string(),
                        "Add a Knowledge Routing table mapping top-level folders to their index files.".to_string(),
                        true,
                        None,
                        None,
                    );
                }
                // F4.2: Auto-load context budget (root CLAUDE.md tokens ≈ bytes/4)
                let est_tokens = n.bytes / 4;
                if est_tokens > 6_000 {
                    push_finding(
                        &mut findings,
                        "F4",
                        "fail",
                        &n.rel_path,
                        None,
                        format!("Auto-load context budget exceeded (~{est_tokens} tokens)"),
                        "Root CLAUDE.md exceeds 6,000 estimated tokens.".to_string(),
                        "Move detailed reference sections into linked notes or scoped rules."
                            .to_string(),
                        true,
                        None,
                        None,
                    );
                } else if est_tokens > 3_000 {
                    push_finding(
                        &mut findings,
                        "F4",
                        "warn",
                        &n.rel_path,
                        None,
                        format!("Auto-load context approaching limit (~{est_tokens} tokens)"),
                        "Root CLAUDE.md exceeds the 3,000-token soft target.".to_string(),
                        "Extract non-essential sections into references/.".to_string(),
                        true,
                        None,
                        None,
                    );
                }
            }
            let (warn_limit, fail_limit) = if is_root { (200, 300) } else { (120, 200) };
            if lines.len() > fail_limit {
                push_finding(
                    &mut findings,
                    "F1",
                    "fail",
                    &n.rel_path,
                    None,
                    format!("CLAUDE.md exceeds line ceiling ({} lines)", lines.len()),
                    format!(
                        "Instruction file exceeds {fail_limit} lines ({} bytes).",
                        n.bytes
                    ),
                    "Extract detailed references into linked notes and keep CLAUDE.md concise."
                        .to_string(),
                    true,
                    None,
                    None,
                );
            } else if lines.len() > warn_limit {
                push_finding(
                    &mut findings,
                    "F1",
                    "warn",
                    &n.rel_path,
                    None,
                    format!("CLAUDE.md is long ({} lines)", lines.len()),
                    format!(
                        "Instruction file exceeds {warn_limit} lines ({} bytes).",
                        n.bytes
                    ),
                    "Extract detailed references into linked notes and keep CLAUDE.md concise."
                        .to_string(),
                    true,
                    None,
                    None,
                );
            }
            // F1.2: Vague rule candidates (heuristic — no auto-apply)
            for (idx, line) in lines.iter().enumerate() {
                if let Some(m) = vague_rule_re.find(line) {
                    push_finding(
                        &mut findings,
                        "F1",
                        "warn",
                        &n.rel_path,
                        Some(idx + 1),
                        format!("Vague rule candidate (\"{}\")", m.as_str()),
                        line.trim().to_string(),
                        "Replace with a concrete anchor (path, command, threshold, or named system).".to_string(),
                        false,
                        None,
                        None,
                    );
                    break; // one candidate per file to avoid noise
                }
            }
        }

        // F2: Karpathy LLM Wiki — broken wikilinks (skip fenced code blocks & inline code)
        let mut in_fence = false;
        for (idx, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            let scrubbed = code_span_re.replace_all(line, "");
            for cap in wikilink_re.captures_iter(&scrubbed) {
                let raw_target = cap[1].trim();
                let key = raw_target.to_ascii_lowercase();
                if key.is_empty() || key.contains("://") {
                    continue;
                }
                if name_set.contains(&key) {
                    *inbound_counts.entry(key).or_insert(0) += 1;
                } else {
                    push_finding(
                        &mut findings,
                        "F2",
                        "fail",
                        &n.rel_path,
                        Some(idx + 1),
                        format!("Broken wikilink [[{raw_target}]]"),
                        format!("Target \"{raw_target}\" does not match any Markdown note in scope."),
                        format!("Create \"{raw_target}.md\" or update the link target to an existing note."),
                        true,
                        None,
                        None,
                    );
                }
            }
        }

        // F3: Caveman Compression — verbose filler & hedging in instruction-layer files
        if n.is_claude_md || n.is_skill_md {
            let filler_hits: usize = filler_re.find_iter(&n.content).count();
            if filler_hits >= 2 {
                push_finding(
                    &mut findings,
                    "F3",
                    "info",
                    &n.rel_path,
                    None,
                    format!("Instruction verbosity ({filler_hits} filler phrases)"),
                    "Repeated filler phrases bloat prompt context on every load.".to_string(),
                    "Tighten phrasing to direct, high-signal statements.".to_string(),
                    false,
                    None,
                    None,
                );
            }
            let hedge_hits: usize = hedge_re.find_iter(&n.content).count();
            if hedge_hits >= 1 {
                push_finding(
                    &mut findings,
                    "F3",
                    "warn",
                    &n.rel_path,
                    None,
                    format!("Hedging language in instruction file ({hedge_hits} hits)"),
                    "Hedging weakens imperative instructions in CLAUDE.md/SKILL.md.".to_string(),
                    "Rewrite hedged instructions as direct imperatives.".to_string(),
                    false,
                    None,
                    None,
                );
            }
        }

        // F4: Chroma Context Rot — oversized Markdown files & lead-in preamble
        if n.bytes > 100_000 {
            push_finding(
                &mut findings,
                "F4",
                "fail",
                &n.rel_path,
                None,
                format!("Oversized context file ({:.1} KB)", n.bytes as f64 / 1024.0),
                "Files above 100 KB degrade retrieval precision and context efficiency."
                    .to_string(),
                "Split into smaller atomic notes and link them from an index note.".to_string(),
                true,
                None,
                None,
            );
        } else if n.bytes > 20_000 {
            push_finding(
                &mut findings,
                "F4",
                "warn",
                &n.rel_path,
                None,
                format!("Large note ({:.1} KB)", n.bytes as f64 / 1024.0),
                "Note exceeds 20 KB; consider summarizing key takeaways at the top.".to_string(),
                "Extract subsections into focused notes linked with [[wikilinks]].".to_string(),
                true,
                None,
                None,
            );
        }
        if (n.is_claude_md || n.is_index) && preamble_re.is_match(&n.content) {
            push_finding(
                &mut findings,
                "F4",
                "info",
                &n.rel_path,
                None,
                "Lead-in preamble delays load-bearing rules".to_string(),
                "File opens with introductory prose instead of leading with rules/routing."
                    .to_string(),
                "Move critical rules or routing table to the top of the file.".to_string(),
                false,
                None,
                None,
            );
        }

        // F5: Anthropic Memory — missing frontmatter, generic filenames, topic mono-files
        if !n.content.starts_with("---\n") && !n.content.starts_with("---\r\n") {
            let proposed = normalize_frontmatter(&n.content, &n.rel_path);
            push_finding(
                &mut findings,
                "F5",
                "info",
                &n.rel_path,
                Some(1),
                "Missing YAML frontmatter".to_string(),
                "Note has no frontmatter header (`title`, `type`, `tags`, `updated`).".to_string(),
                "Add minimal YAML frontmatter for better indexing and memory routing.".to_string(),
                true,
                Some(n.sha256.clone()),
                Some(proposed),
            );
        }
        if !n.is_index && bad_filename_re.is_match(&n.file_name) {
            push_finding(
                &mut findings,
                "F5",
                "warn",
                &n.rel_path,
                None,
                format!("Non-descriptive filename \"{}\"", n.file_name),
                "Generic names like notes.md, untitled.md, or temp.md degrade navigation."
                    .to_string(),
                "Rename to a concise, descriptive kebab-case or title filename.".to_string(),
                true,
                None,
                None,
            );
        }
        let h2_count = lines.iter().filter(|l| l.starts_with("## ")).count();
        if !n.is_index && !n.is_claude_md && h2_count > 5 {
            push_finding(
                &mut findings,
                "F5",
                "info",
                &n.rel_path,
                None,
                format!("Possible topic mono-file ({h2_count} H2 sections)"),
                "Notes with more than 5 H2 sections may bundle unrelated topics.".to_string(),
                "Split unrelated H2 sections into focused atomic notes if appropriate.".to_string(),
                false,
                None,
                None,
            );
        }

        // F6: Progressive Disclosure — SKILL.md size, frontmatter validation, Windows paths
        if n.is_skill_md {
            if lines.len() > 500 {
                push_finding(
                    &mut findings,
                    "F6",
                    "fail",
                    &n.rel_path,
                    None,
                    format!("SKILL.md exceeds 500-line ceiling ({} lines)", lines.len()),
                    "Source framework F6.1 requires SKILL.md body under 500 lines.".to_string(),
                    "Extract detailed sections into sibling `references/` files.".to_string(),
                    true,
                    None,
                    None,
                );
            } else if lines.len() > 220 {
                let parent = Path::new(&n.rel_path).parent().unwrap_or(Path::new(""));
                let has_refs = vault_root.join(parent).join("references").is_dir();
                if !has_refs {
                    push_finding(
                        &mut findings,
                        "F6",
                        "warn",
                        &n.rel_path,
                        None,
                        format!("SKILL.md has {} lines without references/", lines.len()),
                        "Long inline skill instructions increase baseline context cost."
                            .to_string(),
                        "Move detailed examples and templates into a sibling `references/` folder."
                            .to_string(),
                        true,
                        None,
                        None,
                    );
                }
            }
            if win_path_re.is_match(&n.content) {
                push_finding(
                    &mut findings,
                    "F6",
                    "warn",
                    &n.rel_path,
                    None,
                    "Windows-style backslash path in SKILL.md".to_string(),
                    "Backslash paths break portability across Linux and macOS.".to_string(),
                    "Use forward-slash POSIX paths (`references/guide.md`).".to_string(),
                    true,
                    None,
                    None,
                );
            }
        }

        // G7: General Hygiene — %%comments%% (fail), Obsidian syntax, duplicate H1
        if comment_re.is_match(&n.content) {
            let stripped = strip_obsidian_comments(&n.content);
            push_finding(
                &mut findings,
                "G7",
                "fail",
                &n.rel_path,
                None,
                "Visible Obsidian %%comment%% found".to_string(),
                "Obsidian-only `%%...%%` comments render as plain visible text in 2nd Brain."
                    .to_string(),
                "Remove the `%%...%%` block or promote it into explicit text.".to_string(),
                true,
                Some(n.sha256.clone()),
                Some(stripped),
            );
        }
        if callout_re.is_match(&n.content)
            || embed_re.is_match(&n.content)
            || highlight_re.is_match(&n.content)
        {
            push_finding(
                &mut findings,
                "G7",
                "warn",
                &n.rel_path,
                None,
                "Obsidian-specific Markdown syntax detected".to_string(),
                "Found `> [!callout]`, `![[embed]]`, or `==highlight==` syntax.".to_string(),
                "Convert to standard Markdown callouts, links, or bold emphasis.".to_string(),
                true,
                None,
                None,
            );
        }
        let h1_count = lines
            .iter()
            .filter(|l| l.starts_with("# ") && !l.starts_with("##"))
            .count();
        if h1_count > 1 {
            push_finding(
                &mut findings,
                "G7",
                "info",
                &n.rel_path,
                None,
                format!("Multiple H1 headings ({h1_count})"),
                "Using more than one `# ` heading can blur note structure and TOC outlines."
                    .to_string(),
                "Demote secondary `# ` headings to `## `.".to_string(),
                true,
                None,
                None,
            );
        }

        // F10: Claude 5 Rule Rewriting — bare prohibitions, retired instructions, aggressive caps
        if n.is_claude_md || n.is_skill_md {
            for (idx, line) in lines.iter().enumerate() {
                if bare_prohibition_re.is_match(line)
                    && !line.to_ascii_lowercase().contains("because")
                    && !line.to_ascii_lowercase().contains("so that")
                    && !line.contains("—")
                {
                    push_finding(
                        &mut findings,
                        "F10",
                        "info",
                        &n.rel_path,
                        Some(idx + 1),
                        "Bare prohibition without rationale".to_string(),
                        line.trim().to_string(),
                        "Rewrite as guidance + reason (\"Prefer X because Y\") so judgment transfers cleanly.".to_string(),
                        false,
                        None,
                        None,
                    );
                }
                if let Some(m) = retired_instr_re.find(line) {
                    push_finding(
                        &mut findings,
                        "F10",
                        "info",
                        &n.rel_path,
                        Some(idx + 1),
                        format!("Retired instruction candidate (\"{}\")", m.as_str()),
                        line.trim().to_string(),
                        "Remove generic self-management instructions; keep only artifact-specific checks with a reason.".to_string(),
                        false,
                        None,
                        None,
                    );
                }
            }
            let caps_hits = aggressive_caps_re.find_iter(&n.content).count();
            if caps_hits >= 3 {
                push_finding(
                    &mut findings,
                    "F10",
                    "warn",
                    &n.rel_path,
                    None,
                    format!("Aggressive all-caps emphasis ({caps_hits} markers)"),
                    "Excessive all-caps markers dilute true safety boundaries.".to_string(),
                    "Reserve all-caps for genuinely irreversible safety/security rules."
                        .to_string(),
                    false,
                    None,
                    None,
                );
            }
        }
    }

    // F2 orphan notes check (skip root CLAUDE.md, daily notes, indexes)
    for n in &notes {
        if n.is_index || n.rel_path.starts_with("Daily/") {
            continue;
        }
        let stem_hits = inbound_counts.get(&n.stem_lower).copied().unwrap_or(0);
        if stem_hits == 0 {
            push_finding(
                &mut findings,
                "F2",
                "info",
                &n.rel_path,
                None,
                format!("Orphan note: {}", n.file_name),
                "No other note in scope links to this note via `[[wikilink]]`.".to_string(),
                "Link this note from a relevant project, index, or hub note.".to_string(),
                true,
                None,
                None,
            );
        }
    }

    // F8: Reflection — duplicate titles across folders (synthesis candidates)
    for (title, paths) in &title_groups {
        if paths.len() > 1 && !matches!(title.as_str(), "readme" | "index" | "claude" | "agents") {
            push_finding(
                &mut findings,
                "F8",
                "warn",
                &paths[0],
                None,
                format!("Duplicate note title \"{title}\" ({} files)", paths.len()),
                format!("Found at: {}", paths.join(", ")),
                "Review both files and either link them distinctly or consolidate after manual approval.".to_string(),
                false,
                None,
                None,
            );
        }
    }

    // F9: Architecture & Discoverability — missing root CLAUDE.md, missing folder indexes, unrouted folders
    if scope.is_none() && !has_root_claude && !notes.is_empty() {
        push_finding(
            &mut findings,
            "F9",
            "warn",
            "CLAUDE.md",
            None,
            "Missing root vault guide (CLAUDE.md)".to_string(),
            "No root `CLAUDE.md` found to orient users and agents.".to_string(),
            "Run Knowledge Workspace Setup to generate a tailored `CLAUDE.md` and routing table."
                .to_string(),
            true,
            None,
            None,
        );
    }
    let mut sorted_folders: Vec<String> = top_folders.into_iter().collect();
    sorted_folders.sort();
    for folder in sorted_folders {
        if !folders_with_index.contains(&folder) {
            push_finding(
                &mut findings,
                "F9",
                "info",
                &folder,
                None,
                format!("Folder \"{folder}/\" has no index note"),
                "No `CLAUDE.md`, `README.md`, or `index.md` found at the root of this folder.".to_string(),
                format!("Add `{folder}/README.md` or `{folder}/CLAUDE.md` describing what belongs here."),
                true,
                None,
                None,
            );
        }
        if has_root_claude && !root_claude_text.contains(&folder) {
            push_finding(
                &mut findings,
                "F9",
                "info",
                "CLAUDE.md",
                None,
                format!("Top-level folder \"{folder}/\" not listed in CLAUDE.md"),
                "Root routing table does not mention this folder.".to_string(),
                format!("Add a routing row for `{folder}/` in `CLAUDE.md`."),
                true,
                None,
                None,
            );
        }
    }

    let mut frameworks = Vec::new();
    for (code, name) in FRAMEWORKS {
        let mut fail = 0;
        let mut warn = 0;
        let mut info = 0;
        for f in &findings {
            if f.framework == *code {
                match f.severity.as_str() {
                    "fail" => fail += 1,
                    "warn" => warn += 1,
                    _ => info += 1,
                }
            }
        }
        frameworks.push(FrameworkSummary {
            code: (*code).to_string(),
            name: (*name).to_string(),
            fail,
            warn,
            info,
        });
    }

    let fail_count = findings.iter().filter(|f| f.severity == "fail").count();
    let warn_count = findings.iter().filter(|f| f.severity == "warn").count();
    let info_count = findings.iter().filter(|f| f.severity == "info").count();
    let penalty = (fail_count * 10 + warn_count * 3 + info_count).min(100) as u32;
    let score = 100u32.saturating_sub(penalty);

    let run = OptimizerRunSummary {
        id: Uuid::new_v4().to_string(),
        ts_ms: now_ms(),
        scope: scope.unwrap_or("full-vault").to_string(),
        total_files: notes.len(),
        total_bytes,
        fail_count,
        warn_count,
        info_count,
        score,
    };

    let findings_json = serde_json::to_string(&findings).map_err(|e| e.to_string())?;
    db.conn()
        .execute(
            "INSERT INTO optimizer_runs
                (id, ts_ms, scope, total_files, total_bytes, fail_count, warn_count, info_count, score, findings_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                run.id,
                run.ts_ms,
                run.scope,
                run.total_files as i64,
                run.total_bytes as i64,
                run.fail_count as i64,
                run.warn_count as i64,
                run.info_count as i64,
                run.score as i64,
                findings_json
            ],
        )
        .map_err(|e| format!("failed to persist optimizer run: {e}"))?;

    let detail = format!(
        "score={} fail={} warn={} info={}",
        run.score, run.fail_count, run.warn_count, run.info_count
    );
    workspace_core::log_audit(
        db,
        "user",
        "optimizer",
        "audit",
        Some(&run.scope),
        "allow",
        "ok",
        Some(&detail),
    )?;

    Ok(OptimizerAuditReport {
        run,
        frameworks,
        findings,
    })
}

pub fn list_optimizer_runs(
    db: &Database,
    limit: usize,
) -> Result<Vec<OptimizerRunSummary>, String> {
    ensure_workspace_tables(db)?;
    let lim = limit.clamp(1, 100) as i64;
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, ts_ms, scope, total_files, total_bytes, fail_count, warn_count, info_count, score
             FROM optimizer_runs
             ORDER BY ts_ms DESC
             LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([lim], |r| {
            Ok(OptimizerRunSummary {
                id: r.get(0)?,
                ts_ms: r.get(1)?,
                scope: r.get(2)?,
                total_files: r.get::<_, i64>(3)? as usize,
                total_bytes: r.get::<_, i64>(4)? as u64,
                fail_count: r.get::<_, i64>(5)? as usize,
                warn_count: r.get::<_, i64>(6)? as usize,
                info_count: r.get::<_, i64>(7)? as usize,
                score: r.get::<_, i64>(8)? as u32,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Safely applies a single approved content fix: validates path, checks expected SHA-256
/// to reject concurrent edits, saves a recovery copy to Trash, writes atomically, re-indexes,
/// and records an audit log entry.
pub fn apply_optimizer_fix(
    db: &mut Database,
    vault_root: &Path,
    rel_path: &str,
    expected_sha256: &str,
    new_content: &str,
    framework: &str,
    summary: &str,
) -> Result<(), String> {
    if is_protected_rel(rel_path) {
        return Err(format!("refusing to modify protected path: {rel_path}"));
    }
    let abs = validate_rel_path(vault_root, rel_path)?;
    if !abs.is_file() {
        return Err("target note no longer exists".to_string());
    }
    let current_sha = file_sha256(&abs)?;
    if current_sha != expected_sha256 {
        return Err(format!(
            "conflict: \"{rel_path}\" changed on disk since the audit ran"
        ));
    }
    let optimizer_principal = crate::ai_runtime::AgentPrincipal {
        agent_id: "optimizer".to_string(),
        display_name: "Optimizer".to_string(),
        protocol: "desktop".to_string(),
        session_id: format!("optimizer-{}", now_ms()),
        permission_mode: crate::workspace_core::PermissionMode::Maintenance,
        allowed_folders: Vec::new(),
        read_folders: Vec::new(),
        write_folders: Vec::new(),
        allowed_operations: Vec::new(),
    };
    crate::knowledge_sync::write_vault_file_and_record(
        db,
        vault_root,
        &optimizer_principal,
        rel_path,
        new_content.as_bytes(),
        true,
        &format!("Optimizer fix ({framework}): {summary}"),
    )?;

    workspace_core::log_audit(
        db,
        "user",
        "optimizer",
        "apply_fix",
        Some(rel_path),
        "allow",
        "ok",
        Some(&format!("{framework}: {summary}")),
    )?;
    Ok(())
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Renders a self-contained HTML audit report for saving/opening in the built-in HTML viewer.
pub fn render_html_report(report: &OptimizerAuditReport) -> String {
    let mut rows = String::new();
    for f in &report.findings {
        let color = match f.severity.as_str() {
            "fail" => "#ef4444",
            "warn" => "#f59e0b",
            _ => "#3b82f6",
        };
        rows.push_str(&format!(
            "<tr><td><span style='color:{color};font-weight:700;text-transform:uppercase'>{}</span></td>\
             <td>{}</td><td><code>{}</code></td><td><strong>{}</strong><div style='opacity:.75;font-size:12px'>{}</div></td>\
             <td>{}</td></tr>",
            html_escape(&f.severity),
            html_escape(&f.framework),
            html_escape(&f.rel_path),
            html_escape(&f.title),
            html_escape(&f.evidence),
            html_escape(&f.proposed_fix),
        ));
    }

    format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>2nd Brain Audit Report</title>\
         <style>body{{font-family:system-ui,sans-serif;background:#141518;color:#eef0f4;margin:0;padding:32px;}}\
         h1{{margin:0 0 6px}} .meta{{color:#9aa0ad;margin-bottom:24px}}\
         .kpis{{display:grid;grid-template-columns:repeat(5,1fr);gap:12px;margin-bottom:24px}}\
         .kpi{{background:#202227;border:1px solid #2e3138;border-radius:10px;padding:14px}}\
         .kpi strong{{display:block;font-size:26px;margin-top:4px}}\
         table{{width:100%;border-collapse:collapse;background:#1b1d22;border-radius:10px;overflow:hidden}}\
         th,td{{padding:10px 12px;border-bottom:1px solid #2a2d34;text-align:left;vertical-align:top;font-size:13px}}\
         th{{background:#24272e;text-transform:uppercase;font-size:11px;letter-spacing:.04em;color:#a0a6b4}}\
         code{{background:#282a31;padding:2px 6px;border-radius:4px;font-size:12px}}</style></head>\
         <body><h1>2nd Brain — Knowledge Health Report</h1>\
         <div class='meta'>Scope: {} · Files: {} · Bytes: {}</div>\
         <div class='kpis'>\
         <div class='kpi'><span>Score</span><strong>{}/100</strong></div>\
         <div class='kpi'><span>Files</span><strong>{}</strong></div>\
         <div class='kpi'><span>Fail</span><strong style='color:#ef4444'>{}</strong></div>\
         <div class='kpi'><span>Warn</span><strong style='color:#f59e0b'>{}</strong></div>\
         <div class='kpi'><span>Info</span><strong style='color:#60a5fa'>{}</strong></div>\
         </div><table><thead><tr><th>Severity</th><th>Framework</th><th>File</th><th>Finding</th><th>Proposed Fix</th></tr></thead>\
         <tbody>{}</tbody></table></body></html>",
        html_escape(&report.run.scope),
        report.run.total_files,
        report.run.total_bytes,
        report.run.score,
        report.run.total_files,
        report.run.fail_count,
        report.run.warn_count,
        report.run.info_count,
        rows
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn optimizer_detects_all_major_issues_and_applies_fix_safely() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();

        std::fs::write(
            tmp.path().join("bad.md"),
            "# First\n\n%%secret note%%\n\nSee [[Missing Target]]\n\n# Second\n",
        )
        .unwrap();
        std::fs::create_dir_all(tmp.path().join("Notes")).unwrap();
        std::fs::write(tmp.path().join("Notes/dup.md"), "a").unwrap();
        std::fs::create_dir_all(tmp.path().join("Other")).unwrap();
        std::fs::write(tmp.path().join("Other/dup.md"), "b").unwrap();

        let report = run_optimizer_audit(&db, tmp.path(), None).unwrap();
        assert_eq!(report.frameworks.len(), 10);
        assert!(report
            .findings
            .iter()
            .any(|f| f.framework == "F2" && f.severity == "fail"));
        assert!(report
            .findings
            .iter()
            .any(|f| f.framework == "G7" && f.title.contains("%%comment%%")));
        assert!(report.findings.iter().any(|f| f.framework == "F8"));
        assert!(report.findings.iter().any(|f| f.framework == "F9"));

        let g7 = report
            .findings
            .iter()
            .find(|f| f.framework == "G7" && f.can_auto_apply)
            .unwrap();
        let mut db_mut = db;
        // Concurrent modification check: wrong SHA must fail.
        assert!(apply_optimizer_fix(
            &mut db_mut,
            tmp.path(),
            &g7.rel_path,
            "0000",
            g7.proposed_content.as_deref().unwrap(),
            "G7",
            "strip comment"
        )
        .is_err());

        // Matching SHA succeeds, backs up original to trash, and cleans content.
        apply_optimizer_fix(
            &mut db_mut,
            tmp.path(),
            &g7.rel_path,
            g7.expected_sha256.as_deref().unwrap(),
            g7.proposed_content.as_deref().unwrap(),
            "G7",
            "strip comment",
        )
        .unwrap();
        let updated = std::fs::read_to_string(tmp.path().join("bad.md")).unwrap();
        assert!(!updated.contains("%%secret note%%"));
        assert!(!crate::trash::list_trash_copies(tmp.path())
            .unwrap()
            .is_empty());

        let runs = list_optimizer_runs(&db_mut, 5).unwrap();
        assert_eq!(runs.len(), 1);
        let html = render_html_report(&report);
        assert!(html.contains("2nd Brain — Knowledge Health Report"));
    }

    #[test]
    fn optimizer_validates_all_ten_frameworks_and_skips_code_fence_wikilinks() {
        let tmp = TempDir::new().unwrap();
        let db = Database::open_vault(tmp.path()).unwrap();

        // F1 (missing routing + vague rule), F3 (filler + hedge), F4 (preamble),
        // F10 (bare prohibition + retired instruction + aggressive caps)
        std::fs::write(
            tmp.path().join("CLAUDE.md"),
            "This document explains our vault.\n\
             Please note that we just want to keep things clean and work properly.\n\
             I think maybe we should double-check our work.\n\
             NEVER delete notes.\n\
             CRITICAL ALWAYS MANDATORY rule.\n",
        )
        .unwrap();

        // F2 false-positive check: wikilinks inside code fences and inline code must NOT fail.
        std::fs::write(
            tmp.path().join("code-demo.md"),
            "---\ntitle: Code Demo\ntype: note\n---\n\n\
             Inline example: `[[Not A Real Link]]`\n\
             ```markdown\n\
             [[Also Not A Real Link]]\n\
             ```\n",
        )
        .unwrap();

        // F5: non-descriptive filename + >5 H2 mono-file
        std::fs::write(
            tmp.path().join("temp.md"),
            "## One\n## Two\n## Three\n## Four\n## Five\n## Six\n",
        )
        .unwrap();

        // F6: Windows backslash path in SKILL.md
        std::fs::create_dir_all(tmp.path().join("Skills/demo")).unwrap();
        std::fs::write(
            tmp.path().join("Skills/demo/SKILL.md"),
            "---\nname: demo\ndescription: demo skill\n---\n\nSee references\\guide.md\n",
        )
        .unwrap();

        // G7: visible %%comment%%
        std::fs::write(tmp.path().join("hygiene.md"), "Hello %%hidden%%\n").unwrap();

        // F8: duplicate title across folders
        std::fs::create_dir_all(tmp.path().join("FolderA")).unwrap();
        std::fs::create_dir_all(tmp.path().join("FolderB")).unwrap();
        std::fs::write(tmp.path().join("FolderA/shared.md"), "a").unwrap();
        std::fs::write(tmp.path().join("FolderB/shared.md"), "b").unwrap();

        let r1 = run_optimizer_audit(&db, tmp.path(), None).unwrap();
        let r2 = run_optimizer_audit(&db, tmp.path(), None).unwrap();

        // Reproducible score and finding count.
        assert_eq!(r1.run.score, r2.run.score);
        assert_eq!(r1.findings.len(), r2.findings.len());

        // Code-fence & inline-code wikilinks must NOT trigger F2 broken link fails.
        assert!(!r1
            .findings
            .iter()
            .any(|f| f.framework == "F2" && f.evidence.contains("Not A Real Link")));

        for code in ["F1", "F2", "F3", "F4", "F5", "F6", "G7", "F8", "F9", "F10"] {
            assert!(
                r1.findings.iter().any(|f| f.framework == code),
                "expected finding for framework {code}"
            );
        }

        // Heuristic findings must NEVER have can_auto_apply = true.
        assert!(r1
            .findings
            .iter()
            .filter(|f| !f.deterministic)
            .all(|f| !f.can_auto_apply));
    }
}
