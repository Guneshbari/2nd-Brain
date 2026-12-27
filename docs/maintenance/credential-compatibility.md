# Credential & Vault Namespace Compatibility

This document describes the legacy storage namespaces supported by **2nd Brain** to preserve access to existing credentials and vault data.

## OS Keyring Services

- **Current service:** `com.secondbrain.desktop`
- **Legacy fallback service:** `com.benaios.context`

### Dual-Read Migration Behavior

1. Lookups always check `com.secondbrain.desktop` first.
2. When both current and legacy entries exist, the current entry is used and the legacy entry is not read or overwritten.
3. If no entry exists under `com.secondbrain.desktop`, `OsKeyringStore::get` checks `com.benaios.context`.
4. If a legacy credential is found, it is written to `com.secondbrain.desktop` and verified without deleting the legacy entry.
5. Secret values are never logged in error messages or diagnostics.

## Vault Secret Key Prefixes

- **Current prefix:** `secondbrain.keys:`
- **Supported legacy prefixes:** `benaios.keys:` and `vk:`

All three prefixes remain isolated from the general keychain namespace and are rejected if passed to `keychain_*` commands.

## Vault Compatibility Files

- **Ignore rules:** Existing `.benaiosignore` files continue to be honored (fail-closed, `O_NOFOLLOW` on Linux `x86_64`/`aarch64`).
- **Managed skill markers:** `.benaios-managed.json`, `.benaios-staging-`, and `.benaios-old-` remain recognized so existing managed skill directories stay owned and recoverable.

## Retirement Criteria

Legacy fallback support may be retired in a future major release once:
- No supported installation still stores credentials solely under `com.benaios.context`.
- Vaults have migrated any remaining `.benaiosignore` or legacy skill-marker files.
- Users receive advance notice and an explicit migration check before removal.
