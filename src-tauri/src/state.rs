use crate::db::Database;
use crate::watcher::VaultWatcher;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultSummary {
    pub path: String,
    pub name: String,
    pub epoch: u64,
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
}

impl Default for InnerState {
    fn default() -> Self {
        Self {
            server_url: Some("https://benai-os-production.up.railway.app".to_string()),
            vaults_root: None,
            last_vault: None,
            recent_vaults: Vec::new(),
            current_vault: None,
            vault_root: None,
            db: None,
            watcher: None,
            next_epoch: 1,
            background_relaunch: false,
            launched_in_background: std::env::args().any(|a| a == "--background"),
        }
    }
}

#[derive(Debug, Default)]
pub struct AppState(pub Mutex<InnerState>);
