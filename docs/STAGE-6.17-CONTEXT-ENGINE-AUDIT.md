# Stage 6.17 — Context Engine Retrieval, Configurability & Token Budget Audit

**Baseline commit:** `9f797dcf86b68e25e922d45ab4d2c4e26c1449c1` (Stage 6.16, CI `52949235619`)  
**Audit type:** Evidence-only — no application source code was modified.

---

## Executive Summary

`src-tauri/src/context_engine.rs` already provides bounded JSON payload sizing (`max_bytes`), permission-filtered project note collection, provenance entries, and non-destructive truncation ordering (preserving `project_identity`, `project_status`, and `blockers`). This audit identifies the concrete gaps limiting retrieval quality and cross-transport parity:

| Priority | Finding | Location | Classification |
|---|---|---|---|
| **P1** | `STALE_THRESHOLD_MS` is hard-coded to 30 days (`30 * 24 * 3_600_000`); not caller-configurable. | `context_engine.rs:17` | VERIFIED |
| **P1** | No token estimate (`estimatedTokens`) and no optional `maxTokens` budget conversion. | `context_engine.rs:58-65` | VERIFIED |
| **P1** | Cross-transport `ContextOptions` asymmetry: REST hard-codes `ContextOptions::default()`; MCP omits `mode` and `historyLimit`; CLI omits `--max-notes` and `--history-limit`. | `remote_server.rs:1063`, `mcp_contract.rs:284`, `secondbrain.rs:465` | VERIFIED |
| **P1** | Related notes are collected in raw `index::list_tree` order and truncated from byte 0 (`chars().take(snippet_limit)`) — no recency sorting, no optional FTS5/query relevance ranking, and superseded decisions are always included by default. | `context_engine.rs:169-203` | VERIFIED |
| **P2** | `FreshnessInfo` checks `proj.updated_ms` only; does not surface latest handoff/activity timestamp or per-section staleness. | `context_engine.rs:50-55, 206-210` | VERIFIED |
| **P2** | Tracked Stage 6.16 hardening: `backup.rs` falls back to `"unknown"` if `ensure_sync_tables()` fails; Stage 6.16 wrappers in `src/api/ipc.ts` use `call<unknown>`. | `backup.rs`, `src/api/ipc.ts` | VERIFIED |

---

## 1. Cross-Transport `ContextOptions` Parity Matrix

| Option | `ContextOptions` struct | Desktop IPC | REST (`/projects/{id}/context`) | Canonical MCP | CLI |
|---|:---:|:---:|:---:|:---:|:---:|
| `mode` (`summary`/`detailed`) | YES | YES | **NO** (default only) | **NO** | YES (`--mode`) |
| `maxBytes` | YES | YES | **NO** | YES | YES (`--max-bytes`) |
| `maxNotes` | YES | YES | **NO** | YES | **NO** |
| `historyLimit` | YES | YES | **NO** | **NO** | **NO** |
| `staleAfterDays` | **NO** | **NO** | **NO** | **NO** | **NO** |
| `maxTokens` | **NO** | **NO** | **NO** | **NO** | **NO** |
| `query` (relevance filter) | **NO** | **NO** | **NO** | **NO** | **NO** |
| `includeSupersededDecisions` | **NO** | **NO** | **NO** | **NO** | **NO** |

---

## 2. Recommended Stage 6.17 Implementation Scope

1. **Configurable `ContextOptions` (additive, backward-compatible):**
   - `staleAfterDays: Option<u32>` (default `30`, clamped `1..3650`).
   - `maxTokens: Option<usize>` (deterministic conservative heuristic `~4 chars/token`, converted to byte budget alongside `maxBytes`).
   - `query: Option<String>` (optional relevance ranking for `related_knowledge`).
   - `includeSupersededDecisions: Option<bool>` (default `false` so agents prioritize active decisions without wasting budget, while preserving full history when requested).
2. **Deterministic Token Estimation & Freshness Metadata:**
   - Add `estimatedTokens` to `TruncationInfo` (clearly documented as a deterministic heuristic, not a model-specific tokenizer).
   - Expose `staleThresholdDays`, `latestActivityMs`, and `latestHandoffMs` on `FreshnessInfo`.
3. **Ranked Related-Knowledge Retrieval:**
   - Sort candidate project Markdown notes deterministically by: (a) query match score (case-insensitive term hits in title/path/excerpt when `query` is provided), then (b) most recent `mtime`, then (c) path tie-breaker.
4. **Full Cross-Transport Parity:**
   - Wire all `ContextOptions` consistently across Desktop IPC, REST query parameters, Canonical MCP (`mcp_contract.rs`), and CLI (`secondbrain.rs`).
5. **Fold in the two tracked Stage 6.16 hardening items:**
   - Fail `backup::create_backup` explicitly instead of writing `"unknown"` for `vault_id`.
   - Replace `call<unknown>` on Stage 6.16 backup/integrity wrappers in `src/api/ipc.ts` with explicit shared TypeScript interfaces.
