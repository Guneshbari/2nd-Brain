# Stage 8.2.2 — Targeted Native Lifecycle Closure (Evidence-Only)

**Repository:** `Guneshbari/2nd-Brain` (`main`)
**Baseline Commit:** `0777934fa8a73c789a34e3be615ebf829ba6e43d` (Stage 8.2.1 accepted; Option A authorized)
**Scope:** Evidence-only targeted native closure. **No edits made to `src-tauri/src/vault_lifecycle.rs` or any other source file.**

**Read-Only Target:** `/home/gnx/Projects/agent-brain-re/extracted/squashfs-root/usr/bin/desktop`
- `SHA-256`: `f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`
- Ghidra base = ELF VA + `0x100000`.

---

## 1. `delete_vault` (`0x23b6baf..0x23b7435`) — **CLOSED**

### [CFG / Call-Edge] Verified instruction-level flow:
1. **Argument parsing** (`0x23b6baf`): command name `"delete_vault"` (`0x151285`), extracts `path`.
2. **Filesystem root guard** (`0x23b73ec..0x23b7425`): allocates `0x24` (36) bytes containing verbatim string:
   - `"refusing to delete a filesystem root"` (`.rodata` `0x1528a1..0x1528b1`).
3. **Directory type check** (`0x23b72ce..0x23b732e`): checks `S_IFMT` (`0xf000`) and allocates `0x1d` (29) bytes containing verbatim string:
   - `"selected path is not a folder"` (`.rodata` `0x152884..0x152891`).
4. **Blocking trash-task dispatch** (`0x23b700b: call *0x20(%rax)`): spawns the blocking task and awaits completion.
5. **Task-failure / JoinError handling** (`0x23b70d4..0x23b713a`):
   - Logs `"move to trash task failed: {}"` (`.rodata` `0xeb38e`, length-prefixed `\x1b`) from `desktop_lib::commands` at **`src/commands.rs:755`** (`0x2f3`, `0x23b713a: movabs $0x2f300000001, %rax`).
6. **Terminal user-facing error** (`0x23b719f..0x23b7215`):
   - Allocates `0x6c` (108) bytes and copies verbatim string from `.rodata` `0x151bf4..0x151c50`:
     `"Couldn't move the folder to the Trash. Close any Finder dialog and try again, or delete the folder yourself."`
   - **No `remove_dir_all` fallback** on task failure or trash failure in this path.

### Associated `trash-5.2.6` retry loop (`0x26f4a5b..0x26f5550`, `src/commands.rs:675`):
- **Max attempts:** `3` (`0x26f4a8d: cmpl $0x3, 0x28(%rsp)`)
- **Backoff:** constant **300 ms** (`0x26f52c0: mov $0x11e1a300, %eax` ns via `clock_nanosleep` `0x2f8c230`, retrying on `EINTR` `cmp $0x4, %eax`)
- **Per-attempt log:** `"move to trash failed (attempt {}/{}): {}"` (`0x26f51d9` → `0xf2d23`)
- **Exhausted log & return:** `"could not move {} to trash: {}"` (`0x26f5425` → `0xda9c4`), returns the exact same 108-byte string (`0x26f54ec..0x26f552e` → `0x151bf4..0x151c50`).

**Qualification:** The `move to trash task failed: {}` site (`0x23b70d4`) proves `delete_vault` invokes the OS trash task with **no `remove_dir_all` fallback**; the exact vtable pointer connecting `0x23b700b` to the `0x26f4a5b` closure body was not statically dereferenced in this pass, so matching retry count/delay (`3 × 300 ms`) across the two sites is classified as **Strong CFG Match / High Confidence** (both emit the identical 108-byte string from `src/commands.rs:675` and `src/commands.rs:755`).

**Compatibility impact:** Current `vault_lifecycle.rs::delete_vault()` calls `remove_dir_all`. That **diverges** from the original app, which moves the folder to the OS Trash with retry and returns the 108-byte error on failure without permanently deleting.

---

## 2. `delete_departed_vault` (`0x23b3ac8..0x23b4c70`) — **PARTIAL / KEY PATH LOCATED**

### [CFG / Call-Edge] Verified instruction-level findings:
1. **Command wrapper** (`0x23b3ac8`): extracts `path` and `organizationId` (`0x23b4194`).
2. **Membership-ended retention log located inside this exact function body:**
   - `0x23b4a86` → `.rodata` `0xe7c1d`: `"\x1f[vault] membership ended: kept {} item(s) that never synced in {}"`
   - Source location: `desktop_lib::commands` at **`src/commands.rs:891`** (`0x37b`, `0x23b4aec: movabs $0x37b00000001, %rax`).
3. **Directory/file walk helpers directly precede the log (`0x23b465f..0x23b49b5`):**
   - `0x23b465f: call 0x20d94d0`
   - `0x23b4750: call 0x20d3d30`
   - `0x23b4885: call 0x20d3df0`
   - `0x23b48c3: call 0x20e2890`
   - `0x23b48f7: call 0x20c6d60`
   - `0x23b49b5: call 0x2678ec0` (immediately before the `kept {} item(s)` log at `0x23b4a86`).

### Still **Unknown** for `delete_departed_vault`:
- Exact predicate defining a "never synced" item (likely SQLite/local-index comparison, not yet decompiled from `0x20d3d30..0x20c6d60`).
- Whether matched synced files are removed individually with `remove_file` / empty-dir cleanup or moved to trash.
- Whether the numeric return value equals the `kept` count logged at `0x23b4a86` or the deleted count.
- Exact `vault-mismatch` (`0x1bb1dbf`) branch address.

---

## 3. `reset_vault_local_copy` (`0x23b5625..0x23b60a0`) — **STILL OPEN**

### [Function-Level] Findings:
- Command wrapper (`0x23b5625`) extracts `path` and `expectedEpoch` (`0x23b5a0a`).
- Contains a `LEA` to `"delete the vault folder"` (`0x23b5fe1` → `0x15293a`) via the shared error-formatting pattern (`0x20d94d0` / `0x205b5a0` / `0x2434020`).
- No direct `.rodata` string literals naming individual files inside `.context/` were hit in `0x23b5800..0x23b6050`.
- Exact `.context/` entries removed, retained, or recreated around `"delete the vault's sync data"` (`0x27047f9` → `0x1bb272b`) remain **Unknown**.

---

## 4. `vault_stats` (`0x2404bc8..0x240548b`) — **CLOSED** (minor unknowns noted)

### [CFG / Call-Edge] New closures since Stage 8.2.1:
1. **`computedAt` confirmed in top-level serializer:**
   - `0x2404bc8` → `.rodata` `0x14a7fd` (`"computedAt"`, len `0xa` = 10)
   - Directly precedes `"notes"` (`0x2404ee6`).
2. **`activity.weeks[]` and `activity.days[]` element serializer (`0x22e6230..0x22e6370`):**
   - Verified to be a JSON **map/object serializer** emitting `,` (`0x2c`) and `:` (`0x3a`) separators (`0x22e626d`, `0x22e629b`) with a `serialize_key` call at `0x22e6282` (`call 0x272dcb0`).
   - Exact key names inside `0x22e6230` (likely `{ date, count }` or `{ bucket, count }`) remain **Partial / not yet expanded** beyond `0x22e62b0`.

### Complete Verified Top-Level `vault_stats` Schema:
```jsonc
{
  "computedAt": 0,               // 0x2404bc8 (len 10)
  "notes": {                     // 0x2404ee6 (len 5)
    "count": 0,                  // 0x2404f4f
    "bytes": 0,                  // 0x2404f79
    "empty": 0,                  // 0x2404fa3
    "folders": 0                 // 0x2405008
  },
  "attachments": {               // 0x2405033 -> 0x22e79f0
    "count": 0, "bytes": 0
  },
  "otherFiles": {                // 0x240505e -> 0x22e79f0
    "count": 0, "bytes": 0
  },
  "tags": 0,                     // 0x2405350
  "links": 0,                    // 0x240537f
  "brokenLinks": 0,              // 0x24053ab
  "index": {                     // 0x22e74c7 -> 0x22e7480
    "bytes": 0, "files": 0, "extractedTextBytes": 0
  },
  "history": {                   // 0x22e76a7 -> 0x22e7660
    "docs": 0, "updates": 0, "bytes": 0, "orphanDocs": 0, "orphanBytes": 0
  },
  "largestNotes": [ { "path": "", "bytes": 0, "mtime": 0 } ],
  "largestFiles": [ { "path": "", "bytes": 0, "mtime": 0 } ],
  "heaviestHistory": [ { "docId": "", "path": null, "updates": 0, "bytes": 0 } ],
  "activity": {
    "modifiedLast7d": 0,
    "modifiedLast30d": 0,
    "weeks": [],                 // 0x22e6230 -> map/object entries (keys not yet expanded)
    "days": []                   // 0x22e6230 -> map/object entries (keys not yet expanded)
  }
}
```

### Still **Unknown** for `vault_stats`:
- Exact keys inside `0x22e6230` (`activity.weeks[]` / `activity.days[]`).
- Exact SQL definitions for `brokenLinks`, `orphanDocs`, `orphanBytes`, and `otherFiles`.

---

## 5. Summary Status & Safe Implementation Path

| Command | Status | Safe Next Action |
|---|---|---|
| `delete_vault` | **Closed** (moves to OS Trash, no `remove_dir_all` fallback; exact 3 error strings & `src/commands.rs:755` recovered; `3 × 300 ms` retry helper at `src/commands.rs:675`) | **Ready to implement** in its own isolated commit using `trash` crate (3 attempts, 300 ms backoff, exact error strings, preserving all existing `folder_safety` & symlink guards). |
| `vault_stats` | **Closed** (`computedAt` + all 12 top-level keys + nested structs recovered; only `activity.weeks[]`/`days[]` map keys partial) | **Ready to implement** in a separate commit (with `activity.weeks[]`/`days[]` shape explicitly documented as partial). |
| `delete_departed_vault` | **Partial** (`src/commands.rs:891` `membership ended: kept {} item(s) that never synced in {}` located inside function body) | Keep current `remove_vault_dir_unverified()` isolated until unsynced-item predicate and return semantics are closed. |
| `reset_vault_local_copy` | **Open** (exact `.context/` entries unrecovered) | Keep current `remove_context_dir_unverified()` isolated until `.context/` entry list is recovered. |
