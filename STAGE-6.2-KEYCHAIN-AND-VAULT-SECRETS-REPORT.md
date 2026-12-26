# Stage 6.2 — Keychain & Vault Secrets Report

**Baseline:** `aa2f83e409fb3273ee7d2f3531b91a1a76511cf5` (Stage 6.1 & 6.1.1 accepted)  
**Scope:** `src-tauri/src/keychain.rs`, `keyring = "3.6.3"` in `src-tauri/Cargo.toml`, `KeychainState` in `src-tauri/src/lib.rs`, and the 6 `keychain_*` / `vault_secret_*` commands in `src-tauri/src/commands.rs`. OAuth and all previously accepted subsystems remain unchanged.

## 1. Recovered Binary & JS Evidence
- **Vault-secret key prefix rule (`.rodata` `0x1bb2790`):**
  `"vault secret key must start with benaios.keys: or vk:"`
  Confirmed in `index-DmslMJJJ.js`: `QJ=(t,e)=>\`benaios.keys:${t}|${e}\``, `TP=(t,e)=>\`vk:${t}:${e}\``, `Eye`, `hO`, `DB`.
- **Vault-secret value length error (`.rodata` `0x1bb2746`):**
  `"vault secret value has an invalid length"`
- **Keychain error prefixes (`src/keychain.rs` `.rodata`):**
  - `"keychain entry ({key}): {e}"` (`0xd9802`)
  - `"keychain get ({key}): {e}"` (`0xdcf3a`)
  - `"keychain set ({key}): {e}"` (`0xf09cd`)
  - `"keychain delete ({key}): {e}"` (`0xe9159`)
- **General keychain keys observed in `index-DmslMJJJ.js`:** `"session-v2:" + serverUrl`, `"remembered-password-v1"`.
- **No-OS-store warning string (`.rodata` `0x15297b`):** preserved in documentation.

## 2. Implementation Summary
- `KeychainStore` trait abstracts credential storage:
  - Production: `OsKeyringStore` backed by `keyring v3.6.3` (`KEYRING_SERVICE = "com.benaios.context"`).
  - Tests / headless CI: `InMemoryKeychainStore` with structurally separate maps for `SecretNamespace::Keychain` and `SecretNamespace::VaultSecret`.
- **Namespace isolation:** `vault_secret_*` requires `benaios.keys:` or `vk:` prefix; `keychain_*` rejects empty keys and those reserved vault-secret prefixes.
- **No secret logging:** Error strings include only the key and error description, never the secret value.
- **IPC commands registered (6):** `keychain_get`, `keychain_set`, `keychain_delete`, `vault_secret_get`, `vault_secret_set`, `vault_secret_delete`.

*(Total registered IPC handlers: **99** — **99** implemented, **0** stubs.)*

## 3. Preserved Partial / Unknown Details
- Exact original `keyring::Entry::new(service, user)` service string is not directly recovered; uses verified app identifier `"com.benaios.context"`.
- Exact original upper byte-length cap for `vault_secret_set` values is not recovered; currently rejects empty values only.
- All Stage 1.1.1–6.1.1 limitations remain preserved in `RECONSTRUCTION-TRACEABILITY.md`.
