# 2nd Brain — External Agent Integration

Connect any compatible external agent to 2nd Brain via MCP stdio (`secondbrain-mcp`) or the headless CLI (`secondbrain`).

## MCP stdio Configuration Example

```json
{
  "mcpServers": {
    "secondbrain": {
      "command": "/path/to/secondbrain-mcp",
      "args": [
        "--vault", "/path/to/your/vault",
        "--agent-id", "external-agent",
        "--read-folders", "Projects,Daily",
        "--write-folders", "Projects"
      ]
    }
  }
}
```

## Pairing with the Agent Skill

Install `skills/2nd-brain/SKILL.md` into your agent's supported skill directory (`.agents/skills/2nd-brain/SKILL.md` or `.claude/skills/2nd-brain/SKILL.md`).

## Native Setup, Optimizer & Operator Handoffs

- **Setup** initializes structured local vault folders/guides (`setup-state.json` resumable state, explicit conflict handling, Trash-backed overwrites).
- **Optimizer** runs 10 deterministic audit frameworks locally and gates safe fixes behind explicit user approval.
- **Operators** execute deterministic local workflows while the desktop app is open and expose copyable **Handoff spec** prompts so external agents (Claude, Codex, Antigravity, Gemini CLI) can perform any reasoning or edits externally.

No API keys, consumer OAuth tokens, or cloud services are required by 2nd Brain.

## Remote Access (REST/OpenAPI & MCP Streamable HTTP)

For remote or HTTP-based agents, enable **Remote Access** inside the desktop app (disabled by default, localhost-only by default):
- REST API & OpenAPI 3.1: `docs/REST-API.md`, `docs/OPENAPI.md`
- MCP Streamable HTTP: `docs/MCP-HTTP.md`
- Security & TLS reverse-proxy guidance: `docs/REMOTE-ACCESS-SECURITY.md`
