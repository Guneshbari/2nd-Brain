# Multi-Agent Interoperability Test Results (Stage 6.5)

Tested live on Linux using the compiled release binaries:
- `src-tauri/target/release/secondbrain-mcp` (`v0.1.127`)
- `src-tauri/target/release/secondbrain` (`v0.1.127`)

## Live Cross-Transport Scenarios

| Scenario | Transport / Agent | Result |
| --- | --- | --- |
| Initialize & create `Projects/interop.md` | `secondbrain-mcp` (`agent-a`, `--read-folders Projects,Daily --write-folders Projects`) | **PASS** — `isError: false`, `docId: 3a9d24dc-4ad3-4aaf-9853-7ff48cb21ea2`, `sha256: d718c9fe80a92825693f8fd00030769e4c89a05b0b13aefa1ae74b466bb3ede3` |
| Read note created by Agent A | `secondbrain` CLI (`agent-b`, `--read-folders Projects,Daily --json`) | **PASS** — identical `docId`, `sha256`, `sizeBytes: 25`, and content |
| Read-only write denial | `secondbrain` CLI (`agent-c`, `--read-folders Projects`) | **PASS** — exit code `3` (`permission_denied`) |
| Stale SHA conflict rejection | `secondbrain` CLI (`agent-d`, `--write-folders Projects --expected-sha256 deadbeef`) | **PASS** — exit code `4` (`conflict`) |

## Limitations

- Tested with `secondbrain-mcp` stdio client script and `secondbrain` standalone CLI against the same vault without the desktop UI running.
- Full interactive verification inside third-party proprietary desktop clients (Claude Desktop, Codex CLI, Gemini CLI) should be performed using the configurations documented in [`docs/AGENT-INTEGRATION.md`](AGENT-INTEGRATION.md).
