#![recursion_limit = "256"]

pub mod ai_runtime;
pub mod attachments;
pub mod backup;
pub mod clipboard;
pub mod commands;
pub mod context_engine;
pub mod dashboard;
pub mod db;
pub mod external_io;
pub mod extract;
pub mod folder_safety;
pub mod index;
pub mod keychain;
pub mod knowledge_api;
pub mod knowledge_sync;
pub mod mcp_contract;
pub mod nav_guard;
pub mod note_id_sync;
pub mod notefile;
pub mod oauth;
pub mod operator_engine;
pub mod optimizer;
pub mod projects;
pub mod remote_auth;
pub mod remote_server;
pub mod setup_wizard;
pub mod skills_sync;
pub mod starter_vault;
pub mod state;
pub mod sync_batches;
pub mod sync_rules;
pub mod trash;
pub mod vault_lifecycle;
pub mod watcher;
pub mod workspace_core;
pub mod yjs;

use clipboard::ClipboardState;
use dashboard::DashboardState;
use keychain::KeychainState;
use oauth::OAuthState;
use state::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default()
        .manage(AppState::default())
        .manage(remote_server::RemoteServerState::default())
        .manage(ClipboardState::default())
        .manage(DashboardState::default())
        .manage(KeychainState::default())
        .manage(OAuthState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .level_for("notify", log::LevelFilter::Warn)
                .level_for("mio", log::LevelFilter::Warn)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_deep_link::init())
        .setup(|app| {
            log::info!(
                "[startup] 2nd Brain {} setting up; main window created",
                env!("CARGO_PKG_VERSION")
            );
            // Lightweight local scheduler: checks due operators every 60s while app is open.
            // Drops the AppState mutex before running any operator workflow so long jobs
            // never freeze the UI thread or block IPC commands.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(std::time::Duration::from_secs(60));
                loop {
                    ticker.tick().await;
                    let root_opt = {
                        let state = handle.state::<AppState>();
                        let Ok(guard) = state.0.lock() else {
                            continue;
                        };
                        guard.vault_root.clone()
                    };
                    let Some(root) = root_opt else {
                        continue;
                    };
                    let _ = tokio::task::spawn_blocking(move || {
                        if let Ok(mut db) = db::Database::open_vault(&root) {
                            let _ = operator_engine::run_due_operators(&mut db, &root);
                        }
                    })
                    .await;
                }
            });
            Ok(())
        });

    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
            }
        }));
    }

    builder
        .invoke_handler(tauri::generate_handler![
            commands::get_server_url,
            commands::set_server_url,
            commands::get_vaults_root,
            commands::reset_vaults_root,
            commands::list_vaults_root_dirs,
            commands::vault_root_state,
            commands::get_last_vault,
            commands::clear_last_vault,
            commands::get_recent_vaults,
            commands::remove_recent_vault,
            commands::launched_in_background,
            commands::set_background_relaunch,
            commands::open_vault,
            commands::open_vault_in_root,
            commands::create_vault,
            commands::list_tree,
            commands::list_children,
            commands::create_note,
            commands::read_note,
            commands::write_note,
            commands::write_note_if_missing,
            commands::delete_path,
            commands::delete_file,
            commands::delete_folder_if_empty,
            commands::rename_path,
            commands::create_folder,
            commands::ensure_folder,
            commands::note_exists,
            commands::folder_exists,
            commands::save_text_file,
            commands::list_trash_copies,
            commands::read_trash_copy,
            commands::delete_trash_copy,
            commands::restore_trash_copy,
            commands::clipboard_write,
            commands::clipboard_clear_if,
            commands::dashboard_mount_view,
            commands::dashboard_unmount_view,
            commands::mount_dashboard_link,
            commands::update_dashboard_link,
            commands::unmount_dashboard_link,
            commands::get_note_meta,
            commands::search_notes,
            commands::query_notes,
            commands::graph_edges,
            commands::graph_edges_for,
            commands::get_backlinks,
            commands::resolve_wikilink,
            commands::flush_deferred_links,
            commands::list_tags,
            commands::list_property_keys,
            commands::list_property_values,
            commands::list_note_titles,
            commands::load_yjs_state,
            commands::append_yjs_update,
            commands::save_yjs_snapshot,
            commands::save_yjs_state_vectors,
            commands::list_yjs_state_vectors,
            commands::clear_yjs_doc,
            commands::prune_yjs_docs,
            commands::get_disk_base,
            commands::set_disk_base,
            commands::list_disk_drift,
            commands::get_note_ui_state,
            commands::set_note_ui_state,
            commands::pick_vault,
            commands::pick_vaults_root,
            commands::pick_folder,
            commands::pick_files,
            commands::save_file,
            commands::get_file_text,
            commands::list_file_rows,
            commands::list_binaries,
            commands::binary_exists,
            commands::file_stat,
            commands::read_binary_file,
            commands::write_binary_file,
            commands::write_tree_binary,
            commands::skills_targets,
            commands::skills_scan,
            commands::skills_scan_device,
            commands::skills_read_folder,
            commands::skills_read_zip,
            commands::skills_list_device_skill_files,
            commands::skills_read_device_skill_file,
            commands::skills_install,
            commands::skills_remove,
            commands::skills_export_zip,
            commands::google_oauth_listen,
            commands::google_oauth_await,
            commands::google_oauth_return_to_app,
            commands::keychain_get,
            commands::keychain_set,
            commands::keychain_delete,
            commands::vault_secret_get,
            commands::vault_secret_set,
            commands::vault_secret_delete,
            commands::get_vault_config,
            commands::set_vault_config,
            commands::get_vault_types,
            commands::set_vault_types,
            commands::get_sync_rules,
            commands::set_sync_rules,
            commands::read_rules_file,
            commands::write_rules_file,
            commands::peek_vault_stamp,
            commands::delete_vault,
            commands::delete_departed_vault,
            commands::reset_vault_local_copy,
            commands::vault_stats,
            commands::read_external_file,
            commands::import_paths,
            commands::export_path,
            commands::heal_note_id,
            commands::rebind_note_id,
            commands::swap_note_ids,
            commands::content_evidence,
            commands::excluded_hashes,
            commands::delete_files_batch,
            commands::materialize_notes_batch,
            commands::apply_bootstrap_batch,
            commands::upload_attachment,
            commands::download_attachment,
            commands::workspace_list_audit_log,
            commands::setup_get_state,
            commands::setup_save_state,
            commands::setup_get_global_profile,
            commands::setup_save_global_profile,
            commands::setup_preview_plan,
            commands::setup_apply_plan,
            commands::optimizer_run_audit,
            commands::optimizer_list_runs,
            commands::optimizer_apply_fix,
            commands::optimizer_export_html,
            commands::operator_list,
            commands::operator_create,
            commands::operator_set_enabled,
            commands::operator_delete,
            commands::operator_run_now,
            commands::operator_list_runs,
            commands::projects_list,
            commands::projects_create,
            commands::projects_get,
            commands::projects_update_status,
            commands::projects_workspace_context,
            commands::projects_get_context,
            commands::projects_list_tasks,
            commands::projects_create_task,
            commands::projects_update_task_status,
            commands::projects_list_milestones,
            commands::projects_create_milestone,
            commands::projects_list_decisions,
            commands::projects_record_decision,
            commands::projects_list_activity,
            commands::projects_list_audit_log,
            commands::projects_record_progress,
            commands::projects_get_latest_handoff,
            commands::projects_list_handoffs,
            commands::projects_update_task,
            commands::projects_delete_task,
            commands::projects_update_milestone_status,
            commands::projects_supersede_decision,
            commands::projects_create_handoff,
            commands::remote_get_status,
            commands::remote_save_config,
            commands::remote_start_server,
            commands::remote_stop_server,
            commands::remote_list_credentials,
            commands::remote_create_credential,
            commands::remote_revoke_credential,
            commands::remote_rotate_credential,
            commands::remote_list_security_events,
            commands::sync_get_status,
            commands::sync_get_changes,
            commands::sync_list_conflicts,
            commands::sync_get_conflict,
            commands::sync_resolve_conflict,
            commands::db_verify_integrity,
            commands::backup_create,
            commands::backup_list,
            commands::backup_verify,
            commands::backup_restore,
        ])
        .run(tauri::generate_context!())
        .expect("error while running 2nd Brain tauri application");
}
