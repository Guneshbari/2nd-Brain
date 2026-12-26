# Stage 5.3 — Skills Synchronization & Managed-File Lifecycle Report

**Baseline:** `8116850d7ae98d7db24e95929a9b5a4ce579ca96` (Stage 5.2.1 accepted)  
**Scope:** Managed installation, replacement, rollback, ownership-checked removal/release, and ZIP export in `src-tauri/src/skills_sync.rs` (3 new IPC commands). `agent_runner.rs` and all previously accepted subsystems remain unchanged.

## 1. Recovered Original Evidence (`index-DmslMJJJ.js` & `.rodata`)
- **`.benaios-managed.json` marker schema (Verified, `uM()`):**
  `{ skillId, orgId, serverUrl, userId?, name, version, bundleSha256, files: Record<relPath, sha256> }`.
- **Owner matching (`Bte()` & `skills_remove`):**
  Matches `skillId`, `orgId`, normalized `serverUrl` (trimmed, no trailing `/`, lowercased), and `userId` when present and non-empty in the marker.
- **`skills_install` args & result (`Kme`, `cM`, `_Se`, `Qte`):**
  Args: `{ target, name, marker, files: [{ path, contentBase64, sha256, executable }], force, replaceUnmanaged? }`.  
  Result: `{ status: "installed" | "unchanged" | "conflict" | "edited", detail?: "unmanaged" | "other_owner" }`.
- **`skills_remove` args & result (`Jme`):**
  Args: `{ target, name, owner, mode?: "delete" | "release" }`.  
  Result: `{ status: "removed" | "released" | "skipped" | "missing" }`.
- **Verified `.rodata` error strings (`0x1bb0464`–`0x1bb057e`):**
  - `"marker files do not match the payload"`
  - `"marker is missing its owner"`
  - `"marker name does not match the skill name"`
  - `"skills root is a symlink"`
  - `"export path must be absolute"`
  - `"export path must end in .zip"`
  - Staging/backup prefixes: `.benaios-staging-` and `.benaios-old-`.

## 2. IPC Commands Added & Registered (3)
- `skills_install({ target, name, marker, files, force, replaceUnmanaged })`
- `skills_remove({ target, name, owner, mode })`
- `skills_export_zip({ dest, name, files })`

*(Total registered IPC handlers: **93** — **90** implemented, **3** explicit stubs: `google_oauth_*`.)*

## 3. Atomic Lifecycle & Stage 5.3.1 Transaction Closures
- **Explicit commit point:** `std::fs::rename(&staging, &dest)` is the commit point.
  - **Before commit:** failures clean up `&staging` and restore `&old -> &dest` via `rollback_backup()`. If rollback restoration itself fails, both the original error and rollback error are returned and `.benaios-old-<uuid>` is preserved on disk.
  - **After commit:** the new version is live. Post-commit hook failures preserve `.benaios-old-<uuid>` and report `"installed, post-commit cleanup pending (backup preserved at ...)"` rather than deleting the backup or implying rollback. Backup removal failures are returned explicitly (`"installed, failed to remove backup directory ..."`) rather than swallowed.
- **Target-root ancestry validation:** `ensure_safe_target_ancestry()` validates every component between `HOME` and the target root (`~/.claude/skills`, `~/.agents/skills`) using `symlink_metadata`, rejecting symlinked ancestors before install or removal.
- **Unmanaged & owner protection:** Never overwrites unmanaged directories unless `replaceUnmanaged = true` (else returns `{ status: "conflict", detail: "unmanaged" }`), never overwrites another owner's skill (`{ status: "conflict", detail: "other_owner" }`), detects local file drift (`{ status: "edited" }` unless `force = true`), and skips unmanaged or wrong-owner removals.
- **`mode = "release"` vs `"delete"`:** `"release"` removes only `.benaios-managed.json` and preserves user files; `"delete"` moves the directory to `.benaios-old-<uuid>` and deletes it.
- **ZIP export replacement & cleanup:** Enforces absolute destination path, `.zip` suffix, valid single-component skill name, valid/non-duplicate relative paths, and cumulative `25 MiB` cap. Writes to a sibling temporary file and atomically replaces an existing destination `.zip` via `std::fs::rename` (on Unix); cleans up the temp file on every failure path (including injected rename errors or when `dest` is an existing directory) without altering the existing destination. Accepts either UTF-8 `content` or `contentBase64` (`ExportSkillFile`).

## 4. Remaining Limitations & Preserved Unknowns
- **TOCTOU:** Filesystem symlink checks followed by separate open/rename operations are not fully atomic against concurrent external modifications.
- **`ExportSkillFile` shape:** Exact original serialized field shape of `files` passed to `skills_export_zip` was not recovered from JS callers; marked **Partial**.
- **Discovery return schemas:** `ScannedSkill`, `ParsedSkillPackage`, and `SkillFileEntry` remain **Partial / Reconstructed**.
- All Stage 1.1.1–5.2.1 limitations and unknowns remain preserved in `RECONSTRUCTION-TRACEABILITY.md`.
