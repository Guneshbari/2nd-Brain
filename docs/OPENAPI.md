# 2nd Brain — OpenAPI 3.1 Specification

The running Remote Access server serves its OpenAPI 3.1.0 specification dynamically at:

```text
GET http://<bindAddr>:<port>/api/v1/openapi.json
```

The specification declares:
- Server base URL (`http://<bindAddr>:<port>/api/v1`).
- `bearerAuth` HTTP bearer security scheme (`sb_...` scoped credentials).
- All `/api/v1` paths covering health, workspace context, folders, tags, audit, notes, projects, tasks, milestones, decisions, progress events, and session handoffs.

Unauthenticated discovery endpoints are limited to `/api/v1/health` and `/api/v1/openapi.json`.
