# Stage 5.1 — Agent Runtime Implementation Report

**Baseline:** `7f1c09f0fbd44e744860034ae40f731493445f1b` (Stage 5.0 accepted)  
**Scope:** `src-tauri/src/agent_runner.rs` and Tauri wiring for `detect_agents`, `run_agent`, and `cancel_agent` only. **Stage 5.2 / 5.3 (skills sync) NOT started.**

## 1. Verified Parity Recovered & Implemented
- **Recovered `run_agent` Request Schema (`index-DmslMJJJ.js` `dXe`):** `{ agent, prompt, dashboardPath, expectedEpoch, runId }`.
- **Recovered `onEvent` Channel Union (`index-DmslMJJJ.js` `dXe`):**
  - `{ "type": "started" }`
  - `{ "type": "text", "text": "..." }`
  - `{ "type": "status", "text": "..." }`
  - `{ "type": "finished", "success": bool, "cancelled": bool }`
- **Claude Code CLI Builder (`build_claude_args`):** Preserves verified flags (`--print`, `--verbose`, `--no-chrome`, `--no-session-persistence`, `--restricted`, `--safe-mode`, `--output-format stream-json`, `--tools Read,Glob,Grep,Edit,Write`, `--allowedTools Read,Glob,Grep,Edit,Write`, `--permission-mode dontAsk`, `--strict-mcp-config`, `--mcp-config {"mcpServers":{}}`).
- **OpenAI Codex CLI Builder (`build_codex_args`) & Version Gate:**
  - Probes `--version`, parses SemVer, enforces **`>= 0.160.1`** with exact `.rodata` error `"Update Codex to version 0.160.1 or newer: required safe execution flags are unavailable."`.
  - Preserves exact flags (`--sandbox`, `--json`, `--skip-git-repo-check`, `--ephemeral`, `--ignore-user-config`, `--ignore-rules`, `--strict-config`, `-c`) and exact inline TOML `permissions.benaios_dashboard.filesystem={...}`.
  - Checks vault and ancestor directories for `.codex/config.toml`, `requirements.toml`, `managed_config.toml` returning exact `.rodata` conflict error.
- **Lifecycle Guards & Concurrency:**
  - Trusted-window guard (`ensure_trusted_window`, exact `.rodata` `"Installed agents are available only in the trusted app window"`).
  - Vault epoch guard (`"vault_mismatch: the open vault changed"`).
  - Request validation (`"Invalid dashboard agent request"`, `"The dashboard no longer exists"`).
  - Single-run lock (`"Another dashboard agent is already running"`) released via `ActiveRunGuard` on drop.
  - Process-kill cancellation via `cancel_agent({ runId })` emitting `Finished { success: false, cancelled: true }`.

## 2. Reconstructed Behaviour, Omissions & Remaining Unknowns (Stage 5.1.1)
- **Claude flags present in `.rodata` with unrecovered values (`0x1523bd`–`0x152401`):** `--permission-prompts`, `--setting-sources`, and `--settings` appear in `.rodata`, but no corresponding values (`disableAllHooks`, `allowManagedHooksOnly`, etc.) were found in the binary. Per reconstruction rules, they are **not guessed** and remain omitted pending further native decompilation.
- **Process-tree cancellation (`setpgid` at `0x2f9f8f9`):** Unix spawns agent children in their own process group (`process_group(0)`), and `cancel_agent` signals the entire group (`kill(-pid, SIGKILL)`) + direct child kill.
- **Bounded pipe drain:** Stdout/stderr reader completion waits up to `250 ms` after child exit/cancellation so a detached descendant inheriting the pipes cannot hang `run_agent`.
- **Environment variables (`prepare_env`):** Does **not** filter inherited environment variables; it only adds `AGENT_BRAIN_SCOPED_RUN=1`. The original environment allowlist/denylist remains **Unknown**.
- **Validation order:** `run_agent` validates `req.agent` is exactly `"claude"` or `"codex"` **before** resolving the executable on `PATH`.
- **CLI auth state probing:** Detection distinguishes `available` (on `PATH`) vs `ready` (version check passed) and exposes `authHint` (`"claude auth login"` / `"codex login"`). Active OAuth/CLI sign-in probing is **Unknown**.
- **CLI `stream-json` parsing:** Currently streams stdout lines as `AgentEvent::Text` and stderr lines as `AgentEvent::Status`; structured JSON event-to-text unwrapping remains **Partial**.
- **All Stage 1.1.1, Stage 2.1, Stage 3/3.2, and Stage 4.1 limitations** remain preserved.

## 3. Mock CLI Tests Added (`src-tauri/src/agent_runner.rs`)
- `validates_semver_and_codex_version_gate` (`0.159.9` rejected with exact error, `0.160.1` accepted)
- `builds_exact_claude_and_codex_args_and_runs_mock_clis` (args, cwd, env, stdout `Text`, stderr `Status`, exit 0, Codex inline TOML sandbox, `.codex/config.toml` conflict)
- `enforces_guards_duplicate_run_lock_and_cancellation` (trusted-window guard, missing dashboard, concurrent duplicate rejection, `cancel_agent` killing slow mock process and emitting `Finished { cancelled: true }`)
- `rejects_invalid_agent_before_path_lookup` (rejects `"evil-binary"` with `INVALID_REQUEST_ERROR` before `PATH` lookup)
- `cancellation_kills_descendant_and_exit_does_not_hang_on_inherited_pipe` (verifies descendant PID in `/proc` is terminated on process-group cancel and normal exit returns in `< 2 s` despite a background descendant holding stdout open)
