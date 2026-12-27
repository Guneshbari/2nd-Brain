use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

pub const MAX_NOTE_BYTES: usize = 4 * 1024 * 1024;
pub const NOTE_EXTENSIONS: &[&str] = &["md", "mdx", "txt", "htm", "html"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExtractedLink {
    pub raw_target: String,
    pub link_text: String,
    pub position: i64,
}

#[derive(Debug, Clone)]
pub struct ParsedNote {
    pub title: String,
    pub frontmatter: Option<JsonValue>,
    pub tags: Vec<String>,
    pub links: Vec<ExtractedLink>,
    pub body_for_fts: String,
    pub sha256: String,
    pub truncated_at_cap: bool,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Validates that `rel` is a safe relative path inside `vault_root`
/// (no NULs, backslashes, leading `/`, `..`, `.context/`, or escaping symlinks).
pub fn validate_rel_path(vault_root: &Path, rel: &str) -> Result<PathBuf, String> {
    if rel.is_empty() || rel.contains('\0') || rel.contains('\\') {
        return Err("invalid relative path".to_string());
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err("path is outside the vault".to_string());
    }
    for comp in rel_path.components() {
        match comp {
            Component::Normal(seg) => {
                if seg == ".context" {
                    return Err("refusing access to .context internals".to_string());
                }
            }
            Component::CurDir => {}
            _ => return Err("path traversal is not allowed".to_string()),
        }
    }

    let canon_root = std::fs::canonicalize(vault_root)
        .map_err(|e| format!("failed to canonicalize vault root: {e}"))?;
    let candidate = canon_root.join(rel_path);

    // Reject symlinks on any existing ancestor or target component.
    let mut cur = canon_root.clone();
    for comp in rel_path.components() {
        if let Component::Normal(seg) = comp {
            cur.push(seg);
            if let Ok(meta) = std::fs::symlink_metadata(&cur) {
                if meta.file_type().is_symlink() {
                    return Err("symlinks are not allowed".to_string());
                }
            }
        }
    }

    if candidate.exists() {
        let canon_cand = std::fs::canonicalize(&candidate)
            .map_err(|e| format!("failed to canonicalize path: {e}"))?;
        if !canon_cand.starts_with(&canon_root) {
            return Err("resolved path escapes the vault".to_string());
        }
    }

    Ok(candidate)
}

pub fn atomic_write_bytes(abs_path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = abs_path
        .parent()
        .ok_or_else(|| "destination has no parent directory".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("failed to create parent directory: {e}"))?;

    let tmp_name = format!(".tmp.{}.part", uuid::Uuid::new_v4());
    let tmp_path = parent.join(tmp_name);
    {
        let mut f = std::fs::File::create(&tmp_path)
            .map_err(|e| format!("failed to create temp file: {e}"))?;
        f.write_all(bytes)
            .map_err(|e| format!("failed to write temp file: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("failed to sync temp file: {e}"))?;
    }
    std::fs::rename(&tmp_path, abs_path)
        .map_err(|e| format!("failed to replace destination file: {e}"))?;
    Ok(())
}

pub fn parse_frontmatter(content: &str) -> (Option<JsonValue>, &str) {
    let trimmed = content.strip_prefix("\u{feff}").unwrap_or(content);
    if !trimmed.starts_with("---\n") && !trimmed.starts_with("---\r\n") {
        return (None, content);
    }
    let after_open = if let Some(rest) = trimmed.strip_prefix("---\r\n") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("---\n") {
        rest
    } else {
        return (None, content);
    };

    if let Some(end_idx) = after_open.find("\n---") {
        let yaml_str = &after_open[..end_idx];
        let rest_start = end_idx + 4;
        let rest = after_open[rest_start..]
            .strip_prefix("\r\n")
            .or_else(|| after_open[rest_start..].strip_prefix('\n'))
            .unwrap_or(&after_open[rest_start..]);
        let parsed = serde_yaml::from_str::<JsonValue>(yaml_str).ok();
        return (parsed, rest);
    }

    (None, content)
}

fn h1_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?m)^#\s+(.+?)\s*$").unwrap())
}

/// Returns a copy of `body` with fenced code blocks (`` ``` `` / `~~~`) and inline code spans
/// replaced by ASCII spaces matching the original UTF-8 byte length so tags, headings, and links
/// inside code are ignored while byte offsets of subsequent links remain exact.
fn strip_code_spans(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut in_fence: Option<(char, usize)> = None;
    for line in body.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if let Some((fc, flen)) = in_fence {
            let count = trimmed.chars().take_while(|&c| c == fc).count();
            if count >= flen && trimmed[count..].trim().is_empty() {
                in_fence = None;
            }
            for ch in line.chars() {
                if ch == '\n' || ch == '\r' {
                    out.push(ch);
                } else {
                    for _ in 0..ch.len_utf8() {
                        out.push(' ');
                    }
                }
            }
            continue;
        }
        let first = trimmed.chars().next();
        if let Some(fc @ ('`' | '~')) = first {
            let count = trimmed.chars().take_while(|&c| c == fc).count();
            if count >= 3 {
                in_fence = Some((fc, count));
                for ch in line.chars() {
                    if ch == '\n' || ch == '\r' {
                        out.push(ch);
                    } else {
                        for _ in 0..ch.len_utf8() {
                            out.push(' ');
                        }
                    }
                }
                continue;
            }
        }
        // Blank out inline backtick code spans on this line, preserving UTF-8 byte length.
        let mut chars = line.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '`' {
                let mut tick_len = 1usize;
                while chars.peek() == Some(&'`') {
                    chars.next();
                    tick_len += 1;
                }
                let mut span_buf = String::new();
                let mut closed = false;
                while let Some(inner) = chars.next() {
                    if inner == '`' {
                        let mut close_len = 1usize;
                        while chars.peek() == Some(&'`') {
                            chars.next();
                            close_len += 1;
                        }
                        if close_len == tick_len {
                            closed = true;
                            break;
                        }
                        for _ in 0..close_len {
                            span_buf.push('`');
                        }
                    } else {
                        span_buf.push(inner);
                    }
                }
                if closed {
                    let blank_len = tick_len * 2 + span_buf.len();
                    for _ in 0..blank_len {
                        out.push(' ');
                    }
                } else {
                    for _ in 0..tick_len {
                        out.push('`');
                    }
                    out.push_str(&span_buf);
                }
            } else {
                out.push(ch);
            }
        }
    }
    out
}

fn tag_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?:^|[^\p{L}\p{N}_/])#(\d*[\p{L}_/-][\p{L}\p{N}_/-]*)").unwrap())
}

fn wikilink_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[\[([^\]\n]+)\]\]").unwrap())
}

fn mdlink_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"\[([^\]\n]*)\]\(\s*(<[^>\n]+>|[^)\s]+)(?:\s+(?:"[^"\n]*"|'[^'\n]*'))?\s*\)"#)
            .unwrap()
    })
}

pub fn parse_note(rel_path: &str, content: &str) -> ParsedNote {
    let sha256 = sha256_hex(content.as_bytes());
    let (frontmatter, body) = parse_frontmatter(content);

    let fallback_title = Path::new(rel_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(rel_path)
        .to_string();

    let fm_title = frontmatter
        .as_ref()
        .and_then(|fm| fm.get("title"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let prose = strip_code_spans(body);

    let h1_title = h1_regex()
        .captures(&prose)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty());

    let title = fm_title.or(h1_title).unwrap_or(fallback_title);

    if content.len() > MAX_NOTE_BYTES {
        return ParsedNote {
            title,
            frontmatter,
            tags: Vec::new(),
            links: Vec::new(),
            body_for_fts: String::new(),
            sha256,
            truncated_at_cap: true,
        };
    }

    let mut tag_set = BTreeSet::new();
    if let Some(fm_tags) = frontmatter.as_ref().and_then(|fm| fm.get("tags")) {
        if let Some(arr) = fm_tags.as_array() {
            for item in arr {
                if let Some(s) = item.as_str() {
                    let clean = s.trim().trim_start_matches('#');
                    if !clean.is_empty() {
                        tag_set.insert(clean.to_string());
                    }
                }
            }
        } else if let Some(s) = fm_tags.as_str() {
            for part in s.split(',') {
                let clean = part.trim().trim_start_matches('#');
                if !clean.is_empty() {
                    tag_set.insert(clean.to_string());
                }
            }
        }
    }
    let prose_without_links = mdlink_regex().replace_all(&prose, " ");
    let prose_without_links = wikilink_regex().replace_all(&prose_without_links, " ");
    for cap in tag_regex().captures_iter(&prose_without_links) {
        if let Some(m) = cap.get(1) {
            let tag = m.as_str();
            let is_hex_color =
                (tag.len() == 6 || tag.len() == 8) && tag.bytes().all(|b| b.is_ascii_hexdigit());
            if !is_hex_color {
                tag_set.insert(tag.to_string());
            }
        }
    }

    let mut links = Vec::new();
    for cap in wikilink_regex().captures_iter(&prose) {
        if let Some(m) = cap.get(1) {
            let inner = m.as_str();
            let (target_part, alias_part) = inner.split_once('|').unwrap_or((inner, inner));
            let target = target_part.split('#').next().unwrap_or(target_part).trim();
            if !target.is_empty() {
                links.push(ExtractedLink {
                    raw_target: target.to_string(),
                    link_text: alias_part.trim().to_string(),
                    position: m.start() as i64,
                });
            }
        }
    }
    for cap in mdlink_regex().captures_iter(&prose) {
        if let (Some(label), Some(url)) = (cap.get(1), cap.get(2)) {
            let target = url.as_str().trim_matches(|c| c == '<' || c == '>').trim();
            if !target.is_empty()
                && !target.starts_with("http://")
                && !target.starts_with("https://")
                && !target.starts_with('#')
            {
                links.push(ExtractedLink {
                    raw_target: target.to_string(),
                    link_text: label.as_str().trim().to_string(),
                    position: url.start() as i64,
                });
            }
        }
    }

    ParsedNote {
        title,
        frontmatter,
        tags: tag_set.into_iter().collect(),
        links,
        body_for_fts: body.to_string(),
        sha256,
        truncated_at_cap: false,
    }
}

pub fn is_note_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| NOTE_EXTENSIONS.contains(&ext.to_lowercase().as_str()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_frontmatter_tags_and_links() {
        let content = "---\ntitle: Test Note\ntags:\n  - rust\n  - tauri\nstatus: active\n---\n# Ignored Heading\nSee [[Target Note|Alias]] and [Doc](sub/doc.md) #inline-tag.\n";
        let parsed = parse_note("notes/test.md", content);
        assert_eq!(parsed.title, "Test Note");
        assert_eq!(parsed.tags, vec!["inline-tag", "rust", "tauri"]);
        assert_eq!(parsed.links.len(), 2);
        assert_eq!(parsed.links[0].raw_target, "Target Note");
        assert_eq!(parsed.links[1].raw_target, "sub/doc.md");
        assert!(!parsed.truncated_at_cap);
    }

    #[test]
    fn enforces_4mb_note_cap() {
        let big = format!("# Big Title\n{}", "a".repeat(MAX_NOTE_BYTES + 128));
        let parsed = parse_note("big.md", &big);
        assert!(parsed.truncated_at_cap);
        assert_eq!(parsed.title, "Big Title");
        assert!(parsed.body_for_fts.is_empty());
        assert!(parsed.links.is_empty());
    }

    #[test]
    fn rejects_path_traversal_and_context_access() {
        let dir = tempdir().unwrap();
        assert!(validate_rel_path(dir.path(), "../secret.md").is_err());
        assert!(validate_rel_path(dir.path(), ".context/index.sqlite").is_err());
        assert!(validate_rel_path(dir.path(), "a\\b.md").is_err());
        assert!(validate_rel_path(dir.path(), "notes/ok.md").is_ok());
    }

    #[test]
    fn skips_hex_colors_and_code_spans_during_markdown_parsing() {
        let content = concat!(
            "```md\n",
            "# Fake Heading\n",
            "#code_tag [[fake_wiki]] [fake](fake.md)\n",
            "```\n",
            "~~~\n",
            "#tilde_tag [[tilde_wiki]]\n",
            "~~~\n",
            "# Real Heading\n",
            "Inline `#inline_code_tag` and color #3b1c7c #F5F1FF #11223344.\n",
            "Real #area/subtag plus [[Real Target#Section|Label]] and [Ext](https://example.com) [Anchor](#top) [Rel](dir/note.md).\n",
        );
        let parsed = parse_note("notes/md.md", content);
        assert_eq!(parsed.title, "Real Heading");
        assert_eq!(parsed.tags, vec!["area/subtag"]);
        assert_eq!(parsed.links.len(), 2);
        assert_eq!(parsed.links[0].raw_target, "Real Target");
        assert_eq!(parsed.links[0].link_text, "Label");
        assert_eq!(parsed.links[1].raw_target, "dir/note.md");
    }

    #[test]
    fn preserves_utf8_byte_offsets_after_multibyte_code_spans() {
        let content = concat!(
            "```md\n",
            "café — 中文 🚀 #hidden\n",
            "```\n",
            "Inline `é—中🚀` before [[Target]] and [Doc](sub/doc.md).\n",
        );
        let parsed = parse_note("notes/unicode.md", content);
        assert_eq!(parsed.tags, Vec::<String>::new());
        assert_eq!(parsed.links.len(), 2);

        let wiki_expected = content.find("Target]]").unwrap() as i64;
        let md_expected = content.find("sub/doc.md").unwrap() as i64;
        assert_eq!(parsed.links[0].position, wiki_expected);
        assert_eq!(parsed.links[1].position, md_expected);
    }
}
