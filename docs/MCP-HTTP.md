# 2nd Brain — Authenticated MCP Streamable HTTP (`/mcp`)

Remote MCP Streamable HTTP exposes the **exact same 16 knowledge tools** as the local stdio MCP server (`secondbrain-mcp`) over the shared `KnowledgeService`, `projects`, and `context_engine`.

## Endpoint

- `POST /mcp` — JSON-RPC 2.0 requests and notifications (notifications return `202 Accepted`).
- `DELETE /mcp` — closes the session identified by `Mcp-Session-Id`.
- `GET /mcp` — returns `405 Method Not Allowed` (use `POST`).

## Authentication

Every `/mcp` request requires:

```http
Authorization: Bearer sb_<secret>
Content-Type: application/json
```

On `initialize`, the server returns an `Mcp-Session-Id` response header.

## Client Configuration Example

```json
{
  "mcpServers": {
    "2nd-brain": {
      "url": "http://127.0.0.1:47821/mcp",
      "transport": "streamable-http",
      "headers": {
        "Authorization": "Bearer <YOUR_SB_TOKEN>"
      }
    }
  }
}
```

For remote/LAN access, terminate TLS in front of 2nd Brain (Caddy, nginx, or Tailscale) and keep 2nd Brain bound to `127.0.0.1`.
