# Stage 8.2.1 — Native Call-Graph and Serialization Closure (Evidence-Only)

**Repository:** `Guneshbari/2nd-Brain` (`main`)
**Baseline Commit:** `9374d6c58ac22d2a5eba42929abf24d6c5a77a41` (Stage 8.2 audit accepted)
**Scope:** Evidence-only native disassembly and serialization closure. **No edits made to `src-tauri/src/vault_lifecycle.rs` or any other source file.**

**Read-Only Target:** `/home/gnx/Projects/agent-brain-re/extracted/squashfs-root/usr/bin/desktop`
- `SHA-256`: `f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`
- Ghidra base = ELF VA + `0x100000`.

## Evidence Classification Discipline

Every finding below explicitly distinguishes:
- **[CFG / Call-Edge]** — direct control-flow, instruction-level loop/constant, or direct `call` edge verified in disassembly.
- **[Function-Level]** — code inside an identified function body (e.g., command wrapper or `serde::Serialize` impl).
- **[String / Ref]** — `.rodata` string or RIP-relative `LEA` reference without a complete inter-procedural call path.

---

## 1. `vault_stats` — Top-Level & Nested Serialization Schema (**CLOSED**)

**[CFG / Call-Edge] Direct callers linking `history` and `activity` to the top-level serializer:**
- `0x24053fc` → `call 0x22e7660` (`history` `serde::Serialize`)
- `0x240548b` → `call 0x22e7830` (`activity` `serde::Serialize`)
- `0x24053dc` → `call 0x22e7480` (`index` `serde::Serialize`)
- `0x2405423` → `call 0x22e5a60` (`largestNotes` element `serde::Serialize`)
- `0x240544b` → `call 0x22e5a60` (`largestFiles` element `serde::Serialize`)
- `0x240546f` → `call 0x22e55f0` (`heaviestHistory` element `serde::Serialize`)
- `0x2405044` → `call 0x22e79f0` (`attachments` `{ count, bytes }`)
- `0x240506f` → `call 0x22e79f0` (`otherFiles` `{ count, bytes }`)

**[Function-Level] Complete recovered `vault_stats` JSON object** (`0x2404ee6..0x240548b`):

```jsonc
{
  "notes": {                     // 0x2404ee6 (len 5)
    "count": 0,                  // 0x2404f4f (len 5)
    "bytes": 0,                  // 0x2404f79 (len 5)
    "empty": 0,                  // 0x2404fa3 (len 5)
    "folders": 0                 // 0x2405008 (len 7)
  },
  "attachments": {               // 0x2405033 (len 11) -> 0x22e79f0
    "count": 0,                  // 0x22e7a93 (len 5)
    "bytes": 0                   // 0x22e7ab1 (len 5)
  },
  "otherFiles": {                // 0x240505e (len 10) -> 0x22e79f0
    "count": 0,
    "bytes": 0
  },
  "tags": 0,                     // 0x2405350 (len 4)
  "links": 0,                    // 0x240537f (len 5)
  "brokenLinks": 0,              // 0x24053ab (len 11)
  "index": {                     // 0x22e74c7 (len 5) -> 0x22e7480
    "bytes": 0,                  // 0x22e7527 (len 5)
    "files": 0,                  // 0x22e7548 (len 5)
    "extractedTextBytes": 0      // 0x22e7565 (len 18)
  },
  "history": {                   // 0x22e76a7 (len 7) -> 0x22e7660
    "docs": 0,                   // 0x22e7707 (len 4)
    "updates": 0,                // 0x22e7728 (len 7)
    "bytes": 0,                  // 0x22e7745 (len 5)
    "orphanDocs": 0,             // 0x22e7762 (len 10)
    "orphanBytes": 0             // 0x22e777f (len 11)
  },
  "largestNotes": [              // 0x240540f (len 12) -> 0x22e5a60
    { "path": "", "bytes": 0, "mtime": 0 }
  ],
  "largestFiles": [              // 0x240543a (len 12) -> 0x22e5a60
    { "path": "", "bytes": 0, "mtime": 0 }
  ],
  "heaviestHistory": [           // 0x22e563f (len 15) -> 0x22e55f0
    { "docId": "", "path": null, "updates": 0, "bytes": 0 }
  ],
  "activity": {                  // 0x22e7877 (len 8) -> 0x22e7830
    "modifiedLast7d": 0,         // 0x22e78d8 (len 14)
    "modifiedLast30d": 0,        // 0x22e78f9 (len 15)
    "weeks": [],                 // 0x22e791a -> 0x22e6230 (element fields not yet expanded)
    "days": []                   // 0x22e793b -> 0x22e6230 (element fields not yet expanded)
  }
}
```

**Remaining minor unknown for `vault_stats`:**
- Exact element fields of `activity.weeks[]` / `activity.days[]` (`0x22e6230` — likely `{ date/label, count }` or similar; not yet expanded).
- Whether `computedAt` (`0x14a800`) is serialized before `0x2404ee6` or belongs to a sibling struct (not hit in `0x2404e00..0x2404e85`).
- Exact SQL queries / definitions for `brokenLinks`, `orphanDocs`, `orphanBytes`, and `otherFiles`.

**Impact:** This confirms the current `vault_lifecycle.rs::vault_stats()` flat placeholder (`{ notes, files, links, tags, liveDocs, todayStartMs }`) is materially incompatible with the original nested structure.

---

## 2. Trash Retry Loop (`0x26f4a5b..0x26f5550`) — Retry Count & Backoff (**CLOSED**)

**[CFG / Call-Edge] Verified instruction-level loop parameters:**
- **Attempt counter init:** `0x26f4a5b: movl $0x0, 0x28(%rsp)`
- **Max attempts:** `0x26f4a8d: cmpl $0x3, 0x28(%rsp)` → `je 0x26f5385` (**3 attempts total**)
- **Per-attempt error log:** `0x26f51d9` (`"move to trash failed (attempt {}/{}): {}"`) from `desktop_lib::commands` (`src/commands.rs`, line `0x2a3` = **675**, `0x26f522d: movabs $0x2a300000001, %rax`)
- **Retry backoff:** `0x26f52c0: mov $0x11e1a300, %eax` = **`300_000_000` ns (300 ms constant sleep)** via `clock_nanosleep` (`0x2f8c230`), looping on `EINTR` (`cmp $0x4, %eax`)
- **Terminal failure path (`0x26f5385..0x26f552e`):**
  - Logs `"could not move {} to trash: {}"` (`0x26f5425` → `0xda9c4`)
  - Returns `"Couldn't move the folder to the Trash. Close any Finder dialog and try again, or delete the folder yourself."` (`0x26f54ec..0x26f552e` → `0x151bf4..0x151c50`)

**Note on caller link:** A direct `E8` scan of `.text` found only one direct call into `0x26f4800..0x26f5000` (`0x26f4567 → 0x26f4829`). Because Rust `tokio::task::spawn_blocking` dispatches closures through vtable pointers in `.data.rel.ro`, **the direct call edge from `delete_vault` / `delete_departed_vault` to `0x26f4a5b` remains OPEN.**

---

## 3. Command Dispatchers (`delete_vault`, `delete_departed_vault`, `reset_vault_local_copy`)

**[Function-Level] Tauri `generate_handler!` argument-parsing wrappers located:**
- `delete_departed_vault` (`0x23b3ac8..0x23b4200`): extracts `path` and `organizationId` (`0x23b4194`).
- `reset_vault_local_copy` (`0x23b5625..0x23b60a0`): extracts `path` and `expectedEpoch` (`0x23b5a0a`).
  - Also contains a `LEA` to `"delete the vault folder"` (`0x23b5fe1` → `0x15293a`) adjacent to `0x20d94d0` / `0x205b5a0` / `0x2434020` (same error-formatting pattern as `0x2704aaa`).
- `delete_vault` (`0x23b6baf..0x23b7050`): extracts `path` and dispatches via indirect vtable call (`0x23b700b: call *0x20(%rax)`).

**[String / Ref] Still open — NOT yet closed by direct CFG:**
1. **`delete_vault`:** Does it invoke the `0x26f4a5b` trash-with-3x-300ms-retry helper exclusively, or fall back to `remove_dir_all`? *(Call edge open.)*
2. **`delete_departed_vault`:** Exact control flow referencing `"[vault] membership ended: kept {} item(s) that never synced in {}"` (`0xe7c26`), what defines a "never synced" item, whether remaining items are trashed vs permanently deleted, and whether the numeric return value is kept count vs deleted count. *(Call edge open.)*
3. **`reset_vault_local_copy`:** Exact `.context/` entries removed, retained, or recreated around `"delete the vault's sync data"` (`0x27047f9` → `0x1bb272b`). *(Call edge open.)*

---

## 4. Summary Status Table

| Item | Evidence Level | Status |
|---|---|---|
| `vault_stats` top-level & nested JSON structure (`notes`, `attachments`, `otherFiles`, `tags`, `links`, `brokenLinks`, `index`, `history`, `largestNotes`, `largestFiles`, `heaviestHistory`, `activity`) | **[CFG / Call-Edge]** + **[Function-Level]** | **Closed** (only `activity.weeks[]`/`days[]` element fields & `computedAt` remain partial) |
| Trash retry loop (3 attempts, 300 ms `clock_nanosleep`, `EINTR` retry, `src/commands.rs:675`, exact error string) | **[CFG / Call-Edge]** | **Closed** (caller link from `delete_vault` / `delete_departed_vault` remains open) |
| `delete_vault` trash vs `remove_dir_all` call edge | **[String / Ref]** | **Open** |
| `delete_departed_vault` unsynced-item retention (`0xe7c26`) & numeric return | **[String / Ref]** | **Open** |
| `reset_vault_local_copy` exact `.context/` entries | **[String / Ref]** | **Open** |

## 5. Recommendation

- **Do NOT replace `remove_dir_all` in `vault_lifecycle.rs` yet** — the `delete_vault` and `delete_departed_vault` call edges remain open.
- Next steps can proceed in either of two safe, bounded ways:
  1. **Option A (Evidence closure):** Run targeted Ghidra headless decompilation on the indirect `tokio` future targets (`0x23b700b` / `0x27047f9` / `0x2704aaa` / `0x26f4a5b`) to close the 3 remaining call edges, OR
  2. **Option B (Safe, already-evidenced implementation):** Implement the now-verified `vault_stats` nested JSON schema (preserving all existing safety guards on destructive commands) while keeping `remove_vault_dir_unverified()` and `remove_context_dir_unverified()` isolated until the 3 call edges are closed.
