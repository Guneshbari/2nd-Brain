# Stage 5.2 — Skills Discovery & Parsing Report

**Baseline:** `99b0bee8af0805d313e192e99cbc8053ba00256c` (Stage 5.1 accepted)  
**Scope:** Strictly discovery & parsing in `src-tauri/src/skills_sync.rs` (7 IPC commands). **No installation, removal, managed-file writes, or ZIP export (Stage 5.3).** `agent_runner.rs` unchanged.

## 1. Verified Rules & Contracts Implemented
- **Target enumeration (`skills_targets`, `device_skill_roots_for_home`):**
  - Verified sync targets from `index-DmslMJJJ.js` (`Yme`/`Gme`): `claude` (`~/.claude/skills`), `agents` (`~/.agents/skills`).
  - Additional `.rodata` observed directories scanned by `skills_scan_device` (marked `verified: false`): `codex` (`~/.codex/skills`), `cursor` (`~/.cursor/skills`), `gemini` (`~/.gemini/skills`), `copilot` (`~/.config/copilot/skills`). Skips `.system`.
- **Path validation (`validate_skill_rel_path`, `.rodata` `0x1bb0460`–`0x1bb0720`):**
  - Length `1..=240`, component `<= 100`, rejects backslashes, absolute paths, empty/relative (`.`/`..`) components, hidden files/folders, reserved Windows names (`CON`/`PRN`/`AUX`/`NUL`/`COM1`–`9`/`LPT1`–`9`), trailing `.`/` `, control/disallowed characters.
- **Size & `SKILL.md` rules:**
  - Enforces **`25 MiB`** max (`"skill too large (max 25 MiB)"`) on folder reads, ZIP extraction (zip-bomb guarded via `entry.take(...)`), and device file reads.
  - Required top-level `SKILL.md` (`"SKILL.md not found at the top of the folder"` / `"SKILL.md not found"`).
  - Surfaces verified frontmatter error codes from `VaultSettingsDialog-C14rhuUq.js` (`no_frontmatter`, `bad_yaml`).
- **Symlink protection:** Rejects symlinked skills roots (`"skills root is a symlink"`) and symlinked files inside device skill reads.

## 2. IPC Commands Implemented & Registered (7)
- `skills_targets()`
- `skills_scan({ target })`
- `skills_scan_device()`
- `skills_read_folder({ path })`
- `skills_read_zip({ path })`
- `skills_list_device_skill_files({ path })`
- `skills_read_device_skill_file({ path, relPath })`

*(Total registered IPC handlers: **90** — **87** implemented, **3** explicit stubs: `google_oauth_*`.)*

## 3. Return-Schema Confidence & Stage 5.2.1 Security Closures
- **Security & compatibility fixes applied in Stage 5.2.1:**
  - `skills_read_device_skill_file` now checks `symlink_metadata` on the root **and every intermediate path component** before canonicalizing.
  - `skills_read_folder` now checks `entry.metadata()` and reads via `File::take(remaining + 1)` before allocating, preventing unbounded allocation on oversized files.
  - `skills_read_folder` and `skills_read_zip` now propagate `parse_skill_frontmatter` errors (`no_frontmatter`, `bad_yaml`).
  - `skills_scan_device` (`scan_device_roots_for_home`) now propagates individual root errors (e.g., symlinked root) instead of swallowing them with `if let Ok(...)`.
  - `skills_targets_for_home` / `device_skill_roots_for_home` use `symlink_metadata` so symlinked target directories are not reported as real existing directories.
  - Duplicate ZIP entry test now uses a crafted raw ZIP archive with two distinct raw central-directory names (`my-skill/SKILL.md` and `my-skill\SKILL.md`) that normalize to the same `rel_path` (`SKILL.md`), since `zip 2.6.1` collapses byte-identical raw names inside `ZipArchive::new`.
- **Field-level return-schema confidence:**
  - `SkillTarget.target` — **Verified** (`index-DmslMJJJ.js` `Yme`/`Gme`: `M[W.target] = await Gme(W.target)`).
  - `SkillTarget.{path, exists, verified}` — **Partial / Reconstructed** (not directly read in recovered JS).
  - `ScannedSkill`, `ParsedSkillPackage`, `SkillFileEntry` — **Partial / Reconstructed** (exact serialized field names not recovered from frontend callers).
- `skills_install`, `skills_remove`, and `skills_export_zip` remain **deferred to Stage 5.3**.
- All earlier Stage 1.1.1–5.1.1 limitations remain preserved.
