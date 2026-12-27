# Changelog

All notable changes to **2nd Brain** are documented in this file.

## [0.1.127] — 2026-12-27

### Added
- Original **2nd Brain** visual identity (`public/brand/2nd-brain-logo.svg`, `public/brand/2nd-brain-mark.svg`, `public/favicon.svg`) and multi-resolution Tauri icons (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.ico`, `icon.png`).
- Safe, non-destructive dual-read credential compatibility for existing keyring entries and vault secret key prefixes (`secondbrain.keys:`, `benaios.keys:`, `vk:`).
- Product documentation: `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md`, `docs/maintenance/credential-compatibility.md`, and GitHub issue templates.
- Vault deletion via OS Trash (`trash =5.2.6`) with 3 attempts, 300 ms backoff, exact error reporting, and no permanent-deletion fallback.
- Vault statistics with nested JSON schema, SQL aggregations, and 12-week / 371-day activity buckets.

### Changed
- Package metadata set to `second-brain-desktop` (preserving `[lib] name = "desktop_lib"` and application identifier `com.secondbrain.desktop`).
- Updated user-facing strings, OAuth callback page, error messages, and capability descriptions for **2nd Brain**.
- Local-first default configuration (`server_url` defaults to `None`).
