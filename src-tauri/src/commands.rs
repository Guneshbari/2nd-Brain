use crate::state::{AppState, VaultSummary};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::State;

#[derive(Debug, Serialize, Deserialize)]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub available: bool,
    pub version: Option<String>,
}

// --- Phase 3B Implemented Shell Commands ---

#[tauri::command]
pub fn get_server_url(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.server_url.clone())
}

#[tauri::command]
pub fn set_server_url(state: State<'_, AppState>, url: Option<String>) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.server_url = url.filter(|s| !s.trim().is_empty());
    Ok(())
}

#[tauri::command]
pub fn get_vaults_root(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.vaults_root.clone())
}

#[tauri::command]
pub fn reset_vaults_root(state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.vaults_root = None;
    Ok(())
}

#[tauri::command]
pub fn list_vaults_root_dirs(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    let Some(root) = &guard.vaults_root else {
        return Ok(Vec::new());
    };
    let mut dirs = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root) {
        for entry in rd.flatten() {
            if entry.path().is_dir() {
                if let Some(name) = entry.file_name().to_str() {
                    dirs.push(name.to_string());
                }
            }
        }
    }
    dirs.sort();
    Ok(dirs)
}

#[tauri::command]
pub fn vault_root_state(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Value, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    let current_epoch = guard.current_vault.as_ref().map(|v| v.epoch);
    if let (Some(exp), Some(cur)) = (expected_epoch, current_epoch) {
        if exp != cur {
            return Err("vault_mismatch: the open vault changed".to_string());
        }
    }
    Ok(json!({
        "vaultsRoot": guard.vaults_root,
        "currentVault": guard.current_vault,
    }))
}

#[tauri::command]
pub fn get_last_vault(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.last_vault.clone())
}

#[tauri::command]
pub fn clear_last_vault(state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.last_vault = None;
    Ok(())
}

#[tauri::command]
pub fn get_recent_vaults(state: State<'_, AppState>) -> Result<Vec<VaultSummary>, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.recent_vaults.clone())
}

#[tauri::command]
pub fn remove_recent_vault(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.recent_vaults.retain(|v| v.path != path);
    Ok(())
}

#[tauri::command]
pub fn launched_in_background(state: State<'_, AppState>) -> Result<bool, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.launched_in_background)
}

#[tauri::command]
pub fn set_background_relaunch(
    state: State<'_, AppState>,
    background: bool,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.background_relaunch = background;
    Ok(())
}

#[tauri::command]
pub fn detect_agents() -> Result<Vec<AgentInfo>, String> {
    let has_cmd = |cmd: &str| -> bool {
        std::env::var_os("PATH")
            .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(cmd).is_file()))
            .unwrap_or(false)
    };
    Ok(vec![
        AgentInfo {
            id: "claude".to_string(),
            name: "Claude Code".to_string(),
            available: has_cmd("claude"),
            version: None,
        },
        AgentInfo {
            id: "codex".to_string(),
            name: "OpenAI Codex".to_string(),
            available: has_cmd("codex"),
            version: None,
        },
    ])
}

// --- Phase 3C Deferred Backend Stubs ---

#[tauri::command]
pub fn open_vault(_state: State<'_, AppState>, path: String) -> Result<VaultSummary, String> {
    Err(format!("Phase 3C pending: open_vault({path})"))
}

#[tauri::command]
pub fn pick_vault() -> Result<Option<String>, String> {
    Ok(None)
}

#[tauri::command]
pub fn pick_vaults_root() -> Result<Option<String>, String> {
    Ok(None)
}

#[tauri::command]
pub fn create_vault(parent: String, name: String) -> Result<VaultSummary, String> {
    Err(format!("Phase 3C pending: create_vault({parent}/{name})"))
}

#[tauri::command]
pub fn list_tree(_expected_epoch: Option<u64>) -> Result<Vec<Value>, String> {
    Ok(Vec::new())
}

#[tauri::command]
pub fn read_note(path: String, _expected_epoch: Option<u64>) -> Result<String, String> {
    Err(format!("Phase 3C pending: read_note({path})"))
}

#[tauri::command]
pub fn write_note(
    path: String,
    _content: String,
    _expected_epoch: Option<u64>,
    _doc_id: Option<String>,
    _expected_sha: Option<String>,
) -> Result<Value, String> {
    Err(format!("Phase 3C pending: write_note({path})"))
}

#[tauri::command]
pub fn search_notes(_query: String) -> Result<Vec<Value>, String> {
    Ok(Vec::new())
}

#[tauri::command]
pub fn graph_edges() -> Result<Vec<Value>, String> {
    Ok(Vec::new())
}

#[tauri::command]
pub fn get_file_text(_path: String) -> Result<Option<String>, String> {
    Ok(None)
}

#[tauri::command]
pub fn skills_targets() -> Result<Vec<Value>, String> {
    Ok(Vec::new())
}

#[tauri::command]
pub fn run_agent(_request: Value) -> Result<Value, String> {
    Err("Phase 3C pending: run_agent".to_string())
}

#[tauri::command]
pub fn cancel_agent(_run_id: String) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub fn google_oauth_listen() -> Result<Value, String> {
    Err("Phase 3C pending: google_oauth_listen".to_string())
}

#[tauri::command]
pub fn google_oauth_await() -> Result<Value, String> {
    Err("Phase 3C pending: google_oauth_await".to_string())
}

#[tauri::command]
pub fn google_oauth_return_to_app() -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_server_url_and_update() {
        let state = AppState::default();
        assert_eq!(
            state.0.lock().unwrap().server_url.as_deref(),
            Some("https://benai-os-production.up.railway.app")
        );
        state.0.lock().unwrap().server_url = Some("http://localhost:3000".to_string());
        assert_eq!(
            state.0.lock().unwrap().server_url.as_deref(),
            Some("http://localhost:3000")
        );
    }

    #[test]
    fn detect_agents_returns_known_providers() {
        let agents = detect_agents().expect("detect_agents should succeed");
        assert_eq!(agents.len(), 2);
        assert_eq!(agents[0].id, "claude");
        assert_eq!(agents[1].id, "codex");
    }
}
