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

## 2. Reconstructed Behaviour & Remaining Unknowns
- **Environment isolation (`prepare_env`):** Isolated in a dedicated helper setting `AGENT_BRAIN_SCOPED_RUN=1`; the exact original environment variable allowlist/denylist remains **Unknown**.
- **CLI auth state probing:** Detection distinguishes `available` (on `PATH`) vs `ready` (version check passed) and exposes `authHint` (`"claude auth login"` / `"codex login"`). Active OAuth/CLI sign-in probing is **Unknown** and not fabricated.
- **CLI `stream-json` parsing:** Currently streams stdout lines as `AgentEvent::Text` and stderr lines as `AgentEvent::Status`; structured JSON event-to-text unwrapping from real Claude/Codex `stream-json` output remains **Partial**.
- **All Stage 1.1.1, Stage 2.1, Stage 3/3.2, and Stage 4.1 limitations** remain preserved.

## 3. Mock CLI Tests Added (`src-tauri/src/agent_runner.rs`)
- `validates_semver_and_codex_version_gate` (`0.159.9` rejected with exact error, `0.160.1` accepted)
- `builds_exact_claude_and_codex_args_and_runs_mock_clis` (args, cwd, env, stdout `Text`, stderr `Status`, exit 0, Codex inline TOML sandbox, `.codex/config.toml` conflict)
- `enforces_guards_duplicate_run_lock_and_cancellation` (trusted-window guard, missing dashboard, concurrent duplicate rejection, `cancel_agent` killing slow mock process and emitting `Finished { cancelled: true }`)
