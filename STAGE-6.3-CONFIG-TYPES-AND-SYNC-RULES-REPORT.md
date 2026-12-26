# Stage 6.3 — Vault Config, Types & Sync Rules Report

**Baseline:** `0c96d85f62fd33a048480ccd7fb66b644e2e1af2` (Stage 6.2 accepted)  
**Scope:** `src-tauri/src/sync_rules.rs`, module/command registration in `src-tauri/src/lib.rs`, and 8 epoch-guarded IPC commands in `src-tauri/src/commands.rs`. OAuth, keychain, and all Stage 1–5 accepted subsystems remain untouched.

## 1. Recovered Evidence & Implemented Contracts
| Command | File Path | Return / Payload | Confidence |
|---|---|---|---|
| `get_vault_config` / `set_vault_config` | `.context/config.json` (`0x152856`) | Raw UTF-8 `Option<String>` / `content: String` | **Verified** (args, raw text) / **Strong inference** (path) |
| `get_vault_types` / `set_vault_types` | `.context/types.json` (`0x1528d0`) | Raw UTF-8 `Option<String>` / `content: String` | **Verified** (args, raw text) / **Strong inference** (path) |
| `get_sync_rules` / `set_sync_rules` | `.context/sync-rules.json` (`0x1bb03a8`) | JSON `Option<Value>` / `doc: Value` | **Verified** |
| `read_rules_file` / `write_rules_file` | `.benaiosignore` (`0x147385`, `0x1bb03c2`) | Raw UTF-8 `Option<String>` / `text: String` | **Verified** (args, path, errors) / **Strong inference** (backend 64 KiB cap from JS `tve`) |

- **Exact `.benaiosignore` errors preserved (`.rodata` `0x1bb03a8`–`0x1bb03c2`):**
  - `".benaiosignore is too long"`
  - `".benaiosignore is not a plain file"`
- **JS validator constant (`index-DmslMJJJ.js`):** `const tve = 64 * 1024, GB = 500`. `RULES_FILE_MAX_BYTES = 64 * 1024` is enforced on read and write.
- **Safety & fidelity:**
  - All 8 commands enforce `check_epoch(&guard, expected_epoch)?` and require an open vault.
  - Verbatim persistence (no rewriting/normalizing) for `config.json`, `types.json`, and `.benaiosignore`.
  - Rejects symlinked `.context/` directories, symlinked target files, and non-plain files (e.g., directories).
  - Atomic sibling temp-file + `sync_all()` + `rename()` writes with temp cleanup on failure.

*(Total registered IPC handlers: **107** — **107** implemented, **0** stubs.)*

## 2. Preserved Limitations & Qualifications
- **Backend `.benaiosignore` cap:** `64 * 1024` bytes is verified in the frontend validator (`tve`); its exact match to the Rust backend limit remains **Strong inference / Partial**.
- **Line-count limit (`GB = 500`):** Enforced in the frontend validator `KB()`, not duplicated in Rust storage read/write.
- **Stage 6.2 qualification recorded:** `OsKeyringStore` enforces logical namespace separation via reserved prefixes (`benaios.keys:`, `vk:`) rather than two physically separate OS keyring namespaces.
- All Stage 1.1.1–6.2 limitations remain preserved in `RECONSTRUCTION-TRACEABILITY.md`.
