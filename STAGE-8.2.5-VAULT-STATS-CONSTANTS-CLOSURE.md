# Stage 8.2.5 — Remaining Native `vault_stats` Constants and Semantics Closure (Evidence-Only)

**Repository:** `Guneshbari/2nd-Brain` (`main`)
**Baseline Commit:** `19613d98ff9e7e2a6bff1bf694d55128cc61d05d` (Stage 8.2.4 accepted)
**Scope:** Evidence-only closure of remaining `vault_stats` constants and semantics. **No edits made to `src-tauri/src/vault_lifecycle.rs`, `delete_vault`, `delete_departed_vault`, or `reset_vault_local_copy`.**

**Read-Only Target:** `/home/gnx/Projects/agent-brain-re/extracted/squashfs-root/usr/bin/desktop`
- `SHA-256`: `f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`

---

## 1. Activity Buckets, Thresholds & `todayStartMs` Alignment (`0x26c44b8..0x26c49c2`) — **CLOSED**

**[CFG / Call-Edge]** Instruction-level verification of both code paths (`todayStartMs: Some(...)` at `0x26c44b8..0x26c4578` and `todayStartMs: None` at `0x26c4918..0x26c49c2`):

| Metric / Field | Verified Formula / Constant | Evidence Address |
|---|---|---|
| `activity.modifiedLast7d` | `(now_ms - mtime_ms) < 604_800_000` (`0x240c8400`, 7 days in ms; signed `setl`) | `0x26c44be`, `0x26c491f` |
| `activity.modifiedLast30d` | `(now_ms - mtime_ms) < 2_592_000_000` (`0x9a7ec800`, 30 days in ms; signed `setl`) | `0x26c44ca`, `0x26c492d` |
| `activity.weeks` length | **`12`** (`0x0c`), indexed oldest→newest (`0..=11`) | `0x26c4590`, `0x26c45a9` |
| `activity.weeks` bucket | `weeks_ago = max(0, now_ms - mtime_ms) / 604_800_000` (magic multiplier `0x719f9bf48f16b2e3`, `shr $0x1c`); if `weeks_ago < 12`, increment `weeks[11 - weeks_ago]` | `0x26c44d6..0x26c4508`, `0x26c4939..0x26c496a` |
| `activity.days` length | **`371`** (`0x173` = `53 × 7` days, 1-year heatmap), indexed oldest→newest (`0..=370`) | `0x26c450c`, `0x26c49b2`, `0x26c49ba: cmp $0x173, %rdi` |
| `activity.days` window | **`371 × 86_400_000` = `32_054_400_000` ms** (`0x776975400`) | `0x26c4524`, `0x26c4987` |
| `activity.days` (`todayStartMs: Some(t)`) | If `mtime_ms >= t` → index `370` (`0x172`, today). Else if `t - mtime_ms < 0x776975400`, compute day delta using signed divisor `0x9c94578a02cc2379` (`sar $0x19`) from `t` and bucket relative to index `370` (`add $0x172, %rdi`), checking bounds `0..371` (`0xfffffffffad9a401` = `-86_400_000 + 1`). | `0x26c450c..0x26c4564` |
| `activity.days` (`todayStartMs: None`) | `days_ago = max(0, now_ms - mtime_ms) / 86_400_000` (`shr $0xa`, mul `0x31b5d43afe99ef`, `shr $0x6`); if `days_ago < 371`, increment `days[370 - days_ago]`. | `0x26c496e..0x26c49ba` |

**Note on JS bundle:** `index-DmslMJJJ.js` (`@461642`) has only 1 reference to `todayStartMs` (the `mat` IPC wrapper passing `todayStartMs: null`). None of the other `vault_stats` field names (`largestNotes`, `largestFiles`, `heaviestHistory`, `modifiedLast7d`, `modifiedLast30d`, `orphanDocs`, `orphanBytes`, `otherFiles`, `extractedTextBytes`, `brokenLinks`) appear in `index-DmslMJJJ.js`.

---

## 2. Integer Signedness & Units

- **[CFG / Call-Edge] `activity.weeks` / `activity.days` serializer (`0x22e62d0..0x22e62ff`):**
  - Loads each 8-byte element (`shl $0x3, %rbx`), negates for absolute value (`neg %rdi; cmovs %r14, %rdi`), tests sign (`test %r14, %r14; jns`), and emits ASCII `'-'` (`0x2d`) if negative.
  - Because `incq` operates on 8-byte slots storing non-negative counts, values are formatted with the generic signed 64-bit integer path (`i64` / `u64` non-negative counts at runtime).
  - Exact declared Rust field type (`u64` vs `usize` vs `i64`) remains **Provisional** (both produce identical non-negative JSON integers).
- **Timestamp units:** All recovered time thresholds (`604_800_000`, `2_592_000_000`, `32_054_400_000`, `todayStartMs`) are **milliseconds since Unix epoch** (`ms`).
- **Size units:** All `bytes` fields (`LENGTH(...)`, `length(CAST(... AS BLOB))`) are **bytes**.

---

## 3. Unresolved Items (Explicitly Preserved as Unknown / Partial)

| Item | Status | Evidence Found / Missing |
|---|---|---|
| Top-N limits & sort keys for `largestNotes`, `largestFiles`, `heaviestHistory` | **Unknown** | Not hit in `0x26c4c80..0x26c5200`; requires targeting the sorting/truncation helper called before `vault_stats` returns. |
| `attachments` vs `otherFiles` classification | **Unknown** | Extension/kind classification list not yet traced to the `vault_stats` loop. |
| `history.orphanDocs` / `orphanBytes` when `liveDocs` is empty or null | **Partial / Unknown** | `0x1baa591` contains `"refusing to prune CRDT rows against an empty live set"` for pruning; whether `vault_stats` skips orphan counting when `liveDocs` is empty is not yet proven. |
| `index.bytes` source | **Unknown** | `.rodata` contains `PRAGMA page_count` (`0x1ba9fbe`), `PRAGMA page_size` (`0xf5e77`), and `files_fts` BLOB sum (`0x1bab5df`). Exact assignment to `index.bytes` is not yet closed by CFG. |

---

## 4. Summary & Safe Implementation Readiness

- **Fully closed in Stages 8.2.1–8.2.5:**
  - Complete top-level `vault_stats` JSON schema (`computedAt`, `notes`, `attachments`, `otherFiles`, `tags`, `links`, `brokenLinks`, `index`, `history`, `largestNotes`, `largestFiles`, `heaviestHistory`, `activity`).
  - `links` / `brokenLinks` SQL (`SELECT COUNT(dst_note_id), COUNT(*) - COUNT(dst_note_id) FROM links`).
  - `history` `UNION ALL` SQL (`yjs_updates` + `yjs_snapshot`, grouped by `doc_id`).
  - `index.files` (`SELECT COUNT(*) FROM files`) and `index.extractedTextBytes` (`SUM(length(CAST(body AS BLOB))) FROM file_text`).
  - `activity.modifiedLast7d` (`604_800_000` ms), `activity.modifiedLast30d` (`2_592_000_000` ms), `activity.weeks` (`12` oldest→newest integer buckets), `activity.days` (`371 = 53×7` oldest→newest integer buckets, both `todayStartMs: Some(t)` and `None` paths).
- **Still Unknown (must be explicitly documented/isolated if `vault_stats` is implemented next):**
  - Top-N truncation limit for `largestNotes` / `largestFiles` / `heaviestHistory`
  - `attachments` vs `otherFiles` classification rule
  - Empty-`liveDocs` behavior for `orphanDocs` / `orphanBytes`
  - `index.bytes` source (`PRAGMA page_count * page_size` vs DB file size vs `files_fts` BLOB sum)
- **Unchanged / out of scope:** `delete_vault` (`c5e89ac`, accepted), `delete_departed_vault` (isolated), `reset_vault_local_copy` (isolated).
