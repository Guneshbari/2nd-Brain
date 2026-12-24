use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::path::Path;
use std::sync::mpsc;
use std::thread;

#[derive(Debug, Clone, Serialize)]
pub struct FilesChangedPayload {
    pub changes: Vec<String>,
    pub ignored: Vec<String>,
    pub epoch: u64,
}

#[derive(Debug, Clone, Serialize)]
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

fn is_relevant_event(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    )
}

impl VaultWatcher {
    pub fn start(
        vault_root: &Path,
        on_changes: impl Fn(Vec<String>, Vec<String>) + Send + 'static,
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
                if !is_relevant_event(&event.kind) {
                    continue;
                }
                let mut changes = Vec::new();
                let mut ignored = Vec::new();
                for path in event.paths {
                    let Ok(rel) = path.strip_prefix(&root_for_thread) else {
                        continue;
                    };
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    if should_ignore_rel(&rel_str) {
                        if !rel_str.is_empty() {
                            ignored.push(rel_str);
                        }
                        continue;
                    }
                    changes.push(rel_str);
                }
                if !changes.is_empty() || !ignored.is_empty() {
                    changes.sort();
                    changes.dedup();
                    ignored.sort();
                    ignored.dedup();
                    on_changes(changes, ignored);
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
    fn watcher_detects_note_creation_and_ignores_context_internals() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".context")).unwrap();

        let (tx, rx) = mpsc::channel::<(Vec<String>, Vec<String>)>();
        let _watcher = VaultWatcher::start(tmp.path(), move |changes, ignored| {
            let _ = tx.send((changes, ignored));
        })
        .unwrap();

        // Write a .context file (should be ignored) and a note file (should appear in changes).
        std::fs::write(tmp.path().join(".context/state.json"), "{}").unwrap();
        std::fs::write(tmp.path().join("hello.md"), "# Hello").unwrap();

        let mut saw_hello = false;
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok((changes, _ignored)) => {
                    assert!(!changes.iter().any(|c| c.starts_with(".context")));
                    if changes.iter().any(|c| c == "hello.md") {
                        saw_hello = true;
                        break;
                    }
                }
                Err(_) => continue,
            }
        }
        assert!(saw_hello, "watcher did not emit hello.md change");
    }
}
