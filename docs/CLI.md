# 2nd Brain — Headless CLI (`secondbrain`)

Standalone command-line client built directly on `KnowledgeService`, `projects`, and `context_engine`. Works without launching the desktop UI.

## Build

```bash
cargo build --manifest-path src-tauri/Cargo.toml --bin secondbrain --release
```

## Global Flags

- `--vault <path>` (required)
- `--agent-id <id>` (default: `cli-agent`)
- `--session-id <id>`
- `--read-folders f1,f2` (read-only by default)
- `--write-folders f1,f2` (must be a subset of explicit `--read-folders`)
- `--json` (machine-readable JSON on `stdout`)
- `-h, --help` | `-V, --version`

## Commands

- `secondbrain capabilities` | `secondbrain permissions`
- `secondbrain workspace info` | `secondbrain workspace context`
- `secondbrain notes list [--folder <f>]`
- `secondbrain notes search <query> [--limit N]`
- `secondbrain notes read <path>`
- `secondbrain notes create <path> --content <text>`
- `secondbrain notes update <path> --content <text> [--expected-sha256 <sha>]`
- `secondbrain notes append <path> --text <text> [--expected-sha256 <sha>]`
- `secondbrain projects list` | `get <id>` | `context <id> [--mode summary|detailed] [--max-bytes N]`
- `secondbrain tasks list <project-id>` | `update <task-id> <status> [--expected-version N]`
- `secondbrain decisions record <project-id> --title <t> --decision <d> --rationale <r>`
- `secondbrain progress record <project-id> --type <t> --summary <s> [--detail <d>]`
- `secondbrain handoffs create <project-id> --state <s> [--completed ...] [--files ...] [--tests ...] [--unresolved ...] [--next ...]`
- `secondbrain handoffs latest <project-id>`
- `secondbrain sync status`
- `secondbrain sync changes [--since <cursor>] [--limit N]`
- `secondbrain sync conflicts [--status unresolved|resolved|dismissed|all] [--limit N]`
- `secondbrain sync conflict <conflict-id>`
- `secondbrain sync resolve <conflict-id> --strategy accept_canonical|reapplied|replaced|dismissed [--expected-actual-rev <rev>]`

## Exit Codes & JSON Error Schema

Errors emit `{"error":{"code":"...","message":"..."}}`:

| Exit Code | Code | Meaning |
| --- | --- | --- |
| `0` | — | Success |
| `2` | `usage_error` / `invalid_input` | Bad flags, missing args, invalid path |
| `3` | `permission_denied` | Scope or approval denial |
| `4` | `conflict` | Stale `expected-sha256` or `expected-version` |
| `5` | `not_found` | Missing note, project, or task |
| `1` | `internal_error` | Database or filesystem error |
