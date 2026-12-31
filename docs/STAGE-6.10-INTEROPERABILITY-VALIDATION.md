# Stage 6.10 — Universal Agent Interoperability, External Client Validation & Production Readiness

## Scope & Results

| Work package | Scope | Status |
|---|---|---|
| **6.10A** | Independent external MCP client validation (stdio + Streamable HTTP `2025-03-26`) | **VERIFIED** (automated Python stdlib client) |
| **6.10B** | Complete REST/OpenAPI 3.1.0 contract validation (all 26 documented paths) | **VERIFIED** (automated Python stdlib client) |
| **6.10C** | Concurrent multi-agent sync, monotonic cursor pagination, conflict & isolation testing | **VERIFIED** (`concurrent_multi_agent_sync_and_conflict_integrity`) |
| **6.10D** | Reverse-proxy TLS termination & forwarded-header trust boundary validation | **VERIFIED** (`rcgen` + `tokio-rustls` loopback proxy test) |
| **6.10E** | Rollback-failure injection, explicit error reporting & startup reconciliation | **VERIFIED** (`rollback_failure_is_reported_and_startup_reconciliation_repairs_divergence`) |
| **Optional** | `default-run = "second-brain-desktop"` in `src-tauri/Cargo.toml` | **APPLIED** |

No new Cargo or npm dependencies were added. No embedded LLM execution, model-provider adapters, or consumer AI OAuth credentials were introduced.

## External Client Compatibility Matrix

Automated validation is explicitly separated from manual proprietary-client certification:

| Client / Tool | Status | Evidence |
|---|---|---|
| Python stdlib stdio MCP client (`scripts/validate_interop.py`) | **VERIFIED** | `initialize`, `notifications/initialized`, `tools/list` (21 tools), `resources/list`, `prompts/list`, scoped CRUD, permission denial, `sync_status` |
| Python stdlib HTTP client (`scripts/validate_interop.py`) | **VERIFIED** | All 26 OpenAPI 3.1.0 paths, `bearerAuth`, 401/409 handling, conflict resolution, MCP Streamable HTTP `2025-03-26` session create/use/delete (`404` on reuse) |
| Official `mcp` Python/Node SDK packages | **NOT AVAILABLE** | Not installed in the test environment (no third-party packages added) |
| Claude Desktop | **NOT AVAILABLE** | Not installed on host (`claude: NOT FOUND`) |
| Codex CLI / Desktop | **NOT AVAILABLE** | Not installed on host (`codex: NOT FOUND`) |
| Gemini CLI | **NOT AVAILABLE** | Not installed on host (`gemini: NOT FOUND`) |
| Caddy / nginx binaries | **NOT AVAILABLE** | Not installed on host; TLS termination tested with `rcgen` + `tokio-rustls` |

## Findings Fixed During Stage 6.10

1. **Cross-transport MCP argument mismatch (`remote_server.rs`):** HTTP MCP note tools required `relPath` while stdio MCP (`secondbrain-mcp.rs`) uses `path`. HTTP MCP `secondbrain_{read,create,update,append}_note` now accept both `relPath` and `path`.
2. **CORS preflight header (`remote_server.rs`):** Added `MCP-Protocol-Version` to `Access-Control-Allow-Headers` on `OPTIONS` responses.
3. **Silent secondary rollback errors (`knowledge_api.rs`):** `create_note` and `update_note` previously discarded cleanup errors with `let _ =`. Secondary failures during `remove_file`, `index::delete_note`, `atomic_write_bytes`, or `index::index_single_note` are now logged via `log::error!` and appended to the returned `KnowledgeError::Database` message.

## Rollback-Failure & Startup Reconciliation Guarantees (6.10E)

- **Tested and verified:**
  - When `knowledge_change_log` insert fails AND `index::delete_note` fails during `create_note` rollback, the error explicitly includes `rollback failed` and the failing step; running `index::index_vault` on reopen prunes the orphaned ghost index row whose file was removed.
  - When `knowledge_change_log` insert fails AND `index::index_single_note` fails during `update_note` rollback, the original file bytes are preserved on disk, the error explicitly reports the secondary re-index failure, and running `index::index_vault` on reopen restores the index SHA-256 to match disk.
- **Not guaranteed:**
  - If the filesystem write/restore itself fails during rollback (e.g. disk full or I/O error), on-disk bytes may reflect the partially applied write until external recovery.
  - `index::index_vault` reconciles Markdown files and the SQLite search/metadata index; it does not retroactively fabricate missing `knowledge_change_log` entries.

## Reverse-Proxy TLS Termination (6.10D)

The built-in server binds to loopback (`127.0.0.1:47821`) over plain HTTP/1.1 by default. It intentionally **ignores** `X-Forwarded-For`, `X-Forwarded-Proto`, `X-Forwarded-Host`, and `Forwarded`:
- Rate limiting keys off the actual TCP `peer.ip()` so untrusted clients cannot bypass limits by rotating spoofed headers.
- `/api/v1/health` reports `tls: false` accurately regardless of spoofed `X-Forwarded-Proto`.

For remote access, terminate TLS externally and forward `Authorization`, `Mcp-Session-Id`, and `MCP-Protocol-Version`:

```caddyfile
notes.example.internal {
    reverse_proxy 127.0.0.1:47821
}
```

```nginx
server {
    listen 443 ssl;
    server_name notes.example.internal;
    # ssl_certificate / ssl_certificate_key ...

    location / {
        proxy_pass http://127.0.0.1:47821;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header Authorization $http_authorization;
        proxy_set_header Mcp-Session-Id $http_mcp_session_id;
        proxy_set_header MCP-Protocol-Version $http_mcp_protocol_version;
    }
}
```

## Running the External Validator

```bash
# Stdio MCP transport
cargo build --manifest-path src-tauri/Cargo.toml --bin secondbrain-mcp
python3 scripts/validate_interop.py

# Live REST/OpenAPI 3.1 + Streamable HTTP MCP (against an enabled server)
python3 scripts/validate_interop.py --skip-stdio --base-url http://127.0.0.1:47821 --token sb_<secret>
```
