# 2nd Brain — Namespace Migration & Backward Compatibility

This document describes how **2nd Brain** handles application identity, credential storage, and vault metadata namespaces while preserving existing user data.

## 1. Application Identity

| Setting | Value |
|---|---|
| Product Name | `2nd Brain` |
| Application Identifier | `com.secondbrain.desktop` |
| Deep-Link Scheme | `secondbrain://` |
| Package / Crate Name | `second-brain-desktop` (`[lib] name = "desktop_lib"`) |

## 2. OS Keyring & Vault Secrets (`src-tauri/src/keychain.rs`)

- **Primary keyring service:** `com.secondbrain.desktop`
- **Legacy fallback service:** `com.benaios.context`
- **Migration behavior (idempotent, non-destructive):**
  - Reads check `com.secondbrain.desktop` first.
  - If no entry exists under the new service, `OsKeyringStore::get` falls back to `com.benaios.context`.
  - When a legacy credential is found, it is copied to `com.secondbrain.desktop` and verified without deleting the legacy entry.
  - Secret values are never logged in errors or diagnostics.
- **Vault secret key prefixes:**
  - New: `secondbrain.keys:`
  - Legacy compatibility: `benaios.keys:` and `vk:`

## 3. Vault Storage & Ignore Rules

- Vault SQLite index remains at `<vault_root>/.context/index.sqlite` (no breaking move or schema change).
- Existing `.benaiosignore` files remain supported (fail-closed, `O_NOFOLLOW` on Linux `x86_64`/`aarch64`).
- Existing managed skill markers (`.benaios-managed.json`, `.benaios-staging-`, `.benaios-old-`) remain retained so previously installed managed skills continue to be recognized safely.

## 4. Legacy Cloud Endpoint Removal

- The hardcoded default cloud URL previously present in `state.rs` and `appStore.tsx` has been removed (`None` / `""`).
- 2nd Brain operates local-first by default; remote sync endpoints must be explicitly configured by the user.

## 5. Rollback & Data Safety

- No user notes, attachments, SQLite databases, or legacy keychain entries are deleted during migration.
- Re-running against an already-migrated installation is a no-op for the keyring and vault files.
