use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::path::Path;
use std::sync::mpsc;
use std::thread;

/// Verified `files-changed` item shape from original `index-DmslMJJJ.js`:
/// `{ path, kind: "modified" | "removed" | "tree", gone?: boolean, unchanged?: boolean }`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gone: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unchanged: Option<bool>,
}

/// Verified `files-changed` event payload from `sG` in `index-DmslMJJJ.js`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FilesChangedPayload {
    pub changes: Vec<FileChange>,
    pub ignored: Vec<String>,
    pub rules_file: bool,
}

/// Verified `files-indexed` event payload from `rG` in `index-DmslMJJJ.js`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FilesIndexedPayload {
    pub paths: Vec<String>,
}

/// Verified `index-ready` event payload from `Wme` in `index-DmslMJJJ.js`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct IndexReadyPayload {
    pub epoch: u64,
    pub ok: bool,
}

/// Active filesystem watcher for the currently open vault.
/// Dropping this handle stops the underlying `notify` watcher and exits its worker thread.
pub struct VaultWatcher {
    _watcher: RecommendedWatcher,
}

impl std::fmt::Debug for VaultWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VaultWatcher").finish_non_exhaustive()
    }
}

fn is_rules_file(rel: &str) -> bool {
    rel == ".benaiosignore" || rel == ".context/sync-rules.json"
}

fn should_ignore_rel(rel: &str) -> bool {
    if rel.is_empty() {
        return true;
    }
    if rel == ".context" || rel.starts_with(".context/") {
        return true;
    }
    let file_name = rel.rsplit('/').next().unwrap_or(rel);
    file_name.starts_with(".tmp.") && file_name.ends_with(".part")
}

fn change_kind_for(kind: &EventKind) -> Option<&'static str> {
    match kind {
        EventKind::Create(_) | EventKind::Modify(_) => Some("modified"),
        EventKind::Remove(_) => Some("removed"),
        _ => None,
    }
}

impl VaultWatcher {
    pub fn start(
        vault_root: &Path,
        on_changes: impl Fn(FilesChangedPayload) + Send + 'static,
    ) -> Result<Self, String> {
        let root = std::fs::canonicalize(vault_root).unwrap_or_else(|_| vault_root.to_path_buf());
        let root_for_thread = root.clone();
        let (tx, rx) = mpsc::channel::<notify::Result<Event>>();

        let mut watcher = notify::recommended_watcher(move |res| {
            let _ = tx.send(res);
        })
        .map_err(|e| format!("failed to initialize watcher: {e}"))?;

        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(|e| format!("failed to watch vault: {e}"))?;

        thread::spawn(move || {
            while let Ok(res) = rx.recv() {
                let Ok(event) = res else {
                    continue;
                };
                let Some(kind) = change_kind_for(&event.kind) else {
                    continue;
                };
                let mut changes = Vec::new();
                let mut ignored = Vec::new();
                let mut rules_file = false;

                for path in event.paths {
                    let Ok(rel) = path.strip_prefix(&root_for_thread) else {
                        continue;
                    };
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    if is_rules_file(&rel_str) {
                        rules_file = true;
                        continue;
                    }
                    if should_ignore_rel(&rel_str) {
                        if !rel_str.is_empty() {
                            ignored.push(rel_str);
                        }
                        continue;
                    }
                    changes.push(FileChange {
                        path: rel_str,
                        kind: kind.to_string(),
                        gone: if kind == "removed" { Some(true) } else { None },
                        unchanged: None,
                    });
                }

                if !changes.is_empty() || !ignored.is_empty() || rules_file {
                    changes.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.kind.cmp(&b.kind)));
                    changes.dedup();
                    ignored.sort();
                    ignored.dedup();
                    on_changes(FilesChangedPayload {
                        changes,
                        ignored,
                        rules_file,
                    });
                }
            }
        });

        Ok(Self { _watcher: watcher })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tempfile::TempDir;

    #[test]
    fn watcher_emits_structured_file_changes_and_rules_flag() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".context")).unwrap();

        let (tx, rx) = mpsc::channel::<FilesChangedPayload>();
        let _watcher = VaultWatcher::start(tmp.path(), move |payload| {
            let _ = tx.send(payload);
        })
        .unwrap();

        // `.context/index.db` must be ignored; `.benaiosignore` sets `rulesFile: true`.
        std::fs::write(tmp.path().join(".context/state.json"), "{}").unwrap();
        std::fs::write(tmp.path().join(".benaiosignore"), "*.tmp\n").unwrap();
        std::fs::write(tmp.path().join("hello.md"), "# Hello").unwrap();

        let mut saw_hello = false;
        let mut saw_rules = false;
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline && !(saw_hello && saw_rules) {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(payload) => {
                    assert!(!payload
                        .changes
                        .iter()
                        .any(|c| c.path.starts_with(".context")));
                    if payload.rules_file {
                        saw_rules = true;
                    }
                    if payload
                        .changes
                        .iter()
                        .any(|c| c.path == "hello.md" && c.kind == "modified")
                    {
                        saw_hello = true;
                    }
                }
                Err(_) => continue,
            }
        }
        assert!(saw_hello, "watcher did not emit hello.md FileChange");
        assert!(saw_rules, "watcher did not emit rulesFile=true");
    }
}
