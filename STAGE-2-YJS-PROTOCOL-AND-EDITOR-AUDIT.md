# Stage 2 — Binary Yjs IPC Protocol Specification & Editor Audit

**Baseline:** `1b07a48683b210e9d820685a35241a3718e69319` (Stage 1.1.1 accepted)  
**Sources:** `/home/gnx/Projects/agent-brain-re/frontend/assets/index-DmslMJJJ.js`, `Editor-Cw8vL9CJ.js` (`51,458` bytes), `desktop` `.rodata` (`binary ipc:` strings).

## 1. Binary IPC Wire Format Specification (Verified)

### 1.1 `G1(meta, ...chunks)` — Request Frame (Frontend → Rust raw `tauri::ipc::Request`)
```text
[u32_le meta_len] [UTF-8 JSON meta (meta_len bytes)] [chunk_0] [chunk_1] ...
```
- **Verified `.rodata` error strings:**
  - `"binary ipc: truncated frame"` (frame `< 4` bytes)
  - `"binary ipc: meta length past end of frame"` (`4 + meta_len > frame.len()`)
  - `"binary ipc: bad json payload: <err>"` (invalid UTF-8 or JSON)
  - `"binary ipc: snapshot length past end of frame"` (snapshot slice past end)
  - `"binary ipc: state vector past end of frame"` (state vector slice past end)

### 1.2 `Gpe` + `Tme` — `load_yjs_state` Response Frame (Rust `tauri::ipc::Response` → JS `ArrayBuffer`)
```text
[u8 has_snapshot (0|1)]
[u32_le snap_len]                  // 0 when has_snapshot == 0
[snap_bytes (snap_len bytes)]
[u32_le update_count]
repeat update_count times:
  [u32_le update_len]
  [update_bytes (update_len bytes)]
// 9-byte Tme trailer (qL = 9):
[u8 has_last_update_id (0|1)]
[i64_le last_update_id]            // 0 when has_last_update_id == 0
```
- JS `Gpe` returns `{ snapshot: Uint8Array | null, updates: Uint8Array[], updateCount: number }`.
- JS `Tme` reads last 9 bytes; returns `Number(view.getBigInt64(1, true))` if `byte[0] === 1`, else `undefined`.

### 1.3 `Kpe` — `list_yjs_state_vectors` Response Frame (Rust `Response` → JS `ArrayBuffer`)
```text
[u32_le entry_count]
repeat entry_count times:
  [u32_le doc_id_len]
  [doc_id UTF-8 bytes (doc_id_len bytes)]
  [u32_le sv_len]
  [state_vector_bytes (sv_len bytes)]
```
- JS `Kpe` returns `Array<{ docId: string, stateVector: Uint8Array }>`.

### 1.4 Command Contract Comparison

| Command | Original Request Contract | Original Response | Current Stage 1.1.1 Status | Gap |
|---|---|---|---|---|
| `load_yjs_state` | JSON `{ docId, expectedEpoch }` | Binary `Gpe` + `Tme` | JSON `{ snapshot, stateVector, seq, updates }` (missing `lastUpdateId`) | Switch to binary `Response` + compute real `last_update_id` (`MAX(id)`). |
| `append_yjs_update` | `G1({ docId, expectedEpoch }, updateBytes)` | `void` | JSON `{ docId, update: number[], expectedEpoch }` | Switch to raw `G1` decoder in Rust + encoder in TS. |
| `save_yjs_snapshot` | `G1({ docId, expectedEpoch, snapshotLen, upTo }, snapshotBytes, stateVectorBytes)` | `void` (return unused by `Eme`) | JSON `{ docId, snapshot, stateVector, seq, compactUpToId }` | Switch to raw `G1` decoder (`upTo` maps to `compact_up_to_id`). |
| `list_yjs_state_vectors` | JSON `{ expectedEpoch }` | Binary `Kpe` | JSON `Array<{ docId, stateVector, seq }>` | Switch to binary `Kpe` `Response`. |
| `save_yjs_state_vectors` | `G1({ expectedEpoch, entries: Array<[docId, svLen]> }, ...svBytes)` | `void` | **Missing / unregistered** | Implement in `yjs.rs`, `commands.rs`, `lib.rs`, `ipc.ts`. |
| `clear_yjs_doc` | JSON `{ docId, expectedEpoch }` | `void` | Implemented | Verified match. |
| `prune_yjs_docs` | JSON `{ live, expectedEpoch }` | `number` | Implemented | Verified match (empty live-set guard preserved). |

## 2. Editor Audit (`Editor-Cw8vL9CJ.js`, `51,458` bytes)
- Uses **CodeMirror 6** (`@codemirror/state`, `@codemirror/view`, `@codemirror/commands`, `@codemirror/lang-markdown`, `@codemirror/language`, `@codemirror/search`, `@codemirror/lint`) with:
  - `lineNumbers` (optional), `history` / `UndoManager`, `fold`, `search`, `theme` (`cbk-theme` light/dark).
  - **Yjs `Y.Doc`** collaborative document state backed by `load_yjs_state` (`nh`), `append_yjs_update` (`XY`), `save_yjs_snapshot` (`Eme`), `get_disk_base` (`Yf`), `set_disk_base` (`Mx`).
  - Current `src/components/Editor.tsx` is a plain `<textarea>` calling `writeNote` with **no** CodeMirror 6 and **no** Yjs document lifecycle.
- **Unresolved Unknowns (preserved):**
  - All 5 Stage 1.1.1 unknowns remain documented in `STAGE-1.1-COMPATIBILITY-AUDIT.md`.
  - Exact CodeMirror 6 custom decoration plugins inside minified `Editor-Cw8vL9CJ.js` (e.g., exact debounce intervals for snapshot compaction and inline frontmatter widget styling) are only partially inferred; Stage 2 will implement a clean, verified CodeMirror 6 + `yjs` + `Y.UndoManager` editor wired to the real binary Yjs IPC layer without inventing fake cloud sync behaviour.
