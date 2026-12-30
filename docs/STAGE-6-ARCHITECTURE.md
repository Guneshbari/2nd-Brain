# Stage 6 — External-Agent-First Knowledge Infrastructure Architecture

## Architectural Decision (Stage 6.2.1)

**2nd Brain stores, indexes, secures, and exposes knowledge.**
**External AI agents** (Claude, Codex, Gemini CLI, Antigravity, and any MCP-compatible client) perform all reasoning and model execution using their own supported environments and credentials.

### Non-Negotiable Invariants

1. **No embedded LLM execution:** 2nd Brain never runs model completions, streams model tokens, discovers provider models, or tests provider connections.
2. **No consumer OAuth reuse:** 2nd Brain never reuses Antigravity, Gemini CLI, Claude, or other consumer app credentials/entitlements.
3. **Deterministic offline core:** Setup, Optimizer, and built-in Operators run 100% locally with zero remote credentials.
4. **Shared security primitives:** External agents authenticate via `AgentPrincipal` and are governed by `authorize_tool_call`, `ExecutionBudget`, `CancellationFlag`, `workspace_core` path/scope checks, and `workspace_audit_log`.
5. **Non-destructive legacy compatibility:** Any pre-existing `ai_providers` SQLite rows or OS keychain entries from earlier Stage 6.1/6.2 prototypes are left untouched and never automatically deleted.

## Roadmap

| Stage | Scope | Status |
| --- | --- | --- |
| **6.2.1** | Remove embedded provider execution (`ai_providers.rs`, `ai_*` commands/IPC); retain reusable external-agent security primitives in `ai_runtime.rs` | Implemented |
| **6.3.1** | Shared transport-independent Knowledge API (`src-tauri/src/knowledge_api.rs`) with `AgentPrincipal`, optimistic concurrency, and refactored Tauri wrappers | Next |
| **6.3.2** | Structured Project Intelligence & Progress Management (Markdown canonical + SQLite derived indexes) | Planned |
| **6.3.3** | Deterministic Project Context Retrieval & Session Handoffs | Planned |
| **6.4** | Headless Universal MCP Server (`secondbrain-mcp` stdio executable) | Planned |
| **6.5** | Portable `2nd-brain` Agent Skill, CLI, and multi-agent compatibility testing | Planned |
| **6.6** | REST/OpenAPI, authenticated Streamable HTTP MCP, and credential revocation | Planned |
| **6.7** | Complete native Setup onboarding, Optimizer workflows, and Operator orchestration | Planned |
| **6.8** | Dedicated project dashboard, workspace intelligence, and agent activity timeline | Planned |
