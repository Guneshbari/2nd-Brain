# Stage 6.0 — Secrets, Keychain, OAuth, Vault Config & Lifecycle Evidence Audit

**Baseline:** `b601626c30d59dd6e82d1fa69fb82dc92f5d74f0` (Stage 5 accepted & closed)  
**Target:** Agent Brain `0.1.127` (`com.benaios.context`)  
**Scope:** Documentation-only contract recovery for the **22** Stage 6 commands (**19** unregistered `ipc.ts` wrappers + **3** existing `google_oauth_*` stubs). No accepted Stage 1–5 code was modified.

## 1. Command Inventory & Recovered Contracts

### A. Google OAuth (3 registered stubs → ready for Stage 6.1)
| Command | Recovered JS Args | Recovered Return | Binary Evidence | Confidence |
|---|---|---|---|---|
| `google_oauth_listen` | *(none)* | `{ port: number, state: string }` | `127.0.0.1:0` (`0x1bb1d4c`), `src/oauth.rs` (`0xe8f4d`) | **Verified** |
| `google_oauth_await` | *(none)* | `string` (desktop auth code passed to `exchangeDesktopCode`) | `"unexpected sign-in callback (state mismatch)"` (`0x1bb1d20`), callback path `/cb?state=...` | **Verified** |
| `google_oauth_return_to_app` | *(none)* | `()` | `"[oauth] sign-in completed but the main window was unavailable"` (`0x1bb1d68`), `"[oauth] could not focus the app after sign-in: ..."` (`0xd72ff`) | **Verified** |

### B. Keychain & Vault Secrets (6 unregistered)
| Command | Recovered JS Args | Recovered Return | Binary Evidence | Confidence |
|---|---|---|---|---|
| `keychain_set` | `{ serviceKey, value }` | `()` | `src/keychain.rs`, `keyring v3.6.3`, `"keychain set (...): ..."` (`0xf09cd`) | **Verified** (args) / **Strong inference** (return) |
| `keychain_get` | `{ serviceKey }` | `string \| null` | `"keychain get (...): ..."` (`0xdcf3a`) | **Verified** (args) / **Strong inference** (return) |
| `keychain_delete` | `{ serviceKey }` | `()` | `"keychain delete (...): ..."` (`0xe9159`) | **Verified** (args) / **Strong inference** (return) |
| `vault_secret_set` | `{ key, value }` | `()` | `index-DmslMJJJ.js:462159`, `.rodata` (`0xfa5a0`) | **Verified** (args) / **Unknown** (service-name prefix) |
| `vault_secret_get` | `{ key }` | `string \| null` | `index-DmslMJJJ.js:462205`, `.rodata` (`0xf8e90`) | **Verified** (args) / **Unknown** (service-name prefix) |
| `vault_secret_delete` | `{ key }` | `()` | `index-DmslMJJJ.js:462243`, `.rodata` (`0xf6dd0`) | **Verified** (args) / **Unknown** (service-name prefix) |

### C. Vault Config & Types (4 unregistered)
| Command | Recovered JS Args | Recovered File / Evidence | Confidence |
|---|---|---|---|
| `get_vault_config` | `{ expectedEpoch }` | `config.json` (`0x152856`) under `.context/` | **Verified** (args) / **Strong inference** (path) |
| `set_vault_config` | `{ content, expectedEpoch }` | `config.json` (`0x152856`) | **Verified** (args) / **Strong inference** (path) |
| `get_vault_types` | `{ expectedEpoch }` | `types.json` (`0x1528d0`) under `.context/` | **Verified** (args) / **Strong inference** (path) |
| `set_vault_types` | `{ content, expectedEpoch }` | `types.json` (`0x1528d0`) | **Verified** (args) / **Strong inference** (path) |

### D. Sync Rules & Rules File (4 unregistered)
| Command | Recovered JS Args | Recovered File / Evidence | Confidence |
|---|---|---|---|
| `get_sync_rules` | `{ expectedEpoch }` | `.context/sync-rules.json` (`0x1bb03a8`), `src/sync_rules.rs` (`0xe4f19`) | **Verified** |
| `set_sync_rules` | `{ doc, expectedEpoch }` | `.context/sync-rules.json` (`0x1bb03a8`) | **Verified** |
| `read_rules_file` | `{ expectedEpoch }` | `.benaiosignore` (`0x147385`, `0x1bb03c2`) | **Verified** |
| `write_rules_file` | `{ text, expectedEpoch }` | `".benaiosignore is too long"`, `".benaiosignore is not a plain file"` (`0x1bb03a8`–`0x1bb03c2`) | **Verified** (errors/args) / **Unknown** (exact byte cap) |

### E. Vault Lifecycle & Stats (5 unregistered)
| Command | Recovered JS Args | Recovered Return / Notes | Confidence |
|---|---|---|---|
| `delete_vault` | `{ path }` | Safety guard: `"refusing to delete a filesystem root"` (`0x15289b`) | **Verified** (args) / **Unknown** (exact trash vs delete flow) |
| `delete_departed_vault` | `{ path, organizationId }` | Checks stamp `organizationId` before deleting | **Verified** (args) / **Strong inference** (stamp guard) |
| `reset_vault_local_copy` | `{ path, expectedEpoch }` | `index-DmslMJJJ.js:456269` | **Verified** (args) / **Unknown** (exact preserved files) |
| `peek_vault_stamp` | `{ path }` | `{ organizationId?, serverVaultId? }` (`index-DmslMJJJ.js:1306771`, `1306909`) | **Verified** (`organizationId`, `serverVaultId`) |
| `vault_stats` | `{ liveDocs, todayStartMs, expectedEpoch }` | `index-DmslMJJJ.js:461617` (`todayStartMs` passed as `null` by JS wrapper) | **Verified** (args) / **Unknown** (exact return schema) |

## 2. Proposed Stage 6 Implementation Slices
1. **Stage 6.1 — OAuth Loopback (`src-tauri/src/oauth.rs`):** Replace the 3 `google_oauth_*` stubs with `127.0.0.1:0` loopback listener, CSPRNG `state` validation, `/cb?state=...` handling, and main-window focus helper; test with local loopback HTTP requests (valid code, state mismatch, missing code, double await, timeout/cancel).
2. **Stage 6.2 — Keychain & Vault Secrets (`src-tauri/src/keychain.rs`):** Implement `keychain_*` and `vault_secret_*` with an injectable store trait (OS `keyring` in prod, in-memory mock in tests/headless CI); preserve exact error prefixes.
3. **Stage 6.3 — Vault Config, Types & Sync Rules (`src-tauri/src/sync_rules.rs`):** Implement epoch-guarded `.context/config.json`, `.context/types.json`, `.context/sync-rules.json`, and `.benaiosignore` (rejecting non-plain files/symlinks).
4. **Stage 6.4 — Vault Lifecycle & Stats:** Implement `peek_vault_stamp`, `delete_vault`, `delete_departed_vault`, `reset_vault_local_copy`, and `vault_stats` with explicit safety checks (`folder_safety.rs`) and `organizationId` verification.

## 3. Open Unknowns Preserved for Implementation
- Exact `vault_secret_*` keychain service/account prefix format.
- Exact `.benaiosignore` byte-length cap (`".benaiosignore is too long"`).
- Exact `reset_vault_local_copy` preserved-vs-deleted file set.
- Exact `vault_stats` JSON response field names.
- All Stage 1.1.1–5.3.1 limitations remain preserved in `RECONSTRUCTION-TRACEABILITY.md`.
