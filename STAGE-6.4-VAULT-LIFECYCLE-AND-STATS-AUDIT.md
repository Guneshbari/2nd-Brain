# Stage 6.4 — Vault Lifecycle & Stats Evidence Audit

**Baseline:** `bf85fb9ba2dd0331c8e2e198d989b5efe3a7e633` (Stage 6.3.2 accepted)  
**Scope:** Evidence audit and implementation boundaries for the 5 Stage 6.4 commands. No accepted Stage 1–6.3.2 code is modified.

## 1. Evidence Matrix
| Command | Recovered JS Args | Recovered Return | Binary / JS Evidence | Confidence |
|---|---|---|---|---|
| `peek_vault_stamp` | `{ path }` | `Option<{ organizationId?, serverVaultId? }>` | `index-DmslMJJJ.js:1306771`, `1306909`; `.rodata` `0x14a96e` | **Verified** (`organizationId`, `serverVaultId`) |
| `delete_vault` | `{ path }` | `()` | `index-DmslMJJJ.js:456165` (`zL`); `.rodata` `0x1528a1` (`"refusing to delete a filesystem root"`), `0x15293a` (`"delete the vault folder"`), `0xda9c5` (`"could not move ... to trash"`) | **Verified** (args, root safety) / **Unknown** (trash vs permanent delete) |
| `delete_departed_vault` | `{ path, organizationId }` | `u64` (numeric count) | `index-DmslMJJJ.js` (`typeof A == "number" ? A : 0`) | **Verified** (args, numeric return) / **Strong inference** (stamp-gated deletion) |
| `reset_vault_local_copy` | `{ path, expectedEpoch }` | `()` | `index-DmslMJJJ.js:456269` (`cme(n.path, n.epoch)`); `.rodata` `0x1bb272b` (`"delete the vault's sync data"`) | **Verified** (args, epoch guard) / **Partial / Unknown** (exact preserved file list) |
| `vault_stats` | `{ liveDocs, todayStartMs, expectedEpoch }` | JSON object | `index-DmslMJJJ.js:461617` (`mat`, 0 callers); `.rodata` `0x1516f7`–`0x151702` | **Verified** (args) / **Unknown** (exact response schema) |

## 2. Safety & Concurrency Semantics
- All destructive commands (`delete_vault`, `delete_departed_vault`, `reset_vault_local_copy`) run `folder_safety::validate_vault_root` (rejecting `/`, `$HOME`, parent of `$HOME`) and reject symlinked target directories via `symlink_metadata`.
- `reset_vault_local_copy` and `vault_stats` call `check_epoch(&guard, expected_epoch)?` under `AppState`'s mutex and release it before blocking I/O (consistent with Stage 1–6.3 conventions).
- `delete_departed_vault` refuses to delete unstamped vaults or vaults belonging to a different `organizationId`.
- `reset_vault_local_copy` removes `.context/` sync state while leaving user Markdown notes untouched.

## 3. Preserved Unknowns
- **Trash vs permanent delete** in `delete_vault` / `delete_departed_vault` remains **Unknown**.
- **Exact preserved-vs-removed file list** inside `.context/` during `reset_vault_local_copy` remains **Partial / Unknown**.
- **Exact `vault_stats` JSON response keys** remain **Unknown** (`mat` has zero callers in `index-DmslMJJJ.js`).
- All Stage 1.1.1–6.3.2 limitations remain preserved in `RECONSTRUCTION-TRACEABILITY.md`.
