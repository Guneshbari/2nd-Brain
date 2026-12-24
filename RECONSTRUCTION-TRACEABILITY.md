# Reconstruction Traceability Matrix

**Target:** Agent Brain `0.1.127` (`desktop` `SHA-256: f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`)  
**Status:** Stage 1.1 (Compatibility Audit & Corrections) Complete — 71 registered IPC handlers (64 implemented, 7 explicit stubs).

| Reconstructed Module | Original Subsystem | Ghidra Address(es) | REA Evidence ID(s) | Confidence | Notes / Differences |
|---|---|---|---|---|---|
| `src-tauri/src/lib.rs`, `state.rs` | `src/lib.rs`, `src/state.rs` | `0x26346d0` (dispatcher) | `ev_55dde8d5...`, `ev_0a9c7ac2...` | **Verified** | Tauri `2.12.7` + `AppState` + 7 plugins; D-Bus single-instance panic noted in `ev_0efc4df0...`. |
| `src-tauri/src/commands.rs` | `src/commands.rs` | `0x26346d0` (167 callees) | `ev_0a9c7ac2...`, `ev_a10dcb22...` | **Verified** | 127 `ue()` IPC commands mapped from JS bundle. |
| `src-tauri/src/db.rs`, `index.rs`, `notefile.rs` | `src/index.rs`, `src/notefile.rs` | `0x26a12f0` (99 callees) | `ev_21607bea...`, `sqlite_ddl.txt` | **Verified** (DDL) / **Unknown** (exact `user_version` steps) | All 16 SQLite tables/FTS5/indexes recovered; clean v1 migration planned. |
| `src-tauri/src/extract.rs`, `extract_worker.rs` | `src/extract.rs`, `src/extract_worker.rs` | `0x27db10b` (xref) | `ghidra_decompiled_targets.json` | **Strong inference** | `zip`+`quick-xml`+`cfb` + `file_text` SHA-256 cache; no PDF crate in original. |
| `src-tauri/src/folder_safety.rs`, `trash.rs` | `src/folder_safety.rs`, `src/trash.rs` | `0x27c9670` (31 callers) | `ev_ae6bdbe2...`, `.rodata` | **Verified** | **Implemented (Stage 1).** Blocks `/`, `$HOME`, symlinked trash/recovery copies; 5 vault health check categories (`stale-index`, `broken-links`, `linked-paths`, `heavy-history`, `illegal-names`). |
| `src-tauri/src/watcher.rs`, `clipboard.rs` | `src/watcher.rs`, `src/clipboard.rs` | `.rodata` (`files-changed`, `files-indexed`, `vault-opened`, `index-ready`) | `index-DmslMJJJ.js`, `notify-8.2.2`, `arboard` | **Verified** | **Implemented & Corrected (Stage 1.1).** Emits structured `FileChange` (`path`, `kind`, `gone?`, `unchanged?`) + `rulesFile`, `files-indexed`, `vault-opened`, `index-ready`; `clipboard_clear_if` retains SHA-256 on OS clear failure. |
| `src-tauri/src/agent_runner.rs` | `src/agent_runner.rs` | `0x27ae6d0` (13 callees), `0x285575a` | `ev_9e4d804b...`, `ev_87be0aeb...` | **Verified** | Claude Code & Codex (`>= 0.160.1`) inline TOML sandbox. |
| `src-tauri/src/skills_sync.rs` | `src/skills_sync.rs` | `0x260eb21` (15 xrefs) | `ghidra_decompiled_targets.json` | **Strong inference** | `SKILL.md`, 25 MiB cap, `.benaios-managed.json` atomic swap. |
| `src-tauri/src/oauth.rs`, `keychain.rs` | `src/oauth.rs`, `src/keychain.rs` | `0x2616da0`, `0x21f6750`, `0x2418595`, `0x24fcb39` | `ev_e0ff7450...`, `ev_9f0a4c60...`, `ev_aab4743d...`, `ev_7e677b7a...` | **Verified** | `127.0.0.1:0` OAuth listener, `state` check, `keyring` + mock fallback. |
| `src/` (React/TS frontend) | Embedded `.rodata` PHF assets (389 files) | — | `ev_a10dcb22...` | **Verified** | Reconstructed cleanly in TS/React preserving original CSS/fonts/templates. |
