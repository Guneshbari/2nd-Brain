use crate::attachments::{self, BinaryEntry, FileStat, WriteBinaryMeta};
use crate::clipboard::{self, ClipboardState};
use crate::dashboard::{self, DashboardBounds, DashboardState};
use crate::db::Database;
use crate::external_io::{self, ImportPathsResult};
use crate::extract::{self, FileRow};
use crate::folder_safety;
use crate::index::{self, GraphEdge, NoteMeta, NoteQuery, NoteSearchHit, TreeEntry};
use crate::keychain::KeychainState;
use crate::note_id_sync::{self, ContentEvidence, ExcludedHash, SwapNoteIdEntry};
use crate::notefile::{atomic_write_bytes, validate_rel_path};
use crate::oauth::{self, OAuthListenResult, OAuthState, DEFAULT_OAUTH_TIMEOUT};
use crate::skills_sync::{
    self, ExportSkillFile, InstallSkillFile, InstallSkillResult, ParsedSkillPackage,
    RemoveSkillResult, ScannedSkill, SkillMarker, SkillOwner, SkillTarget,
};
use crate::state::{AppState, InnerState, VaultSummary};
use crate::sync_batches::{
    self, BatchItemResult, BootstrapBatchResult, DeleteFileItem, DownloadAttachmentRequest,
    DownloadAttachmentResult, MaterializeItemResult, MaterializeNoteItem, UploadAttachmentRequest,
    UploadAttachmentResult,
};
use crate::sync_rules;
use crate::trash::{self, TrashCopy};
use crate::vault_lifecycle::{self, VaultStamp};
use crate::watcher::{FilesIndexedPayload, IndexReadyPayload, VaultWatcher};
use crate::yjs::{self, AppendYjsUpdateMeta, DiskDriftEntry};
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::ipc::{Channel, InvokeBody, Request, Response};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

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

fn default_vaults_root() -> Option<String> {
    #[cfg(target_os = "windows")]
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    #[cfg(not(target_os = "windows"))]
    let home = std::env::var_os("HOME").map(PathBuf::from);
    home.map(|h| {
        h.join("Documents")
            .join("2nd Brain Vaults")
            .to_string_lossy()
            .to_string()
    })
}

#[tauri::command]
pub fn get_vaults_root(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.vaults_root.clone().or_else(default_vaults_root))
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
    guard.persist();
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
    if guard.last_vault.as_deref() == Some(path.as_str()) {
        guard.last_vault = None;
    }
    guard.persist();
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
pub fn open_vault(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<VaultSummary, String> {
    let t_total = std::time::Instant::now();
    let vault_path = PathBuf::from(&path);
    folder_safety::validate_vault_location(&vault_path)?;
    if !vault_path.is_dir() {
        return Err("selected path is not a folder".to_string());
    }
    let t_index = std::time::Instant::now();
    let mut db = Database::open_vault(&vault_path)?;
    let index_ok = index::index_vault(&mut db, &vault_path).is_ok();
    let index_ms = t_index.elapsed().as_millis();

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

    let t_watcher = std::time::Instant::now();
    let app_for_watcher = app.clone();
    let vault_for_watcher = vault_path.clone();
    let watcher = match VaultWatcher::start(&vault_path, move |payload| {
        let note_paths: Vec<String> = payload
            .changes
            .iter()
            .filter(|c| {
                let ext = std::path::Path::new(&c.path)
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase());
                matches!(ext.as_deref(), Some("md" | "mdx" | "txt" | "htm" | "html"))
            })
            .map(|c| c.path.clone())
            .collect();

        if !note_paths.is_empty() {
            let mut reindexed = false;
            let app_state = app_for_watcher.state::<AppState>();
            if let Ok(mut g) = app_state.0.lock() {
                if g.current_vault.as_ref().map(|v| v.epoch) == Some(epoch) {
                    if let Some(db_mut) = g.db.as_mut() {
                        match index::index_vault(db_mut, &vault_for_watcher) {
                            Ok(_) => reindexed = true,
                            Err(e) => eprintln!("[watcher] index failed for vault: {e}"),
                        }
                    }
                }
            };
            if reindexed {
                let _ = app_for_watcher
                    .emit("files-indexed", FilesIndexedPayload { paths: note_paths });
            }
        }
        let _ = app_for_watcher.emit("files-changed", payload);
    }) {
        Ok(w) => Some(w),
        Err(e) => {
            eprintln!(
                "[watcher] failed to start for {}: {e}",
                vault_path.display()
            );
            None
        }
    };
    let watcher_ms = t_watcher.elapsed().as_millis();

    guard.vault_root = Some(vault_path);
    guard.db = Some(db);
    guard.watcher = watcher;
    guard.current_vault = Some(summary.clone());
    guard.last_vault = Some(path.clone());
    guard.recent_vaults.retain(|v| v.path != path);
    guard.recent_vaults.insert(0, summary.clone());
    guard.persist();
    let t_config = std::time::Instant::now();
    if let Some(root) = guard.vault_root.as_deref() {
        let _ = sync_rules::get_vault_config(root);
    }
    let config_ms = t_config.elapsed().as_millis();
    let t_publish = std::time::Instant::now();
    let _ = app.emit("vault-opened", &summary);
    let _ = app.emit(
        "index-ready",
        IndexReadyPayload {
            epoch,
            ok: index_ok,
        },
    );
    let publish_ms = t_publish.elapsed().as_millis();
    drop(guard);

    log::info!(
        "[open_vault] {} — index_open {}ms watcher {}ms publish {}ms config {}ms total {}ms",
        path,
        index_ms,
        watcher_ms,
        publish_ms,
        config_ms,
        t_total.elapsed().as_millis()
    );
    Ok(summary)
}

#[tauri::command]
pub fn open_vault_in_root(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    create: Option<bool>,
) -> Result<VaultSummary, String> {
    let vault_path = PathBuf::from(&path);
    folder_safety::validate_vault_location(&vault_path)?;
    if create == Some(true) && !vault_path.exists() {
        std::fs::create_dir_all(vault_path.join(".context"))
            .map_err(|e| format!("failed to create vault folder: {e}"))?;
    }
    open_vault(app, state, path)
}

#[tauri::command]
pub fn create_vault(
    app: AppHandle,
    state: State<'_, AppState>,
    parent: String,
    name: String,
) -> Result<VaultSummary, String> {
    if name.trim().is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("invalid vault name".to_string());
    }
    let vault_path = PathBuf::from(&parent).join(name.trim());
    folder_safety::validate_vault_location(&vault_path)?;
    std::fs::create_dir_all(vault_path.join(".context"))
        .map_err(|e| format!("failed to create vault folder: {e}"))?;
    let global = crate::setup_wizard::load_global_profile().unwrap_or_default();
    if global.has_data() {
        let mut db = crate::db::Database::open_vault(&vault_path)?;
        let seeded_state = crate::setup_wizard::seed_state_from_global(&global);
        let res = crate::setup_wizard::apply_setup_plan(
            &mut db,
            &vault_path,
            seeded_state.clone(),
            false,
        )?;
        // Keep vault-level setup marked incomplete so users can still add vault-specific projects/priorities.
        let _ = crate::setup_wizard::save_setup_state(&vault_path, seeded_state);
        log::info!(
            "[create_vault] {} — seeded from global profile ({} files, {} folders)",
            vault_path.display(),
            res.created_files.len(),
            res.created_folders.len()
        );
    } else {
        let seeded = crate::starter_vault::seed_starter_vault(&vault_path)?;
        log::info!(
            "[create_vault] {} — seeded {} starter notes",
            vault_path.display(),
            seeded
        );
    }
    open_vault(app, state, vault_path.to_string_lossy().to_string())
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
pub fn list_children(
    state: State<'_, AppState>,
    path: String,
    expected_epoch: Option<u64>,
) -> Result<Vec<TreeEntry>, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    let dir = if path.is_empty() || path == "." {
        root.clone()
    } else {
        validate_rel_path(root, &path)?
    };
    let mut entries = Vec::new();
    let rd = std::fs::read_dir(&dir).map_err(|e| format!("failed to read folder: {e}"))?;
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if name == ".context" || (name.starts_with(".tmp.") && name.ends_with(".part")) {
            continue;
        }
        let item_path = item.path();
        let is_dir = item_path.is_dir();
        let rel = if path.is_empty() || path == "." {
            name.clone()
        } else {
            format!("{}/{}", path.trim_end_matches('/'), name)
        };
        let ext = if is_dir {
            None
        } else {
            item_path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
        };
        entries.push(TreeEntry {
            id: None,
            path: rel,
            name,
            is_dir,
            ext,
            mtime: None,
        });
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(entries)
}

fn create_note_inner(
    db: &mut Database,
    root: &std::path::Path,
    parent: &str,
    name: &str,
) -> Result<NoteMeta, String> {
    let meta = index::create_note(db, root, parent, name)?;
    if let Err(err) = crate::knowledge_sync::append_change(
        db,
        &desktop_principal(),
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "note",
            entity_id: &meta.id,
            operation: "create",
            rel_path: Some(&meta.path),
            project_id: None,
            prev_rev: None,
            new_rev: meta.sha256.as_deref(),
            source_ref: None,
            summary: Some(&format!("Created note {}", meta.path)),
        },
    ) {
        if let Err(rb_err) = index::delete_note(db, root, &meta.path) {
            log::error!(
                "[commands] create_note rollback failed for \"{}\": {rb_err}",
                meta.path
            );
            return Err(format!("{err}; rollback failed ({rb_err})"));
        }
        return Err(err);
    }
    Ok(meta)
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
    create_note_inner(db, &root, &parent, &name)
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

fn write_note_inner(
    db: &mut Database,
    root: &std::path::Path,
    path: &str,
    content: &str,
    doc_id: Option<&str>,
    expected_sha: Option<&str>,
) -> Result<NoteMeta, String> {
    let clean = path.replace('\\', "/").trim_start_matches('/').to_string();
    let prev_meta = index::get_note_meta(db, &clean).ok().flatten();
    let prev_sha = prev_meta.as_ref().and_then(|m| m.sha256.clone());
    let prev_bytes = validate_rel_path(root, &clean)
        .ok()
        .filter(|p| p.is_file())
        .and_then(|p| std::fs::read(p).ok());
    let meta = index::write_note(db, root, path, content, doc_id, expected_sha)?;
    let op = if prev_meta.is_some() {
        "update"
    } else {
        "create"
    };
    if prev_sha.as_deref() != meta.sha256.as_deref() || op == "create" {
        if let Err(err) = crate::knowledge_sync::append_change(
            db,
            &desktop_principal(),
            crate::knowledge_sync::AppendChangeInput {
                entity_type: "note",
                entity_id: &meta.id,
                operation: op,
                rel_path: Some(&meta.path),
                project_id: None,
                prev_rev: prev_sha.as_deref(),
                new_rev: meta.sha256.as_deref(),
                source_ref: None,
                summary: Some(&format!(
                    "{} note {}",
                    if op == "create" { "Created" } else { "Updated" },
                    meta.path
                )),
            },
        ) {
            if let Ok(abs) = validate_rel_path(root, &meta.path) {
                if let Some(orig) = prev_bytes {
                    let _ = atomic_write_bytes(&abs, &orig);
                    let _ = index::index_single_note(db, root, &meta.path, None);
                } else {
                    let _ = index::delete_note(db, root, &meta.path);
                }
            }
            return Err(err);
        }
    }
    Ok(meta)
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
    write_note_inner(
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
    let created = index::write_note_if_missing(db, &root, &path, &content, doc_id.as_deref())?;
    if created {
        let clean = path.replace('\\', "/").trim_start_matches('/').to_string();
        let meta = index::get_note_meta(db, &clean).ok().flatten();
        let entity_id = meta.as_ref().map(|m| m.id.as_str()).unwrap_or(&clean);
        let new_sha = meta.as_ref().and_then(|m| m.sha256.as_deref());
        if let Err(err) = crate::knowledge_sync::append_change(
            db,
            &desktop_principal(),
            crate::knowledge_sync::AppendChangeInput {
                entity_type: "note",
                entity_id,
                operation: "create",
                rel_path: Some(&clean),
                project_id: None,
                prev_rev: None,
                new_rev: new_sha,
                source_ref: None,
                summary: Some(&format!("Created note {clean}")),
            },
        ) {
            let _ = index::delete_note(db, &root, &clean);
            return Err(err);
        }
    }
    Ok(created)
}

fn delete_path_inner(db: &mut Database, root: &std::path::Path, path: &str) -> Result<(), String> {
    let clean = path.replace('\\', "/").trim_start_matches('/').to_string();
    let abs = validate_rel_path(root, &clean)?;
    folder_safety::validate_delete_target(&abs)?;
    let prev_meta = index::get_note_meta(db, &clean).ok().flatten();
    let entity_id = prev_meta
        .as_ref()
        .map(|m| m.id.clone())
        .unwrap_or_else(|| clean.clone());
    let prev_sha = prev_meta.as_ref().and_then(|m| m.sha256.clone());
    let is_file = abs.is_file();
    if is_file {
        trash::save_trash_copy(root, &clean, &abs)?;
    }
    index::delete_note(db, root, &clean)?;
    crate::knowledge_sync::append_change(
        db,
        &desktop_principal(),
        crate::knowledge_sync::AppendChangeInput {
            entity_type: if is_file { "note" } else { "folder" },
            entity_id: &entity_id,
            operation: "delete",
            rel_path: Some(&clean),
            project_id: None,
            prev_rev: prev_sha.as_deref(),
            new_rev: None,
            source_ref: None,
            summary: Some(&format!("Deleted {clean}")),
        },
    )?;
    Ok(())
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
    delete_path_inner(db, &root, &path)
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
pub fn delete_folder_if_empty(
    state: State<'_, AppState>,
    path: String,
    expected_epoch: Option<u64>,
    _allow_excluded: Option<bool>,
) -> Result<bool, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    let abs = validate_rel_path(root, &path)?;
    folder_safety::validate_delete_target(&abs)?;
    if !abs.is_dir() {
        return Ok(false);
    }
    let mut entries = std::fs::read_dir(&abs).map_err(|e| format!("failed to read folder: {e}"))?;
    if entries.next().is_some() {
        return Ok(false);
    }
    std::fs::remove_dir(&abs).map_err(|e| format!("failed to remove folder: {e}"))?;
    Ok(true)
}

#[tauri::command]
pub fn save_text_file(path: String, contents: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if p.as_os_str().is_empty() {
        return Err("empty destination path".to_string());
    }
    atomic_write_bytes(&p, contents.as_bytes())
}

#[tauri::command]
pub fn list_trash_copies(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Vec<TrashCopy>, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    trash::list_trash_copies(root)
}

#[tauri::command]
pub fn read_trash_copy(
    state: State<'_, AppState>,
    stamp: String,
    rel_path: String,
    expected_epoch: Option<u64>,
) -> Result<String, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    trash::read_trash_copy(root, &stamp, &rel_path)
}

#[tauri::command]
pub fn delete_trash_copy(
    state: State<'_, AppState>,
    stamp: String,
    rel_path: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    trash::delete_trash_copy(root, &stamp, &rel_path)
}

fn restore_trash_copy_inner(
    db: &mut Database,
    root: &std::path::Path,
    stamp: &str,
    rel_path: &str,
) -> Result<String, String> {
    let restored = trash::restore_trash_copy(root, stamp, rel_path)?;
    if let Some((parent, _)) = restored.rsplit_once('/') {
        if !parent.is_empty() {
            index::upsert_folder_chain(db, parent)?;
        }
    }
    let lower = restored.to_ascii_lowercase();
    let is_md = lower.ends_with(".md") || lower.ends_with(".markdown");
    if is_md {
        index::index_single_note(db, root, &restored, None)?;
        index::flush_deferred_links(db)?;
    }
    let meta = if is_md {
        index::get_note_meta(db, &restored).ok().flatten()
    } else {
        None
    };
    let entity_id = meta.as_ref().map(|m| m.id.as_str()).unwrap_or(&restored);
    let new_sha = meta.as_ref().and_then(|m| m.sha256.as_deref());
    crate::knowledge_sync::append_change(
        db,
        &desktop_principal(),
        crate::knowledge_sync::AppendChangeInput {
            entity_type: if is_md { "note" } else { "file" },
            entity_id,
            operation: "restore",
            rel_path: Some(&restored),
            project_id: None,
            prev_rev: None,
            new_rev: new_sha,
            source_ref: Some(stamp),
            summary: Some(&format!("Restored from Trash: {restored}")),
        },
    )?;
    Ok(restored)
}

#[tauri::command]
pub fn restore_trash_copy(
    state: State<'_, AppState>,
    stamp: String,
    rel_path: String,
    expected_epoch: Option<u64>,
) -> Result<String, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    restore_trash_copy_inner(db, &root, &stamp, &rel_path)
}

#[tauri::command]
pub fn clipboard_write(
    clipboard: State<'_, ClipboardState>,
    text: String,
    html: Option<String>,
) -> Result<String, String> {
    clipboard::clipboard_write(&clipboard, &text, html.as_deref())
}

#[tauri::command]
pub fn clipboard_clear_if(
    clipboard: State<'_, ClipboardState>,
    expected_sha256: String,
) -> Result<bool, String> {
    clipboard::clipboard_clear_if(&clipboard, &expected_sha256)
}

#[tauri::command]
pub fn dashboard_mount_view(
    window: WebviewWindow,
    state: State<'_, AppState>,
    dashboards: State<'_, DashboardState>,
    path: String,
    epoch: u64,
) -> Result<String, String> {
    dashboard::ensure_main_webview(window.label())?;
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, Some(epoch))?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    dashboards.mount_view(root, &path, epoch)
}

#[tauri::command]
pub fn dashboard_unmount_view(
    window: WebviewWindow,
    dashboards: State<'_, DashboardState>,
    lease: String,
    epoch: u64,
) -> Result<(), String> {
    dashboard::ensure_main_webview(window.label())?;
    dashboards.unmount_view(&lease, epoch)
}

#[tauri::command]
pub fn mount_dashboard_link(
    window: WebviewWindow,
    dashboards: State<'_, DashboardState>,
    url: String,
    bounds: DashboardBounds,
    on_load: Channel<Value>,
) -> Result<String, String> {
    dashboard::ensure_main_webview(window.label())?;
    let label = dashboards.mount_link(&url, bounds)?;
    let _ = on_load.send(json!({ "label": label, "status": "validated" }));
    Ok(label)
}

#[tauri::command]
pub fn update_dashboard_link(
    window: WebviewWindow,
    dashboards: State<'_, DashboardState>,
    label: String,
    bounds: DashboardBounds,
    visible: bool,
) -> Result<(), String> {
    dashboard::ensure_main_webview(window.label())?;
    dashboards.update_link(&label, bounds, visible)
}

#[tauri::command]
pub fn unmount_dashboard_link(
    window: WebviewWindow,
    dashboards: State<'_, DashboardState>,
    label: String,
) -> Result<(), String> {
    dashboard::ensure_main_webview(window.label())?;
    dashboards.unmount_link(&label)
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
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    let rel = if parent.is_empty() || parent == "." {
        name
    } else {
        format!("{}/{}", parent.trim_end_matches('/'), name)
    };
    let mut svc = crate::knowledge_api::KnowledgeService::new(db, &root);
    svc.create_folder(&desktop_principal(), &rel)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn ensure_folder(
    state: State<'_, AppState>,
    path: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    let mut svc = crate::knowledge_api::KnowledgeService::new(db, &root);
    svc.create_folder(&desktop_principal(), &path)
        .map(|_| ())
        .map_err(|e| e.to_string())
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

fn extract_raw_body<'a>(request: &'a Request<'_>) -> Result<&'a [u8], String> {
    match request.body() {
        InvokeBody::Raw(bytes) => Ok(bytes.as_slice()),
        InvokeBody::Json(_) => Err("binary ipc: expected raw binary body".to_string()),
    }
}

#[tauri::command]
pub fn load_yjs_state(
    state: State<'_, AppState>,
    doc_id: String,
    expected_epoch: Option<u64>,
) -> Result<Response, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    let yjs_state = yjs::load_yjs_state(db, &doc_id)?;
    let frame = yjs::encode_yjs_state_frame(&yjs_state, yjs_state.last_update_id);
    Ok(Response::new(frame))
}

#[tauri::command]
pub fn append_yjs_update(state: State<'_, AppState>, request: Request<'_>) -> Result<(), String> {
    let raw = extract_raw_body(&request)?;
    let (meta, update) = yjs::decode_g1_frame::<AppendYjsUpdateMeta>(raw)?;
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, meta.expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::append_yjs_update(db, &meta.doc_id, update)
}

#[tauri::command]
pub fn save_yjs_snapshot(state: State<'_, AppState>, request: Request<'_>) -> Result<(), String> {
    let raw = extract_raw_body(&request)?;
    let (meta, snapshot, state_vector) = yjs::decode_save_yjs_snapshot_frame(raw)?;
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, meta.expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::save_yjs_snapshot(db, &meta.doc_id, snapshot, state_vector, None, meta.up_to)?;
    Ok(())
}

#[tauri::command]
pub fn save_yjs_state_vectors(
    state: State<'_, AppState>,
    request: Request<'_>,
) -> Result<(), String> {
    let raw = extract_raw_body(&request)?;
    let (meta, entries) = yjs::decode_save_yjs_state_vectors_frame(raw)?;
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, meta.expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    yjs::save_yjs_state_vectors(db, &entries)
}

#[tauri::command]
pub fn list_yjs_state_vectors(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Response, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    let pairs = yjs::list_yjs_state_vector_pairs(db)?;
    Ok(Response::new(yjs::encode_state_vectors_frame(&pairs)))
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
pub async fn pick_vault(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        Ok(app
            .dialog()
            .file()
            .blocking_pick_folder()
            .map(|p| p.to_string()))
    })
    .await
    .map_err(|e| format!("dialog task failed: {e}"))?
}

#[tauri::command]
pub async fn pick_vaults_root(app: AppHandle) -> Result<Option<String>, String> {
    pick_vault(app).await
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    pick_vault(app).await
}

#[tauri::command]
pub async fn pick_files(app: AppHandle) -> Result<Option<Vec<String>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        Ok(app
            .dialog()
            .file()
            .blocking_pick_files()
            .map(|paths| paths.into_iter().map(|p| p.to_string()).collect()))
    })
    .await
    .map_err(|e| format!("dialog task failed: {e}"))?
}

#[tauri::command]
pub async fn save_file(app: AppHandle, default_name: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = app.dialog().file();
        if !default_name.is_empty() {
            dialog = dialog.set_file_name(default_name);
        }
        Ok(dialog.blocking_save_file().map(|p| p.to_string()))
    })
    .await
    .map_err(|e| format!("dialog task failed: {e}"))?
}

#[tauri::command]
pub fn get_file_text(state: State<'_, AppState>, path: String) -> Result<Option<String>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let (_, db) = open_vault_parts(&mut guard)?;
    extract::get_file_text(db, &path)
}

#[tauri::command]
pub fn list_file_rows(state: State<'_, AppState>) -> Result<Vec<FileRow>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let (_, db) = open_vault_parts(&mut guard)?;
    extract::list_file_rows(db)
}

#[tauri::command]
pub fn list_binaries(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Vec<BinaryEntry>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    attachments::list_binaries(db, &root)
}

#[tauri::command]
pub fn binary_exists(
    state: State<'_, AppState>,
    rel_path: String,
    expected_epoch: Option<u64>,
) -> Result<bool, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    attachments::binary_exists(root, &rel_path)
}

#[tauri::command]
pub fn file_stat(
    state: State<'_, AppState>,
    rel_path: String,
    expected_epoch: Option<u64>,
) -> Result<Option<FileStat>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    attachments::file_stat(db, &root, &rel_path)
}

#[tauri::command]
pub fn read_binary_file(
    state: State<'_, AppState>,
    rel_path: String,
    expected_epoch: Option<u64>,
) -> Result<Response, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    let bytes = attachments::read_binary_file(root, &rel_path)?;
    Ok(Response::new(bytes))
}

fn write_binary_file_inner(
    db: &mut Database,
    root: &std::path::Path,
    rel_path: &str,
    bytes: &[u8],
) -> Result<FileStat, String> {
    let stat = attachments::write_binary_file(db, root, rel_path, bytes)?;
    let clean = rel_path
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_string();
    let sha = crate::workspace_core::sha256_bytes(bytes);
    crate::knowledge_sync::append_change(
        db,
        &desktop_principal(),
        crate::knowledge_sync::AppendChangeInput {
            entity_type: "file",
            entity_id: &clean,
            operation: "update",
            rel_path: Some(&clean),
            project_id: None,
            prev_rev: None,
            new_rev: Some(&sha),
            source_ref: None,
            summary: Some(&format!(
                "Updated attachment {clean} ({} bytes)",
                bytes.len()
            )),
        },
    )?;
    Ok(stat)
}

#[tauri::command]
pub fn write_binary_file(
    state: State<'_, AppState>,
    request: Request<'_>,
) -> Result<FileStat, String> {
    let raw = extract_raw_body(&request)?;
    let (meta, bytes) = yjs::decode_g1_frame::<WriteBinaryMeta>(raw)?;
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, meta.expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    write_binary_file_inner(db, &root, &meta.rel_path, bytes)
}

#[tauri::command]
pub fn write_tree_binary(
    state: State<'_, AppState>,
    request: Request<'_>,
) -> Result<FileStat, String> {
    write_binary_file(state, request)
}

#[tauri::command]
pub fn skills_targets() -> Result<Vec<SkillTarget>, String> {
    Ok(skills_sync::skills_targets())
}

#[tauri::command]
pub fn skills_scan(target: String) -> Result<Vec<ScannedSkill>, String> {
    skills_sync::skills_scan(&target)
}

#[tauri::command]
pub fn skills_scan_device() -> Result<Vec<ScannedSkill>, String> {
    skills_sync::skills_scan_device()
}

#[tauri::command]
pub fn skills_read_folder(path: String) -> Result<ParsedSkillPackage, String> {
    skills_sync::skills_read_folder(std::path::Path::new(&path))
}

#[tauri::command]
pub fn skills_read_zip(path: String) -> Result<ParsedSkillPackage, String> {
    skills_sync::skills_read_zip(std::path::Path::new(&path))
}

#[tauri::command]
pub fn skills_list_device_skill_files(path: String) -> Result<Vec<String>, String> {
    skills_sync::skills_list_device_skill_files(std::path::Path::new(&path))
}

#[tauri::command]
pub fn skills_read_device_skill_file(path: String, rel_path: String) -> Result<String, String> {
    skills_sync::skills_read_device_skill_file(std::path::Path::new(&path), &rel_path)
}

#[tauri::command]
pub fn skills_install(
    target: String,
    name: String,
    marker: SkillMarker,
    files: Vec<InstallSkillFile>,
    force: bool,
    replace_unmanaged: Option<bool>,
) -> Result<InstallSkillResult, String> {
    skills_sync::skills_install(
        &target,
        &name,
        &marker,
        &files,
        force,
        replace_unmanaged.unwrap_or(false),
    )
}

#[tauri::command]
pub fn skills_remove(
    target: String,
    name: String,
    owner: SkillOwner,
    mode: Option<String>,
) -> Result<RemoveSkillResult, String> {
    let mode = mode.as_deref().unwrap_or("delete");
    skills_sync::skills_remove(&target, &name, &owner, mode)
}

#[tauri::command]
pub fn skills_export_zip(
    dest: String,
    name: String,
    files: Vec<ExportSkillFile>,
) -> Result<(), String> {
    skills_sync::skills_export_zip(std::path::Path::new(&dest), &name, &files)
}

#[tauri::command]
pub fn google_oauth_listen(oauth: State<'_, OAuthState>) -> Result<OAuthListenResult, String> {
    oauth.listen()
}

#[tauri::command]
pub async fn google_oauth_await(oauth: State<'_, OAuthState>) -> Result<String, String> {
    let oauth_clone = oauth.inner().clone();
    tauri::async_runtime::spawn_blocking(move || oauth_clone.await_code(DEFAULT_OAUTH_TIMEOUT))
        .await
        .map_err(|e| format!("oauth: await task failed: {e}"))?
}

#[tauri::command]
pub fn google_oauth_return_to_app(app: AppHandle) -> Result<(), String> {
    oauth::return_to_app(&app);
    Ok(())
}

#[tauri::command]
pub fn keychain_get(
    keychain: State<'_, KeychainState>,
    service_key: String,
) -> Result<Option<String>, String> {
    keychain.keychain_get(&service_key)
}

#[tauri::command]
pub fn keychain_set(
    keychain: State<'_, KeychainState>,
    service_key: String,
    value: String,
) -> Result<(), String> {
    keychain.keychain_set(&service_key, &value)
}

#[tauri::command]
pub fn keychain_delete(
    keychain: State<'_, KeychainState>,
    service_key: String,
) -> Result<(), String> {
    keychain.keychain_delete(&service_key)
}

#[tauri::command]
pub fn vault_secret_get(
    keychain: State<'_, KeychainState>,
    key: String,
) -> Result<Option<String>, String> {
    keychain.vault_secret_get(&key)
}

#[tauri::command]
pub fn vault_secret_set(
    keychain: State<'_, KeychainState>,
    key: String,
    value: String,
) -> Result<(), String> {
    keychain.vault_secret_set(&key, &value)
}

#[tauri::command]
pub fn vault_secret_delete(keychain: State<'_, KeychainState>, key: String) -> Result<(), String> {
    keychain.vault_secret_delete(&key)
}

#[tauri::command]
pub fn get_vault_config(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Option<String>, String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    sync_rules::get_vault_config(&vault_root)
}

#[tauri::command]
pub fn set_vault_config(
    state: State<'_, AppState>,
    content: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    sync_rules::set_vault_config(&vault_root, &content)
}

#[tauri::command]
pub fn get_vault_types(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Option<String>, String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    sync_rules::get_vault_types(&vault_root)
}

#[tauri::command]
pub fn set_vault_types(
    state: State<'_, AppState>,
    content: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    sync_rules::set_vault_types(&vault_root, &content)
}

#[tauri::command]
pub fn get_sync_rules(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Option<Value>, String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    sync_rules::get_sync_rules(&vault_root)
}

#[tauri::command]
pub fn set_sync_rules(
    state: State<'_, AppState>,
    doc: Value,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    sync_rules::set_sync_rules(&vault_root, &doc)
}

#[tauri::command]
pub fn read_rules_file(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Option<String>, String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    sync_rules::read_rules_file(&vault_root)
}

#[tauri::command]
pub fn write_rules_file(
    state: State<'_, AppState>,
    text: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    sync_rules::write_rules_file(&vault_root, &text)
}

#[tauri::command]
pub fn peek_vault_stamp(path: String) -> Result<Option<VaultStamp>, String> {
    vault_lifecycle::peek_vault_stamp(std::path::Path::new(&path))
}

#[tauri::command]
pub async fn delete_vault(path: String) -> Result<(), String> {
    let target = std::path::PathBuf::from(path);
    match tokio::task::spawn_blocking(move || vault_lifecycle::delete_vault(&target)).await {
        Ok(res) => res,
        Err(e) => {
            eprintln!("move to trash task failed: {e}");
            Err(vault_lifecycle::TRASH_MOVE_ERROR.to_string())
        }
    }
}

#[tauri::command]
pub fn delete_departed_vault(path: String, organization_id: String) -> Result<u64, String> {
    vault_lifecycle::delete_departed_vault(std::path::Path::new(&path), &organization_id)
}

#[tauri::command]
pub fn reset_vault_local_copy(
    state: State<'_, AppState>,
    path: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
    }
    vault_lifecycle::reset_vault_local_copy(std::path::Path::new(&path))
}

#[tauri::command]
pub fn vault_stats(
    state: State<'_, AppState>,
    live_docs: Option<Vec<String>>,
    today_start_ms: Option<i64>,
    expected_epoch: Option<u64>,
) -> Result<Value, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let db = guard
        .db
        .as_ref()
        .ok_or_else(|| "index not initialized".to_string())?;
    let vault_root = guard
        .current_vault
        .as_ref()
        .ok_or_else(|| "no vault open".to_string())?;
    vault_lifecycle::vault_stats(
        db,
        std::path::Path::new(&vault_root.path),
        live_docs.as_deref(),
        today_start_ms,
    )
}

#[tauri::command]
pub fn read_external_file(path: String, max_bytes: Option<u64>) -> Result<Response, String> {
    let bytes = external_io::read_external_file(std::path::Path::new(&path), max_bytes)?;
    Ok(Response::new(bytes))
}

#[tauri::command]
pub fn import_paths(
    state: State<'_, AppState>,
    dest: String,
    sources: Vec<String>,
    expected_epoch: Option<u64>,
) -> Result<ImportPathsResult, String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    external_io::import_paths(&vault_root, &dest, &sources)
}

#[tauri::command]
pub fn export_path(
    state: State<'_, AppState>,
    rel: String,
    dest: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    external_io::export_path(&vault_root, &rel, std::path::Path::new(&dest))
}

#[tauri::command]
pub fn heal_note_id(
    state: State<'_, AppState>,
    path: String,
    doc_id: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let db = guard
        .db
        .as_mut()
        .ok_or_else(|| "index not initialized".to_string())?;
    note_id_sync::heal_note_id(db, &path, &doc_id)
}

#[tauri::command]
pub fn rebind_note_id(
    state: State<'_, AppState>,
    path: String,
    doc_id: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let db = guard
        .db
        .as_mut()
        .ok_or_else(|| "index not initialized".to_string())?;
    note_id_sync::rebind_note_id(db, &path, &doc_id)
}

#[tauri::command]
pub fn swap_note_ids(
    state: State<'_, AppState>,
    entries: Vec<SwapNoteIdEntry>,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let db = guard
        .db
        .as_mut()
        .ok_or_else(|| "index not initialized".to_string())?;
    note_id_sync::swap_note_ids(db, &entries)
}

#[tauri::command]
pub fn content_evidence(
    state: State<'_, AppState>,
    doc_ids: Vec<String>,
    expected_epoch: Option<u64>,
) -> Result<ContentEvidence, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let db = guard
        .db
        .as_ref()
        .ok_or_else(|| "index not initialized".to_string())?;
    note_id_sync::content_evidence(db, &doc_ids)
}

#[tauri::command]
pub fn excluded_hashes(
    state: State<'_, AppState>,
    paths: Vec<String>,
    expected_epoch: Option<u64>,
) -> Result<Vec<ExcludedHash>, String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    note_id_sync::excluded_hashes(&vault_root, &paths)
}

#[tauri::command]
pub fn delete_files_batch(
    state: State<'_, AppState>,
    items: Vec<DeleteFileItem>,
    expected_epoch: Option<u64>,
    allow_excluded: Option<bool>,
) -> Result<Vec<BatchItemResult>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let vault_root = guard
        .vault_root
        .clone()
        .ok_or_else(|| "no vault is open".to_string())?;
    let db = guard
        .db
        .as_mut()
        .ok_or_else(|| "index not initialized".to_string())?;
    sync_batches::delete_files_batch(&vault_root, db, &items, allow_excluded.unwrap_or(false))
}

#[tauri::command]
pub fn materialize_notes_batch(
    state: State<'_, AppState>,
    items: Vec<MaterializeNoteItem>,
    expected_epoch: Option<u64>,
    index_only: Option<bool>,
) -> Result<Vec<MaterializeItemResult>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let vault_root = guard
        .vault_root
        .clone()
        .ok_or_else(|| "no vault is open".to_string())?;
    let db = guard
        .db
        .as_mut()
        .ok_or_else(|| "index not initialized".to_string())?;
    sync_batches::materialize_notes_batch(&vault_root, db, &items, index_only.unwrap_or(false))
}

#[tauri::command]
pub fn apply_bootstrap_batch(
    state: State<'_, AppState>,
    request: Request<'_>,
) -> Result<BootstrapBatchResult, String> {
    let bytes = match request.body() {
        InvokeBody::Raw(raw) => raw.clone(),
        InvokeBody::Json(_) => return Err("binary ipc: expected raw G1 frame".to_string()),
    };
    let (header, decoded) = sync_batches::decode_bootstrap_frame(&bytes)?;
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, header.expected_epoch)?;
    let vault_root = guard
        .vault_root
        .clone()
        .ok_or_else(|| "no vault is open".to_string())?;
    let db = guard
        .db
        .as_mut()
        .ok_or_else(|| "index not initialized".to_string())?;
    sync_batches::apply_bootstrap_batch(&vault_root, db, &decoded)
}

#[tauri::command]
pub async fn upload_attachment(
    state: State<'_, AppState>,
    request: UploadAttachmentRequest,
) -> Result<UploadAttachmentResult, String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, request.expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    sync_batches::upload_attachment_async(&vault_root, &request).await
}

#[tauri::command]
pub async fn download_attachment(
    state: State<'_, AppState>,
    request: DownloadAttachmentRequest,
) -> Result<DownloadAttachmentResult, String> {
    let vault_root = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, request.expected_epoch)?;
        guard
            .vault_root
            .clone()
            .ok_or_else(|| "no vault is open".to_string())?
    };
    sync_batches::download_attachment_async(&vault_root, &request).await
}

// --- Shared Audit Log, Knowledge Workspace Setup, Optimizer & Operators ---

#[tauri::command]
pub fn workspace_list_audit_log(
    state: State<'_, AppState>,
    limit: Option<usize>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::workspace_core::AuditLogEntry>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_root, db) = open_vault_parts(&mut guard)?;
    crate::workspace_core::list_audit_log(db, limit.unwrap_or(50))
}

#[tauri::command]
pub fn setup_get_state(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<crate::setup_wizard::SetupState, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    crate::setup_wizard::load_setup_state(root)
}

#[tauri::command]
pub fn setup_save_state(
    state: State<'_, AppState>,
    setup_state: crate::setup_wizard::SetupState,
    expected_epoch: Option<u64>,
) -> Result<crate::setup_wizard::SetupState, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    crate::setup_wizard::save_setup_state(root, setup_state)
}

#[tauri::command]
pub fn setup_preview_plan(
    state: State<'_, AppState>,
    setup_state: crate::setup_wizard::SetupState,
    expected_epoch: Option<u64>,
) -> Result<crate::setup_wizard::SetupPlan, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    Ok(crate::setup_wizard::build_setup_plan(root, &setup_state))
}

#[tauri::command]
pub fn setup_get_global_profile() -> Result<crate::setup_wizard::GlobalProfile, String> {
    crate::setup_wizard::load_global_profile()
}

#[tauri::command]
pub fn setup_save_global_profile(
    profile: crate::setup_wizard::GlobalProfile,
) -> Result<crate::setup_wizard::GlobalProfile, String> {
    crate::setup_wizard::save_global_profile(profile)
}

#[tauri::command]
pub fn setup_apply_plan(
    state: State<'_, AppState>,
    setup_state: crate::setup_wizard::SetupState,
    overwrite_existing: Option<bool>,
    expected_epoch: Option<u64>,
) -> Result<crate::setup_wizard::SetupApplyResult, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::setup_wizard::apply_setup_plan(
        db,
        &root,
        setup_state,
        overwrite_existing.unwrap_or(false),
    )
}

#[tauri::command]
pub fn optimizer_run_audit(
    state: State<'_, AppState>,
    scope: Option<String>,
    expected_epoch: Option<u64>,
) -> Result<crate::optimizer::OptimizerAuditReport, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::optimizer::run_optimizer_audit(db, &root, scope.as_deref())
}

#[tauri::command]
pub fn optimizer_list_runs(
    state: State<'_, AppState>,
    limit: Option<usize>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::optimizer::OptimizerRunSummary>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_root, db) = open_vault_parts(&mut guard)?;
    crate::optimizer::list_optimizer_runs(db, limit.unwrap_or(20))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn optimizer_apply_fix(
    state: State<'_, AppState>,
    rel_path: String,
    expected_sha256: String,
    new_content: String,
    framework: String,
    summary: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::optimizer::apply_optimizer_fix(
        db,
        &root,
        &rel_path,
        &expected_sha256,
        &new_content,
        &framework,
        &summary,
    )
}

#[tauri::command]
pub fn optimizer_export_html(
    state: State<'_, AppState>,
    scope: Option<String>,
    expected_epoch: Option<u64>,
) -> Result<String, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    let report = crate::optimizer::run_optimizer_audit(db, &root, scope.as_deref())?;
    let html = crate::optimizer::render_html_report(&report);
    let rel_path = "Reports/knowledge-health-report.html";
    let abs = validate_rel_path(&root, rel_path)?;
    index::upsert_folder_chain(db, "Reports")?;
    atomic_write_bytes(&abs, html.as_bytes())?;
    Ok(rel_path.to_string())
}

#[tauri::command]
pub fn operator_list(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::operator_engine::OperatorRecord>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_root, db) = open_vault_parts(&mut guard)?;
    crate::operator_engine::list_operators(db)
}

#[tauri::command]
pub fn operator_create(
    state: State<'_, AppState>,
    input: crate::operator_engine::OperatorInput,
    expected_epoch: Option<u64>,
) -> Result<crate::operator_engine::OperatorRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::operator_engine::create_operator(db, &root, input)
}

#[tauri::command]
pub fn operator_set_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
    expected_epoch: Option<u64>,
) -> Result<crate::operator_engine::OperatorRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_root, db) = open_vault_parts(&mut guard)?;
    crate::operator_engine::set_operator_enabled(db, &id, enabled)
}

#[tauri::command]
pub fn operator_delete(
    state: State<'_, AppState>,
    id: String,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_root, db) = open_vault_parts(&mut guard)?;
    crate::operator_engine::delete_operator(db, &id)
}

#[tauri::command]
pub fn operator_run_now(
    state: State<'_, AppState>,
    id: String,
    expected_epoch: Option<u64>,
) -> Result<crate::operator_engine::OperatorRunRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::operator_engine::run_operator_now(db, &root, &id)
}

#[tauri::command]
pub fn operator_list_runs(
    state: State<'_, AppState>,
    operator_id: Option<String>,
    limit: Option<usize>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::operator_engine::OperatorRunRecord>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_root, db) = open_vault_parts(&mut guard)?;
    crate::operator_engine::list_operator_runs(db, operator_id.as_deref(), limit.unwrap_or(30))
}

// --- Stage 6.6 Project Intelligence Desktop IPC Wrappers ---

fn desktop_principal() -> crate::ai_runtime::AgentPrincipal {
    crate::ai_runtime::AgentPrincipal::desktop("desktop-ui")
}

#[tauri::command]
pub fn projects_list(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::projects::ProjectRecord>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::projects::list_projects(db, &desktop_principal())
}

#[tauri::command]
pub fn projects_create(
    state: State<'_, AppState>,
    input: crate::projects::CreateProjectInput,
    expected_epoch: Option<u64>,
) -> Result<crate::projects::ProjectRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::projects::create_project(db, &root, &desktop_principal(), input)
}

#[tauri::command]
pub fn projects_get(
    state: State<'_, AppState>,
    project_id: String,
    expected_epoch: Option<u64>,
) -> Result<crate::projects::ProjectRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::projects::get_project(db, &desktop_principal(), &project_id)
}

#[tauri::command]
pub fn projects_update_status(
    state: State<'_, AppState>,
    project_id: String,
    status: String,
    expected_version: Option<i64>,
    expected_epoch: Option<u64>,
) -> Result<crate::projects::ProjectRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::projects::update_project_status(
        db,
        &root,
        &desktop_principal(),
        &project_id,
        &status,
        expected_version,
    )
}

#[tauri::command]
pub fn projects_workspace_context(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<crate::context_engine::WorkspaceContextResponse, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::context_engine::get_workspace_context(db, &desktop_principal())
}

#[tauri::command]
pub fn projects_get_context(
    state: State<'_, AppState>,
    project_id: String,
    options: Option<crate::context_engine::ContextOptions>,
    expected_epoch: Option<u64>,
) -> Result<crate::context_engine::ProjectContextResponse, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::context_engine::get_project_context(
        db,
        &root,
        &desktop_principal(),
        &project_id,
        options.unwrap_or_default(),
    )
}

#[tauri::command]
pub fn projects_list_tasks(
    state: State<'_, AppState>,
    project_id: String,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::projects::TaskRecord>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::projects::list_project_tasks(db, &desktop_principal(), &project_id)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn projects_create_task(
    state: State<'_, AppState>,
    project_id: String,
    title: String,
    description: String,
    milestone_id: Option<String>,
    priority: Option<String>,
    expected_epoch: Option<u64>,
) -> Result<crate::projects::TaskRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::projects::run_mutation_with_snapshot(db, &root, &project_id, || {
        crate::projects::create_task(
            db,
            &desktop_principal(),
            &project_id,
            &title,
            &description,
            milestone_id.as_deref(),
            priority.as_deref(),
        )
    })
}

#[tauri::command]
pub fn projects_update_task_status(
    state: State<'_, AppState>,
    project_id: String,
    task_id: String,
    status: String,
    expected_version: Option<i64>,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    let actual_project_id = crate::projects::resolve_project_id_for_task(db, &task_id)?;
    if !project_id.is_empty() && actual_project_id != project_id {
        return Err(format!(
            "task \"{task_id}\" does not belong to project \"{project_id}\""
        ));
    }
    crate::projects::run_mutation_with_snapshot(db, &root, &actual_project_id, || {
        crate::projects::update_task_status(
            db,
            &desktop_principal(),
            &task_id,
            &status,
            expected_version,
        )
    })
}

#[tauri::command]
pub fn projects_list_milestones(
    state: State<'_, AppState>,
    project_id: String,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::projects::MilestoneRecord>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::projects::list_milestones(db, &desktop_principal(), &project_id)
}

#[tauri::command]
pub fn projects_create_milestone(
    state: State<'_, AppState>,
    project_id: String,
    title: String,
    target_date: Option<String>,
    completion_criteria: String,
    expected_epoch: Option<u64>,
) -> Result<crate::projects::MilestoneRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::projects::run_mutation_with_snapshot(db, &root, &project_id, || {
        crate::projects::create_milestone(
            db,
            &desktop_principal(),
            &project_id,
            &title,
            target_date.as_deref(),
            &completion_criteria,
        )
    })
}

#[tauri::command]
pub fn projects_list_decisions(
    state: State<'_, AppState>,
    project_id: String,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::projects::DecisionRecord>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::projects::list_decisions(db, &desktop_principal(), &project_id)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn projects_record_decision(
    state: State<'_, AppState>,
    project_id: String,
    title: String,
    decision: String,
    rationale: String,
    alternatives: String,
    consequences: String,
    expected_epoch: Option<u64>,
) -> Result<crate::projects::DecisionRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::projects::run_mutation_with_snapshot(db, &root, &project_id, || {
        crate::projects::record_decision(
            db,
            &desktop_principal(),
            &project_id,
            &title,
            &decision,
            &rationale,
            &alternatives,
            &consequences,
        )
    })
}

#[tauri::command]
pub fn projects_list_activity(
    state: State<'_, AppState>,
    project_id: String,
    limit: Option<usize>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::projects::ProgressEvent>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::projects::list_project_activity(
        db,
        &desktop_principal(),
        &project_id,
        limit.unwrap_or(50),
    )
}

#[tauri::command]
pub fn projects_list_audit_log(
    state: State<'_, AppState>,
    project_id: String,
    limit: Option<usize>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::workspace_core::AuditLogEntry>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::projects::list_project_audit_log(
        db,
        &desktop_principal(),
        &project_id,
        limit.unwrap_or(80),
    )
}

#[tauri::command]
pub fn projects_record_progress(
    state: State<'_, AppState>,
    project_id: String,
    event_type: String,
    summary: String,
    detail: Option<String>,
    expected_epoch: Option<u64>,
) -> Result<crate::projects::ProgressEvent, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::projects::run_mutation_with_snapshot(db, &root, &project_id, || {
        crate::projects::record_progress(
            db,
            &desktop_principal(),
            &project_id,
            &event_type,
            &summary,
            detail.as_deref(),
        )
    })
}

#[tauri::command]
pub fn projects_get_latest_handoff(
    state: State<'_, AppState>,
    project_id: String,
    expected_epoch: Option<u64>,
) -> Result<Option<crate::projects::SessionHandoff>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::projects::get_latest_handoff(db, &desktop_principal(), &project_id)
}

#[tauri::command]
pub fn projects_list_handoffs(
    state: State<'_, AppState>,
    project_id: String,
    limit: Option<usize>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::projects::SessionHandoff>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::projects::list_session_handoffs(
        db,
        &desktop_principal(),
        &project_id,
        limit.unwrap_or(50),
    )
}

#[tauri::command]
pub fn projects_update_task(
    state: State<'_, AppState>,
    task_id: String,
    input: crate::projects::UpdateTaskInput,
    expected_epoch: Option<u64>,
) -> Result<crate::projects::TaskRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    let pid = crate::projects::resolve_project_id_for_task(db, &task_id)?;
    crate::projects::run_mutation_with_snapshot(db, &root, &pid, || {
        crate::projects::update_task(db, &desktop_principal(), &task_id, input)
    })
}

#[tauri::command]
pub fn projects_delete_task(
    state: State<'_, AppState>,
    task_id: String,
    expected_version: Option<i64>,
    approved: bool,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    let pid = crate::projects::resolve_project_id_for_task(db, &task_id)?;
    crate::projects::run_mutation_with_snapshot(db, &root, &pid, || {
        crate::projects::delete_task(
            db,
            &desktop_principal(),
            &task_id,
            expected_version,
            approved,
        )
    })
}

#[tauri::command]
pub fn projects_update_milestone_status(
    state: State<'_, AppState>,
    milestone_id: String,
    status: String,
    expected_epoch: Option<u64>,
) -> Result<crate::projects::MilestoneRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    let pid = crate::projects::resolve_project_id_for_milestone(db, &milestone_id)?;
    crate::projects::run_mutation_with_snapshot(db, &root, &pid, || {
        crate::projects::update_milestone_status(db, &desktop_principal(), &milestone_id, &status)
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn projects_supersede_decision(
    state: State<'_, AppState>,
    decision_id: String,
    title: String,
    decision: String,
    rationale: String,
    alternatives: Option<String>,
    consequences: Option<String>,
    expected_epoch: Option<u64>,
) -> Result<crate::projects::DecisionRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    let pid = crate::projects::resolve_project_id_for_decision(db, &decision_id)?;
    crate::projects::run_mutation_with_snapshot(db, &root, &pid, || {
        crate::projects::supersede_decision(
            db,
            &desktop_principal(),
            &decision_id,
            &title,
            &decision,
            &rationale,
            alternatives.as_deref().unwrap_or(""),
            consequences.as_deref().unwrap_or(""),
        )
    })
}

#[tauri::command]
pub fn projects_create_handoff(
    state: State<'_, AppState>,
    project_id: String,
    handoff: crate::projects::SessionHandoff,
    expected_epoch: Option<u64>,
) -> Result<crate::projects::SessionHandoff, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    crate::projects::run_mutation_with_snapshot(db, &root, &project_id, || {
        crate::projects::create_session_handoff(db, &desktop_principal(), &project_id, handoff)
    })
}

// --- Stage 6.8: Remote Interoperability (REST/OpenAPI + MCP Streamable HTTP) ---

#[tauri::command]
pub fn remote_get_status(
    state: State<'_, AppState>,
    remote: State<'_, crate::remote_server::RemoteServerState>,
    expected_epoch: Option<u64>,
) -> Result<serde_json::Value, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    let config = crate::remote_auth::load_config(db)?;
    let status = remote
        .0
        .lock()
        .map_err(|e| e.to_string())?
        .as_ref()
        .map(|h| h.status());
    Ok(json!({ "config": config, "server": status }))
}

#[tauri::command]
pub fn remote_save_config(
    state: State<'_, AppState>,
    config: crate::remote_auth::RemoteAccessConfig,
    expected_epoch: Option<u64>,
) -> Result<crate::remote_auth::RemoteAccessConfig, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::remote_auth::save_config(db, config)
}

#[tauri::command]
pub async fn remote_start_server(
    state: State<'_, AppState>,
    remote: State<'_, crate::remote_server::RemoteServerState>,
    expected_epoch: Option<u64>,
) -> Result<crate::remote_server::RemoteServerStatus, String> {
    let (root, mut config) = {
        let mut guard = state.0.lock().map_err(|e| e.to_string())?;
        check_epoch(&guard, expected_epoch)?;
        let (root, db) = open_vault_parts(&mut guard)?;
        let cfg = crate::remote_auth::load_config(db)?;
        (root, cfg)
    };
    config.enabled = true;
    config.validate()?;

    let existing = {
        let mut slot = remote.0.lock().map_err(|e| e.to_string())?;
        slot.take()
    };
    if let Some(h) = existing {
        h.stop();
    }

    let handle = crate::remote_server::start_server(root, config.clone()).await?;
    let status = handle.status();
    let persist_res = {
        let mut guard = state.0.lock().map_err(|e| e.to_string())?;
        let (_, db) = open_vault_parts(&mut guard)?;
        crate::remote_auth::save_config(db, config)
    };
    if let Err(err) = persist_res {
        handle.stop();
        return Err(format!(
            "remote server started but failed to persist config (stopped for safety): {err}"
        ));
    }
    let mut slot = remote.0.lock().map_err(|e| e.to_string())?;
    *slot = Some(handle);
    Ok(status)
}

#[tauri::command]
pub fn remote_stop_server(
    state: State<'_, AppState>,
    remote: State<'_, crate::remote_server::RemoteServerState>,
    expected_epoch: Option<u64>,
) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let existing = remote.0.lock().map_err(|e| e.to_string())?.take();
    if let Some(h) = existing {
        h.stop();
    }
    let (_, db) = open_vault_parts(&mut guard)?;
    let mut cfg = crate::remote_auth::load_config(db)?;
    cfg.enabled = false;
    crate::remote_auth::save_config(db, cfg)?;
    Ok(())
}

#[tauri::command]
pub fn remote_list_credentials(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::remote_auth::CredentialMetadata>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::remote_auth::list_credentials(db)
}

#[tauri::command]
pub fn remote_create_credential(
    state: State<'_, AppState>,
    input: crate::remote_auth::CreateCredentialInput,
    expected_epoch: Option<u64>,
) -> Result<crate::remote_auth::IssuedCredential, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::remote_auth::create_credential(db, input)
}

#[tauri::command]
pub fn remote_revoke_credential(
    state: State<'_, AppState>,
    credential_id: String,
    expected_epoch: Option<u64>,
) -> Result<crate::remote_auth::CredentialMetadata, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::remote_auth::revoke_credential(db, &credential_id)
}

#[tauri::command]
pub fn remote_rotate_credential(
    state: State<'_, AppState>,
    credential_id: String,
    expected_epoch: Option<u64>,
) -> Result<crate::remote_auth::IssuedCredential, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::remote_auth::rotate_credential(db, &credential_id)
}

#[tauri::command]
pub fn remote_list_security_events(
    state: State<'_, AppState>,
    limit: Option<usize>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::workspace_core::AuditLogEntry>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    let all = crate::workspace_core::list_audit_log(db, limit.unwrap_or(100))?;
    Ok(all
        .into_iter()
        .filter(|e| {
            e.module == "remote_auth"
                || e.transport == "mcp"
                || e.transport == "rest"
                || e.decision == "deny"
        })
        .collect())
}

// --- Stage 6.9: Universal Agent Context & Knowledge Synchronization ---

#[tauri::command]
pub fn sync_get_status(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<crate::knowledge_sync::SyncStatusResponse, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::knowledge_sync::get_sync_status(db, &desktop_principal())
}

#[tauri::command]
pub fn sync_get_changes(
    state: State<'_, AppState>,
    cursor: Option<String>,
    options: Option<crate::knowledge_sync::ChangesOptions>,
    expected_epoch: Option<u64>,
) -> Result<crate::knowledge_sync::ChangesResponse, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::knowledge_sync::get_changes_since(
        db,
        &desktop_principal(),
        cursor.as_deref(),
        options.unwrap_or_default(),
    )
}

#[tauri::command]
pub fn sync_list_conflicts(
    state: State<'_, AppState>,
    status: Option<String>,
    limit: Option<usize>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::knowledge_sync::ConflictRecord>, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::knowledge_sync::list_conflicts(
        db,
        &desktop_principal(),
        status.as_deref(),
        limit.unwrap_or(50),
    )
}

#[tauri::command]
pub fn sync_get_conflict(
    state: State<'_, AppState>,
    conflict_id: String,
    expected_epoch: Option<u64>,
) -> Result<crate::knowledge_sync::ConflictRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::knowledge_sync::get_conflict(db, &desktop_principal(), &conflict_id)
}

#[tauri::command]
pub fn sync_resolve_conflict(
    state: State<'_, AppState>,
    conflict_id: String,
    strategy: String,
    expected_actual_rev: Option<String>,
    expected_epoch: Option<u64>,
) -> Result<crate::knowledge_sync::ConflictRecord, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    crate::knowledge_sync::resolve_conflict(
        db,
        &desktop_principal(),
        &conflict_id,
        &strategy,
        expected_actual_rev.as_deref(),
    )
}

fn safe_backup_zip_path(vault_root: &std::path::Path, filename: &str) -> Result<PathBuf, String> {
    if filename.is_empty()
        || !filename.ends_with(".zip")
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains("..")
    {
        return Err(format!("invalid backup filename \"{filename}\""));
    }
    Ok(crate::backup::backups_dir(vault_root).join(filename))
}

#[tauri::command]
pub fn db_verify_integrity(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<crate::db::IntegrityReport, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (_, db) = open_vault_parts(&mut guard)?;
    Ok(db.verify_integrity())
}

#[tauri::command]
pub fn backup_create(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<crate::backup::BackupSummary, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    let summary = crate::backup::create_backup(db, &root)?;
    let _ = crate::workspace_core::log_audit(
        db,
        "desktop:user",
        "backup",
        "create",
        Some(&summary.filename),
        "allow",
        "ok",
        Some(&format!(
            "files={} size={} integrity={}",
            summary.file_count, summary.size_bytes, summary.integrity_status
        )),
    );
    Ok(summary)
}

#[tauri::command]
pub fn backup_list(
    state: State<'_, AppState>,
    expected_epoch: Option<u64>,
) -> Result<Vec<crate::backup::BackupSummary>, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    crate::backup::list_backups(root)
}

#[tauri::command]
pub fn backup_verify(
    state: State<'_, AppState>,
    filename: String,
    expected_epoch: Option<u64>,
) -> Result<crate::backup::BackupVerificationReport, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let root = guard
        .vault_root
        .as_ref()
        .ok_or_else(|| "no vault is open".to_string())?;
    let zip_path = safe_backup_zip_path(root, &filename)?;
    Ok(crate::backup::verify_backup(&zip_path))
}

#[tauri::command]
pub fn backup_restore(
    state: State<'_, AppState>,
    filename: String,
    target_dir: String,
    approved: bool,
    expected_epoch: Option<u64>,
) -> Result<crate::backup::BackupRestoreResult, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    check_epoch(&guard, expected_epoch)?;
    let (root, db) = open_vault_parts(&mut guard)?;
    let zip_path = safe_backup_zip_path(&root, &filename)?;
    let target = PathBuf::from(&target_dir);
    folder_safety::validate_delete_target(&target)?;
    let res = crate::backup::restore_backup(&zip_path, &target, approved)?;
    let _ = crate::workspace_core::log_audit(
        db,
        "desktop:user",
        "backup",
        "restore",
        Some(&filename),
        "allow",
        "ok",
        Some(&format!(
            "files={} replaced={}",
            res.restored_files, res.replaced_existing
        )),
    );
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_server_url_is_none() {
        let state = AppState::default();
        assert_eq!(state.0.lock().unwrap().server_url, None);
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

    #[cfg(unix)]
    #[test]
    fn delete_path_aborts_when_trash_recovery_copy_fails() {
        let tmp = tempfile::TempDir::new().unwrap();
        let outside = tempfile::TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let note = tmp.path().join("important.md");
        std::fs::write(&note, "keep me safe").unwrap();
        index::index_vault(&mut db, tmp.path()).unwrap();

        // Replace .context/trash with a symlink so save_trash_copy fails.
        std::os::unix::fs::symlink(outside.path(), tmp.path().join(".context/trash")).unwrap();
        let err = delete_path_inner(&mut db, tmp.path(), "important.md").unwrap_err();
        assert_eq!(err, "refusing a trash directory behind a symlink");
        // Original note must remain untouched on disk.
        assert!(note.is_file());
    }

    #[test]
    fn stage_615a_desktop_mutations_emit_deduped_scoped_ledger_events() {
        let tmp = tempfile::TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let desktop = desktop_principal();
        let scoped_ro = crate::ai_runtime::AgentPrincipal::read_only(
            "reader",
            "Scoped Reader",
            "mcp-http",
            "s-615a",
            vec!["Projects".into()],
        );

        // 1. Folder creation via KnowledgeService (idempotent second call emits NO duplicate).
        {
            let mut svc = crate::knowledge_api::KnowledgeService::new(&mut db, tmp.path());
            svc.create_folder(&desktop, "Projects").unwrap();
            svc.create_folder(&desktop, "Projects").unwrap();
            svc.create_folder(&desktop, "Private").unwrap();
        }

        // 2. Desktop create_note, write_note (edit + no-op), delete_path, and Trash restore.
        let created = create_note_inner(&mut db, tmp.path(), "Projects", "spec.md").unwrap();
        assert!(created.path.ends_with("spec.md"));
        let edited = write_note_inner(
            &mut db,
            tmp.path(),
            "Projects/spec.md",
            "# Spec v1",
            None,
            None,
        )
        .unwrap();
        // No-op save with identical bytes must NOT emit a duplicate update event.
        write_note_inner(
            &mut db,
            tmp.path(),
            "Projects/spec.md",
            "# Spec v1",
            None,
            edited.sha256.as_deref(),
        )
        .unwrap();
        // Private note must stay hidden from scoped_ro.
        create_note_inner(&mut db, tmp.path(), "Private", "secret.md").unwrap();

        // Delete creates Trash recovery copy + delete tombstone.
        delete_path_inner(&mut db, tmp.path(), "Projects/spec.md").unwrap();
        let copies = trash::list_trash_copies(tmp.path()).unwrap();
        let spec_copy = copies
            .iter()
            .find(|c| c.rel_path == "Projects/spec.md")
            .expect("trash copy must exist");
        restore_trash_copy_inner(&mut db, tmp.path(), &spec_copy.stamp, &spec_copy.rel_path)
            .unwrap();

        // 3. Attachment binary write emits metadata-only event (no raw binary bytes).
        write_binary_file_inner(&mut db, tmp.path(), "Projects/diagram.bin", b"\x00\x01BIN")
            .unwrap();

        let all = crate::knowledge_sync::get_changes_since(
            &db,
            &desktop,
            None,
            crate::knowledge_sync::ChangesOptions {
                limit: Some(50),
                ..Default::default()
            },
        )
        .unwrap();
        let folder_creates = all
            .changes
            .iter()
            .filter(|c| {
                c.entity_type == "folder"
                    && c.operation == "create"
                    && c.rel_path.as_deref() == Some("Projects")
            })
            .count();
        assert_eq!(
            folder_creates, 1,
            "idempotent create_folder must not duplicate"
        );

        let spec_updates = all
            .changes
            .iter()
            .filter(|c| {
                c.entity_type == "note"
                    && c.operation == "update"
                    && c.rel_path.as_deref() == Some("Projects/spec.md")
            })
            .count();
        assert_eq!(
            spec_updates, 1,
            "no-op editor save must not emit duplicate update"
        );

        assert!(all.changes.iter().any(|c| {
            c.operation == "delete" && c.rel_path.as_deref() == Some("Projects/spec.md")
        }));
        assert!(all.changes.iter().any(|c| {
            c.operation == "restore" && c.rel_path.as_deref() == Some("Projects/spec.md")
        }));
        let att_ev = all
            .changes
            .iter()
            .find(|c| {
                c.entity_type == "file" && c.rel_path.as_deref() == Some("Projects/diagram.bin")
            })
            .expect("attachment metadata event missing");
        assert!(att_ev.summary.as_deref().unwrap_or("").contains("5 bytes"));
        assert!(!att_ev.summary.as_deref().unwrap_or("").contains("BIN"));

        // Scoped reader MUST see Projects events and MUST NOT see Private events.
        let scoped = crate::knowledge_sync::get_changes_since(
            &db,
            &scoped_ro,
            None,
            crate::knowledge_sync::ChangesOptions {
                limit: Some(50),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!scoped.changes.is_empty());
        assert!(scoped.changes.iter().all(|c| c
            .rel_path
            .as_deref()
            .unwrap_or("")
            .starts_with("Projects")));
    }
}
