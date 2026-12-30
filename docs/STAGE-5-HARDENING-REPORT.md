# Stage 5 — Hardening, Scheduling & Framework Fidelity Report

Baseline commit: `19d70ce34291410275d2aae55414894bfcd92924`

## 1. Security & Validation Closure (S5-01, S5-06)

- **Commit:** `47c27da` (CI `52763044631` — **success**)
- Implemented `workspace_core::check_read_permission`, `PermissionMode::parse_strict`, and `validate_rel_folder`.
- Enforced folder-scoped read permissions across **all** operator read paths (`collect_open_tasks_authorized`, `daily_briefing`, `weekly_project_review`, and `knowledge_maintenance` via `optimizer::run_optimizer_audit_scoped`).
- Prevented bypass via `weekly_project_review` (`Projects/` cannot be read if outside `allowed_folders`).
- Denied access attempts are recorded in `workspace_audit_log` with `decision = "deny"`.
- Rejected invalid permission modes, unsupported workflow IDs (no silent fallback to `daily_briefing`), and invalid/traversal `output_folder` or `allowed_folders` entries.
- Enforced `max_reads` budget strictly across both operators and scoped optimizer audits.

## 2. Custom Scheduling & Scheduler Reliability (S5-02, S5-05)

- **Commit:** `c92189e`
- Added a validated, zero-dependency 5-field POSIX cron parser (`parse_cron`, `next_cron_run_ms`) in explicit **UTC** timezone (`SCHEDULE_TIMEZONE = "UTC"`).
- Implemented calendar-correct monthly schedules (`next_monthly_run_ms`, clamping Jan 31 → Feb 28 / Feb 29).
- Documented and enforced missed-run catch-up policy (`CATCH_UP_POLICY = "coalesce_one"`): overdue operators run once after restart and advance `next_run_ms` strictly into the future.
- Added atomic SQLite run claims (`try_claim_run`) preventing duplicate concurrent execution, plus `recover_interrupted_runs` marking stale `running` rows as `interrupted` on restart.
- Updated `src-tauri/src/lib.rs` background scheduler to drop the `AppState` mutex before running workflows inside `tokio::task::spawn_blocking` with a dedicated DB handle.
- Added Custom (5-field cron, UTC) option to `src/components/OperatorsView.tsx`.
- **OS-level background scheduling note:** Foreground in-app scheduling is implemented and supported across Linux/macOS/Windows. Native OS scheduling (`systemd --user` timers on Linux, `launchd` on macOS, Task Scheduler on Windows) is not yet installed automatically; operators tick every 60s while 2nd Brain is open.

## 3. Deterministic vs AI-Powered Execution Boundary (S5-03)

- **Finding:** This repository intentionally has **no built-in LLM/AI provider client** in `src-tauri/src/` (local-first, zero mandatory cloud credentials).
- All current built-in workflows (`daily_briefing`, `weekly_project_review`, `knowledge_maintenance`) are explicitly labeled **Deterministic (local)** in `OperatorsView.tsx` and execute 100% offline with zero remote credentials.
- No fake or simulated AI-powered execution was introduced. Unsupported/arbitrary workflows are explicitly rejected rather than silently routed to `daily_briefing`.

## 4. Optimizer 10-Framework Source-to-Implementation Matrix (S5-04)

Reference material verified read-only from `/home/gnx/Downloads/optimizer/SKILL.md` and `references/passes-*.md`:

| Code | Source Framework | Checks Implemented in `src-tauri/src/optimizer.rs` | Classification | Auto-Apply |
| --- | --- | --- | --- | --- |
| F1 | Anthropic CLAUDE.md | Missing routing section; line ceilings (root 200/300, folder 120/200); vague rule candidates (F1.2) | Deterministic (size/routing), Heuristic (F1.2) | None (manual) |
| F2 | Karpathy LLM Wiki | Broken `[[wikilinks]]` (skips fenced code blocks & inline code & `://` schemes); orphan notes | Deterministic | None (manual) |
| F3 | Caveman Compression | Filler phrase density (F3.1); hedging language in instruction files (F3.2) | Heuristic | None (manual) |
| F4 | Chroma Context Rot | Oversized notes (>20 KB warn, >100 KB fail); root `CLAUDE.md` auto-load token budget (3K/6K, F4.2); lead-in preamble (F4.4) | Deterministic (sizes/tokens), Heuristic (preamble) | None (manual) |
| F5 | Anthropic Memory | Missing YAML frontmatter; non-descriptive filenames (F5.3); >5 H2 topic mono-files (F5.2) | Deterministic (frontmatter/filenames), Heuristic (mono-file) | Frontmatter only (SHA-256 + Trash backup) |
| F6 | Progressive Disclosure | `SKILL.md` >220 lines without `references/` and >500-line ceiling (F6.1); Windows backslash paths (F6.6) | Deterministic | None (manual) |
| G7 | General Hygiene | Visible Obsidian `%%comments%%` (`fail`); Obsidian-only syntax (`warn`); multiple H1s (`info`) | Deterministic | `%%comments%%` only (SHA-256 + Trash backup) |
| F8 | Reflection (Anthropic Dreams) | Cross-folder duplicate note title synthesis candidates | Heuristic | None (walk/manual) |
| F9 | Architecture & Discoverability | Top-level folder index presence & routing coverage | Deterministic | None (manual) |
| F10 | Claude 5 Rule Rewriting | Bare prohibitions without causal rationale (F10.2); retired self-management instructions (F10.1); aggressive all-caps emphasis (F10.4) | Heuristic | None (manual) |

Heuristic findings (`deterministic: false`) are enforced never to set `can_auto_apply = true` (covered by `optimizer_validates_all_ten_frameworks_and_skips_code_fence_wikilinks`).
