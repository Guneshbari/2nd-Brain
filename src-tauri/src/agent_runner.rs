use crate::notefile::validate_rel_path;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

pub const CODEX_MIN_VERSION: (u64, u64, u64) = (0, 160, 1);

pub const CODEX_VERSION_ERROR: &str =
    "Update Codex to version 0.160.1 or newer: required safe execution flags are unavailable.";
pub const CODEX_CONFIG_CONFLICT_ERROR: &str = "Project or managed Codex configuration prevents a scoped run. The user config is already ignored; check vault or ancestor .codex/config.toml files and system policy.";
pub const TRUSTED_WINDOW_ERROR: &str =
    "Installed agents are available only in the trusted app window";
pub const ALREADY_RUNNING_ERROR: &str = "Another dashboard agent is already running";
pub const INVALID_REQUEST_ERROR: &str = "Invalid dashboard agent request";
pub const DASHBOARD_MISSING_ERROR: &str = "The dashboard no longer exists";

pub const CODEX_SANDBOX_TOML: &str = r#"permissions.benaios_dashboard.filesystem={":root"="deny",":minimal"="read",":tmpdir"="deny",":slash_tmp"="deny",":workspace_roots"={"."="write",".context"="deny",".git"="deny",".env"="deny",".claude"="deny",".codex"="deny",".agents"="deny"}}"#;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub available: bool,
    pub ready: bool,
    pub version: Option<String>,
    pub auth_hint: String,
    pub reason: Option<String>,
}

/// Verified request payload from `dXe` in `index-DmslMJJJ.js`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunAgentRequest {
    pub agent: String,
    pub prompt: String,
    pub dashboard_path: String,
    pub expected_epoch: Option<u64>,
    pub run_id: String,
}

/// Verified `onEvent` Channel union from `dXe` in `index-DmslMJJJ.js`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AgentEvent {
    Started,
    Text { text: String },
    Status { text: String },
    Finished { success: bool, cancelled: bool },
}

#[derive(Debug)]
struct ActiveRun {
    run_id: String,
    cancelled: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

#[derive(Debug, Default, Clone)]
pub struct AgentRunnerState {
    active: Arc<Mutex<Option<ActiveRun>>>,
}

struct ActiveRunGuard {
    active: Arc<Mutex<Option<ActiveRun>>>,
    run_id: String,
}

impl Drop for ActiveRunGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.active.lock() {
            if guard.as_ref().map(|r| r.run_id.as_str()) == Some(self.run_id.as_str()) {
                *guard = None;
            }
        }
    }
}

pub fn ensure_trusted_window(window_label: &str) -> Result<(), String> {
    if window_label == "main" {
        Ok(())
    } else {
        Err(TRUSTED_WINDOW_ERROR.to_string())
    }
}

pub fn parse_semver(output: &str) -> Option<(u64, u64, u64)> {
    for token in output.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() >= 3 {
            if let (Ok(major), Ok(minor), Ok(patch)) = (
                parts[0].parse::<u64>(),
                parts[1].parse::<u64>(),
                parts[2].parse::<u64>(),
            ) {
                return Some((major, minor, patch));
            }
        }
    }
    None
}

fn find_on_path(cmd: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(cmd))
            .find(|p| p.is_file())
    })
}

fn probe_version(bin: &Path) -> Option<String> {
    let output = Command::new(bin).arg("--version").output().ok()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    parse_semver(&combined).map(|(a, b, c)| format!("{a}.{b}.{c}"))
}

pub fn detect_agent_with_binary(id: &str, name: &str, bin: Option<&Path>) -> AgentInfo {
    let auth_hint = if id == "codex" {
        "codex login"
    } else {
        "claude auth login"
    }
    .to_string();

    let Some(path) = bin else {
        return AgentInfo {
            id: id.to_string(),
            name: name.to_string(),
            available: false,
            ready: false,
            version: None,
            auth_hint,
            reason: Some(format!("{name} CLI not found on PATH")),
        };
    };

    let version = probe_version(path);
    if id == "codex" {
        match version.as_deref().and_then(parse_semver) {
            Some(ver) if ver >= CODEX_MIN_VERSION => AgentInfo {
                id: id.to_string(),
                name: name.to_string(),
                available: true,
                ready: true,
                version,
                auth_hint,
                reason: None,
            },
            _ => AgentInfo {
                id: id.to_string(),
                name: name.to_string(),
                available: true,
                ready: false,
                version,
                auth_hint,
                reason: Some(CODEX_VERSION_ERROR.to_string()),
            },
        }
    } else {
        let has_version = version.is_some();
        AgentInfo {
            id: id.to_string(),
            name: name.to_string(),
            available: true,
            ready: has_version,
            version,
            auth_hint,
            reason: if has_version {
                None
            } else {
                Some("Could not determine Claude Code CLI version.".to_string())
            },
        }
    }
}

pub fn detect_agents() -> Vec<AgentInfo> {
    let claude = find_on_path("claude");
    let codex = find_on_path("codex");
    vec![
        detect_agent_with_binary("claude", "Claude Code", claude.as_deref()),
        detect_agent_with_binary("codex", "OpenAI Codex", codex.as_deref()),
    ]
}

/// Exact verified Claude Code CLI arguments from `.rodata` (`0x15239e`–`0x15244f`, `0x1bb0a5e`).
pub fn build_claude_args(prompt: &str) -> Vec<String> {
    vec![
        "--print".to_string(),
        "--verbose".to_string(),
        "--no-chrome".to_string(),
        "--no-session-persistence".to_string(),
        "--restricted".to_string(),
        "--safe-mode".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--tools".to_string(),
        "Read,Glob,Grep,Edit,Write".to_string(),
        "--allowedTools".to_string(),
        "Read,Glob,Grep,Edit,Write".to_string(),
        "--permission-mode".to_string(),
        "dontAsk".to_string(),
        "--strict-mcp-config".to_string(),
        "--mcp-config".to_string(),
        r#"{"mcpServers":{}}"#.to_string(),
        prompt.to_string(),
    ]
}

/// Exact verified Codex CLI arguments and inline TOML sandbox from `.rodata` (`0x1bb0a5e`).
pub fn build_codex_args(prompt: &str) -> Vec<String> {
    vec![
        "--sandbox".to_string(),
        "--json".to_string(),
        "--skip-git-repo-check".to_string(),
        "--ephemeral".to_string(),
        "--ignore-user-config".to_string(),
        "--ignore-rules".to_string(),
        "--strict-config".to_string(),
        "-c".to_string(),
        CODEX_SANDBOX_TOML.to_string(),
        prompt.to_string(),
    ]
}

/// Checks vault and ancestor directories for Codex config files that prevent safe scoping.
pub fn check_codex_config_conflicts(vault_root: &Path) -> Result<(), String> {
    let mut cur = Some(vault_root);
    while let Some(dir) = cur {
        for rel in [
            ".codex/config.toml",
            "requirements.toml",
            "managed_config.toml",
        ] {
            if dir.join(rel).exists() {
                return Err(CODEX_CONFIG_CONFLICT_ERROR.to_string());
            }
        }
        cur = dir.parent();
    }
    Ok(())
}

/// Marks the child process with `SECOND_BRAIN_SCOPED_RUN=1`.
///
/// NOTE: This does **not** filter inherited environment variables. The original
/// agent-runner environment allowlist/denylist remains **Unknown** (see
/// `STAGE-5.1-AGENT-RUNTIME-IMPLEMENTATION-REPORT.md`).
fn prepare_env(cmd: &mut Command) {
    cmd.env("SECOND_BRAIN_SCOPED_RUN", "1");
}

#[cfg(unix)]
fn kill_process_group(pid: u32) {
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    // Negative PID signals the entire process group created via `process_group(0)`.
    unsafe {
        let _ = kill(-(pid as i32), SIGKILL);
    }
}

#[cfg(not(unix))]
fn kill_process_group(_pid: u32) {}

fn terminate_child_tree(child: &mut Child) {
    kill_process_group(child.id());
    let _ = child.kill();
}

impl AgentRunnerState {
    pub fn cancel_agent(&self, run_id: &str) -> Result<(), String> {
        let guard = self.active.lock().map_err(|e| e.to_string())?;
        if let Some(active) = guard.as_ref() {
            if active.run_id == run_id {
                active.cancelled.store(true, Ordering::SeqCst);
                if let Ok(mut child_guard) = active.child.lock() {
                    if let Some(child) = child_guard.as_mut() {
                        terminate_child_tree(child);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn run_agent_with_binary(
        &self,
        vault_root: &Path,
        req: &RunAgentRequest,
        bin_path: &Path,
        emit: impl Fn(AgentEvent) + Send + Sync + 'static,
    ) -> Result<(), String> {
        if req.run_id.trim().is_empty()
            || req.prompt.trim().is_empty()
            || !matches!(req.agent.as_str(), "claude" | "codex")
        {
            return Err(INVALID_REQUEST_ERROR.to_string());
        }

        let dash_abs = validate_rel_path(vault_root, &req.dashboard_path)?;
        if !dash_abs.is_file() {
            return Err(DASHBOARD_MISSING_ERROR.to_string());
        }

        if req.agent == "codex" {
            check_codex_config_conflicts(vault_root)?;
            let info = detect_agent_with_binary("codex", "OpenAI Codex", Some(bin_path));
            if !info.ready {
                return Err(info
                    .reason
                    .unwrap_or_else(|| CODEX_VERSION_ERROR.to_string()));
            }
        }

        let cancelled = Arc::new(AtomicBool::new(false));
        let child_slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));

        {
            let mut guard = self.active.lock().map_err(|e| e.to_string())?;
            if guard.is_some() {
                return Err(ALREADY_RUNNING_ERROR.to_string());
            }
            *guard = Some(ActiveRun {
                run_id: req.run_id.clone(),
                cancelled: Arc::clone(&cancelled),
                child: Arc::clone(&child_slot),
            });
        }

        let _run_guard = ActiveRunGuard {
            active: Arc::clone(&self.active),
            run_id: req.run_id.clone(),
        };

        let args = if req.agent == "codex" {
            build_codex_args(&req.prompt)
        } else {
            build_claude_args(&req.prompt)
        };

        let mut cmd = Command::new(bin_path);
        cmd.args(&args)
            .current_dir(vault_root)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        prepare_env(&mut cmd);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to spawn {} agent: {e}", req.agent))?;
        let child_pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        {
            let mut cg = child_slot.lock().map_err(|e| e.to_string())?;
            *cg = Some(child);
        }

        let emit = Arc::new(emit);
        emit(AgentEvent::Started);

        let (out_done_tx, out_done_rx) = std::sync::mpsc::channel::<()>();
        let out_emit = Arc::clone(&emit);
        let _out_thread = thread::spawn(move || {
            if let Some(stdout) = stdout {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if !line.trim().is_empty() {
                        out_emit(AgentEvent::Text { text: line });
                    }
                }
            }
            let _ = out_done_tx.send(());
        });

        let (err_done_tx, err_done_rx) = std::sync::mpsc::channel::<()>();
        let err_emit = Arc::clone(&emit);
        let _err_thread = thread::spawn(move || {
            if let Some(stderr) = stderr {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if !line.trim().is_empty() {
                        err_emit(AgentEvent::Status { text: line });
                    }
                }
            }
            let _ = err_done_tx.send(());
        });

        let status = loop {
            let poll = {
                let mut cg = child_slot.lock().map_err(|e| e.to_string())?;
                match cg.as_mut() {
                    Some(c) => c.try_wait().map_err(|e| e.to_string())?,
                    None => break None,
                }
            };
            if let Some(st) = poll {
                break Some(st);
            }
            if cancelled.load(Ordering::SeqCst) {
                if let Ok(mut cg) = child_slot.lock() {
                    if let Some(c) = cg.as_mut() {
                        terminate_child_tree(c);
                    }
                }
            }
            thread::sleep(std::time::Duration::from_millis(15));
        };

        // Ensure no orphaned process-group descendants keep pipes open on cancel.
        let was_cancelled = cancelled.load(Ordering::SeqCst);
        if was_cancelled {
            kill_process_group(child_pid);
        }

        // Bound pipe draining so a detached descendant holding stdout/stderr cannot hang forever.
        let drain_timeout = std::time::Duration::from_millis(250);
        let _ = out_done_rx.recv_timeout(drain_timeout);
        let _ = err_done_rx.recv_timeout(drain_timeout);

        let success = !was_cancelled && status.map(|s| s.success()).unwrap_or(false);
        emit(AgentEvent::Finished {
            success,
            cancelled: was_cancelled,
        });
        Ok(())
    }

    pub fn run_agent(
        &self,
        vault_root: &Path,
        req: &RunAgentRequest,
        emit: impl Fn(AgentEvent) + Send + Sync + 'static,
    ) -> Result<(), String> {
        // Validate agent identifier BEFORE executable PATH lookup.
        if !matches!(req.agent.as_str(), "claude" | "codex") {
            return Err(INVALID_REQUEST_ERROR.to_string());
        }
        let bin = find_on_path(&req.agent)
            .ok_or_else(|| format!("{} CLI not found on PATH", req.agent))?;
        self.run_agent_with_binary(vault_root, req, &bin, emit)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::TempDir;

    fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        let mut perms = std::fs::metadata(&p).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&p, perms).unwrap();
        p
    }

    #[test]
    fn validates_semver_and_codex_version_gate() {
        let tmp = TempDir::new().unwrap();
        let old = write_script(tmp.path(), "codex-old", "#!/bin/sh\necho 'codex 0.159.9'\n");
        let new = write_script(tmp.path(), "codex-new", "#!/bin/sh\necho 'codex 0.160.1'\n");

        let info_old = detect_agent_with_binary("codex", "OpenAI Codex", Some(&old));
        assert!(info_old.available && !info_old.ready);
        assert_eq!(info_old.reason.as_deref(), Some(CODEX_VERSION_ERROR));

        let info_new = detect_agent_with_binary("codex", "OpenAI Codex", Some(&new));
        assert!(info_new.available && info_new.ready);
        assert_eq!(info_new.version.as_deref(), Some("0.160.1"));
    }

    #[test]
    fn builds_exact_claude_and_codex_args_and_runs_mock_clis() {
        let vault = TempDir::new().unwrap();
        std::fs::write(vault.path().join("dash.html"), "<h1>hi</h1>").unwrap();
        let bin_dir = TempDir::new().unwrap();
        let mock_claude = write_script(
            bin_dir.path(),
            "claude",
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'claude 1.2.3'; exit 0; fi\necho \"args:$*\"\necho \"cwd:$(pwd)\"\necho \"env:$SECOND_BRAIN_SCOPED_RUN\"\necho \"diag-msg\" >&2\n",
        );

        let runner = AgentRunnerState::default();
        let events = Arc::new(Mutex::new(Vec::new()));
        let ev_clone = Arc::clone(&events);
        runner
            .run_agent_with_binary(
                vault.path(),
                &RunAgentRequest {
                    agent: "claude".into(),
                    prompt: "Update chart".into(),
                    dashboard_path: "dash.html".into(),
                    expected_epoch: Some(1),
                    run_id: "r1".into(),
                },
                &mock_claude,
                move |e| ev_clone.lock().unwrap().push(e),
            )
            .unwrap();

        let captured = events.lock().unwrap();
        assert_eq!(captured.first(), Some(&AgentEvent::Started));
        assert!(captured.iter().any(|e| matches!(
            e,
            AgentEvent::Text { text } if text.contains("--strict-mcp-config") && text.contains("dontAsk")
        )));
        assert!(captured.iter().any(|e| matches!(
            e,
            AgentEvent::Text { text } if text.contains("env:1")
        )));
        assert!(captured.iter().any(|e| matches!(
            e,
            AgentEvent::Status { text } if text == "diag-msg"
        )));
        assert_eq!(
            captured.last(),
            Some(&AgentEvent::Finished {
                success: true,
                cancelled: false
            })
        );

        // Codex args contain inline TOML sandbox and config conflicts are rejected.
        let codex_args = build_codex_args("Fix layout");
        assert!(codex_args.iter().any(|a| a == CODEX_SANDBOX_TOML));
        std::fs::create_dir_all(vault.path().join(".codex")).unwrap();
        std::fs::write(vault.path().join(".codex/config.toml"), "").unwrap();
        assert_eq!(
            check_codex_config_conflicts(vault.path()).unwrap_err(),
            CODEX_CONFIG_CONFLICT_ERROR
        );
    }

    #[test]
    fn enforces_guards_duplicate_run_lock_and_cancellation() {
        let vault = TempDir::new().unwrap();
        std::fs::write(vault.path().join("dash.html"), "<h1>hi</h1>").unwrap();
        let bin_dir = TempDir::new().unwrap();
        let slow = write_script(bin_dir.path(), "claude", "#!/bin/sh\nsleep 10\n");

        assert_eq!(
            ensure_trusted_window("other").unwrap_err(),
            TRUSTED_WINDOW_ERROR
        );

        let runner = AgentRunnerState::default();
        assert_eq!(
            runner
                .run_agent_with_binary(
                    vault.path(),
                    &RunAgentRequest {
                        agent: "claude".into(),
                        prompt: "x".into(),
                        dashboard_path: "missing.html".into(),
                        expected_epoch: Some(1),
                        run_id: "bad".into(),
                    },
                    &slow,
                    |_| {},
                )
                .unwrap_err(),
            DASHBOARD_MISSING_ERROR
        );

        // Spawn long-running mock in background thread, reject duplicate, then cancel.
        let runner_bg = runner.clone();
        let vault_path = vault.path().to_path_buf();
        let slow_path = slow.clone();
        let events = Arc::new(Mutex::new(Vec::new()));
        let ev_bg = Arc::clone(&events);
        let handle = thread::spawn(move || {
            runner_bg.run_agent_with_binary(
                &vault_path,
                &RunAgentRequest {
                    agent: "claude".into(),
                    prompt: "wait".into(),
                    dashboard_path: "dash.html".into(),
                    expected_epoch: Some(1),
                    run_id: "run-slow".into(),
                },
                &slow_path,
                move |e| ev_bg.lock().unwrap().push(e),
            )
        });

        thread::sleep(std::time::Duration::from_millis(80));
        assert_eq!(
            runner
                .run_agent_with_binary(
                    vault.path(),
                    &RunAgentRequest {
                        agent: "claude".into(),
                        prompt: "dup".into(),
                        dashboard_path: "dash.html".into(),
                        expected_epoch: Some(1),
                        run_id: "run-dup".into(),
                    },
                    &slow,
                    |_| {},
                )
                .unwrap_err(),
            ALREADY_RUNNING_ERROR
        );

        runner.cancel_agent("run-slow").unwrap();
        handle.join().unwrap().unwrap();
        assert!(events.lock().unwrap().contains(&AgentEvent::Finished {
            success: false,
            cancelled: true
        }));
    }

    #[test]
    fn rejects_invalid_agent_before_path_lookup() {
        let vault = TempDir::new().unwrap();
        let runner = AgentRunnerState::default();
        assert_eq!(
            runner
                .run_agent(
                    vault.path(),
                    &RunAgentRequest {
                        agent: "evil-binary".into(),
                        prompt: "hi".into(),
                        dashboard_path: "dash.html".into(),
                        expected_epoch: None,
                        run_id: "bad-agent".into(),
                    },
                    |_| {},
                )
                .unwrap_err(),
            INVALID_REQUEST_ERROR
        );
    }

    #[test]
    fn cancellation_kills_descendant_and_exit_does_not_hang_on_inherited_pipe() {
        let vault = TempDir::new().unwrap();
        std::fs::write(vault.path().join("dash.html"), "<h1>hi</h1>").unwrap();
        let bin_dir = TempDir::new().unwrap();
        let pid_file = vault.path().join("child.pid");

        // 1. Descendant survives direct child only if process group isn't killed.
        let tree_script = write_script(
            bin_dir.path(),
            "claude-tree",
            &format!(
                "#!/bin/sh\nsleep 15 &\necho $! > \"{}\"\nwait\n",
                pid_file.display()
            ),
        );
        let runner = AgentRunnerState::default();
        let runner_bg = runner.clone();
        let vp = vault.path().to_path_buf();
        let handle = thread::spawn(move || {
            runner_bg.run_agent_with_binary(
                &vp,
                &RunAgentRequest {
                    agent: "claude".into(),
                    prompt: "tree".into(),
                    dashboard_path: "dash.html".into(),
                    expected_epoch: None,
                    run_id: "run-tree".into(),
                },
                &tree_script,
                |_| {},
            )
        });
        thread::sleep(std::time::Duration::from_millis(120));
        runner.cancel_agent("run-tree").unwrap();
        handle.join().unwrap().unwrap();
        thread::sleep(std::time::Duration::from_millis(80));
        let desc_pid: u32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(
            !PathBuf::from(format!("/proc/{desc_pid}")).exists(),
            "descendant process {desc_pid} should have been terminated with its process group"
        );

        // 2. Direct child exits immediately while a background descendant holds stdout open.
        let pipe_script = write_script(
            bin_dir.path(),
            "claude-pipe",
            "#!/bin/sh\necho 'before-exit'\n(sleep 5) &\nexit 0\n",
        );
        let start = std::time::Instant::now();
        let events = Arc::new(Mutex::new(Vec::new()));
        let ev_c = Arc::clone(&events);
        runner
            .run_agent_with_binary(
                vault.path(),
                &RunAgentRequest {
                    agent: "claude".into(),
                    prompt: "pipe".into(),
                    dashboard_path: "dash.html".into(),
                    expected_epoch: None,
                    run_id: "run-pipe".into(),
                },
                &pipe_script,
                move |e| ev_c.lock().unwrap().push(e),
            )
            .unwrap();
        assert!(
            start.elapsed() < std::time::Duration::from_secs(2),
            "run_agent hung waiting on descendant-held pipe"
        );
        assert_eq!(
            events.lock().unwrap().last(),
            Some(&AgentEvent::Finished {
                success: true,
                cancelled: false
            })
        );
    }
}
