# 2nd Brain — REST API (`/api/v1`)

Versioned, scoped HTTP/1.1 interoperability API over the shared `KnowledgeService`, `projects`, and `context_engine`.

> Disabled by default. Binds to `127.0.0.1:47821` (plain HTTP). For remote deployments, terminate TLS with a reverse proxy (Caddy, nginx, or Tailscale).

## Authentication

All protected endpoints require a scoped agent bearer token:

```http
Authorization: Bearer sb_<secret>
```

Tokens are issued in **Remote Access** inside the desktop app, stored as SHA-256 hashes only, and enforce independent `readFolders` and `writeFolders` scopes.

## Endpoints

- `GET /api/v1/health` — unauthenticated liveness check (`{ status, version, tls, modelExecution }`).
- `GET /api/v1/openapi.json` — unauthenticated OpenAPI 3.1.0 specification.
- `GET /api/v1/workspace/context` — accessible workspace summary & backend-derived task totals.
- `GET /api/v1/folders?parent=...` — authorized folders.
- `GET /api/v1/tags` — vault tags.
- `GET /api/v1/audit?limit=50` — scoped audit history (never contains secrets).
- `GET /api/v1/notes?folder=...` — list authorized notes.
- `GET /api/v1/notes/search?q=...&limit=20` — FTS5 search across authorized notes.
- `GET /api/v1/notes/read?path=...` — read note with SHA-256 hash.
- `POST /api/v1/notes` — create note (`{ relPath, content }`).
- `PUT /api/v1/notes` — update note (`{ relPath, content, expectedSha256? }`).
- `POST /api/v1/notes/append` — append text (`{ relPath, addition, expectedSha256? }`).
- `GET /api/v1/projects`, `POST /api/v1/projects`, `GET /api/v1/projects/{id}`, `GET /api/v1/projects/{id}/context`, `PUT /api/v1/projects/{id}/status`.
- `GET/POST /api/v1/projects/{id}/tasks`, `PUT /api/v1/projects/{id}/tasks/{taskId}/status`.
- `GET/POST /api/v1/projects/{id}/milestones`, `GET/POST /api/v1/projects/{id}/decisions`.
- `GET /api/v1/projects/{id}/activity`, `POST /api/v1/projects/{id}/progress`.
- `GET/POST /api/v1/projects/{id}/handoff`.
- `GET /api/v1/sync/status`, `GET /api/v1/sync/changes?since=...&limit=...`, `GET /api/v1/sync/conflicts`, `GET /api/v1/sync/conflicts/{conflictId}`, `POST /api/v1/sync/conflicts/{conflictId}/resolve`.
