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

### 1.4 Command Contract Comparison (Pre-Stage-2 Baseline vs Final Stage 2.1 Status)

| Command | Original Request Contract | Original Response | Pre-Stage-2 Baseline (1b07a48) | Final Stage 2.1 Status |
|---|---|---|---|---|
| `load_yjs_state` | JSON `{ docId, expectedEpoch }` | Binary `Gpe` + `Tme` | JSON (missing `lastUpdateId`) | **Implemented & verified** (`Response` + real `MAX(id)` trailer + bounds-checked TS decoder). |
| `append_yjs_update` | `G1({ docId, expectedEpoch }, updateBytes)` | `void` | JSON args | **Implemented & verified** (`InvokeBody::Raw` + `encodeG1Frame`). |
| `save_yjs_snapshot` | `G1({ docId, expectedEpoch, snapshotLen, upTo }, snapshotBytes, stateVectorBytes)` | `void` | JSON args | **Implemented & verified** (`InvokeBody::Raw` + `encodeG1Frame`). |
| `list_yjs_state_vectors` | JSON `{ expectedEpoch }` | Binary `Kpe` | JSON array | **Implemented & verified** (`Response` + bounds-checked TS decoder). |
| `save_yjs_state_vectors` | `G1({ expectedEpoch, entries: Array<[docId, svLen]> }, ...svBytes)` | `void` | Missing / unregistered | **Implemented & verified** (`yjs.rs`, `commands.rs`, `lib.rs`, `ipc.ts`). |
| `clear_yjs_doc` | JSON `{ docId, expectedEpoch }` | `void` | Implemented | **Implemented & verified**. |
| `prune_yjs_docs` | JSON `{ live, expectedEpoch }` | `number` | Implemented | **Implemented & verified** (empty live-set guard preserved). |

## 2. Editor Audit & Stage 2.1 Lifecycle Alignment (`Editor-Cw8vL9CJ.js`, `51,458` bytes)
- Verified from `Editor-Cw8vL9CJ.js` (`y-codemirror.next` pattern):
  - `this._ytext.observe(this._observer)` applies non-local `Y.Text` deltas back into CodeMirror annotated to prevent echo loops; `destroy()` calls `unobserve`.
  - CodeMirror's own `history()` extension is **not** used; undo/redo is driven exclusively by `Y.UndoManager`.
  - Editor mount lifecycle is keyed by document identity (`docId` / `activePath` / `epoch`), not `noteContent`.
- **Stage 2.1 Corrections Applied (`src/components/Editor.tsx`):**
  - Removed CodeMirror `history()` and `historyKeymap`; `Mod-z` / `Mod-Shift-z` / `Mod-y` call `Y.UndoManager` exclusively.
  - Added bidirectional `yText.observe(onYTextChange)` applying non-local deltas back into `EditorView` with `ySyncOrigin` annotation; properly unobserves on cleanup.
  - Removed `noteContent` from `useEffect` dependencies (uses `initialContentRef`) so post-save refreshes never destroy/remount `EditorView`, `Y.Doc`, or `Y.UndoManager`.
  - Added lifecycle tests in `src/__tests__/editor.test.tsx` (no remount on `noteContent` update, reload on document switch, binary `G1` snapshot sent on Save).
- **Still Partial / Unknown:**
  - Custom CodeMirror decoration plugins (inline frontmatter/wikilink/callout widgets) and exact snapshot compaction debounce timer remain **Unknown**.
  - All 5 Stage 1.1.1 unknowns remain preserved in `STAGE-1.1-COMPATIBILITY-AUDIT.md`.
