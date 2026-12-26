# Stage 5.4 — Cross-Subsystem Compatibility Audit & Acceptance Report

**Baseline:** `72921b88df531e480ce863b255422b3860fdf9b1` (Stage 5.3 / 5.3.1 accepted)  
**Target:** Agent Brain `0.1.127` (`com.benaios.context`)  
**Scope:** Documentation-only cross-subsystem audit closing Stage 5. No source code in accepted subsystems was modified.

## 1. Stage 5 Checkpoint Ledger
| Checkpoint | Commit | Scope | Status |
|---|---|---|---|
| **5.0** | `7f1c09f` | Evidence discovery & IPC contract audit | Accepted |
| **5.1 / 5.1.1** | `40b2725` → `99b0bee` | `agent_runner.rs` (Claude/Codex CLI, Codex `>= 0.160.1`, TOML sandbox, Unix `process_group` cancel, bounded pipe drain) | Accepted |
| **5.2 / 5.2.1** | `3c90acf` → `8116850` | `skills_sync.rs` discovery, validation, folder/ZIP/device reads, symlink root/intermediate rejection, bounded reads, frontmatter & scan error propagation | Accepted |
| **5.3 / 5.3.1** | `fca042f` → `72921b8` | `skills_install`, `skills_remove`, `skills_export_zip`, `.benaios-managed.json`, explicit commit point & rollback errors, target ancestry check, export replace/cleanup | Accepted |
| **5.4** | *(this commit)* | Cross-subsystem compatibility audit & Stage 6 handoff | Ready for review |

All **13** Stage 5 IPC commands are implemented and registered in `src-tauri/src/lib.rs`:
- Agent runtime (`3`): `detect_agents`, `run_agent`, `cancel_agent`
- Skills sync (`10`): `skills_targets`, `skills_scan`, `skills_scan_device`, `skills_read_folder`, `skills_read_zip`, `skills_list_device_skill_files`, `skills_read_device_skill_file`, `skills_install`, `skills_remove`, `skills_export_zip`

## 2. Repository-Wide IPC Reconciliation
- **Registered unique Tauri commands (`src-tauri/src/lib.rs`):** **93** (**90** implemented, **3** explicit stubs: `google_oauth_listen`, `google_oauth_await`, `google_oauth_return_to_app`).
- **Custom/binary `invoke()` wrappers (`src/api/ipc.ts`):** `read_binary_file`, `write_binary_file`, `write_tree_binary`, `load_yjs_state`, `append_yjs_update`, `save_yjs_snapshot`, `save_yjs_state_vectors`, `list_yjs_state_vectors` (all verified present and using `encodeG1Frame` / `decode*` binary codecs).
- **Deferred `ipc.ts` commands not yet registered in `lib.rs` (32):**
  - **Stage 6 candidate — Secrets, Keychain, OAuth & Vault Config/Sync (19):** `keychain_get`, `keychain_set`, `keychain_delete`, `vault_secret_get`, `vault_secret_set`, `vault_secret_delete`, `get_sync_rules`, `set_sync_rules`, `get_vault_config`, `set_vault_config`, `get_vault_types`, `set_vault_types`, `read_rules_file`, `write_rules_file`, `delete_vault`, `delete_departed_vault`, `reset_vault_local_copy`, `peek_vault_stamp`, `vault_stats` *(plus completing the 3 `google_oauth_*` stubs)*.
  - **Stage 7 candidate — Sync Batch, Cloud Attachments, Import/Export & Note-ID Repair (13):** `apply_bootstrap_batch`, `content_evidence`, `delete_files_batch`, `download_attachment`, `excluded_hashes`, `export_path`, `heal_note_id`, `import_paths`, `materialize_notes_batch`, `read_external_file`, `rebind_note_id`, `swap_note_ids`, `upload_attachment`.

## 3. Preserved Cross-Stage Limitations & Unknowns
No Stage 1.1.1–5.3.1 unknown has been silently upgraded to verified:
- **Stage 1.1.1:** 5 unresolved items preserved (see `STAGE-1.1-COMPATIBILITY-AUDIT.md`).
- **Stage 2.1:** CodeMirror custom decoration plugins & exact compaction debounce remain **Unknown** (`Editor.tsx` remains **Partial**).
- **Stage 3 / 3.2:** Legacy OLE stream parsing & backend `skipped_size` threshold **Unknown**; DOCX HTML rendering (`mammoth`) **Partial**; XLSX partial-relationship fallback caveat documented.
- **Stage 4.1:** WebGL shader visuals & remote WebView embedding **Partial**; `benaios-view://` streaming & template-only path scope **Unknown**; 64 KB widget state limit **Strong inference**.
- **Stage 5.1.1:** Claude flag values (`--permission-prompts`, `--setting-sources`, `--settings`), env allowlist/denylist, auth probe, and `stream-json` unwrap remain **Unknown / Partial**.
- **Stage 5.2.1 / 5.3.1:**
  1. **TOCTOU:** Symlink validation and subsequent filesystem operations are not atomic against concurrent external modifications.
  2. **`HOME` ancestry:** `ensure_safe_target_ancestry()` starts at `HOME`; ancestors of `HOME` itself are not checked.
  3. **Post-commit cleanup:** A failed recursive backup deletion can leave a partially deleted `.benaios-old-*` directory (error is now surfaced).
  4. **ZIP portability:** Atomic replacement via `std::fs::rename` is established for Unix, not all supported OSes.
  5. **Partial schemas:** `ScannedSkill`, `ParsedSkillPackage`, `SkillFileEntry`, and `ExportSkillFile` remain **Partial / Reconstructed**.
  6. **Device scan semantics:** Error propagation for inaccessible provider roots is a defensible fix, though exact original behaviour remains **Unknown**.

## 4. Non-Parity Statement
Acceptance of Stage 5 covers only the agent runtime and skills subsystems listed above. The remaining **32** unregistered `ipc.ts` commands and **3** `google_oauth_*` stubs are **not** yet reconstructed. Do not treat Stage 5 completion as full application parity with Agent Brain `0.1.127`.
