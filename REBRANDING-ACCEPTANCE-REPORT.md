# 2nd Brain — Rebranding & Repository Cleanup Acceptance Report

**Repository:** `https://github.com/Guneshbari/2nd-Brain` (`main`)
**Baseline Commit:** `27d00424914262ff530ad504e9cc977ff3dee7e2`
**Product Identity:** `2nd Brain` / `com.secondbrain.desktop` / `secondbrain://`

## 1. Summary

The application and public repository have been rebranded as **2nd Brain**, obsolete reconstruction/stage reports have been removed from the current `main` tree (with Git history preserved untouched), professional product documentation has been added, and safe backward-compatible keyring migration has been implemented.

## 2. Visual Assets Created & Replaced

- **Added:**
  - `public/brand/2nd-brain-mark.svg` — original knowledge-graph square app icon mark
  - `public/brand/2nd-brain-logo.svg` — original wordmark + mark for README / docs
  - `public/favicon.svg` — frontend favicon
  - `src-tauri/icons/32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.ico` — rendered from `2nd-brain-mark.svg`
- **Removed:**
  - `public/benaios-icon.png`

## 3. Source Code, Config & Metadata Changes

- `package.json`: `"name": "second-brain-desktop"`
- `src-tauri/Cargo.toml` / `src-tauri/Cargo.lock`: `"name": "second-brain-desktop"`, updated description (`[lib] name = "desktop_lib"` preserved)
- `src-tauri/tauri.conf.json`: registered all 5 generated PNG/ICO icon assets
- `src-tauri/capabilities/default.json`: updated description to `"Default capabilities for 2nd Brain desktop shell"`
- `index.html`: favicon updated to `/favicon.svg`
- `src-tauri/src/lib.rs`, `clipboard.rs`, `folder_safety.rs`, `oauth.rs`, `agent_runner.rs`: updated user-facing strings, OAuth callback page, error messages, and env var (`SECOND_BRAIN_SCOPED_RUN`)
- `src-tauri/src/state.rs`, `src-tauri/src/commands.rs`, `src/state/appStore.tsx`, `src/__tests__/app.test.tsx`: removed hardcoded legacy default cloud server URL (`server_url` defaults to `None` / `""`)
- `src/components/VaultPicker.tsx`: updated logo to `/brand/2nd-brain-mark.svg`
- `src/App.tsx`: removed `(benaios-view://)` UI label
- `src/api/ipc.ts`, `src/api/yjsBinary.ts`, `src/components/Viewers.tsx`, `src/styles/shell.css`, `public/boot-guard.js`, `public/legacy-polyfills.js`: updated comments to **2nd Brain**

## 4. Safe Namespace Migration & Remaining Compatibility References

See [BRANDING-MIGRATION.md](BRANDING-MIGRATION.md) for full details.

- **Keyring (`src-tauri/src/keychain.rs`):** primary service `com.secondbrain.desktop` with safe, non-destructive dual-read migration from legacy `com.benaios.context`; accepts `secondbrain.keys:` alongside legacy `benaios.keys:` and `vk:`.
- **Vault ignore file (`src-tauri/src/sync_rules.rs`, `src-tauri/src/sync_batches.rs`):** `.benaiosignore` retained for existing-vault compatibility (fail-closed, `O_NOFOLLOW` on Linux `x86_64`/`aarch64`).
- **Managed skills markers (`src-tauri/src/skills_sync.rs`):** `.benaios-managed.json`, `.benaios-staging-`, `.benaios-old-` retained so existing managed skills remain safely owned/recoverable.
- **Dashboard template CSS (`public/dashboard-template-spacing.css`):** `meta[name="benaios-template"]` selector retained for vendored HTML templates.
- **Codex sandbox profile key (`src-tauri/src/agent_runner.rs`):** `permissions.benaios_dashboard.filesystem` retained inside sandbox profile string (no user-facing exposure).

## 5. Documentation Added & Obsolete Reports Removed

- **Added product docs:** `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md`, `BRANDING-MIGRATION.md`, `REBRANDING-BASELINE-AUDIT.md`, `REBRANDING-ACCEPTANCE-REPORT.md`, `.github/ISSUE_TEMPLATE/bug_report.md`, `.github/ISSUE_TEMPLATE/feature_request.md`.
- **Removed from current `main` tree (44 obsolete files; Git history untouched):** all `STAGE-*.md`, `PHASE-*.md`, `FINAL-*.md`, `COMPLETE-*.md`, `EXISTING-*.md`, `FRONTEND-RECONSTRUCTION-REPORT.md`, `IPC-CONTRACT-MATRIX.md`, `RECONSTRUCTION-TRACEABILITY.md`, and `TAURI-SHELL-RECONSTRUCTION-REPORT.md`.

## 6. GitHub Repository Metadata Updated

- **Description:** `"2nd Brain — local-first desktop knowledge-management and personal knowledge infrastructure built with Tauri 2, Rust, React, TypeScript, CodeMirror 6, Yjs, and SQLite FTS5."`
- **Topics:** `second-brain`, `knowledge-management`, `local-first`, `tauri`, `rust`, `react`, `markdown`, `sqlite-fts5`, `yjs`.

## 7. Automated Verification Results

- `cargo fmt --check`: **passed**
- `cargo clippy --all-targets -- -D warnings`: **passed**
- `cargo test`: **90/90** unit tests + **1/1** `e2e_workflow` passed
- `cargo build`: **passed**
- `npx tsc --noEmit`: **passed**
- `npm test -- --run`: **8/8 test files, 25/25 Vitest tests passed**
- `npm run build`: **passed**

## 8. Remaining Work / Notes

- No repository-level `LICENSE` file exists yet; add one after choosing the project license.
- macOS/Windows desktop builds and live visible-window QA remain unverified on Linux CI.
- `delete_departed_vault` unsynced-item retention and `reset_vault_local_copy` exact `.context/` scope remain documented as isolated legacy behaviors.
