# Stage 8.4 — `vault_stats` Native Parity Closure Audit (Evidence-Only)

**Repository:** `Guneshbari/2nd-Brain` (`main`)
**Baseline Commit:** `f5e28a659206fc26ce1a38a389c7b739d6bc7988` (Stage 8.3 accepted with qualifications)
**Scope:** Evidence-only closure audit targeting the remaining `vault_stats` parity gaps. **No source files modified.**

**Read-Only Target:** `/home/gnx/Projects/agent-brain-re/extracted/squashfs-root/usr/bin/desktop`
- `SHA-256`: `f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`

---

## 1. Newly Closed: Top-N Truncation Limit = `10` for All Three Arrays (**VERIFIED**)

**[CFG / Call-Edge]** Disassembly at `0x26c54f0..0x26c5665` proves that **all three** top-N arrays are sorted and truncated to **`10`** (`0x0a`), matching Stage 8.3's `PROVISIONAL_TOP_N = 10` constant:

| Array | Sort Call | Truncation Check | Truncated Length | Evidence Address |
|---|---|---|---|---|
| `largestNotes` | `call 0x2273b00` | `cmp $0xa, %rbx` | **`10`** (`mov $0xa, %ebx`) | `0x26c54fc..0x26c557e` |
| `largestFiles` | `call 0x2273b00` (shared) | `cmp $0xa, %rbx` | **`10`** (`mov $0xa, %ebx`) | `0x26c554c..0x26c55c7` |
| `heaviestHistory` | `call 0x2273910` | `cmp $0xa, %rbx` | **`10`** (`mov $0xa, %eax`) | `0x26c5609..0x26c5641` |

**Qualification:** The limit `10` is now **Verified** (no longer provisional). The exact internal sort-key / tie-break instructions inside comparators `0x2273b00` and `0x2273910` were not expanded in this pass and remain **Partial**.

---

## 2. Updated `index.bytes` Candidate Xrefs (**PARTIAL / STILL OPEN**)

Direct `.text` RIP-relative xrefs were located for all three SQLite size queries:
- `PRAGMA page_count` (`0x1ba9fc8`) ← `0x259a394`, `0x259a849`
- `PRAGMA page_size` (`0xf5e70`) ← `0x259a00b`, `0x259a264`
- `SELECT COALESCE(SUM(length(CAST(name AS BLOB)) + length(CAST(body AS BLOB))), 0) FROM files_fts` (`0x1bab5cf`) ← `0x25b09e7`, `0x25b0c0f`

Notice `0x259a00b`/`0x259a394` sit in the same function region (`0x259a...`), while `0x25b09e7` sits immediately adjacent to `index.files` / `index.extractedTextBytes` (`0x25b074d`!). However, because the assignment dataflow into the `index.bytes` struct field was not directly traced in this pass, `index.bytes` remains **Unknown / Open** — do not alter `compute_index_bytes_provisional()` yet.

---

## 3. Remaining Unresolved Qualifications (Preserved)

| Area | Status | Notes |
|---|---|---|
| Top-N limit (`largestNotes`, `largestFiles`, `heaviestHistory`) | **Verified = `10`** | Closed at `0x26c5501`, `0x26c5551`, `0x26c560e`. |
| Sort keys / tie-breakers inside `0x2273b00` & `0x2273910` | **Partial** | Shared comparator for notes/files (`0x2273b00`), separate for history (`0x2273910`); exact field tie-break order not expanded. |
| `attachments` vs `otherFiles` classification | **Unknown** | Extension/kind classification list not yet traced to `vault_stats`. |
| Empty/missing `liveDocs` orphan behavior | **Unknown** | Still isolated in `is_orphan_doc_provisional()`. |
| `index.bytes` source | **Unknown** | `PRAGMA page_count * page_size` (`0x259a...`) vs `files_fts` BLOB sum (`0x25b09e7`) vs disk DB size. |
| Filesystem exclusions (`.benaiosignore`, hidden dirs, etc.) | **Unknown** | Current `.context` + symlink exclusion remains a qualification. |
| `notes.empty` semantics (0 bytes vs whitespace-only) | **Unknown** | Current `bytes == 0` check remains a qualification. |
| Activity integer-boundary arithmetic | **Partial** | Saturating arithmetic handles normal ranges; extreme `i64` boundary equivalence not proven. |

---

## 4. Recommendation

- Keep `src-tauri/src/vault_lifecycle.rs` unchanged for now — the newly verified `top-N = 10` matches the existing `PROVISIONAL_TOP_N = 10` value, so no code change is needed until at least `index.bytes` (`0x25b09e7` vs `0x259a...`) and `notes.empty` / `attachments` are resolved.
- This document records the closure of `top-N = 10` and preserves all remaining unknowns honestly.
