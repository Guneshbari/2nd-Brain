# Stage 7.0 — Remaining 13 IPC Commands Evidence Audit

**Baseline:** `600e4796f8f2dfbf44d8aff21b89d94e993c220b` (Stage 6.4.1 accepted; Stage 6.4 destructive lifecycle parity remains Partial as documented)  
**Target:** Agent Brain `0.1.127` (`com.benaios.context`)  
**Scope:** Documentation-only audit covering the final **13** unregistered `ipc.ts` commands. No source code modified.

## 1. Command Inventory & Recovered Evidence

### A. External File & Import/Export (3) — proposed **Stage 7.1**
| Command | Recovered JS Args | Return / Error Evidence | Confidence |
|---|---|---|---|
| `read_external_file` | `{ path, maxBytes }` | Raw binary (`Response` / `ArrayBuffer` → `new Uint8Array(n)`); exact error regex `/^file too large: (\d+)$/` (`index-DmslMJJJ.js:461790–461900`, `KY`). **Note:** current `src/api/ipc.ts:184–185` is a stale Phase 3B `call<unknown>` placeholder to be updated in Stage 7.1. | **Verified** (original JS) |
| `import_paths` | `{ dest, sources, expectedEpoch }` | `index-DmslMJJJ.js:458800`; `.rodata` `0x1518ed` | **Verified** (args) / **Unknown** (conflict/return shape) |
| `export_path` | `{ rel, dest, expectedEpoch }` | `index-DmslMJJJ.js:458880`; `.rodata` `0x1518df` | **Verified** (args) / **Unknown** (return shape) |

### B. Note-ID Repair & Sync Helpers (5) — proposed **Stage 7.2**
| Command | Recovered JS Args | Binary / JS Evidence | Confidence |
|---|---|---|---|
| `heal_note_id` | `{ path, docId, expectedEpoch }` | `index-DmslMJJJ.js:457183`; `.rodata` `0x1514fc` | **Verified** (args) / **Strong inference** (index update) |
| `rebind_note_id` | `{ path, docId, expectedEpoch }` | `index-DmslMJJJ.js:457103`; `.rodata` `0x151508` | **Verified** (args) / **Strong inference** (index update) |
| `swap_note_ids` | `{ entries, expectedEpoch }` | `index-DmslMJJJ.js:457683`; `.rodata` `0x15178e` | **Verified** (args) / **Unknown** (entry schema) |
| `content_evidence` | `{ docIds, expectedEpoch }` | `index-DmslMJJJ.js:457610`; `.rodata` `0xf8b40` | **Verified** (args) / **Unknown** (return schema) |
| `excluded_hashes` | `{ paths, expectedEpoch }` | `index-DmslMJJJ.js:463594`; `.rodata` `0x151544` | **Verified** (args) / **Unknown** (return schema) |

### C. Sync Batches & Cloud Attachments (5) — proposed **Stage 7.3**
| Command | Recovered JS Args | Binary / JS Evidence | Confidence |
|---|---|---|---|
| `delete_files_batch` | `{ items, expectedEpoch, allowExcluded }` | `.rodata` `0x1473af`: `"inbound removal batch exceeds 64 files"` | **Verified** (args, 64-file cap) |
| `materialize_notes_batch` | `{ items, expectedEpoch, indexOnly }` | `index-DmslMJJJ.js:460486`; `.rodata` `0x1514ab` | **Verified** (args) / **Unknown** (item/return shape) |
| `apply_bootstrap_batch` | `G1` binary frame: `{ expectedEpoch, entries: [{ docId, relPath, contentLen, snapshotLen, stateVectorLen }] }` + concatenated `[contentBytes, snapshot, stateVector]` per entry | **Original JS verified (`index-DmslMJJJ.js:460100–460480`, `HL`)** — see Section 1.D reconciliation below. `.rodata` `0x151496`. | **Verified** (original wire format) |
| `upload_attachment` | `{ relPath, url, method, headers, range, expectedSha256, expectedEpoch }` | `.rodata` `0x1528f5` (`"file changed during upload"`), `0xd8213`, `0xe7bca` | **Verified** (args, errors) |
| `download_attachment` | `{ url, relPath, headers, expectedSha256, tree, expectedEpoch }` | `.rodata` `0xe3b4b` (`"download failed: HTTP .. ..."`) | **Verified** (args, error) |

### D. Wire-Contract Reconciliation (`apply_bootstrap_batch` & `read_external_file`)
- **Contradiction resolved:** The current reconstructed `src/api/ipc.ts:281–282` (`call<unknown>("apply_bootstrap_batch", { items, expectedEpoch })`) is a **stale Phase 3B placeholder**, NOT the original application's IPC contract.
- **Authoritative original `index-DmslMJJJ.js:460100–460480` (`HL`):**
  ```js
  HL = (t, e) => {
    const n = new TextEncoder, s = t.map(i => n.encode(i.content));
    return ue("apply_bootstrap_batch", G1(
      { expectedEpoch: e != null ? e : null,
        entries: t.map((i, r) => ({
          docId: i.docId, relPath: i.relPath,
          contentLen: s[r].byteLength, snapshotLen: i.snapshot.byteLength,
          stateVectorLen: i.stateVector.byteLength
        })) },
      ...t.flatMap((i, r) => [s[r], i.snapshot, i.stateVector])
    ));
  }
  ```
- **Action for Stage 7.3:** Update `src/api/ipc.ts`'s `applyBootstrapBatch` to call `encodeG1Frame(...)` matching `HL` above when implementing the Rust `apply_bootstrap_batch` handler.
- **Similarly for Stage 7.1 (`read_external_file`):** Original `KY` (`index-DmslMJJJ.js:461790`) converts the raw binary `ArrayBuffer` into `new Uint8Array(n)` and maps `/^file too large: (\d+)$/` to `ExternalFileTooLarge(bytes)`. Update `src/api/ipc.ts:184–185` from `call<unknown>` to `invoke<ArrayBuffer>` + `Uint8Array` during Stage 7.1.

## 2. Preserved Cross-Stage Limitations
- All Stage 1.1.1–6.4.1 limitations remain explicitly deferred and unchanged in `RECONSTRUCTION-TRACEABILITY.md`:
  - Stage 6.4.1 permanent deletion (`remove_vault_dir_unverified`), whole-`.context/` reset (`remove_context_dir_unverified`), and `vault_stats` schema remain **Partial / Unverified**.
  - Stage 5.1.1–5.3.1, 4.1, 3.2, 2.1, and 1.1.1 residuals remain preserved.
