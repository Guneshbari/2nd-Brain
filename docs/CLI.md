# 2nd Brain — Headless CLI (`secondbrain`)

Standalone, JSON-capable CLI built on the same `KnowledgeService`, `projects`, `context_engine`, and `knowledge_sync` layer as the desktop app, REST API, and MCP servers.

## Global Flags

- `--vault <path>` — vault root path (required).
- `--agent-id <id>` — actor identity recorded in audit and sync ledger.
- `--session-id <id>` — session identifier for handoffs and audit correlation.
- `--read-folders <csv>` — independent read-folder scope.
- `--write-folders <csv>` — independent write-folder scope.
- `--json` — emit structured JSON output.
- `--approved` — explicit confirmation required for destructive operations (`notes delete`, `tasks delete`).

## Commands

### Discovery & Workspace
- `secondbrain capabilities`
- `secondbrain permissions`
- `secondbrain workspace info`
- `secondbrain workspace context`
- `secondbrain audit list [--limit N]`
- `secondbrain tags list`

### Folders & Notes
- `secondbrain folders list [--parent <rel>]`
- `secondbrain folders create <rel-path>`
- `secondbrain notes list [--folder <rel>]`
- `secondbrain notes search <query> [--limit N]`
- `secondbrain notes read <rel-path>`
- `secondbrain notes metadata <rel-path>`
- `secondbrain notes backlinks <rel-path>`
- `secondbrain notes graph [rel-path]`
- `secondbrain notes create <rel-path> --content <text>`
- `secondbrain notes update <rel-path> --content <text> [--expected-sha <sha>]`
- `secondbrain notes append <rel-path> --text <text> [--expected-sha <sha>]`
- `secondbrain notes move <src-rel-path> --dst <dst-rel-path>`
- `secondbrain notes rename <src-rel-path> --dst <dst-rel-path>`
- `secondbrain notes delete <rel-path> --approved`

### Projects, Tasks, Milestones, Decisions & Handoffs
- `secondbrain projects list`
- `secondbrain projects create --name <name> [--description <text>] [--status <s>] [--priority <p>]`
- `secondbrain projects get <project-id>`
- `secondbrain projects context <project-id> [--max-bytes N]`
- `secondbrain projects archive <project-id>`
- `secondbrain tasks list <project-id>`
- `secondbrain tasks create <project-id> --title <title> [--description <text>] [--priority <p>]`
- `secondbrain tasks update <task-id> --status <s> [--expected-version N]`
- `secondbrain tasks edit <task-id> [--title <t>] [--description <d>] [--priority <p>] [--expected-version N]`
- `secondbrain tasks delete <task-id> [--expected-version N] --approved`
- `secondbrain milestones list <project-id>`
- `secondbrain milestones create <project-id> --title <title> [--description <text>]`
- `secondbrain milestones status <milestone-id> --status <planned|in_progress|completed|cancelled>`
- `secondbrain decisions list <project-id>`
- `secondbrain decisions record <project-id> --title <t> --decision <d> [--rationale <r>]`
- `secondbrain decisions supersede <decision-id> --title <t> --decision <d> [--rationale <r>]`
- `secondbrain progress record <project-id> --type <t> --summary <s>`
- `secondbrain activity list <project-id> [--limit N]`
- `secondbrain handoffs create <project-id> --state <summary> [--next <step>...]`
- `secondbrain handoffs latest <project-id>`
- `secondbrain handoffs list <project-id> [--limit N]`

### Synchronization & Conflicts
- `secondbrain sync status`
- `secondbrain sync changes [--since <cursor>] [--limit N]`
- `secondbrain sync conflicts [--status <s>] [--limit N]`
- `secondbrain sync conflict <conflict-id>`
- `secondbrain sync resolve <conflict-id> --strategy <accept_canonical|reapplied|replaced|dismissed> [--expected-actual-rev <rev>]`

## Exit Codes

- `0` — success
- `1` — internal/database/IO error
- `2` — usage/invalid arguments
- `3` — permission denied or approval required
- `4` — optimistic concurrency conflict
- `5` — not found
- `6` — invalid path or input
