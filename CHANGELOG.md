# Changelog

All notable changes to **2nd Brain** are documented in this file.

## [0.1.127] — 2026-12-27

### Added
- Original **2nd Brain** brand identity (`public/brand/2nd-brain-logo.svg`, `public/brand/2nd-brain-mark.svg`, `public/favicon.svg`) and multi-resolution Tauri icons (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.ico`, `icon.png`).
- Safe, non-destructive dual-read keyring service migration from legacy `com.benaios.context` to `com.secondbrain.desktop` and support for the `secondbrain.keys:` vault secret prefix alongside legacy `benaios.keys:` and `vk:`.
- Product documentation: `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md`, `BRANDING-MIGRATION.md`, and GitHub issue templates.
- Vault deletion via OS Trash (`trash =5.2.6`) with 3 attempts, 300 ms backoff, exact error reporting, and no permanent-deletion fallback.
- Recovered nested `vault_stats` JSON schema, SQL aggregations, and 12-week / 371-day activity buckets.

### Changed
- Renamed package metadata from `agent-brain-desktop` to `second-brain-desktop` (preserving `[lib] name = "desktop_lib"` and app identifier `com.secondbrain.desktop`).
- Updated user-facing strings, OAuth callback page, error messages, and capability descriptions to **2nd Brain**.
- Removed hardcoded legacy default cloud server URL (`server_url` defaults to `None`).
- Removed obsolete internal stage/reconstruction reports from the current `main` tree (Git history preserved).

### Removed
- Removed inherited `public/benaios-icon.png`.
