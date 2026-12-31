# 2nd Brain — REST API (`/api/v1`)

Versioned, scoped HTTP/1.1 interoperability API over the shared `KnowledgeService`, `projects`, `context_engine`, and `knowledge_sync` layers.

> Disabled by default. Binds to `127.0.0.1:47821` (plain HTTP). For remote deployments, terminate TLS externally (Caddy, nginx, or Tailscale). Forwarded headers (`X-Forwarded-For`, `X-Forwarded-Proto`, `Forwarded`) are ignored for rate limiting and TLS reporting.

## Authentication & Errors

All protected endpoints require a scoped agent bearer token:

```http
Authorization: Bearer sb_<secret>
```

Tokens are issued in **Remote Access** inside the desktop app, stored as SHA-256 hashes only, and enforce independent `readFolders` and `writeFolders` scopes.

Common HTTP statuses: `200 OK`, `201 Created`, `400 Bad Request`, `401 Unauthorized`, `403 Forbidden`, `404 Not Found`, `409 Conflict` (optimistic concurrency mismatch; conflict persisted to `knowledge_sync_conflicts`), `413 Payload Too Large`, `429 Too Many Requests`.

## Endpoints (OpenAPI 3.1.0 — 38 operations across 32 path templates)

### Discovery (unauthenticated)
- `GET /api/v1/health` — liveness check (`{ status, version, tls, modelExecution }`).
- `GET /api/v1/openapi.json` — live OpenAPI 3.1.0 specification.

### Workspace & Audit
- `GET /api/v1/workspace/context` — accessible workspace summary and backend-derived task totals.
- `GET /api/v1/folders?parent=...` — list authorized folders.
- `POST /api/v1/folders` — create folder (`{ relPath }`).
- `GET /api/v1/tags` — list vault tags.
- `GET /api/v1/audit?limit=50` — scoped audit history (never contains secrets).

### Notes & Relationships
- `GET /api/v1/notes?folder=...` — list authorized notes.
- `GET /api/v1/notes/search?q=...&limit=20` — FTS5 search across authorized notes.
- `GET /api/v1/notes/read?path=...` — read note with SHA-256 hash.
- `GET /api/v1/notes/metadata?path=...` — indexed note metadata and SHA-256.
- `GET /api/v1/notes/backlinks?path=...` — notes linking to the target note.
- `GET /api/v1/notes/graph?path=...` — authorized graph context (omit `path` for vault subgraph).
- `POST /api/v1/notes` — create note (`{ relPath, content }`).
- `PUT /api/v1/notes` — update note (`{ relPath, content, expectedSha256? }`).
- `POST /api/v1/notes/append` — append text (`{ relPath, addition, expectedSha256? }`).
- `POST /api/v1/notes/move` — move note (`{ srcRelPath, dstRelPath }`).
- `POST /api/v1/notes/rename` — rename note (`{ srcRelPath, dstRelPath }`).
- `DELETE /api/v1/notes?path=...&approved=true` — Trash recovery + delete (requires `approved=true`).

### Projects, Tasks, Milestones, Decisions & Handoffs
- `GET /api/v1/projects` / `POST /api/v1/projects` — list / create canonical projects.
- `GET /api/v1/projects/{id}` — get project details.
- `GET /api/v1/projects/{id}/context` — bounded, provenance-annotated project context.
- `PUT /api/v1/projects/{id}/status` — update status (`{ status, expectedVersion? }`).
- `POST /api/v1/projects/{id}/archive` — archive project (preserves history & snapshot).
- `GET /api/v1/projects/{id}/tasks` / `POST /api/v1/projects/{id}/tasks` — list / create tasks.
- `PUT /api/v1/projects/{id}/tasks/{taskId}` — edit task (`{ title?, description?, priority?, milestoneId?, expectedVersion? }`).
- `DELETE /api/v1/projects/{id}/tasks/{taskId}?approved=true&expectedVersion=...` — approval-gated task deletion.
- `PUT /api/v1/projects/{id}/tasks/{taskId}/status` — transition task status (`{ status, expectedVersion? }`).
- `GET /api/v1/projects/{id}/milestones` / `POST /api/v1/projects/{id}/milestones` — list / create milestones.
- `PUT /api/v1/projects/{id}/milestones/{milestoneId}/status` — transition milestone status (`planned | in_progress | completed | cancelled`).
- `GET /api/v1/projects/{id}/decisions` / `POST /api/v1/projects/{id}/decisions` — list / record decisions.
- `POST /api/v1/projects/{id}/decisions/{decisionId}/supersede` — supersede active decision with linked replacement (`{ title, decision, rationale?, alternatives?, consequences? }`).
- `GET /api/v1/projects/{id}/activity` / `POST /api/v1/projects/{id}/progress` — list / record progress events.
- `GET /api/v1/projects/{id}/handoff` / `POST /api/v1/projects/{id}/handoff` — get latest / create session handoff.
- `GET /api/v1/projects/{id}/handoffs?limit=50` — list newest-first session handoff history.

### Universal Synchronization & Conflicts
- `GET /api/v1/sync/status` — high-watermark, unresolved conflict count, and agent contributions.
- `GET /api/v1/sync/changes?since=...&limit=50&highWatermark=...` — permission-filtered incremental change stream.
- `GET /api/v1/sync/conflicts?status=...&limit=50` — list persisted synchronization conflicts.
- `GET /api/v1/sync/conflicts/{conflictId}` — conflict details.
- `POST /api/v1/sync/conflicts/{conflictId}/resolve` — explicit resolution (`{ strategy: "accept_canonical" | "reapplied" | "replaced" | "dismissed", expectedActualRev? }`).
