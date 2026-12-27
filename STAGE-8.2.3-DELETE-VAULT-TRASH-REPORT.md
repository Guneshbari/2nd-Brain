# Stage 8.2.3 — `delete_vault` OS Trash Parity Report

**Repository:** `Guneshbari/2nd-Brain` (`main`)
**Baseline Commit:** `b094672005015e02d2c7ff715356b328a67a6aec` (Stage 8.2.2 accepted)
**Scope:** Tightly scoped implementation of `delete_vault` OS Trash behavior only. `delete_departed_vault`, `reset_vault_local_copy`, and `vault_stats` were **not** modified.

## Summary of Changes

- [`src-tauri/Cargo.toml`](src-tauri/Cargo.toml) & [`src-tauri/Cargo.lock`](src-tauri/Cargo.lock): added pinned `trash = "=5.2.6"` matching the recovered binary crate version.
- [`src-tauri/src/vault_lifecycle.rs`](src-tauri/src/vault_lifecycle.rs):
  - Added recovered constants:
    - `TRASH_MAX_ATTEMPTS = 3` (`src/commands.rs:675`, `0x26f4a8d`)
    - `TRASH_RETRY_BACKOFF = Duration::from_millis(300)` (`src/commands.rs:675`, `0x26f52c0`)
    - `TRASH_MOVE_ERROR = "Couldn't move the folder to the Trash. Close any Finder dialog and try again, or delete the folder yourself."` (108 bytes, `.rodata 0x151bf4`)
  - Implemented `move_vault_to_trash_with_retry()` (3 attempts, constant 300 ms `std::thread::sleep` backoff which handles `EINTR`, logs per-attempt and terminal failure, **no `remove_dir_all` fallback**).
  - Updated `delete_vault()` to validate with `ensure_safe_non_symlink_dir()` (preserving root, `$HOME`, ancestor-of-`$HOME`, non-directory `"selected path is not a folder"`, and symlink guards) and move via `trash::delete`.
  - Added `delete_vault_with_mover()` (`#[cfg(test)]`) so CI tests verify retry, final failure, and target preservation without relying on a desktop trash daemon.
  - Preserved `delete_departed_vault()`, `reset_vault_local_copy()`, and `vault_stats()` unchanged.
- [`src-tauri/src/commands.rs`](src-tauri/src/commands.rs):
  - Converted `delete_vault` command to `async` dispatching via `tokio::task::spawn_blocking` off the UI thread.
  - On `JoinError`, logs `"move to trash task failed: {e}"` (`src/commands.rs:755`) and returns `TRASH_MOVE_ERROR`.

## Audit Qualification Preserved

As documented in `STAGE-8.2.2-TARGETED-NATIVE-CLOSURE.md`, matching `3 × 300 ms` across `src/commands.rs:675` and `src/commands.rs:755` is high-confidence CFG evidence; the indirect `spawn_blocking` vtable pointer in `delete_vault` was not statically dereferenced.

## Local Verification

- `cargo fmt --check`: passed
- `cargo clippy --all-targets -- -D warnings`: passed
- `cargo test --lib vault_lifecycle`: **6 passed; 0 failed**
  - `trash_retry_constants_match_recovered_evidence`
  - `rejects_symlinked_vault_targets`
  - `reset_local_copy_preserves_user_notes_and_delete_vault_guards_root`
  - `peek_stamp_and_delete_departed_vault_enforce_org_match`
  - `vault_stats_returns_counts_from_sqlite_index`
  - `delete_vault_retries_three_times_and_preserves_target_on_failure`
- `cargo test --test e2e_workflow`: **1 passed; 0 failed**

## Out of Scope / Still On Hold

- `vault_stats`: on hold pending `activity.weeks[]`/`days[]` element keys and SQL definitions for `brokenLinks`, `orphanDocs`, `orphanBytes`, `otherFiles`.
- `delete_departed_vault`: unchanged (`remove_vault_dir_unverified()` isolated) pending unsynced-item predicate and return-value semantics.
- `reset_vault_local_copy`: unchanged (`remove_context_dir_unverified()` isolated) pending exact `.context/` deletion scope.
