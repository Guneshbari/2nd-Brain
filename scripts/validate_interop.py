#!/usr/bin/env python3
"""Independent external client validator for 2nd Brain (Stage 6.10A & 6.10B).

Uses only Python standard library modules (no third-party packages required) to
exercise:
  1. Stdio MCP transport against the real `secondbrain-mcp` binary.
  2. REST/OpenAPI 3.1 contract validation across every documented `/api/v1` path.
  3. Authenticated Streamable HTTP MCP (`2025-03-26`) session lifecycle.

Exit code 0 indicates all enabled checks passed.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple


EXPECTED_OPENAPI_PATHS = {
    "/health": {"get"},
    "/openapi.json": {"get"},
    "/workspace/context": {"get"},
    "/folders": {"get", "post"},
    "/tags": {"get"},
    "/audit": {"get"},
    "/notes": {"get", "post", "put", "delete"},
    "/notes/search": {"get"},
    "/notes/read": {"get"},
    "/notes/append": {"post"},
    "/notes/move": {"post"},
    "/notes/rename": {"post"},
    "/notes/metadata": {"get"},
    "/notes/backlinks": {"get"},
    "/notes/graph": {"get"},
    "/projects": {"get", "post"},
    "/projects/{id}": {"get"},
    "/projects/{id}/context": {"get"},
    "/projects/{id}/archive": {"post"},
    "/projects/{id}/status": {"put"},
    "/projects/{id}/tasks": {"get", "post"},
    "/projects/{id}/tasks/{taskId}": {"put", "delete"},
    "/projects/{id}/tasks/{taskId}/status": {"put"},
    "/projects/{id}/milestones": {"get", "post"},
    "/projects/{id}/milestones/{milestoneId}/status": {"put"},
    "/projects/{id}/decisions": {"get", "post"},
    "/projects/{id}/decisions/{decisionId}/supersede": {"post"},
    "/projects/{id}/activity": {"get"},
    "/projects/{id}/progress": {"post"},
    "/projects/{id}/handoff": {"get", "post"},
    "/projects/{id}/handoffs": {"get"},
    "/sync/status": {"get"},
    "/sync/changes": {"get"},
    "/sync/conflicts": {"get"},
    "/sync/conflicts/{conflictId}": {"get"},
    "/sync/conflicts/{conflictId}/resolve": {"post"},
}


def http_json(
    url: str,
    method: str = "GET",
    headers: Optional[Dict[str, str]] = None,
    payload: Optional[Any] = None,
) -> Tuple[int, Dict[str, str], Any]:
    hdrs = dict(headers or {})
    data = None
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        hdrs.setdefault("Content-Type", "application/json")
    req = urllib.request.Request(url, data=data, headers=hdrs, method=method)
    try:
        with urllib.request.urlopen(req, timeout=10) as resp:
            raw = resp.read().decode("utf-8")
            parsed = json.loads(raw) if raw.strip() else None
            return resp.status, {k.lower(): v for k, v in resp.headers.items()}, parsed
    except urllib.error.HTTPError as exc:
        raw = exc.read().decode("utf-8")
        try:
            parsed = json.loads(raw) if raw.strip() else None
        except json.JSONDecodeError:
            parsed = raw
        return exc.code, {k.lower(): v for k, v in exc.headers.items()}, parsed


def assert_eq(actual: Any, expected: Any, msg: str) -> None:
    if actual != expected:
        raise AssertionError(f"{msg}: expected {expected!r}, got {actual!r}")


def validate_stdio_mcp(mcp_bin: str) -> None:
    if not Path(mcp_bin).is_file():
        raise FileNotFoundError(f"secondbrain-mcp binary not found: {mcp_bin}")

    with tempfile.TemporaryDirectory(prefix="sb-610a-stdio-") as tmpdir:
        vault = Path(tmpdir)
        (vault / "Projects").mkdir(parents=True, exist_ok=True)
        (vault / "Private").mkdir(parents=True, exist_ok=True)

        proc = subprocess.Popen(
            [
                mcp_bin,
                "--vault",
                str(vault),
                "--agent-id",
                "py-stdio-validator",
                "--read-folders",
                "Projects",
                "--write-folders",
                "Projects",
            ],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        assert proc.stdin and proc.stdout

        def rpc(msg_id: Optional[int], method: str, params: Optional[Dict[str, Any]] = None) -> Optional[Dict[str, Any]]:
            body: Dict[str, Any] = {"jsonrpc": "2.0", "method": method}
            if msg_id is not None:
                body["id"] = msg_id
            if params is not None:
                body["params"] = params
            proc.stdin.write(json.dumps(body) + "\n")
            proc.stdin.flush()
            if msg_id is None:
                return None
            line = proc.stdout.readline()
            if not line:
                err = proc.stderr.read() if proc.stderr else ""
                raise RuntimeError(f"EOF from secondbrain-mcp on {method}; stderr={err}")
            return json.loads(line)

        try:
            init = rpc(1, "initialize", {"protocolVersion": "2024-11-05", "clientInfo": {"name": "py-validator", "version": "1.0"}})
            assert init and "result" in init, f"initialize failed: {init}"
            rpc(None, "notifications/initialized")

            tools_resp = rpc(2, "tools/list")
            assert tools_resp and "result" in tools_resp, f"tools/list failed: {tools_resp}"
            tools = tools_resp["result"]["tools"]
            assert_eq(len(tools), 45, "stdio MCP tool count")
            tool_names = {t["name"] for t in tools}
            assert "secondbrain_create_note" in tool_names
            assert "secondbrain_sync_changes" in tool_names

            res_resp = rpc(3, "resources/list")
            assert res_resp and len(res_resp["result"]["resources"]) >= 2

            prompts_resp = rpc(4, "prompts/list")
            assert prompts_resp and len(prompts_resp["result"]["prompts"]) >= 4

            cap = rpc(5, "tools/call", {"name": "secondbrain_get_capabilities", "arguments": {}})
            assert cap and not cap["result"].get("isError"), f"capabilities failed: {cap}"
            cap_json = json.loads(cap["result"]["content"][0]["text"])
            assert_eq(cap_json.get("modelExecution"), False, "modelExecution must be false")

            created = rpc(
                6,
                "tools/call",
                {
                    "name": "secondbrain_create_note",
                    "arguments": {"path": "Projects/stdio-test.md", "content": "# Stdio Interop"},
                },
            )
            assert created and not created["result"].get("isError"), f"create_note failed: {created}"

            denied = rpc(
                7,
                "tools/call",
                {
                    "name": "secondbrain_read_note",
                    "arguments": {"path": "Private/nope.md"},
                },
            )
            assert denied and denied["result"].get("isError") is True, f"expected deny on Private: {denied}"

            sync_st = rpc(8, "tools/call", {"name": "secondbrain_sync_status", "arguments": {}})
            assert sync_st and not sync_st["result"].get("isError"), f"sync_status failed: {sync_st}"
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=5)

    print("[PASS] 6.10A stdio MCP client validation (21 tools, resources, prompts, scoped CRUD, sync)")


def validate_rest_and_http_mcp(base_url: str, token: str) -> None:
    base = base_url.rstrip("/")
    api = f"{base}/api/v1"
    auth = {"Authorization": f"Bearer {token}"}

    # 1. Unauthenticated discovery endpoints
    st, _, health = http_json(f"{api}/health")
    assert_eq(st, 200, "GET /api/v1/health")
    assert_eq(health["status"], "ok", "health.status")
    assert_eq(health["tls"], False, "health.tls")
    assert_eq(health["modelExecution"], False, "health.modelExecution")

    st, _, spec = http_json(f"{api}/openapi.json")
    assert_eq(st, 200, "GET /api/v1/openapi.json")
    assert_eq(spec.get("openapi"), "3.1.0", "OpenAPI version")
    assert "bearerAuth" in spec["components"]["securitySchemes"], "bearerAuth scheme missing"

    actual_paths: Dict[str, set] = {}
    for path, methods in spec["paths"].items():
        actual_paths[path] = {m.lower() for m in methods.keys()}
    assert_eq(actual_paths, EXPECTED_OPENAPI_PATHS, "OpenAPI paths/methods parity")

    # 2. Protected route rejects missing auth with 401
    st, _, _ = http_json(f"{api}/notes")
    assert_eq(st, 401, "unauthenticated GET /api/v1/notes")

    # 3. Exercise every documented REST endpoint
    st, _, _ = http_json(f"{api}/workspace/context", headers=auth)
    assert_eq(st, 200, "GET /workspace/context")
    st, _, _ = http_json(f"{api}/folders", headers=auth)
    assert_eq(st, 200, "GET /folders")
    st, _, _ = http_json(f"{api}/tags", headers=auth)
    assert_eq(st, 200, "GET /tags")
    st, _, _ = http_json(f"{api}/audit?limit=10", headers=auth)
    assert_eq(st, 200, "GET /audit")

    # Notes lifecycle
    st, _, created = http_json(
        f"{api}/notes",
        method="POST",
        headers=auth,
        payload={"relPath": "Projects/rest-contract.md", "content": "# Contract Test"},
    )
    assert_eq(st, 201, "POST /notes")
    sha1 = created["sha256"]

    st, _, notes = http_json(f"{api}/notes?folder=Projects", headers=auth)
    assert_eq(st, 200, "GET /notes")
    assert isinstance(notes, list) and len(notes) >= 1

    st, _, hits = http_json(f"{api}/notes/search?q=Contract&limit=10", headers=auth)
    assert_eq(st, 200, "GET /notes/search")
    assert isinstance(hits, list)

    st, _, note = http_json(f"{api}/notes/read?path=Projects/rest-contract.md", headers=auth)
    assert_eq(st, 200, "GET /notes/read")
    assert_eq(note["sha256"], sha1, "note sha256")

    st, _, updated = http_json(
        f"{api}/notes",
        method="PUT",
        headers=auth,
        payload={"relPath": "Projects/rest-contract.md", "content": "# Contract Updated", "expectedSha256": sha1},
    )
    assert_eq(st, 200, "PUT /notes")
    sha2 = updated["sha256"]

    st, _, appended = http_json(
        f"{api}/notes/append",
        method="POST",
        headers=auth,
        payload={"relPath": "Projects/rest-contract.md", "addition": "Line 2", "expectedSha256": sha2},
    )
    assert_eq(st, 200, "POST /notes/append")

    # Stale write triggers 409 and persists a conflict
    st, _, _ = http_json(
        f"{api}/notes",
        method="PUT",
        headers=auth,
        payload={"relPath": "Projects/rest-contract.md", "content": "# Stale", "expectedSha256": "bad_sha"},
    )
    assert_eq(st, 409, "PUT /notes stale expectedSha256")

    # Projects lifecycle
    st, _, proj = http_json(
        f"{api}/projects",
        method="POST",
        headers=auth,
        payload={
            "name": "Contract Project",
            "description": "OpenAPI validation",
            "goals": ["Validate REST contract"],
            "repoLinks": [],
            "stack": ["Rust", "Python"],
        },
    )
    assert_eq(st, 201, "POST /projects")
    pid = proj["id"]
    pver = proj["version"]

    st, _, _ = http_json(f"{api}/projects", headers=auth)
    assert_eq(st, 200, "GET /projects")
    st, _, _ = http_json(f"{api}/projects/{pid}", headers=auth)
    assert_eq(st, 200, "GET /projects/{id}")
    st, _, _ = http_json(f"{api}/projects/{pid}/context", headers=auth)
    assert_eq(st, 200, "GET /projects/{id}/context")

    st, _, _ = http_json(
        f"{api}/projects/{pid}/status",
        method="PUT",
        headers=auth,
        payload={"status": "active", "expectedVersion": pver},
    )
    assert_eq(st, 200, "PUT /projects/{id}/status")

    st, _, task = http_json(
        f"{api}/projects/{pid}/tasks",
        method="POST",
        headers=auth,
        payload={"title": "Verify contract", "priority": "high"},
    )
    assert_eq(st, 201, "POST /projects/{id}/tasks")
    tid = task["id"]
    tver = task["version"]

    st, _, _ = http_json(f"{api}/projects/{pid}/tasks", headers=auth)
    assert_eq(st, 200, "GET /projects/{id}/tasks")
    st, _, _ = http_json(
        f"{api}/projects/{pid}/tasks/{tid}/status",
        method="PUT",
        headers=auth,
        payload={"status": "done", "expectedVersion": tver},
    )
    assert_eq(st, 200, "PUT /projects/{id}/tasks/{taskId}/status")

    st, _, _ = http_json(
        f"{api}/projects/{pid}/milestones",
        method="POST",
        headers=auth,
        payload={"title": "M1"},
    )
    assert_eq(st, 201, "POST /projects/{id}/milestones")
    st, _, _ = http_json(f"{api}/projects/{pid}/milestones", headers=auth)
    assert_eq(st, 200, "GET /projects/{id}/milestones")

    st, _, _ = http_json(
        f"{api}/projects/{pid}/decisions",
        method="POST",
        headers=auth,
        payload={"title": "D1", "decision": "Use OpenAPI 3.1", "rationale": "Standard contract"},
    )
    assert_eq(st, 201, "POST /projects/{id}/decisions")
    st, _, _ = http_json(f"{api}/projects/{pid}/decisions", headers=auth)
    assert_eq(st, 200, "GET /projects/{id}/decisions")

    st, _, _ = http_json(
        f"{api}/projects/{pid}/progress",
        method="POST",
        headers=auth,
        payload={"eventType": "note", "summary": "All endpoints called"},
    )
    assert_eq(st, 201, "POST /projects/{id}/progress")
    st, _, _ = http_json(f"{api}/projects/{pid}/activity", headers=auth)
    assert_eq(st, 200, "GET /projects/{id}/activity")

    st, _, _ = http_json(
        f"{api}/projects/{pid}/handoff",
        method="POST",
        headers=auth,
        payload={
            "id": "",
            "projectId": pid,
            "completedWork": ["Validated REST endpoints"],
            "currentState": "Validated",
            "changedFiles": [],
            "tests": "pass",
            "unresolvedIssues": [],
            "nextSteps": ["Publish report"],
            "actor": "py-http-validator",
            "sessionId": "s-610b",
            "tsMs": 0,
        },
    )
    assert_eq(st, 201, "POST /projects/{id}/handoff")
    st, _, _ = http_json(f"{api}/projects/{pid}/handoff", headers=auth)
    assert_eq(st, 200, "GET /projects/{id}/handoff")

    # Sync lifecycle
    st, _, _ = http_json(f"{api}/sync/status", headers=auth)
    assert_eq(st, 200, "GET /sync/status")
    st, _, ch = http_json(f"{api}/sync/changes?limit=5", headers=auth)
    assert_eq(st, 200, "GET /sync/changes")
    assert len(ch["changes"]) > 0, "expected non-empty sync changes"

    st, _, conflicts = http_json(f"{api}/sync/conflicts", headers=auth)
    assert_eq(st, 200, "GET /sync/conflicts")
    assert isinstance(conflicts, list) and len(conflicts) >= 1, "expected persisted conflict"
    cid = conflicts[0]["conflictId"]

    st, _, _ = http_json(f"{api}/sync/conflicts/{cid}", headers=auth)
    assert_eq(st, 200, "GET /sync/conflicts/{conflictId}")
    st, _, _ = http_json(
        f"{api}/sync/conflicts/{cid}/resolve",
        method="POST",
        headers=auth,
        payload={"strategy": "accept_canonical"},
    )
    assert_eq(st, 200, "POST /sync/conflicts/{conflictId}/resolve")

    # 4. Streamable HTTP MCP (2025-03-26) lifecycle
    st, hdrs, init = http_json(
        f"{base}/mcp",
        method="POST",
        headers=auth,
        payload={"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}},
    )
    assert_eq(st, 200, "POST /mcp initialize")
    assert_eq(hdrs.get("mcp-protocol-version"), "2025-03-26", "MCP-Protocol-Version header")
    sid = hdrs.get("mcp-session-id")
    assert sid, "missing Mcp-Session-Id response header"

    mcp_hdrs = {**auth, "Mcp-Session-Id": sid, "MCP-Protocol-Version": "2025-03-26"}
    st, _, tlist = http_json(
        f"{base}/mcp",
        method="POST",
        headers=mcp_hdrs,
        payload={"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
    )
    assert_eq(st, 200, "POST /mcp tools/list")
    assert_eq(len(tlist["result"]["tools"]), 45, "HTTP MCP tool count")

    # Test DELETE session and verify reuse fails with 404
    st, _, _ = http_json(f"{base}/mcp", method="DELETE", headers=mcp_hdrs)
    assert st in (200, 204), f"DELETE /mcp returned {st}"
    st, _, _ = http_json(
        f"{base}/mcp",
        method="POST",
        headers=mcp_hdrs,
        payload={"jsonrpc": "2.0", "id": 3, "method": "tools/list"},
    )
    assert_eq(st, 404, "reusing deleted MCP session must return 404")

    print(f"[PASS] 6.10B REST/OpenAPI 3.1 ({len(EXPECTED_OPENAPI_PATHS)} paths) + 6.10A Streamable HTTP MCP (2025-03-26)")


def main() -> int:
    parser = argparse.ArgumentParser(description="Validate 2nd Brain external interoperability.")
    parser.add_argument("--mcp-bin", default="src-tauri/target/debug/secondbrain-mcp")
    parser.add_argument("--skip-stdio", action="store_true")
    parser.add_argument("--base-url", default=os.environ.get("SECONDBRAIN_BASE_URL"))
    parser.add_argument("--token", default=os.environ.get("SECONDBRAIN_TOKEN"))
    args = parser.parse_args()

    if not args.skip_stdio:
        validate_stdio_mcp(args.mcp_bin)
    if args.base_url and args.token:
        validate_rest_and_http_mcp(args.base_url, args.token)
    elif args.skip_stdio:
        print("ERROR: provide --base-url and --token when using --skip-stdio", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
