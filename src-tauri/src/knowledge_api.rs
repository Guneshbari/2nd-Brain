//! Stage 6.3.1 — Shared, transport-independent Knowledge API.
//!
//! Single reusable Rust service layer exposing vault operations to:
//! - Desktop UI (Tauri commands)
//! - Deterministic local Operators
//! - Headless MCP stdio server (`secondbrain-mcp`)
//! - Future CLI / REST transports
//!
//! Security & integrity guarantees:
//! - Zero dependency on Tauri UI state or any model execution runtime.
//! - Read-only-by-default authorization via `AgentPrincipal`.
//! - Vault-relative path validation, symlink rejection, and protected-path guards.
//! - Optimistic concurrency via SHA-256 (`expected_sha256`).
//! - Preserves `doc_id` and backlinks on moves/renames via `index::rename_note`.
//! - Explicit approval gate (`approved == true`) for destructive deletion.
//! - Every successful and denied operation is attributed in `workspace_audit_log`.

use crate::ai_runtime::AgentPrincipal;
use crate::db::Database;
use crate::index::{self, GraphEdge, NoteMeta, NoteSearchHit, TreeEntry};
use crate::notefile::{atomic_write_bytes, validate_rel_path};
use crate::trash;
use crate::workspace_core::{
    self, check_read_permission, check_write_permission, file_sha256, is_protected_rel,
    validate_rel_folder, AuditLogEntry,
};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::path::Path;

pub const KNOWLEDGE_API_VERSION: &str = "1.0.0";

pub const SUPPORTED_OPERATIONS: &[&str] = &[
    "get_vault_info",
    "get_capabilities",
    "list_folders",
    "list_notes",
    "search_notes",
    "read_note",
    "create_note",
    "update_note",
    "append_note",
    "create_folder",
    "move_note",
    "rename_note",
    "delete_note",
    "get_note_metadata",
    "list_tags",
    "get_backlinks",
    "get_graph_context",
    "get_audit_history",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeError {
    NotFound(String),
    AlreadyExists(String),
    PermissionDenied(String),
    ApprovalRequired(String),
    Conflict {
        rel_path: String,
        expected_sha256: String,
        actual_sha256: String,
    },
    InvalidPath(String),
    InvalidInput(String),
    Io(String),
    Database(String),
}

impl std::fmt::Display for KnowledgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(m) => write!(f, "not found: {m}"),
            Self::AlreadyExists(m) => write!(f, "already exists: {m}"),
            Self::PermissionDenied(m) => write!(f, "permission denied: {m}"),
            Self::ApprovalRequired(m) => write!(f, "approval required: {m}"),
            Self::Conflict {
                rel_path,
                expected_sha256,
                actual_sha256,
            } => write!(
                f,
                "conflict on \"{rel_path}\": expected sha256 {expected_sha256}, found {actual_sha256}"
            ),
            Self::InvalidPath(m) => write!(f, "invalid path: {m}"),
            Self::InvalidInput(m) => write!(f, "invalid input: {m}"),
            Self::Io(m) => write!(f, "io error: {m}"),
            Self::Database(m) => write!(f, "database error: {m}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultInfo {
    pub api_version: String,
    pub vault_name: String,
    pub note_count: usize,
    pub folder_count: usize,
    pub model_execution: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilitiesResponse {
    pub api_version: String,
    pub operations: Vec<String>,
    pub supports_optimistic_concurrency: bool,
    pub supports_scoped_permissions: bool,
    pub supports_trash_recovery: bool,
    pub model_execution: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteDocument {
    pub rel_path: String,
    pub doc_id: Option<String>,
    pub title: String,
    pub content: String,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteNoteResult {
    pub rel_path: String,
    pub doc_id: Option<String>,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphContextResponse {
    pub root_note_id: Option<String>,
    pub edges: Vec<GraphEdge>,
    pub backlinks: Vec<JsonValue>,
}

fn format_rollback_error(primary: &str, rollback_errs: &[String]) -> String {
    if rollback_errs.is_empty() {
        primary.to_string()
    } else {
        format!("{primary}; rollback failed ({})", rollback_errs.join("; "))
    }
}

pub struct KnowledgeService<'a> {
    pub db: &'a mut Database,
    pub vault_root: &'a Path,
}

impl<'a> KnowledgeService<'a> {
    pub fn new(db: &'a mut Database, vault_root: &'a Path) -> Self {
        Self { db, vault_root }
    }

    fn audit(
        &self,
        principal: &AgentPrincipal,
        action: &str,
        target: Option<&str>,
        decision: &str,
        outcome: &str,
        detail: Option<&str>,
    ) {
        let full_detail = match detail {
            Some(d) => format!("session={} {d}", principal.session_id),
            None => format!("session={}", principal.session_id),
        };
        let _ = workspace_core::log_audit(
            self.db,
            &principal.actor_label(),
            "knowledge_api",
            action,
            target,
            decision,
            outcome,
            Some(&full_detail),
        );
    }

    fn require_op(&self, principal: &AgentPrincipal, op: &str) -> Result<(), KnowledgeError> {
        if !principal.allows_operation(op) {
            let msg = format!(
                "principal \"{}\" is not granted operation \"{op}\"",
                principal.agent_id
            );
            self.audit(principal, op, None, "deny", "denied", Some(&msg));
            return Err(KnowledgeError::PermissionDenied(msg));
        }
        Ok(())
    }

    fn authorize_read(
        &self,
        principal: &AgentPrincipal,
        op: &str,
        rel_path: &str,
    ) -> Result<String, KnowledgeError> {
        self.require_op(principal, op)?;
        let clean = rel_path
            .replace('\\', "/")
            .trim_start_matches('/')
            .to_string();
        if let Err(err) = check_read_permission(
            principal.permission_mode,
            principal.effective_read_folders(),
            &clean,
        ) {
            self.audit(principal, op, Some(&clean), "deny", "denied", Some(&err));
            return Err(KnowledgeError::PermissionDenied(err));
        }
        Ok(clean)
    }

    fn authorize_write(
        &self,
        principal: &AgentPrincipal,
        op: &str,
        rel_path: &str,
    ) -> Result<String, KnowledgeError> {
        self.require_op(principal, op)?;
        let clean = rel_path
            .replace('\\', "/")
            .trim_start_matches('/')
            .to_string();
        if let Err(err) = check_write_permission(
            principal.permission_mode,
            principal.effective_write_folders(),
            &clean,
        ) {
            self.audit(principal, op, Some(&clean), "deny", "denied", Some(&err));
            return Err(KnowledgeError::PermissionDenied(err));
        }
        Ok(clean)
    }

    fn reject_if_symlink(&self, abs: &Path, rel: &str) -> Result<(), KnowledgeError> {
        if let Ok(meta) = std::fs::symlink_metadata(abs) {
            if meta.file_type().is_symlink() {
                return Err(KnowledgeError::InvalidPath(format!(
                    "refusing symlinked path: \"{rel}\""
                )));
            }
        }
        Ok(())
    }

    pub fn get_capabilities(
        &self,
        principal: &AgentPrincipal,
    ) -> Result<CapabilitiesResponse, KnowledgeError> {
        self.require_op(principal, "get_capabilities")?;
        Ok(CapabilitiesResponse {
            api_version: KNOWLEDGE_API_VERSION.to_string(),
            operations: SUPPORTED_OPERATIONS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            supports_optimistic_concurrency: true,
            supports_scoped_permissions: true,
            supports_trash_recovery: true,
            model_execution: false,
        })
    }

    pub fn get_vault_info(&self, principal: &AgentPrincipal) -> Result<VaultInfo, KnowledgeError> {
        self.require_op(principal, "get_vault_info")?;
        let entries = index::list_tree(self.db).map_err(KnowledgeError::Database)?;
        let mut note_count = 0usize;
        let mut folder_count = 0usize;
        for e in entries {
            if is_protected_rel(&e.path) {
                continue;
            }
            if check_read_permission(
                principal.permission_mode,
                principal.effective_read_folders(),
                &e.path,
            )
            .is_err()
            {
                continue;
            }
            if e.is_dir {
                folder_count += 1;
            } else {
                note_count += 1;
            }
        }
        let vault_name = self
            .vault_root
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Vault")
            .to_string();
        Ok(VaultInfo {
            api_version: KNOWLEDGE_API_VERSION.to_string(),
            vault_name,
            note_count,
            folder_count,
            model_execution: false,
        })
    }

    pub fn list_folders(
        &self,
        principal: &AgentPrincipal,
        parent: Option<&str>,
    ) -> Result<Vec<TreeEntry>, KnowledgeError> {
        self.require_op(principal, "list_folders")?;
        let parent_clean = parent
            .map(|p| p.replace('\\', "/").trim_matches('/').to_string())
            .filter(|p| !p.is_empty());
        let entries = index::list_tree(self.db).map_err(KnowledgeError::Database)?;
        Ok(entries
            .into_iter()
            .filter(|e| e.is_dir && !is_protected_rel(&e.path))
            .filter(|e| {
                check_read_permission(
                    principal.permission_mode,
                    principal.effective_read_folders(),
                    &e.path,
                )
                .is_ok()
            })
            .filter(|e| match &parent_clean {
                Some(p) => e.path.starts_with(&format!("{p}/")),
                None => true,
            })
            .collect())
    }

    pub fn list_notes(
        &self,
        principal: &AgentPrincipal,
        folder: Option<&str>,
    ) -> Result<Vec<TreeEntry>, KnowledgeError> {
        self.require_op(principal, "list_notes")?;
        let folder_clean = folder
            .map(|p| p.replace('\\', "/").trim_matches('/').to_string())
            .filter(|p| !p.is_empty());
        let entries = index::list_tree(self.db).map_err(KnowledgeError::Database)?;
        Ok(entries
            .into_iter()
            .filter(|e| !e.is_dir && !is_protected_rel(&e.path))
            .filter(|e| {
                check_read_permission(
                    principal.permission_mode,
                    principal.effective_read_folders(),
                    &e.path,
                )
                .is_ok()
            })
            .filter(|e| match &folder_clean {
                Some(p) => e.path == *p || e.path.starts_with(&format!("{p}/")),
                None => true,
            })
            .collect())
    }

    pub fn search_notes(
        &self,
        principal: &AgentPrincipal,
        query: &str,
        limit: Option<usize>,
    ) -> Result<Vec<NoteSearchHit>, KnowledgeError> {
        self.require_op(principal, "search_notes")?;
        let hits = index::search_notes(self.db, query).map_err(KnowledgeError::Database)?;
        let cap = limit.unwrap_or(50).clamp(1, 200);
        let filtered: Vec<NoteSearchHit> = hits
            .into_iter()
            .filter(|h| {
                check_read_permission(
                    principal.permission_mode,
                    principal.effective_read_folders(),
                    &h.path,
                )
                .is_ok()
            })
            .take(cap)
            .collect();
        self.audit(
            principal,
            "search_notes",
            Some(query),
            "allow",
            "ok",
            Some(&format!("hits={}", filtered.len())),
        );
        Ok(filtered)
    }

    pub fn read_note(
        &self,
        principal: &AgentPrincipal,
        rel_path: &str,
    ) -> Result<NoteDocument, KnowledgeError> {
        let clean = self.authorize_read(principal, "read_note", rel_path)?;
        let abs =
            validate_rel_path(self.vault_root, &clean).map_err(KnowledgeError::InvalidPath)?;
        self.reject_if_symlink(&abs, &clean)?;
        if !abs.is_file() {
            return Err(KnowledgeError::NotFound(clean));
        }
        let bytes = std::fs::read(&abs).map_err(|e| KnowledgeError::Io(e.to_string()))?;
        let content = String::from_utf8(bytes.clone())
            .map_err(|_| KnowledgeError::InvalidInput(format!("note is not UTF-8: {clean}")))?;
        let sha256 = workspace_core::sha256_bytes(&bytes);
        let meta = index::get_note_meta(self.db, &clean).map_err(KnowledgeError::Database)?;
        let title = meta
            .as_ref()
            .and_then(|m| m.title.clone())
            .unwrap_or_else(|| {
                Path::new(&clean)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&clean)
                    .to_string()
            });
        self.audit(principal, "read_note", Some(&clean), "allow", "ok", None);
        Ok(NoteDocument {
            rel_path: clean,
            doc_id: meta.map(|m| m.id),
            title,
            content,
            sha256,
            size_bytes: bytes.len() as u64,
        })
    }

    pub fn create_note(
        &mut self,
        principal: &AgentPrincipal,
        rel_path: &str,
        content: &str,
    ) -> Result<WriteNoteResult, KnowledgeError> {
        let clean = self.authorize_write(principal, "create_note", rel_path)?;
        let abs =
            validate_rel_path(self.vault_root, &clean).map_err(KnowledgeError::InvalidPath)?;
        self.reject_if_symlink(&abs, &clean)?;
        if abs.exists() {
            return Err(KnowledgeError::AlreadyExists(clean));
        }
        if let Some((parent, _)) = clean.rsplit_once('/') {
            index::upsert_folder_chain(self.db, parent).map_err(KnowledgeError::Database)?;
        }
        atomic_write_bytes(&abs, content.as_bytes()).map_err(KnowledgeError::Io)?;
        let sha256 = workspace_core::sha256_bytes(content.as_bytes());
        if let Err(err) = index::index_single_note(self.db, self.vault_root, &clean, None) {
            let mut rollback_errs = Vec::new();
            if let Err(e) = std::fs::remove_file(&abs) {
                rollback_errs.push(format!("remove_file: {e}"));
            }
            return Err(KnowledgeError::Database(format_rollback_error(
                &err,
                &rollback_errs,
            )));
        }
        if let Err(err) = index::flush_deferred_links(self.db) {
            let mut rollback_errs = Vec::new();
            if let Err(e) = index::delete_note(self.db, self.vault_root, &clean) {
                rollback_errs.push(format!("index::delete_note: {e}"));
            }
            if let Err(e) = std::fs::remove_file(&abs) {
                rollback_errs.push(format!("remove_file: {e}"));
            }
            return Err(KnowledgeError::Database(format_rollback_error(
                &err,
                &rollback_errs,
            )));
        }
        let doc_id = index::get_note_meta(self.db, &clean)
            .ok()
            .flatten()
            .map(|m| m.id);
        let entity_id = doc_id.as_deref().unwrap_or(&clean);
        if let Err(err) = crate::knowledge_sync::append_change(
            self.db,
            principal,
            crate::knowledge_sync::AppendChangeInput {
                entity_type: "note",
                entity_id,
                operation: "create",
                rel_path: Some(&clean),
                project_id: None,
                prev_rev: None,
                new_rev: Some(&sha256),
                source_ref: None,
                summary: Some(&format!("Created note {clean}")),
            },
        ) {
            // Roll back both SQLite index entry and newly created file so no ghost note exists without a change event.
            let mut rollback_errs = Vec::new();
            if let Err(e) = index::delete_note(self.db, self.vault_root, &clean) {
                rollback_errs.push(format!("index::delete_note: {e}"));
            }
            if abs.exists() {
                if let Err(e) = std::fs::remove_file(&abs) {
                    rollback_errs.push(format!("remove_file: {e}"));
                }
            }
            if !rollback_errs.is_empty() {
                log::error!(
                    "[knowledge_api] create_note rollback failed for \"{clean}\": {}",
                    rollback_errs.join("; ")
                );
            }
            return Err(KnowledgeError::Database(format_rollback_error(
                &err,
                &rollback_errs,
            )));
        }
        self.audit(
            principal,
            "create_note",
            Some(&clean),
            "allow",
            "ok",
            Some(&format!("sha256={sha256}")),
        );
        Ok(WriteNoteResult {
            rel_path: clean,
            doc_id,
            sha256,
            size_bytes: content.len() as u64,
        })
    }

    pub fn update_note(
        &mut self,
        principal: &AgentPrincipal,
        rel_path: &str,
        content: &str,
        expected_sha256: Option<&str>,
    ) -> Result<WriteNoteResult, KnowledgeError> {
        let clean = self.authorize_write(principal, "update_note", rel_path)?;
        let abs =
            validate_rel_path(self.vault_root, &clean).map_err(KnowledgeError::InvalidPath)?;
        self.reject_if_symlink(&abs, &clean)?;
        if !abs.is_file() {
            return Err(KnowledgeError::NotFound(clean));
        }
        let current_sha = file_sha256(&abs).map_err(KnowledgeError::Io)?;
        if let Some(exp) = expected_sha256 {
            if exp != current_sha {
                if let Err(err) = crate::knowledge_sync::record_conflict(
                    self.db,
                    principal,
                    crate::knowledge_sync::RecordConflictInput {
                        entity_type: "note",
                        entity_id: &clean,
                        rel_path: Some(&clean),
                        project_id: None,
                        expected_rev: exp,
                        actual_rev: &current_sha,
                        category: "stale_note_revision",
                        detail: Some("note content SHA-256 mismatch on update"),
                    },
                ) {
                    self.audit(
                        principal,
                        "update_note",
                        Some(&clean),
                        "deny",
                        "conflict_record_failed",
                        Some(&err),
                    );
                    return Err(KnowledgeError::Database(format!(
                        "conflict detected on \"{clean}\" (expected {exp}, actual {current_sha}) and failed to persist conflict record: {err}"
                    )));
                }
                self.audit(
                    principal,
                    "update_note",
                    Some(&clean),
                    "deny",
                    "conflict",
                    Some(&format!("expected={exp} actual={current_sha}")),
                );
                return Err(KnowledgeError::Conflict {
                    rel_path: clean,
                    expected_sha256: exp.to_string(),
                    actual_sha256: current_sha,
                });
            }
        }
        let prev_bytes = std::fs::read(&abs).map_err(|e| KnowledgeError::Io(e.to_string()))?;
        trash::save_trash_copy(self.vault_root, &clean, &abs).map_err(KnowledgeError::Io)?;
        atomic_write_bytes(&abs, content.as_bytes()).map_err(KnowledgeError::Io)?;
        let new_sha = workspace_core::sha256_bytes(content.as_bytes());
        if let Err(err) = index::index_single_note(self.db, self.vault_root, &clean, None) {
            let mut rollback_errs = Vec::new();
            if let Err(e) = atomic_write_bytes(&abs, &prev_bytes) {
                rollback_errs.push(format!("restore_file: {e}"));
            }
            if !rollback_errs.is_empty() {
                log::error!(
                    "[knowledge_api] update_note rollback failed for \"{clean}\": {}",
                    rollback_errs.join("; ")
                );
            }
            return Err(KnowledgeError::Database(format_rollback_error(
                &err,
                &rollback_errs,
            )));
        }
        if let Err(err) = index::flush_deferred_links(self.db) {
            let mut rollback_errs = Vec::new();
            if let Err(e) = atomic_write_bytes(&abs, &prev_bytes) {
                rollback_errs.push(format!("restore_file: {e}"));
            }
            if let Err(e) = index::index_single_note(self.db, self.vault_root, &clean, None) {
                rollback_errs.push(format!("index::index_single_note: {e}"));
            }
            if !rollback_errs.is_empty() {
                log::error!(
                    "[knowledge_api] update_note rollback failed for \"{clean}\": {}",
                    rollback_errs.join("; ")
                );
            }
            return Err(KnowledgeError::Database(format_rollback_error(
                &err,
                &rollback_errs,
            )));
        }
        let doc_id = index::get_note_meta(self.db, &clean)
            .ok()
            .flatten()
            .map(|m| m.id);
        let entity_id = doc_id.as_deref().unwrap_or(&clean);
        if let Err(err) = crate::knowledge_sync::append_change(
            self.db,
            principal,
            crate::knowledge_sync::AppendChangeInput {
                entity_type: "note",
                entity_id,
                operation: "update",
                rel_path: Some(&clean),
                project_id: None,
                prev_rev: Some(&current_sha),
                new_rev: Some(&new_sha),
                source_ref: None,
                summary: Some(&format!("Updated note {clean}")),
            },
        ) {
            // Restore original file bytes and re-index previous content on ledger failure.
            let mut rollback_errs = Vec::new();
            if let Err(e) = atomic_write_bytes(&abs, &prev_bytes) {
                rollback_errs.push(format!("restore_file: {e}"));
            }
            if let Err(e) = index::index_single_note(self.db, self.vault_root, &clean, None) {
                rollback_errs.push(format!("index::index_single_note: {e}"));
            }
            if !rollback_errs.is_empty() {
                log::error!(
                    "[knowledge_api] update_note rollback failed for \"{clean}\": {}",
                    rollback_errs.join("; ")
                );
            }
            return Err(KnowledgeError::Database(format_rollback_error(
                &err,
                &rollback_errs,
            )));
        }
        self.audit(
            principal,
            "update_note",
            Some(&clean),
            "allow",
            "ok",
            Some(&format!("sha256={new_sha}")),
        );
        Ok(WriteNoteResult {
            rel_path: clean,
            doc_id,
            sha256: new_sha,
            size_bytes: content.len() as u64,
        })
    }

    pub fn append_note(
        &mut self,
        principal: &AgentPrincipal,
        rel_path: &str,
        text: &str,
        expected_sha256: Option<&str>,
    ) -> Result<WriteNoteResult, KnowledgeError> {
        let existing = self.read_note(principal, rel_path)?;
        let sep = if existing.content.is_empty() || existing.content.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let combined = format!("{}{sep}{text}", existing.content);
        let exp = expected_sha256.unwrap_or(&existing.sha256);
        self.update_note(principal, rel_path, &combined, Some(exp))
    }

    pub fn create_folder(
        &mut self,
        principal: &AgentPrincipal,
        rel_folder: &str,
    ) -> Result<String, KnowledgeError> {
        let valid = validate_rel_folder(rel_folder).map_err(KnowledgeError::InvalidPath)?;
        let clean = self.authorize_write(principal, "create_folder", &valid)?;
        let abs =
            validate_rel_path(self.vault_root, &clean).map_err(KnowledgeError::InvalidPath)?;
        let existed = abs.is_dir();
        std::fs::create_dir_all(&abs).map_err(|e| KnowledgeError::Io(e.to_string()))?;
        index::upsert_folder_chain(self.db, &clean).map_err(KnowledgeError::Database)?;
        if !existed {
            crate::knowledge_sync::append_change(
                self.db,
                principal,
                crate::knowledge_sync::AppendChangeInput {
                    entity_type: "folder",
                    entity_id: &clean,
                    operation: "create",
                    rel_path: Some(&clean),
                    project_id: None,
                    prev_rev: None,
                    new_rev: None,
                    source_ref: None,
                    summary: Some(&format!("Created folder {clean}")),
                },
            )
            .map_err(KnowledgeError::Database)?;
        }
        self.audit(
            principal,
            "create_folder",
            Some(&clean),
            "allow",
            "ok",
            None,
        );
        Ok(clean)
    }

    pub fn move_note(
        &mut self,
        principal: &AgentPrincipal,
        from_rel: &str,
        to_rel: &str,
    ) -> Result<WriteNoteResult, KnowledgeError> {
        let from_clean = self.authorize_write(principal, "move_note", from_rel)?;
        let to_clean = self.authorize_write(principal, "move_note", to_rel)?;
        let from_abs =
            validate_rel_path(self.vault_root, &from_clean).map_err(KnowledgeError::InvalidPath)?;
        let to_abs =
            validate_rel_path(self.vault_root, &to_clean).map_err(KnowledgeError::InvalidPath)?;
        self.reject_if_symlink(&from_abs, &from_clean)?;
        self.reject_if_symlink(&to_abs, &to_clean)?;
        if !from_abs.is_file() {
            return Err(KnowledgeError::NotFound(from_clean));
        }
        if to_abs.exists() {
            return Err(KnowledgeError::AlreadyExists(to_clean));
        }
        if let Some((parent, _)) = to_clean.rsplit_once('/') {
            index::upsert_folder_chain(self.db, parent).map_err(KnowledgeError::Database)?;
        }
        index::rename_note(self.db, self.vault_root, &from_clean, &to_clean)
            .map_err(KnowledgeError::Database)?;
        index::flush_deferred_links(self.db).map_err(KnowledgeError::Database)?;
        let sha256 = file_sha256(&to_abs).map_err(KnowledgeError::Io)?;
        let size_bytes = std::fs::metadata(&to_abs).map(|m| m.len()).unwrap_or(0);
        let doc_id = index::get_note_meta(self.db, &to_clean)
            .ok()
            .flatten()
            .map(|m| m.id);
        let entity_id = doc_id.as_deref().unwrap_or(&to_clean);
        crate::knowledge_sync::append_change(
            self.db,
            principal,
            crate::knowledge_sync::AppendChangeInput {
                entity_type: "note",
                entity_id,
                operation: "move",
                rel_path: Some(&to_clean),
                project_id: None,
                prev_rev: None,
                new_rev: Some(&sha256),
                source_ref: Some(&from_clean),
                summary: Some(&format!("Moved note {from_clean} -> {to_clean}")),
            },
        )
        .map_err(KnowledgeError::Database)?;
        self.audit(
            principal,
            "move_note",
            Some(&to_clean),
            "allow",
            "ok",
            Some(&format!("from={from_clean}")),
        );
        Ok(WriteNoteResult {
            rel_path: to_clean,
            doc_id,
            sha256,
            size_bytes,
        })
    }

    pub fn rename_note(
        &mut self,
        principal: &AgentPrincipal,
        from_rel: &str,
        to_rel: &str,
    ) -> Result<WriteNoteResult, KnowledgeError> {
        self.move_note(principal, from_rel, to_rel)
    }

    pub fn delete_note(
        &mut self,
        principal: &AgentPrincipal,
        rel_path: &str,
        approved: bool,
    ) -> Result<(), KnowledgeError> {
        let clean = self.authorize_write(principal, "delete_note", rel_path)?;
        if !approved {
            self.audit(
                principal,
                "delete_note",
                Some(&clean),
                "deny",
                "approval_required",
                None,
            );
            return Err(KnowledgeError::ApprovalRequired(format!(
                "deleting \"{clean}\" requires explicit user approval"
            )));
        }
        let abs =
            validate_rel_path(self.vault_root, &clean).map_err(KnowledgeError::InvalidPath)?;
        self.reject_if_symlink(&abs, &clean)?;
        if !abs.is_file() {
            return Err(KnowledgeError::NotFound(clean));
        }
        trash::save_trash_copy(self.vault_root, &clean, &abs).map_err(KnowledgeError::Io)?;
        index::delete_note(self.db, self.vault_root, &clean).map_err(KnowledgeError::Database)?;
        crate::knowledge_sync::append_change(
            self.db,
            principal,
            crate::knowledge_sync::AppendChangeInput {
                entity_type: "note",
                entity_id: &clean,
                operation: "delete",
                rel_path: Some(&clean),
                project_id: None,
                prev_rev: None,
                new_rev: None,
                source_ref: None,
                summary: Some(&format!("Deleted note {clean} (tombstone)")),
            },
        )
        .map_err(KnowledgeError::Database)?;
        self.audit(principal, "delete_note", Some(&clean), "allow", "ok", None);
        Ok(())
    }

    pub fn get_note_metadata(
        &self,
        principal: &AgentPrincipal,
        rel_path: &str,
    ) -> Result<Option<NoteMeta>, KnowledgeError> {
        let clean = self.authorize_read(principal, "get_note_metadata", rel_path)?;
        index::get_note_meta(self.db, &clean).map_err(KnowledgeError::Database)
    }

    pub fn list_tags(&self, principal: &AgentPrincipal) -> Result<Vec<String>, KnowledgeError> {
        self.require_op(principal, "list_tags")?;
        index::list_tags(self.db).map_err(KnowledgeError::Database)
    }

    pub fn get_backlinks(
        &self,
        principal: &AgentPrincipal,
        rel_path: &str,
    ) -> Result<Vec<JsonValue>, KnowledgeError> {
        let clean = self.authorize_read(principal, "get_backlinks", rel_path)?;
        let Some(meta) = index::get_note_meta(self.db, &clean).map_err(KnowledgeError::Database)?
        else {
            return Ok(Vec::new());
        };
        index::get_backlinks(self.db, &meta.id).map_err(KnowledgeError::Database)
    }

    pub fn get_graph_context(
        &self,
        principal: &AgentPrincipal,
        rel_path: Option<&str>,
    ) -> Result<GraphContextResponse, KnowledgeError> {
        self.require_op(principal, "get_graph_context")?;
        if let Some(rp) = rel_path {
            let clean = self.authorize_read(principal, "get_graph_context", rp)?;
            let meta = index::get_note_meta(self.db, &clean).map_err(KnowledgeError::Database)?;
            let Some(m) = meta else {
                return Ok(GraphContextResponse {
                    root_note_id: None,
                    edges: Vec::new(),
                    backlinks: Vec::new(),
                });
            };
            let edges = index::graph_edges_for(self.db, std::slice::from_ref(&m.id))
                .map_err(KnowledgeError::Database)?;
            let backlinks =
                index::get_backlinks(self.db, &m.id).map_err(KnowledgeError::Database)?;
            Ok(GraphContextResponse {
                root_note_id: Some(m.id),
                edges,
                backlinks,
            })
        } else {
            let edges = index::graph_edges(self.db).map_err(KnowledgeError::Database)?;
            Ok(GraphContextResponse {
                root_note_id: None,
                edges,
                backlinks: Vec::new(),
            })
        }
    }

    pub fn get_audit_history(
        &self,
        principal: &AgentPrincipal,
        limit: usize,
    ) -> Result<Vec<AuditLogEntry>, KnowledgeError> {
        self.require_op(principal, "get_audit_history")?;
        let entries =
            workspace_core::list_audit_log(self.db, limit).map_err(KnowledgeError::Database)?;
        let read_scope = principal.effective_read_folders();
        if read_scope.is_empty() {
            return Ok(entries);
        }
        Ok(entries
            .into_iter()
            .filter(|e| match e.target_path.as_deref() {
                Some(t) => check_read_permission(principal.permission_mode, read_scope, t).is_ok(),
                None => e.actor == principal.actor_label(),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn scoped_writer(folders: Vec<&str>) -> AgentPrincipal {
        let list: Vec<String> = folders.into_iter().map(str::to_string).collect();
        AgentPrincipal::with_independent_scopes(
            "test-agent",
            "Test Agent",
            "mcp-stdio",
            "sess-42",
            list.clone(),
            list,
        )
    }

    #[test]
    fn knowledge_api_enforces_permissions_concurrency_identity_and_audit() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let mut api = KnowledgeService::new(&mut db, tmp.path());

        let ro = AgentPrincipal::read_only("reader", "Reader", "mcp-stdio", "s1", vec![]);
        let caps = api.get_capabilities(&ro).unwrap();
        assert!(!caps.model_execution);
        assert!(caps.supports_optimistic_concurrency);

        // Read-only cannot create notes.
        assert!(matches!(
            api.create_note(&ro, "Notes/a.md", "nope"),
            Err(KnowledgeError::PermissionDenied(_))
        ));

        // Scoped writer can create, read, update with matching SHA, and gets Conflict on stale SHA.
        let writer = scoped_writer(vec!["Notes"]);
        let created = api
            .create_note(&writer, "Notes/a.md", "# Alpha\n\n[[Notes/b]]")
            .unwrap();
        assert!(created.doc_id.is_some());

        // Cannot write outside Notes/.
        assert!(matches!(
            api.create_note(&writer, "Private/secret.md", "nope"),
            Err(KnowledgeError::PermissionDenied(_))
        ));

        // Stale SHA rejected with Conflict.
        assert!(matches!(
            api.update_note(&writer, "Notes/a.md", "overwrite", Some("deadbeef")),
            Err(KnowledgeError::Conflict { .. })
        ));

        // Matching SHA succeeds and appends cleanly.
        let updated = api
            .append_note(&writer, "Notes/a.md", "Second line", Some(&created.sha256))
            .unwrap();
        assert_ne!(updated.sha256, created.sha256);

        // Move preserves doc_id.
        let moved = api
            .move_note(&writer, "Notes/a.md", "Notes/alpha.md")
            .unwrap();
        assert_eq!(moved.doc_id, created.doc_id);

        // Destructive delete requires explicit approval.
        assert!(matches!(
            api.delete_note(&writer, "Notes/alpha.md", false),
            Err(KnowledgeError::ApprovalRequired(_))
        ));
        assert!(api.delete_note(&writer, "Notes/alpha.md", true).is_ok());

        // Audit records carry actor + session attribution.
        let logs = api.get_audit_history(&ro, 50).unwrap();
        assert!(logs.iter().any(|l| l.actor == "mcp-stdio:test-agent"
            && l.detail.as_deref().unwrap_or("").contains("sess-42")));
        assert!(logs.iter().any(|l| l.decision == "deny"));

        // Independent read/write scopes: reading Daily never implies writing Daily.
        let mixed = AgentPrincipal::with_independent_scopes(
            "mixed",
            "Mixed Agent",
            "mcp-stdio",
            "s-mix",
            vec!["Daily".into(), "Projects".into()],
            vec!["Projects".into()],
        );
        assert!(api.create_note(&mixed, "Projects/ok.md", "# Ok").is_ok());
        assert!(matches!(
            api.create_note(&mixed, "Daily/no.md", "# No"),
            Err(KnowledgeError::PermissionDenied(_))
        ));
    }

    #[test]
    fn knowledge_api_rejects_traversal_and_protected_paths() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let mut api = KnowledgeService::new(&mut db, tmp.path());
        let desktop = AgentPrincipal::desktop("d1");

        assert!(api.read_note(&desktop, "../etc/passwd").is_err());
        assert!(api.read_note(&desktop, ".context/config.json").is_err());
        assert!(api.create_note(&desktop, "attachments/x.md", "no").is_err());
    }

    #[test]
    fn ledger_and_conflict_persistence_failures_roll_back_and_propagate() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let desktop = AgentPrincipal::desktop("d1");
        crate::knowledge_sync::ensure_sync_tables(&db).unwrap();

        // Inject ledger failure via SQLite trigger.
        db.conn()
            .execute_batch(
                "CREATE TRIGGER fail_change_insert BEFORE INSERT ON knowledge_change_log
                 BEGIN SELECT RAISE(ABORT, 'injected ledger failure'); END;",
            )
            .unwrap();

        // create_note MUST fail, remove the created file, and leave no index row.
        {
            let mut api = KnowledgeService::new(&mut db, tmp.path());
            let err = api.create_note(&desktop, "Projects/ghost.md", "# Ghost");
            assert!(matches!(err, Err(KnowledgeError::Database(_))));
        }
        assert!(!tmp.path().join("Projects/ghost.md").exists());
        assert!(index::get_note_meta(&db, "Projects/ghost.md")
            .unwrap()
            .is_none());

        // Drop trigger, create real note, then re-inject ledger failure for update_note.
        db.conn()
            .execute_batch("DROP TRIGGER fail_change_insert;")
            .unwrap();
        let created = {
            let mut api = KnowledgeService::new(&mut db, tmp.path());
            api.create_note(&desktop, "Projects/real.md", "# Original")
                .unwrap()
        };
        db.conn()
            .execute_batch(
                "CREATE TRIGGER fail_change_insert BEFORE INSERT ON knowledge_change_log
                 BEGIN SELECT RAISE(ABORT, 'injected ledger failure'); END;",
            )
            .unwrap();

        // update_note MUST fail AND restore the original file bytes.
        {
            let mut api = KnowledgeService::new(&mut db, tmp.path());
            let err = api.update_note(
                &desktop,
                "Projects/real.md",
                "# Corrupted",
                Some(&created.sha256),
            );
            assert!(matches!(err, Err(KnowledgeError::Database(_))));
        }
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("Projects/real.md")).unwrap(),
            "# Original"
        );

        // Inject conflict persistence failure on stale update_note -> error MUST explicitly propagate.
        db.conn()
            .execute_batch(
                "CREATE TRIGGER fail_conflict_insert BEFORE INSERT ON knowledge_sync_conflicts
                 BEGIN SELECT RAISE(ABORT, 'injected conflict failure'); END;",
            )
            .unwrap();
        let mut api = KnowledgeService::new(&mut db, tmp.path());
        let err = api.update_note(&desktop, "Projects/real.md", "# Stale", Some("bad_sha"));
        match err {
            Err(KnowledgeError::Database(msg)) => {
                assert!(
                    msg.contains("failed to persist conflict record"),
                    "unexpected msg: {msg}"
                );
            }
            other => {
                panic!("expected Database error for conflict persistence failure, got {other:?}")
            }
        }
    }

    #[test]
    fn rollback_failure_is_reported_and_startup_reconciliation_repairs_divergence() {
        let tmp = TempDir::new().unwrap();
        let mut db = Database::open_vault(tmp.path()).unwrap();
        let desktop = AgentPrincipal::desktop("s-610e");

        // Create a real baseline note.
        let created = {
            let mut api = KnowledgeService::new(&mut db, tmp.path());
            api.create_note(&desktop, "Projects/base.md", "# Baseline")
                .unwrap()
        };

        // 1) Inject ledger insert failure AND secondary index::delete_note failure during create_note rollback.
        db.conn()
            .execute_batch(
                "CREATE TRIGGER fail_change_insert BEFORE INSERT ON knowledge_change_log
                 BEGIN SELECT RAISE(ABORT, 'injected ledger failure'); END;
                 CREATE TRIGGER fail_note_delete BEFORE DELETE ON notes
                 BEGIN SELECT RAISE(ABORT, 'injected rollback delete failure'); END;",
            )
            .unwrap();
        {
            let mut api = KnowledgeService::new(&mut db, tmp.path());
            let err = api.create_note(&desktop, "Projects/ghost.md", "# Ghost");
            match err {
                Err(KnowledgeError::Database(msg)) => {
                    assert!(
                        msg.contains("injected ledger failure") && msg.contains("rollback failed"),
                        "secondary rollback failure must be explicitly reported, got: {msg}"
                    );
                }
                other => panic!("expected Database error with rollback failure, got {other:?}"),
            }
        }
        // The file was removed on rollback, while the SQLite row survived because DELETE was aborted.
        assert!(!tmp.path().join("Projects/ghost.md").exists());
        assert!(index::get_note_meta(&db, "Projects/ghost.md")
            .unwrap()
            .is_some());

        // 2) Inject ledger failure AND secondary index::index_single_note failure during update_note rollback.
        // We drop fail_note_delete and add a trigger that aborts only when restoring the original SHA.
        db.conn()
            .execute_batch("DROP TRIGGER fail_note_delete;")
            .unwrap();
        let orig_sha = created.sha256.clone();
        db.conn()
            .execute_batch(&format!(
                "CREATE TRIGGER fail_note_restore BEFORE UPDATE ON notes
                 WHEN NEW.path = 'Projects/base.md' AND NEW.sha256 = '{orig_sha}'
                 BEGIN SELECT RAISE(ABORT, 'injected rollback reindex failure'); END;"
            ))
            .unwrap();
        {
            let mut api = KnowledgeService::new(&mut db, tmp.path());
            let err = api.update_note(
                &desktop,
                "Projects/base.md",
                "# Attempted Update",
                Some(&orig_sha),
            );
            match err {
                Err(KnowledgeError::Database(msg)) => {
                    assert!(
                        msg.contains("injected ledger failure")
                            && msg.contains("rollback failed")
                            && msg.contains("index::index_single_note"),
                        "update_note rollback failure must be explicitly reported, got: {msg}"
                    );
                }
                other => {
                    panic!("expected Database error with update rollback failure, got {other:?}")
                }
            }
        }
        // On disk the original bytes were restored, while SQLite still holds the attempted update SHA.
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("Projects/base.md")).unwrap(),
            "# Baseline"
        );
        let diverged = index::get_note_meta(&db, "Projects/base.md")
            .unwrap()
            .unwrap();
        assert_ne!(diverged.sha256.as_deref(), Some(orig_sha.as_str()));

        // Drop injected triggers and run startup reconciliation (index_vault).
        db.conn()
            .execute_batch("DROP TRIGGER fail_note_restore; DROP TRIGGER fail_change_insert;")
            .unwrap();
        drop(db);
        let mut reopened = Database::open_vault(tmp.path()).unwrap();
        index::index_vault(&mut reopened, tmp.path()).unwrap();
        assert!(
            index::get_note_meta(&reopened, "Projects/ghost.md")
                .unwrap()
                .is_none(),
            "startup reconciliation must prune ghost index entry whose file is missing"
        );
        let repaired = index::get_note_meta(&reopened, "Projects/base.md")
            .unwrap()
            .unwrap();
        assert_eq!(
            repaired.sha256.as_deref(),
            Some(orig_sha.as_str()),
            "startup reconciliation must restore index SHA to match on-disk bytes"
        );
    }
}
