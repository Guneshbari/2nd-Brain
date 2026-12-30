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

No API keys, consumer OAuth tokens, or cloud services are required by 2nd Brain.
