# Stage 5.0 — Agent Runtime & Skills Synchronization Discovery Audit

**Baseline:** `9787daa72c8a82b3f17acb440876186954c48224` (Stage 4.1 accepted)  
**Scope:** Read-only discovery and IPC contract audit (**Stage 5.0**). No implementation changes in this checkpoint.  
**Sources:** `/home/gnx/Projects/agent-brain-re/` (`desktop` `.rodata` at `0x1521c0`–`0x152620`, `0x1bb0460`–`0x1bb0720`, `0x1bb0a20`–`0x1bb0c80`, `0x1ba9905`; `pseudo_codex_sandbox_0x27ae6d0.c`; `index-DmslMJJJ.js`; `ipc_signatures.txt`).

## 1. Agent Runtime (`src/agent_runner.rs`) — Verified Evidence

### 1.1 Supported CLIs & Version Requirements
- **Claude Code (`claude`)**
  - Auth hint: `claude auth login`
  - Description (`.rodata` `0x152202`): `"restricted file tools, confined by Claude Code to this vault. No shell or MCP tools."`
  - Verified CLI flags (`.rodata` `0x15239e`–`0x15244f`, `0x1bb0a5e`):
    - `--restricted`, `--safe-mode`
    - `--tools`, `--allowedTools` → `"Read,Glob,Grep,Edit,Write"`
    - `--permission-mode` → `"dontAsk"`, `--permission-prompts`
    - `--strict-mcp-config`, `--mcp-config` → `'{"mcpServers":{}}'`
    - `--setting-sources`, `--settings`, `--no-session-persistence`
    - `--output-format` → `"stream-json"`, `--print`, `--verbose`, `--no-chrome`
- **OpenAI Codex (`codex`)**
  - Minimum version: **`>= 0.160.1`** (`"Update Codex to version 0.160.1 or newer: required safe execution flags are unavailable."`)
  - Auth hint: `codex login`
  - Verified CLI flags: `--sandbox`, `--json`, `--skip-git-repo-check`, `--ephemeral`, `--ignore-user-config`, `--ignore-rules`, `--strict-config`
  - Exact inline TOML filesystem sandbox profile (`.rodata` `0x1bb0a5e`, `FUN_027ae6d0`):
    ```toml
    permissions.benaios_dashboard.filesystem={":root"="deny",":minimal"="read",":tmpdir"="deny",":slash_tmp"="deny",":workspace_roots"={"."="write",".context"="deny",".git"="deny",".env"="deny",".claude"="deny",".codex"="deny",".agents"="deny"}}
    ```
  - Refuses runs if project/managed `requirements.toml` / `managed_config.toml` or `.codex/config.toml` prevents scoping.

### 1.2 Lifecycle Guards & Exact Errors
- Trusted window guard: `"Installed agents are available only in the trusted app window"` (`0x1bb0a20`)
- Single-run lock: `"Another dashboard agent is already running"` (`0x1525d0`)
- Vault epoch guard: `"vault_mismatch: the open vault changed"`
- Request validation: `"Invalid dashboard agent request"`, `"The dashboard no longer exists"`
- Cancellation: `cancel_agent({ runId })`

## 2. Skills Synchronization (`src/skills_sync.rs`) — Verified Evidence

### 2.1 Constraints & Validation Rules (`.rodata` `0x1ba9905`, `0x1bb0460`–`0x1bb0720`)
- Max skill size: **`25 MiB`** (`"skill too large (max 25 MiB)"`)
- Required top-level file: **`SKILL.md`** (`"SKILL.md not found at the top of the folder"`, `"SKILL.md not found"`)
- Path validation:
  - Length `1..=240` chars, component length `<= 100` chars
  - Rejects empty components, backslashes, absolute paths, relative (`..`/`.`) components, hidden files/folders, reserved Windows device names, trailing dot/space, disallowed characters
- Export rules: `"export path must be absolute"`, `"export path must end in .zip"`
- Symlink guard: `"skills root is a symlink"`
- Managed-file ownership & atomic swap:
  - Marker file: **`.benaios-managed.json`**
  - Staging prefix: **`.benaios-staging-`**
  - Backup/old prefix: **`.benaios-old-`**
  - Exact marker errors: `"marker files do not match the payload"`, `"marker is missing its owner"`, `"marker name does not match the skill name"`
- Target directories identified in `.rodata`: `.claude`, `.codex` (implied), `.agents`, `.cursor` (`cursor`), `.gemini` (`gemini`), `copilot`, `.config`, `.system`.

## 3. Complete Stage 5 IPC Contract Inventory (13 Commands)

| Command | Original Frontend Args (`index-DmslMJJJ.js`) | Current Status | Planned Checkpoint |
|---|---|---|---|
| `detect_agents` | `()` | Implemented (basic PATH check; lacks version/auth probe) | 5.1 |
| `run_agent` | `{ request, onEvent: Channel }` | Stub (`Err`) | 5.1 |
| `cancel_agent` | `{ runId }` | Stub (`Err`) | 5.1 |
| `skills_targets` | `()` | Stub (`Err`) | 5.2 |
| `skills_scan` | `{ target }` | Unregistered | 5.2 |
| `skills_scan_device` | `()` | Unregistered | 5.2 |
| `skills_read_folder` | `{ path }` | Unregistered | 5.2 |
| `skills_read_zip` | `{ path }` | Unregistered | 5.2 |
| `skills_list_device_skill_files` | `{ path }` | Unregistered | 5.2 |
| `skills_read_device_skill_file` | `{ path, relPath }` | Unregistered | 5.2 |
| `skills_install` | `{ target, name, marker, files, force, replaceUnmanaged }` | Unregistered | 5.3 |
| `skills_remove` | `{ target, name, owner, mode }` | Unregistered | 5.3 |
| `skills_export_zip` | `{ dest, name, files }` | Unregistered | 5.3 |

## 4. Planned Checkpoints & Unknowns
- **5.1:** `agent_runner.rs` (detection + version check, Claude Code & Codex arg/env/sandbox builders, single-run lock, `stream-json` Channel streaming, `cancel_agent` process-tree termination, mock CLI tests).
- **5.2:** `skills_sync.rs` discovery & parsing (target enumeration, path validation, 25 MiB cap, `SKILL.md` check, scan/read folder/zip/device).
- **5.3:** `skills_sync.rs` sync & managed lifecycle (`.benaios-managed.json` ownership validation, `.benaios-staging-` / `.benaios-old-` atomic install/remove/export zip).
- **5.4:** Cross-subsystem compatibility audit and Stage 5 acceptance.

### Unknowns Preserved (Not Invented)
- Exact `onEvent` Channel JSON event schema emitted by `run_agent` for stderr/stdout/exit/error events.
- Exact environment variable allowlist/denylist stripped before spawning Claude Code / Codex.
- Exact `.benaios-managed.json` field-level schema beyond verified `owner`, `name`, and `files` checks.
- Exact `skills_targets` return object fields and OS-specific home-dir mappings.
- All earlier Stage 1.1.1, Stage 2.1, Stage 3/3.2 (DOCX Partial, XLSX partial-rels caveat), and Stage 4.1 (WebGL shaders, remote WebView embed, `benaios-view://` streaming, template-only path scope, 64 KB state limit Strong inference) limitations remain preserved.
