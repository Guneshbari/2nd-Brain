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
- **Safety & fidelity (updated Stage 6.3.1):**
  - All 8 commands enforce `check_epoch(&guard, expected_epoch)?` and require an open vault. The mutex is released before blocking filesystem I/O (matching Stage 1–5 `commands.rs` conventions), so an in-flight call may finish against the previously open vault if a switch races with it.
  - Verbatim persistence (no rewriting/normalizing) for `config.json`, `types.json`, and `.benaiosignore`.
  - Rejects symlinked `.context/` directories, symlinked target files, and non-plain files (e.g., directories). `open_plain_file_read` uses Linux `O_NOFOLLOW` verified against `libc-0.2.192` (`x86_64`: `0x20000` / `0o400_000`; `aarch64`: `0x8000` / `0o100_000`), restricts `ELOOP` (`40`) mapping strictly to `#[cfg(target_os = "linux")]`, and checks `file.metadata().is_file()` on the opened descriptor. Other Linux architectures and non-Linux Unix targets currently rely on `symlink_metadata()` without explicit `O_NOFOLLOW`.
  - `read_rules_file` bounds the actual read via `File::take(RULES_FILE_MAX_BYTES + 1)` and validates UTF-8.
  - Writes use `create_new(true)` sibling temp files + `sync_all()` + `rename()` with temp cleanup on failure. Atomic replacement via `std::fs::rename` is established for **Unix** only (cross-platform Windows replace semantics are not verified).

*(Total registered IPC handlers: **107** — **107** implemented, **0** stubs.)*

## 2. Preserved Limitations & Qualifications
- **Residual TOCTOU:** Without a descriptor-relative `openat`/`renameat` crate, a residual TOCTOU window remains between `.context/` validation, temp-file creation, and final `rename()` under concurrent external filesystem modification.
- **Epoch lock scope:** `check_epoch` runs before releasing the `AppState` mutex; an already-authorized call can finish against the previous vault path during a concurrent vault switch.
- **Backend `.benaiosignore` cap:** `64 * 1024` bytes is verified in the frontend validator (`tve`); its exact match to the Rust backend limit remains **Strong inference / Partial**.
- **Line-count limit (`GB = 500`):** Enforced in the frontend validator `KB()`, not duplicated in Rust storage read/write.
- **Stage 6.2 qualification recorded:** `OsKeyringStore` enforces logical namespace separation via reserved prefixes (`benaios.keys:`, `vk:`) rather than two physically separate OS keyring namespaces.
- All Stage 1.1.1–6.2 limitations remain preserved in `RECONSTRUCTION-TRACEABILITY.md`.
