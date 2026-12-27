# Stage 8.2.4 — Targeted Native `vault_stats` Closure (Evidence-Only)

**Repository:** `Guneshbari/2nd-Brain` (`main`)
**Baseline Commit:** `c5e89ace4e1ed38ca2a11646a6cae5e995224fc7` (Stage 8.2.3 accepted)
**Scope:** Evidence-only `vault_stats` closure. **No edits made to `src-tauri/src/vault_lifecycle.rs` or any other source file.**

**Read-Only Target:** `/home/gnx/Projects/agent-brain-re/extracted/squashfs-root/usr/bin/desktop`
- `SHA-256`: `f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`

---

## 1. Correction: `activity.weeks[]` and `activity.days[]` are Integer Arrays (**CLOSED**)

**[CFG / Call-Edge]** Disassembly of `0x22e6230..0x22e6374` corrects the Stage 8.2.2 note that `weeks`/`days` elements were JSON objects:
- `0x22e626d`: emits `,` (`0x2c`)
- `0x22e6282`: `call 0x272dcb0` (writes field key: `"weeks"` or `"days"`)
- `0x22e629b`: emits `:` (`0x3a`)
- `0x22e62ba`: emits **`[` (`0x5b`)**
- `0x22e62d0..0x22e6344`: formats each **8-byte integer** (`0x22e6370: shl $0x3, %rbx`, signed/unsigned decimal formatting via `0x2f8e610`) directly into the array
- `0x22e6353`: emits **`]` (`0x5d`)**

**Conclusion:** `activity.weeks` and `activity.days` are plain JSON arrays of integers (`Vec<u64>` / `Vec<i64>`), **not** arrays of objects.

---

## 2. Exact SQL Queries Recovered from `.rodata`

### A. `links` and `brokenLinks` (**CLOSED**)
- **`.rodata` `0x1ba9b08`:**
  ```sql
  SELECT COUNT(dst_note_id), COUNT(*) - COUNT(dst_note_id) FROM links
  ```
- `links` = count of resolved links (`dst_note_id IS NOT NULL`).
- `brokenLinks` = count of unresolved links (`dst_note_id IS NULL`).

### B. `history` (`docs`, `updates`, `bytes`, `orphanDocs`, `orphanBytes`) & `heaviestHistory` (**CLOSED**)
- **`.rodata` `0x1bab337`** (direct `.text` xrefs: `0x25ae274`, `0x25ae698`):
  ```sql
  SELECT doc_id, SUM(updates) AS updates, SUM(bytes) AS bytes FROM (
      SELECT doc_id,
             COUNT(*) AS updates,
             COALESCE(SUM(LENGTH("update")), 0) AS bytes
        FROM yjs_updates
       WHERE doc_id IS NOT NULL
       GROUP BY doc_id
      UNION ALL
      SELECT doc_id, 0 AS updates, LENGTH(snapshot) AS bytes
        FROM yjs_snapshot
       WHERE doc_id IS NOT NULL AND snapshot IS NOT NULL
  )
  GROUP BY doc_id
  ```
- `history.docs` = row count returned.
- `history.updates` = sum of `updates`.
- `history.bytes` = sum of `bytes`.
- `history.orphanDocs` / `history.orphanBytes` = count & byte sum of rows whose `doc_id` is **not** in the `liveDocs` argument passed to `vault_stats`.
- *(Note: `0x1baa591` also contains `"refusing to prune CRDT rows against an empty live set"` for the pruning path; whether `orphanDocs`/`orphanBytes` skip counting when `liveDocs` is empty remains **Unknown**.)*

### C. `index` (`files`, `extractedTextBytes`, `bytes`) (**PARTIAL / STRONG EVIDENCE**)
- **`.rodata` `0x1bab58d`** (direct `.text` xrefs: `0x25b074d`, `0x25b094b`):
  ```sql
  SELECT COUNT(*) FROM files
  ```
- **`.rodata` `0x1bab595`:**
  ```sql
  SELECT COALESCE(SUM(length(CAST(body AS BLOB))), 0) FROM file_text
  ```
- **`.rodata` `0x1bab5df`:**
  ```sql
  SELECT COALESCE(SUM(length(CAST(name AS BLOB)) + length(CAST(body AS BLOB))), 0)
    FROM files_fts
  ```
  - `index.files` = `SELECT COUNT(*) FROM files`.
  - `index.extractedTextBytes` = `SUM(length(CAST(body AS BLOB)))` from `file_text`.
  - `index.bytes` = SQLite database size or `files_fts` BLOB sum (exact assignment between the two not yet traced by CFG).

---

## 3. Complete `vault_stats` Top-Level Schema Summary

```jsonc
{
  "computedAt": 0,                  // 0x2404bc8 (ms epoch)
  "notes": { "count": 0, "bytes": 0, "empty": 0, "folders": 0 },
  "attachments": { "count": 0, "bytes": 0 },
  "otherFiles": { "count": 0, "bytes": 0 },
  "tags": 0,
  "links": 0,                       // COUNT(dst_note_id)
  "brokenLinks": 0,                 // COUNT(*) - COUNT(dst_note_id)
  "index": { "bytes": 0, "files": 0, "extractedTextBytes": 0 },
  "history": { "docs": 0, "updates": 0, "bytes": 0, "orphanDocs": 0, "orphanBytes": 0 },
  "largestNotes": [ { "path": "", "bytes": 0, "mtime": 0 } ],
  "largestFiles": [ { "path": "", "bytes": 0, "mtime": 0 } ],
  "heaviestHistory": [ { "docId": "", "path": null, "updates": 0, "bytes": 0 } ],
  "activity": {
    "modifiedLast7d": 0,
    "modifiedLast30d": 0,
    "weeks": [0, 0, ...],           // integer array (0x22e6230)
    "days": [0, 0, ...]             // integer array (0x22e6230)
  }
}
```

## 4. Remaining Unknowns (Explicitly Preserved)

- Exact top-N truncation limit for `largestNotes`, `largestFiles`, and `heaviestHistory` (not yet extracted from sorting/truncation instructions).
- Exact extension classification separating `attachments` vs `otherFiles`.
- Exact bucket counts and `todayStartMs` alignment for `activity.weeks` and `activity.days` (`todayStartMs` is parsed at `0x2404762`; JS wrapper `mat` passes `null`).
- Whether `orphanDocs`/`orphanBytes` evaluate to `0` when `liveDocs` is empty or missing.
- Whether `index.bytes` comes from the SQLite file size on disk or the `files_fts` BLOB sum (`0x1bab5df`).

## 5. Status

- **Stage 8.2.3 (`delete_vault`)**: accepted (`c5e89ac`).
- **`vault_stats`**: schema and core SQL queries (`links`/`brokenLinks`, `history`, `index.files`, `index.extractedTextBytes`) are now closed, including the critical correction that `activity.weeks` and `activity.days` are integer arrays.
- **`delete_departed_vault`** & **`reset_vault_local_copy`**: unchanged and still isolated.
