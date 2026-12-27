# Stage 8.2 — Destructive Vault Lifecycle Parity Audit (Evidence-Only)

**Repository:** `Guneshbari/2nd-Brain` (`main`)
**Baseline Commit:** `e27b8d4b0615e82797d1e88506a7b9f912ae23e3` (Stage 8.1.1 accepted)
**Scope:** Evidence collection only for the 5 Stage 6.4/8.2 vault lifecycle commands. **No source code modified in this checkpoint.**

**Read-Only Target Artifacts:**
- Extracted ELF: `/home/gnx/Projects/agent-brain-re/extracted/squashfs-root/usr/bin/desktop`
  - `SHA-256`: `f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`
  - `.rodata`: ELF VA `0xd2000` (file offset `0xd2000`, size `0x1bdf2a5`)
  - `.text`: ELF VA `0x1ef8a40` (file offset `0x1ef7a40`, size `0x1014596`)
  - Note: Ghidra image base adds `+0x100000` to ELF VAs.
- Recovered Frontend Bundle: `/home/gnx/Projects/agent-brain-re/frontend/assets/index-DmslMJJJ.js`
- Current Reconstructed Source (inspected read-only): `src-tauri/src/vault_lifecycle.rs`

---

## 1. Original Frontend IPC Wrappers (`index-DmslMJJJ.js`)

| Command | JS Symbol & Offset | Exact Recovered Call | Status |
|---|---|---|---|
| `delete_vault` | `zL` (`@456165`) | `ue("delete_vault", { path: t })` | **Verified** |
| `delete_departed_vault` | `lme` (`@456204`) | `ue("delete_departed_vault", { path: t, organizationId: e })` | **Verified** |
| `reset_vault_local_copy` | `cme` (`@456269`) | `ue("reset_vault_local_copy", { path: t, expectedEpoch: e != null ? e : null })` | **Verified** |
| `peek_vault_stamp` | `ad` (`@456712`) | `ue("peek_vault_stamp", { path: t })` | **Verified** |
| `vault_stats` | `mat` (`@461617`) | `ue("vault_stats", { liveDocs: t, todayStartMs: null, expectedEpoch: e != null ? e : null })` | **Verified** (args); 0 direct callers matched `mat(` |

Caller behavior recorded from earlier JS inspection:
- `delete_vault`: closes vault if active, invokes `zL(path)`, removes from recents.
- `delete_departed_vault`: caller checks `typeof A == "number" ? A : 0` (numeric return expected).
- `reset_vault_local_copy`: invoked for synced vaults; closes tabs, invokes `cme(path, epoch)`, then runs `applyVaultFolder(..., { create: true })`.

---

## 2. Native `.rodata` Strings & `.text` RIP-Relative Xrefs

### 2.1 `trash-5.2.6` Folder-Trash Retry Cluster (`0x26f4e50..0x26f5550`)

Direct RIP-relative `LEA` instructions in `.text` prove that application code invokes `trash-5.2.6` with a retry loop and produces a user-facing folder-trash error:

| `.text` ELF VA | Ghidra VA | Target `.rodata` VA | String | Evidence Class |
|---|---|---|---|---|
| `0x26f4f39` | `0x27f4f39` | `0x144528` | `"trash"` | **Verified** |
| `0x26f4f81` | `0x27f4f81` | `0xd4d98` | `"/home/runner/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/trash-5.2.6/src/lib.rs"` | **Verified** |
| `0x26f50e4` | `0x27f50e4` | `0xf4769` | `"Error during a `trash` operation: ..."` | **Verified** |
| `0x26f51d9` | `0x27f51d9` | `0xf2d23` | `"move to trash failed (attempt {}/{}): {}"` | **Verified** |
| `0x26f540d` | `0x27f540d` | `0x14739a` | `"desktop_lib::commands"` (`src/commands.rs` at `0xdff72`) | **Verified** |
| `0x26f5425` | `0x27f5425` | `0xda9c4` | `"could not move {} to trash: {}"` | **Verified** |
| `0x26f54ec..0x26f552e` | `0x27f54ec..0x27f552e` | `0x151bf4..0x151c50` | `"Couldn't move the folder to the Trash. Close any Finder dialog and try again, or delete the folder yourself."` | **Verified** |

Related `.rodata` strings present in the binary (no direct RIP-relative `LEA` hit in our quick scan — likely referenced indirectly or via formatted-args tables):
- `0xe0948`: `"trash-5.2.6/src/freedesktop.rs"`
- `0xeb38f`: `"move to trash task failed: {}"`
- `0xe7c26`: `"[vault] membership ended: kept {} item(s) that never synced in {}"`
- `0x1bb27b7`: `"refusing to trash a directory"`
- `0x1bb27d4`: `"refusing to trash a path inside an ignored dir"`

### 2.2 Vault Deletion & Sync-Reset Strings (`0x2704700..0x2704b00` & `0x23b5fe1`)

| `.text` ELF VA | Ghidra VA | Target `.rodata` VA | String | Evidence Class |
|---|---|---|---|---|
| `0x2704709` | `0x2804709` | `0xfe1b0` | `".context"` | **Verified** |
| `0x27047f9` | `0x28047f9` | `0x1bb272b` | `"delete the vault's sync data"` | **Verified** |
| `0x2704aaa` | `0x2804aaa` | `0x15293a` | `"delete the vault folder"` | **Verified** |
| `0x23b5fe1` | `0x24b5fe1` | `0x15293a` | `"delete the vault folder"` | **Verified** |

Note on command-name xrefs discovered in `.text`:
- `delete_departed_vault` (`0x15125a`) ← `0x23b3ac8`
- `reset_vault_local_copy` (`0x15126f`) ← `0x23b5625`
- `delete_vault` (`0x151285`) ← `0x23b6baf`
- `vault_stats` (`0x1516f7`) ← `0x2404606`
- `peek_vault_stamp` (`0xf97a0`) ← `0x2421ce6`

**Important call-graph qualification:** This audit confirms that `trash-5.2.6` **is** genuinely called from `desktop_lib::commands` (`src/commands.rs`) with retry logic and a folder-trash error message (`"Couldn't move the folder to the Trash. ..."`). However, this quick disassembly pass did **not** yet recover the complete inter-procedural call edges proving:
1. Whether `delete_vault` directly calls the `0x26f4e50` trash helper (and falls back or fails on error), vs calling `remove_dir_all`.
2. Whether `delete_departed_vault` moves the vault to trash, deletes only synced items while keeping unsynced items (`0xe7c26`), or calls `remove_dir_all`.
3. The exact list of files/subdirectories deleted inside `.context/` by `reset_vault_local_copy` (`0x27047f9`).

### 2.3 `vault_stats` Serde Serialization Fields (`0x22e7680..0x22e7950`)

Two `serde::Serialize` struct implementations were located in `.text` referencing the `.rodata` block at `0x14a790..0x14a880`:

- **`history` sub-struct** (`0x22e76a7`, `.rodata` `0x14a836`):
  - `docs` (`0x1035b0`)
  - `updates` (`0x14a7bf`)
  - `bytes` (`0x14a53b`)
  - `orphanDocs` (`0x14a7c6`)
  - `orphanBytes` (`0x14a7d0`)
- **`activity` sub-struct** (`0x22e7877`, `.rodata` `0xfd0a0`):
  - `modifiedLast7d` (`0x14a7db`)
  - `modifiedLast30d` (`0x14a7e9`)
  - `weeks` (`0x14a7f8`)
  - `days` (`0xff9e0`)

Additional adjacent field names in the same `.rodata` block (`0x14a790..0x14a880`, **Partial** — not yet individually traced to `LEA` sites in this pass):
`computedAt`, `notes`, `attachments`, `otherFiles`, `links`, `brokenLinks`, `index`, `largestNotes`, `largestFiles`, `heaviestHistory`, `docId`, `stamp`, `results`, `linkedPaths`, `state`, `empty`, `extractedTextBytes`.

---

## 3. Comparison vs Current `src-tauri/src/vault_lifecycle.rs`

| Area | Current Reconstruction | Evidenced Original | Classification |
|---|---|---|---|
| `peek_vault_stamp` | Reads `organizationId`, `serverVaultId` from `.context/config.json`, rejects symlinks/non-dirs | Same IPC contract (`{ path }`) | **Partial** (exact missing/corrupt handling unverified) |
| `delete_vault` | `remove_vault_dir_unverified()` calls `std::fs::remove_dir_all` | Binary contains `trash-5.2.6` retry loop in `src/commands.rs` returning `"Couldn't move the folder to the Trash..."` AND `"delete the vault folder"` | **Unknown / Gap** (call edge from `delete_vault` to trash helper not yet closed) |
| `delete_departed_vault` | Checks org match, returns `vault-mismatch` on mismatch, calls `remove_dir_all`, returns `1`/`0` | `vault-mismatch` string exists (`0x1bb1dbf`); `"membership ended: kept {} item(s) that never synced in {}"` (`0xe7c26`) exists; JS checks numeric return | **Partial / Unknown** (unsynced-item preservation & trash vs permanent delete unverified) |
| `reset_vault_local_copy` | `remove_context_dir_unverified()` removes entire `.context/`, preserves user files and `.benaiosignore` | `"delete the vault's sync data"` (`0x1bb272b`) + `.context` (`0xfe1b0`); JS calls `applyVaultFolder(..., { create: true })` afterward | **Partial** (exact preserved-vs-removed files inside `.context/` unverified) |
| `vault_stats` | Returns flat `{ notes, files, links, tags, liveDocs, todayStartMs }` | Binary serializes nested `history` (`docs`, `updates`, `bytes`, `orphanDocs`, `orphanBytes`) and `activity` (`modifiedLast7d`, `modifiedLast30d`, `weeks`, `days`) plus adjacent stats fields | **Gap / Partial** (current flat shape diverges from recovered `history` & `activity` serde structs) |

---

## 4. Proposed Narrow Stage 8.2.1 Plan (Pending Review)

Do **not** modify `src-tauri/src/vault_lifecycle.rs` until this audit is reviewed. Suggested follow-up steps:
1. Complete Ghidra decompilation of the 3 command dispatchers (`0x23b3ac8`, `0x23b5625`, `0x23b6baf` + `+0x100000` Ghidra base) and the trash helper (`0x27f4e50` Ghidra base) to confirm exact call edges:
   - `delete_vault` → trash-with-retry vs `remove_dir_all`
   - `delete_departed_vault` → unsynced-item retention (`0xe7c26`) and return-count semantics
   - `reset_vault_local_copy` → exact `.context/` entries removed
2. Trace the top-level `vault_stats` `Serialize` impl next to `0x22e7680..0x22e7950` to confirm exact field names and types.
3. Only after those call edges are documented, implement matching behavior (and add tests) in `src-tauri/src/vault_lifecycle.rs`.

## 5. Preserved Unknowns
- Exact retry count and backoff delay in the `trash-5.2.6` retry loop (`0xf2d23`).
- Exact inter-procedural call edges from `delete_vault` and `delete_departed_vault` to `0x26f4e50` vs `remove_dir_all`.
- Whether `delete_departed_vault` returns kept count vs removed count, and exact definition of "never synced" items.
- Exact preserved-vs-removed entries inside `.context/` for `reset_vault_local_copy`.
- Complete top-level JSON schema for `vault_stats` beyond the verified `history` and `activity` sub-structs.
- All previously accepted Stage 6.x–8.1.1 residual unknowns remain unchanged.
