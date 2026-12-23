# Tauri Shell Reconstruction Report (Phase 3B)

**Project:** `/home/gnx/Projects/agent-brain-reconstructed/src-tauri/`  
**Target:** Agent Brain `0.1.127` (`com.benaios.context`)

## 1. Configuration & Capabilities
- **`src-tauri/tauri.conf.json`:**
  - `productName`: `"Agent Brain"`, `version`: `"0.1.127"`, `identifier`: `"com.benaios.context"`
  - `frontendDist`: `"../dist"`, `devUrl`: `"http://localhost:1420"`
  - Main window: `1280x840` (`minWidth: 800`, `minHeight: 600`)
  - CSP: `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' asset: http://asset.localhost https://asset.localhost data: blob: https:; connect-src 'self' ipc: http://ipc.localhost https: wss: http://localhost:* ws://localhost:* http://127.0.0.1:* ws://127.0.0.1:*; object-src 'none'; base-uri 'self'; form-action 'none'`
  - Deep-link scheme: `benaios`
- **`src-tauri/capabilities/default.json`:** Enables `core:default`, `dialog:default`, `fs:default`, `log:default`, `opener:default`, `deep-link:default` on `main`.

## 2. Entry Point, Plugins & State (`src-tauri/src/`)
- **`main.rs` & `lib.rs`:**
  - Registers `AppState` and plugins: `tauri-plugin-dialog`, `tauri-plugin-fs`, `tauri-plugin-log`, `tauri-plugin-opener`, `tauri-plugin-deep-link`, and `tauri-plugin-single-instance` (guarded on `DBUS_SESSION_BUS_ADDRESS` to prevent the unhandled D-Bus panic observed in `ev_0efc4df0...`).
  - Registers 29 core/stubbed IPC commands in `tauri::generate_handler![]` for Phase 3B (remaining backend commands deferred to Phase 3C per scope constraints).
- **`state.rs`:** `AppState(Mutex<InnerState>)` tracking `server_url` (default `https://benai-os-production.up.railway.app`), `vaults_root`, `last_vault`, `recent_vaults`, `current_vault`, `background_relaunch`, `launched_in_background`.
- **`commands.rs`:** Implements Phase 3B shell commands (`get_server_url`, `set_server_url`, `get_vaults_root`, `reset_vaults_root`, `list_vaults_root_dirs`, `vault_root_state`, `get_last_vault`, `clear_last_vault`, `get_recent_vaults`, `remove_recent_vault`, `launched_in_background`, `set_background_relaunch`, `detect_agents`) plus explicit `Phase 3C pending` stubs.
