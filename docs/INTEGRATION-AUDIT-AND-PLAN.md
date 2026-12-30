# 2nd Brain — Setup, Optimizer & Operator Integration Audit and Plan

**Baseline commit:** `c8b079b76af11347a75c1d182d6a32a6bb57f666` (`main`)
**Reference material (read-only, unmodified):**
- `/home/gnx/Downloads/setup/` & `setup.zip` (36 files: `SKILL.md` + 35 reference templates)
- `/home/gnx/Downloads/optimizer/` & `optimizer.zip` (25 files: `SKILL.md` + 24 references & HTML report templates)
- `/home/gnx/Downloads/operator/` & `operator.zip` (3 files: `SKILL.md` + `operator-prompt-template.md` + `connector-fragments.md`)

All three ZIP archives match their extracted directories. None of the reference directories, ZIP archives, AppImages, or external vaults were modified.

---

## 1. Current Repository Architecture (Reusable Infrastructure)

| Layer | Existing Modules | Reused By |
| --- | --- | --- |
| Storage & Indexing | `src-tauri/src/db.rs` (SQLite + FTS5, 16 tables), `index.rs` (`upsert_folder_chain`, `index_single_note`, `flush_deferred_links`, `list_tree`), `notefile.rs` (`validate_rel_path`, `atomic_write_bytes`, `parse_note`) | Setup, Optimizer, Operator |
| Vault Safety & Recovery | `trash.rs` (`save_trash_copy`, `restore_trash_copy`, `run_vault_health_checks`), `folder_safety.rs`, `vault_lifecycle.rs` (`vault_stats`) | Setup, Optimizer, Operator |
| Credentials & Config | `keychain.rs` (OS keyring), `sync_rules.rs` (`config.json` / `types.json`), `state.rs` (`PersistedState`) | Operator |
| Events & Skills | `watcher.rs` (`notify`), `skills_sync.rs` (local Agent Skills), `starter_vault.rs` | Setup, Optimizer, Operator |
| Frontend | React 18, TypeScript, Vite, `src/api/ipc.ts`, `src/lib/workspaceUpdates.ts`, `src/components/ActivitySidebar.tsx`, `src/components/Dialogs.tsx` | All 3 UIs |

**No duplicate crates needed:** `Cargo.toml` already includes `rusqlite`, `tokio`, `regex`, `serde`, `serde_json`, `serde_yaml`, `sha2`, `uuid`, `walkdir`, `notify`, `reqwest`, `keyring`, `trash`.

**Gaps identified:**
- No shared **Permission / Audit Log** service for autonomous operations or structural edits.
- No **persistent scheduler** or **operator execution history** table.
- No **Setup wizard state** persisted per vault for resumable onboarding.
- No **10-framework deterministic Optimizer engine** or **audit snapshot history**.
- No **in-app Knowledge API / MCP server** yet (designed via clean Rust service modules so an MCP layer can call the exact same functions later).

---

## 2. Source-Skill Findings & Baalda Compatibility Matrix

| Source Capability / Dependency | Origin | Classification | 2nd Brain Integration |
| --- | --- | --- | --- |
| Plain Markdown vault storage (`.md`, YAML frontmatter, `[[wikilinks]]`, `#tags`, `- [ ]`) | Setup, Optimizer, Operator | **Supported** | Native `notefile.rs` + `index.rs` |
| Protected `.context/` and `attachments/` directories | All 3 | **Supported** | Enforced in `validate_rel_path`, `optimizer.rs`, `setup_wizard.rs`, `operator_engine.rs` |
| Two workspace modes (`Solopreneurs/Professionals` -> `professional`, `Business/Teams` -> `business`) | Setup Phase 0 | **Adaptable** | Native Setup Wizard with profile presets (`professional`, `business`, `personal`, `student`, `developer`, `custom`) |
| 12-category brain-dump onboarding (3 batches x 4 categories) | Setup Phase B | **Adaptable** | Resumable multi-step wizard persisted in `<vault>/.context/setup-state.json` (never writes empty placeholders) |
| `mcp__visualize__show_widget` (Cowork HTML form tool) | Setup | **Unavailable** | Replaced by native React wizard UI |
| `CLAUDE.md` per-folder routing indexes | Setup, Optimizer, Operator | **Supported** | Generated & audited as standard Markdown routing indexes (preserving `CLAUDE.md` convention for AI compatibility) |
| `move_note` / `move_folder` / `delete_note` / `create_folder` over Baalda MCP (`relay-mcp`) | Optimizer R2, Operator | **Adaptable** | Routed through local Rust `index.rs` / `commands.rs` preserving `doc_id` (no external MCP required) |
| Pre-apply vault checkpoint | Optimizer R3 | **Adaptable** | Automatic `trash::save_trash_copy` backup before every modified file in apply mode |
| Obsidian syntax detection (`![[embeds]]`, `> [!callout]`, `==highlight==`, `%%comment%%`) | Optimizer R4 | **Supported** | Deterministic checks in G7 General Hygiene (`%%comment%%` flagged as `fail`) |
| 10 Audit Frameworks (**F1–F6, G7, F8, F9, F10**) | Optimizer | **New Implementation** | Deterministic Rust engine in `src-tauri/src/optimizer.rs` + HTML report export |
| Semantic AI judgment in F8 Reflection / F10 rule rewrites | Optimizer | **Adaptable / Local-first** | Deterministic heuristic candidates + concrete proposed edits; no hidden remote LLM calls |
| Live external connectors (Fireflies, Otter, Slack, Teams, Discord, Circle, Discourse) | Operator Phase 1 Q2 | **Unavailable (External MCP)** | Honest connector registry with permission toggles; local-first Vault + Maintenance workflows work offline with zero external credentials |
| `schedule` skill (remote Claude Code cron trigger) | Operator Phase 4 | **New Implementation** | Native persistent local scheduler in `src-tauri/src/operator_engine.rs` (SQLite-backed jobs, runs, retry/timeout, pause/resume) |
| `AskUserQuestion` / `TaskCreate` | All 3 | **Unavailable** | Replaced by native wizard steps, progress bars, and live task lists in React |

---

## 3. Optimizer — Exact 10 Source Frameworks Preserved

| Code | Framework | Scope |
| --- | --- | --- |
| **F1** | Anthropic CLAUDE.md | Root & folder `CLAUDE.md` files (size, sections, routing presence, contradictions) |
| **F2** | Karpathy LLM Wiki | Broken `[[wikilinks]]`, orphan notes, missing inbound links, index coverage |
| **F3** | Caveman Compression | Instruction-layer verbosity, filler phrases, redundant phrasing |
| **F4** | Chroma Context Rot | Oversized files (>20 KB / >100 KB), distracting boilerplate, stale dated sections |
| **F5** | Anthropic Memory | File size caps, naming consistency, missing frontmatter metadata, index health |
| **F6** | Progressive Disclosure | `SKILL.md` layering, inline bulk content, missing `references/` split |
| **G7** | General Hygiene | `%%comments%%` (`fail`), Obsidian syntax (`![[`, `==`, `[!`), duplicate H1s, em-dash density, missing frontmatter |
| **F8** | Reflection (Anthropic Dreams) | Cross-file duplicate titles/overlap detection, synthesis opportunities between session & curated layers |
| **F9** | Architecture & Discoverability | Role discovery (curated/session/archive/meta), missing folder indexes (`README.md`/`CLAUDE.md`/`index.md`), unrouted top-level folders |
| **F10** | Claude 5 Rule Rewriting | Bare prohibitions without rationale, overly rigid `ALWAYS`/`NEVER`/`MUST` phrasing, proposed judgment-based rewrites |

---

## 4. Proposed Module Boundaries & Shared Services

1. **`src-tauri/src/workspace_core.rs` (Shared Infrastructure)**
   - Vault-scoped **Audit Log** persisted in SQLite (`workspace_audit_log`).
   - **Permission & Authorization** model (`ReadOnly`, `ReadWriteScoped`, `Maintenance`) with allowed-folder scoping and explicit destructive-op checks.
   - Safe path validation reusing `notefile::validate_rel_path`, `.context/` & `attachments/` protection, and SHA-256 optimistic concurrency guards.
2. **`src-tauri/src/setup_wizard.rs` (Stage 1 — Knowledge Workspace Setup)**
   - Supports `professional` (Solopreneurs/Professionals), `business` (Business/Teams), plus presets (`personal`, `student`, `developer`, `custom`).
   - Resumable onboarding state saved at `<vault>/.context/setup-state.json`.
   - Generates folder plan + real personalized Markdown file preview (omitting empty sections — no bracketed placeholders).
   - Conflict-safe apply (`write_note_if_missing` semantics — never overwrites existing user notes without explicit approval) + audit log + `index::upsert_folder_chain`.
3. **`src-tauri/src/optimizer.rs` (Stage 2 — Knowledge Health & Optimizer)**
   - Implements all 10 frameworks (**F1–F6, G7, F8, F9, F10**) deterministically with file paths, line numbers, severity (`fail` / `warn` / `info`), evidence, and concrete proposed fixes.
   - Clearly marks `deterministic: true` vs `recommendation` findings.
   - Persists audit runs & before/after metrics in SQLite (`optimizer_runs`).
   - Safe apply: backs up every modified file via `trash::save_trash_copy`, verifies expected SHA-256 to detect concurrent edits, applies atomically, re-indexes, and logs to `workspace_audit_log`.
   - Generates a self-contained HTML audit report and dated reorganization plan Markdown file.
4. **`src-tauri/src/operator_engine.rs` (Stage 3 — Autonomous Knowledge Operators)**
   - SQLite tables: `operators` and `operator_runs`.
   - Supports `hourly`, `every_4h`, `daily`, `weekly`, `monthly`, and custom schedules with persistent `next_run_at`.
   - Renders the personalized operational prompt from `CLAUDE.md` + `Context/` discovery (stripping disabled connectors and unfilled `{{...}}` placeholders).
   - Enforces least-privilege permissions (default `read_only`), budgets (`max_reads`, `max_writes`, `max_housekeeping`), pause/resume/disable/delete, manual execution, cancellation, and retry/failure recording.
   - Built-in local execution engines for **Daily Knowledge Briefing**, **Weekly Project Review**, and **Knowledge Maintenance** (real vault scans & Markdown report outputs, no mock data!).
   - Background Tokio scheduler loop checking due operators while the app runs (explicitly documenting the desktop-app lifetime limitation).
5. **Frontend Views (Stage 1–4)**
   - `src/components/SetupWizardModal.tsx` — Resumable onboarding wizard with mode/profile picker, 12-category progressive disclosure, folder & file content preview, conflict report, and apply.
   - `src/components/OptimizerView.tsx` — Knowledge Health dashboard with 10-framework breakdown, severity/search filters, finding detail & change preview, single/batch apply, audit history comparison, and HTML report export.
   - `src/components/OperatorsView.tsx` — Operator dashboard, create wizard, prompt preview, schedule & permission editor, manual run, pause/resume/delete, execution history & logs.

---

## 5. Security & Data Integrity Commitments

- Default all operators & external agents to **read-only**; explicit authorization required for writes.
- Every structural modification validates vault boundaries, rejects symlinks & `..`, checks SHA-256 before writing, and saves a recovery copy via `trash::save_trash_copy`.
- `.context/` and `attachments/` are excluded from audits and operator sweeps.
- No secrets stored in SQLite, Markdown, or generated prompts.
- No remote LLM calls or private vault exfiltration without explicit user configuration.
- Zero modifications to `/home/gnx/Downloads/{setup,optimizer,operator}*`, original AppImage, or external Obsidian vaults.

---

## 6. Implementation Stages & Gates

- **Stage 0 (Current):** Repository & source audit, compatibility matrix, plan committed to `main`.
- **Stage 1:** `workspace_core.rs` + `setup_wizard.rs` + `SetupWizardModal.tsx` + tests + CI green.
- **Stage 2:** `optimizer.rs` (all 10 frameworks, backups, SHA guard, HTML report, history) + `OptimizerView.tsx` + tests + CI green.
- **Stage 3:** `operator_engine.rs` (SQLite persistence, prompt generator, scheduler, local workflows, permissions) + `OperatorsView.tsx` + tests + CI green.
- **Stage 4:** Unified navigation, cross-module triggers, end-to-end tests, updated docs, final CI verification & release report.
