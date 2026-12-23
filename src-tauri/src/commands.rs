use crate::db::Database;
use crate::index::{self, GraphEdge, NoteMeta, NoteQuery, NoteSearchHit, TreeEntry};
use crate::notefile::validate_rel_path;
use crate::state::{AppState, InnerState, VaultSummary};
use crate::yjs::{self, DiskDriftEntry, YjsState};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::State;

#[derive(Debug, Serialize, Deserialize)]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub available: bool,
    pub version: Option<String>,
}

fn check_epoch(guard: &InnerState, expected_epoch: Option<u64>) -> Result<(), String> {
    if let Some(exp) = expected_epoch {
        match &guard.current_vault {
            Some(v) if v.epoch == exp => Ok(()),
            _ => Err("vault_mismatch: the open vault changed".to_string()),
        }
    } else {
        Ok(())
    }
}

fn open_vault_parts(guard: &mut InnerState) -> Result<(PathBuf, &mut Database), String> {
    let root = guard
        .vault_root
        .clone()
        .ok_or_else(|| "no vault is open".to_string())?;
    let db = guard
        .db
        .as_mut()
        .ok_or_else(|| "no vault is open".to_string())?;
    Ok((root, db))
}

// --- Shell & Server Commands ---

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
    check_epoch(&guard, expected_epoch)?;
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
pub fn set_background_relaunch(state: State<'_, AppState>, background: bool) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.background_relaunch = background;
    Ok(())
}

// --- Phase 3C.1 Vault, Note, Index, Search, Graph & Yjs Commands ---

#[tauri::command]
pub fn open_vault(state: State<'_, AppState>, path: String) -> Result<VaultSummary, String> {
    let vault_path = PathBuf::from(&path);
    if !vault_path.is_dir() {
        return Err("selected path is not a folder".to_string());
    }
    let mut db = Database::open_vault(&vault_path)?;
    index::index_vault(&mut db, &vault_path)?;

    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let epoch = guard.next_epoch;
    guard.next_epoch += 1;
    let name = vault_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Vault")
        .to_string();
    let summary = VaultSummary {
        path: path.clone(),
        name,
        epoch,
    };
    guard.vault_root = Some(vault_path);
    guard.db = Some(db);
    guard.current_vault = Some(summary.clone());
    guard.last_vault = Some(path.clone());
    guard.recent_vaults.retain(|v| v.path != path);
    guard.recent_vaults.insert(0, summary.clone());
    Ok(summary)
}

#[tauri::command]
pub fn create_vault(
    state: State<'_, AppState>,
    parent: String,
    name: String,
) -> Result<VaultSummary, String> {
    if name.trim().is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("invalid vault name".to_string());
    }
    let vault_path = PathBuf::from(&parent).join(name.trim());
    std::fs::create_dir_all(vault_path.join(".context"))
        .map_err(|e| format!("failed to create vault folder: {e}"))?;
    open_vault(state, vault_path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn list_tree(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Vec<TreeEntry>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::list_tree(db)
}

#[tauri::command]
pub fn create_note(
    state: State<'_, AppState>,
    parent: String,
    name: String,
    expected_epoch: Option<u64>,
) -> Result<NoteMeta, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    index::create_note(db, &root, &parent, &name)
}

#[tauri::command]
pub fn read_note(
    state: State<'_, AppState>,
    path: String,
    expected_epoch: Option<u64>,
) -> Result<String, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    index::read_note(root, &path)
}

#[tauri::command]
pub fn write_note(
    state: State<'_, AppState>,
    path: String,
    content: String,
    expected_epoch: Option<u64>,
    doc_id: Option<String>,
    expected_sha: Option<String>,
) -> Result<NoteMeta, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    index::write_note(
        db,
        &root,
        &path,
        &content,
        doc_id.as_deref(),
        expected_sha.as_deref(),
    )
}

#[tauri::command]
pub fn write_note_if_missing(
    state: State<'_, AppState>,
    path: String,
    content: String,
    expected_epoch: Option<u64>,
    doc_id: Option<String>,
) -> Result<bool, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    index::write_note_if_missing(db, &root, &path, &content, doc_id.as_deref())
}

#[tauri::command]
pub fn delete_path(
    state: State<'_, AppState>,
    path: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    index::delete_note(db, &root, &path)
}

#[tauri::command]
pub fn delete_file(
    state: State<'_, AppState>,
    path: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    delete_path(state, path, expected_epoch)
}

#[tauri::command]
pub fn rename_path(
    state: State<'_, AppState>,
    from: String,
    to: String,
    expected_epoch: Option<u64>,
    _allow_excluded_target: Option<bool>,
    defer_links: Option<bool>,
) -> Result<NoteMeta, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    let meta = index::rename_note(db, &root, &from, &to)?;
    if defer_links != Some(true) {
        index::flush_deferred_links(db)?;
    }
    Ok(meta)
}

#[tauri::command]
pub fn create_folder(
    state: State<'_, AppState>,
    parent: String,
    name: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    let rel = if parent.is_empty() || parent == "." {
        name
    } else {
        format!("{}/{}", parent.trim_end_matches('/'), name)
    };
    let abs = validate_rel_path(root, &rel)?;
    std::fs::create_dir_all(&abs).map_err(|e| format!("failed to create folder: {e}"))
}

#[tauri::command]
pub fn ensure_folder(
    state: State<'_, AppState>,
    path: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    let abs = validate_rel_path(root, &path)?;
    std::fs::create_dir_all(&abs).map_err(|e| format!("failed to ensure folder: {e}"))
}

#[tauri::command]
pub fn note_exists(
    state: State<'_, AppState>,
    path: String,
    expected_epoch: Option<u64>,
) -> Result<bool, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    Ok(validate_rel_path(root, &path)?.is_file())
}

#[tauri::command]
pub fn folder_exists(state: State<'_, AppState>, path: String) -> Result<bool, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    Ok(validate_rel_path(root, &path)?.is_dir())
}

#[tauri::command]
pub fn get_note_meta(state: State<'_, AppState>, path: String) -> Result<Option<NoteMeta>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::get_note_meta(db, &path)
}

#[tauri::command]
pub fn search_notes(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<NoteSearchHit>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::search_notes(db, &query)
}

#[tauri::command]
pub fn query_notes(state: State<'_, AppState>, query: NoteQuery) -> Result<Vec<NoteMeta>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::query_notes(db, &query)
}

#[tauri::command]
pub fn graph_edges(state: State<'_, AppState>) -> Result<Vec<GraphEdge>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::graph_edges(db)
}

#[tauri::command]
pub fn graph_edges_for(
    state: State<'_, AppState>,
    note_ids: Vec<String>,
) -> Result<Vec<GraphEdge>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::graph_edges_for(db, &note_ids)
}

#[tauri::command]
pub fn get_backlinks(state: State<'_, AppState>, note_id: String) -> Result<Vec<Value>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::get_backlinks(db, &note_id)
}

#[tauri::command]
pub fn resolve_wikilink(
    state: State<'_, AppState>,
    name: String,
) -> Result<Option<String>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::resolve_wikilink(db, &name)
}

#[tauri::command]
pub fn flush_deferred_links(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::flush_deferred_links(db)
}

#[tauri::command]
pub fn list_tags(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Vec<String>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::list_tags(db)
}

#[tauri::command]
pub fn list_property_keys(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Vec<String>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::list_property_keys(db)
}

#[tauri::command]
pub fn list_property_values(
    state: State<'_, AppState>,
    key: String,
    expected_epoch: Option<u64>,
) -> Result<Vec<String>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::list_property_values(db, &key)
}

#[tauri::command]
pub fn list_note_titles(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Vec<Value>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    index::list_note_titles(db)
}

// --- Yjs Persistence Commands ---

#[tauri::command]
pub fn load_yjs_state(
    state: State<'_, AppState>,
    doc_id: String,
    expected_epoch: Option<u64>,
) -> Result<YjsState, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::load_yjs_state(db, &doc_id)
}

#[tauri::command]
pub fn append_yjs_update(
    state: State<'_, AppState>,
    doc_id: String,
    update: Vec<u8>,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::append_yjs_update(db, &doc_id, &update)
}

#[tauri::command]
pub fn save_yjs_snapshot(
    state: State<'_, AppState>,
    doc_id: String,
    snapshot: Vec<u8>,
    state_vector: Vec<u8>,
    seq: Option<i64>,
    compact_up_to_id: Option<i64>,
    expected_epoch: Option<u64>,
) -> Result<i64, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::save_yjs_snapshot(db, &doc_id, &snapshot, &state_vector, seq, compact_up_to_id)
}

#[tauri::command]
pub fn list_yjs_state_vectors(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Vec<Value>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::list_yjs_state_vectors(db)
}

#[tauri::command]
pub fn clear_yjs_doc(
    state: State<'_, AppState>,
    doc_id: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::clear_yjs_doc(db, &doc_id)
}

#[tauri::command]
pub fn prune_yjs_docs(
    state: State<'_, AppState>,
    live: Vec<String>,
    expected_epoch: Option<u64>,
) -> Result<usize, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::prune_yjs_docs(db, &live)
}

#[tauri::command]
pub fn get_disk_base(
    state: State<'_, AppState>,
    doc_id: String,
    expected_epoch: Option<u64>,
) -> Result<Option<String>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::get_disk_base(db, &doc_id)
}

#[tauri::command]
pub fn set_disk_base(
    state: State<'_, AppState>,
    doc_id: String,
    sha256: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::set_disk_base(db, &doc_id, &sha256)
}

#[tauri::command]
pub fn list_disk_drift(
    state: State<'_, AppState>,
    entries: Vec<DiskDriftEntry>,
    expected_epoch: Option<u64>,
) -> Result<Vec<Value>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    yjs::list_disk_drift(db, &root, &entries)
}

#[tauri::command]
pub fn get_note_ui_state(
    state: State<'_, AppState>,
    doc_id: String,
    expected_epoch: Option<u64>,
) -> Result<Option<Value>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::get_note_ui_state(db, &doc_id)
}

#[tauri::command]
pub fn set_note_ui_state(
    state: State<'_, AppState>,
    doc_id: String,
    ui_state: Value,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::set_note_ui_state(db, &doc_id, &ui_state)
}

// --- Phase 3C.2+ Unresolved / Deferred Commands ---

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

#[tauri::command]
pub fn pick_vault() -> Result<Option<String>, String> {
    Err("unresolved in Phase 3C.1: dialog picker belongs to Phase 3C.2+".to_string())
}

#[tauri::command]
pub fn pick_vaults_root() -> Result<Option<String>, String> {
    Err("unresolved in Phase 3C.1: dialog picker belongs to Phase 3C.2+".to_string())
}

#[tauri::command]
pub fn get_file_text(_path: String) -> Result<Option<String>, String> {
    Err("unresolved in Phase 3C.1: extract_worker belongs to Phase 3C.2".to_string())
}

#[tauri::command]
pub fn skills_targets() -> Result<Vec<Value>, String> {
    Err("unresolved in Phase 3C.1: skills_sync belongs to Phase 3C.2+".to_string())
}

#[tauri::command]
pub fn run_agent(_request: Value) -> Result<Value, String> {
    Err("unresolved in Phase 3C.1: agent_runner belongs to Phase 3C.2+".to_string())
}

#[tauri::command]
pub fn cancel_agent(_run_id: String) -> Result<(), String> {
    Err("unresolved in Phase 3C.1: agent_runner belongs to Phase 3C.2+".to_string())
}

#[tauri::command]
pub fn google_oauth_listen() -> Result<Value, String> {
    Err("unresolved in Phase 3C.1: oauth belongs to Phase 3C.2+".to_string())
}

#[tauri::command]
pub fn google_oauth_await() -> Result<Value, String> {
    Err("unresolved in Phase 3C.1: oauth belongs to Phase 3C.2+".to_string())
}

#[tauri::command]
pub fn google_oauth_return_to_app() -> Result<(), String> {
    Err("unresolved in Phase 3C.1: oauth belongs to Phase 3C.2+".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_server_url_and_detect_agents() {
        let state = AppState::default();
        assert_eq!(
            state.0.lock().unwrap().server_url.as_deref(),
            Some("https://benai-os-production.up.railway.app")
        );
        let agents = detect_agents().unwrap();
        assert_eq!(agents.len(), 2);
    }

    #[test]
    fn epoch_guard_rejects_stale_epoch() {
        let inner = InnerState {
            current_vault: Some(VaultSummary {
                path: "/tmp/v".into(),
                name: "v".into(),
                epoch: 3,
            }),
            ..Default::default()
        };
        assert!(check_epoch(&inner, Some(3)).is_ok());
        assert!(check_epoch(&inner, Some(2))
            .unwrap_err()
            .contains("vault_mismatch"));
    }
}
