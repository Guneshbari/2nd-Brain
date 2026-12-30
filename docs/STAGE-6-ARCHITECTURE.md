# Stage 6 — Shared AI Provider & Agent Execution Infrastructure

## Goal

Build a single, provider-independent agent execution runtime (`src-tauri/src/ai_runtime.rs`) shared by:

1. **Autonomous Knowledge Operators** (`operator_engine.rs`)
2. **Future Desktop Assistant** (in-app chat/command workflows)
3. **Future MCP Server / External Agent Clients** (scoped read/write tool calls over the vault)

## Security & Local-First Principles

- **Zero mandatory cloud accounts:** Deterministic local workflows continue to work 100% offline.
- **No plaintext secrets in SQLite:** `AiProviderConfig` stores only a `keychain_ref` pointing into the OS keychain (`keychain.rs`), never raw API keys.
- **Default-deny tool authorization:** Every tool call passes through `authorize_tool_call`, reusing `workspace_core::check_read_permission` and `workspace_core::check_write_permission`.
- **Approval gates:** Privileged or approval-required tool calls are rejected unless `approved == true`.
- **Explicit budgets & cancellation:** Every run tracks steps, tokens, estimated cost, timeout, and a cooperative `CancellationFlag`.
- **No fake AI:** Test doubles (`MockProvider`) live strictly under `#[cfg(test)]`. Production code never labels a deterministic workflow as AI-powered.

## Stage Roadmap

| Stage | Scope | Status |
| --- | --- | --- |
| **6.1** | Provider-independent interface (`ai_runtime.rs`), persistence schema (`ai_providers`, `agent_runs`, `agent_tool_calls`), tool authorization & budget guards | Implemented |
| **6.2** | Real HTTP adapters for OpenAI, Anthropic, Gemini, and Ollama using existing `reqwest` + `rustls` stack | Planned |
| **6.3** | Authorized vault tool executor (`search_notes`, `read_note`, `write_note`, `run_optimizer`) and MCP adapter layer | Planned |
| **6.4** | Opt-in AI-powered Operators with folder-scoped retrieval and explicit `execution_type: "ai_powered"` | Planned |
| **6.5** | Approval queue UI, live cancellation, cost/token observability, and `workspace_audit_log` correlation | Planned |
| **6.6** | Optional OS-level background scheduling (`systemd --user`, `launchd`, Task Scheduler) and crash recovery | Planned |
