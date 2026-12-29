use crate::db::Database;
use crate::watcher::VaultWatcher;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultSummary {
    pub path: String,
    pub name: String,
    pub epoch: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedState {
    server_url: Option<String>,
    vaults_root: Option<String>,
    last_vault: Option<String>,
    recent_vaults: Vec<VaultSummary>,
}

fn state_file_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA").map(|d| {
            PathBuf::from(d)
                .join("com.secondbrain.desktop")
                .join("state.json")
        })
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("com.secondbrain.desktop")
                .join("state.json")
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            Some(
                PathBuf::from(xdg)
                    .join("com.secondbrain.desktop")
                    .join("state.json"),
            )
        } else {
            std::env::var_os("HOME").map(|h| {
                PathBuf::from(h)
                    .join(".config")
                    .join("com.secondbrain.desktop")
                    .join("state.json")
            })
        }
    }
}

fn load_persisted(path: &Path) -> PersistedState {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return PersistedState::default();
    };
    serde_json::from_str::<PersistedState>(&raw).unwrap_or_default()
}

fn save_persisted(path: &Path, data: &PersistedState) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(json) = serde_json::to_string_pretty(data) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, json).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

#[derive(Debug)]
pub struct InnerState {
    pub server_url: Option<String>,
    pub vaults_root: Option<String>,
    pub last_vault: Option<String>,
    pub recent_vaults: Vec<VaultSummary>,
    pub current_vault: Option<VaultSummary>,
    pub vault_root: Option<PathBuf>,
    pub db: Option<Database>,
    pub watcher: Option<VaultWatcher>,
    pub next_epoch: u64,
    pub background_relaunch: bool,
    pub launched_in_background: bool,
    pub state_path: Option<PathBuf>,
}

impl InnerState {
    pub fn persist(&self) {
        let Some(ref path) = self.state_path else {
            return;
        };
        let mut recent = self.recent_vaults.clone();
        recent.truncate(12);
        save_persisted(
            path,
            &PersistedState {
                server_url: self.server_url.clone(),
                vaults_root: self.vaults_root.clone(),
                last_vault: self.last_vault.clone(),
                recent_vaults: recent,
            },
        );
    }
}

impl Default for InnerState {
    fn default() -> Self {
        let state_path = state_file_path();
        let persisted = state_path
            .as_deref()
            .map(load_persisted)
            .unwrap_or_default();
        Self {
            server_url: persisted.server_url,
            vaults_root: persisted.vaults_root,
            last_vault: persisted.last_vault,
            recent_vaults: persisted.recent_vaults,
            current_vault: None,
            vault_root: None,
            db: None,
            watcher: None,
            next_epoch: 1,
            background_relaunch: false,
            launched_in_background: std::env::args().any(|a| a == "--background"),
            state_path,
        }
    }
}

#[derive(Debug, Default)]
pub struct AppState(pub Mutex<InnerState>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_state_round_trips_last_and_recent_vaults() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("state.json");
        let data = PersistedState {
            server_url: Some("https://example.com".to_string()),
            vaults_root: Some("/vaults".to_string()),
            last_vault: Some("/vaults/alpha".to_string()),
            recent_vaults: vec![VaultSummary {
                path: "/vaults/alpha".to_string(),
                name: "Alpha".to_string(),
                epoch: 3,
            }],
        };
        save_persisted(&file, &data);
        let loaded = load_persisted(&file);
        assert_eq!(loaded.last_vault.as_deref(), Some("/vaults/alpha"));
        assert_eq!(loaded.recent_vaults.len(), 1);
        assert_eq!(loaded.recent_vaults[0].name, "Alpha");
        assert_eq!(loaded.server_url.as_deref(), Some("https://example.com"));
    }
}
