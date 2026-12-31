# 2nd Brain — OpenAPI 3.1 Specification

The running Remote Access server serves its OpenAPI 3.1.0 specification dynamically at:

```text
GET http://<bindAddr>:<port>/api/v1/openapi.json
```

The specification declares:
- Server base URL (`http://<bindAddr>:<port>/api/v1`).
- `bearerAuth` HTTP bearer security scheme (`sb_...` scoped credentials).
- All `/api/v1` paths covering health, OpenAPI discovery, workspace context, folders (`GET/POST`), tags, audit, notes (`GET/POST/PUT/DELETE`, `search`, `read`, `append`, `move`, `rename`, `metadata`, `backlinks`, `graph`), projects (`GET/POST`, `{id}`, `context`, `status`, `archive`), tasks (`GET/POST`, `{taskId}` `PUT/DELETE`, `status`), milestones (`GET/POST`, `{milestoneId}/status`), decisions (`GET/POST`, `{decisionId}/supersede`), activity/progress, session handoffs (`handoff`, `handoffs`), and universal synchronization (`sync/status`, `sync/changes`, `sync/conflicts`, `sync/conflicts/{conflictId}`, `resolve`).

Unauthenticated discovery endpoints are limited to `/api/v1/health` and `/api/v1/openapi.json`.

Contract parity against a live server can be verified with:

```bash
python3 scripts/validate_interop.py --skip-stdio --base-url http://127.0.0.1:47821 --token sb_<secret>
```
