# 2nd Brain — Authenticated MCP Streamable HTTP (`/mcp`)

Remote MCP Streamable HTTP exposes the **exact same 21 knowledge & synchronization tools** as the local stdio MCP server (`secondbrain-mcp`) over the shared `KnowledgeService`, `projects`, `context_engine`, and `knowledge_sync`.

## Supported Protocol Revision

- **Streamable HTTP:** `2025-03-26` (returned on `initialize` in both the JSON result and `MCP-Protocol-Version` response header).
- Any request supplying an unsupported `MCP-Protocol-Version` header is rejected with `400 Bad Request`.
- Sessions are **credential-bound** with a 1-hour idle TTL: non-`initialize` requests must include `Mcp-Session-Id`; cross-credential access/deletion returns `403 Forbidden`; unknown, expired, or deleted sessions return `404 Not Found`.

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
