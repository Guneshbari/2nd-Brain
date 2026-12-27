# Stage 8.1 — Attachment Transport Evidence Supplement

**Status:** Evidence-only supplement (no attachment transport code modified).  
**Target Binary:** `/home/gnx/Projects/agent-brain-re/extracted/squashfs-root/usr/bin/desktop` (`SHA-256: f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`)  
**ELF Sections (`readelf -SW`):** `.rodata` VA `0xd2000` (file off `0xd2000`, size `0x1bdf2a5`); `.text` VA `0x1ef8a40` (file off `0x1ef7a40`, size `0x1014596`). Ghidra image base adds `+0x100000` to ELF VAs (`AGENT-BRAIN-NATIVE-FUNCTION-MAP.md`).

> **Scope note:** This supplement strictly separates **verified application-code xrefs** from **standard crate defaults** and **unknowns**. No `src-tauri/src/sync_batches.rs` or HTTP transport code was changed.

---

## 1. Verified Native Code Clusters (RIP-Relative `.text` → `.rodata` Xrefs)

### A. `upload_attachment` Cluster (`VA 0x2406400..0x2409800` / Ghidra `0x2506400..0x2509800`)

| `.text` VA | Ghidra Addr | `.rodata` VA | Recovered String / Field | What It Proves | Confidence |
| --- | --- | --- | --- | --- | --- |
| `0x240663c` | `0x250663c` | `0x151732` | `"method"` | Deserialized IPC field for HTTP method | **Verified** |
| `0x2406855` | `0x2506855` | `0xec3a7` | `"range {}..{} is outside {} ({} bytes)"` | Local byte-range validation before sending | **Verified** |
| `0x24069f7` | `0x25069f7` | `0x14b52a` | `"headers"` | Deserialized IPC headers map | **Verified** |
| `0x2406b55` | `0x2506b55` | `0x151738` | `"range"` | Deserialized IPC upload range `(start, end)` | **Verified** |
| `0x2406cf7` | `0x2506cf7` | `0xea2b8` | `"size is {} bytes, intent declared {}"` | Compares on-disk file size against `expectedSize` | **Verified** |
| `0x2406dcc` | `0x2506dcc` | `0x1512e9` | `"expectedSha256"` | Deserialized IPC SHA-256 guard | **Verified** |
| `0x24073dc` | `0x25073dc` | `0xee36b` | `"file is empty, intent declared {}"` | Explicit rejection when file is 0 bytes while `expectedSize > 0` | **Verified** |
| `0x240773f` | `0x250773f` | `0x15173d` | `"expectedSize"` | Deserialized IPC size guard | **Verified** |
| `0x2407d7e` | `0x2507d7e` | `0xf1d74` | `"HTTP client unavailable: {}"` | Lazy/fallible `reqwest::Client` construction error wrapper | **Verified** |
| `0x240909b` | `0x250909b` | `0xd8212` | `"upload failed: {}"` | Outer upload error prefix | **Verified** |
| `0x24093bf` | `0x25093bf` | `0xdce65` | `"invalid HTTP method: {}"` | Explicit HTTP method validation before request dispatch | **Verified** |
| `0x24094b2` | `0x25094b2` | `0xe7bc9` | `"upload failed: the server answered before all {} bytes of {} were sent"` | **Incremental/streaming upload tracking** detects early server response before full byte count is sent | **Verified** |

### B. `download_attachment` Cluster (`VA 0x2514800..0x2517000` / Ghidra `0x2614800..0x2617000`)

| `.text` VA | Ghidra Addr | `.rodata` VA | Recovered String | What It Proves | Confidence |
| --- | --- | --- | --- | --- | --- |
| `0x2514c2f` | `0x2614c2f` | `0xe5fb5` | `"download failed: {}"` | Outer download error prefix | **Verified** |
| `0x25153d2` | `0x26153d2` | `0xe3b4a` | `"download failed: HTTP {} {}"` | Non-2xx HTTP status formatted with status + reason/body | **Verified** |
| `0x2516723` | `0x2616723` | `0xdeebd` | `"downloaded bytes hash to {}, expected {}"` | SHA-256 verification error format (matches JS `vwe` regex `@811111`) | **Verified** |

---

## 2. Application Configuration vs. Standard Crate Defaults

| Topic | Verified Application Evidence | Standard Crate Default / Unproven | Classification |
| --- | --- | --- | --- |
| **HTTP client construction** | Fallible construction path (`@0x2407d7e`, `"HTTP client unavailable: {}"`) inside the `upload_attachment` cluster. | Exact `ClientBuilder` method calls (timeouts, pool, HTTP/2, default headers) are not yet decompiled from Ghidra pseudocode. | **Partial** (existence verified; builder options **Unknown**) |
| **TLS backend & root CA** | Binary bundles `reqwest-0.13.4`, `hyper-rustls-0.27.9`, `tokio-rustls-0.26.4`, `rustls-0.23.46`, `rustls-webpki-0.103.15`, `ring-0.17.14`, and `rustls-platform-verifier-0.7.0`. No `native-tls`, `openssl`, `webpki-roots`, or `rustls-native-certs` present. | **Not proven by crate presence alone** whether the attachment client sets a custom `tls_config`, disables cert validation, or relies on `reqwest`'s default rustls+platform-verifier selection. | **Partial** (bundled stack **Verified**; client-specific TLS options **Unknown**) |
| **Redirect policy** | `reqwest-0.13.4/src/redirect.rs` and `tower_http::follow_redirect::RequestUri` are bundled. | **Not proven** whether the attachment client uses `reqwest`'s default policy (10 redirects) or a custom policy (e.g., `Policy::none()` / cross-origin auth-header stripping). | **Unknown** (app-specific policy) |
| **Upload `range` trace** | JS `Dme` (`@461104`) passes `range: range ?? null` → Rust deserializes `range` (`@0x2406b55`) → bounds-checks against local file size (`@0x2406855`, `"range {}..{} is outside {} ({} bytes)"`) → transmits bytes with premature-response check (`@0x24094b2`). | Exact slicing vs seek-and-stream implementation inside the body stream closure is not yet decompiled. | **Verified** (arg + validation + early-response check) / **Partial** (exact stream closure) |
| **Download `Range` behaviour** | JS `_me` (`@461409`) has **no** dedicated `range` field. Caller passes `headers = r.direct ? {} : authHeaders()` (`@850294`). No download-range `.rodata` string was found in `0x2514800..0x2517000`. | A caller-supplied `Range` header inside `headers` would be forwarded transparently. Explicit Rust-side `Range` resume logic is **not** evidenced, though un-decompiled code outside this cluster cannot be ruled out. | **Partial** (no IPC `range` arg **Verified**; header forwarding **Verified**; absent native resume **Inferred**) |
| **Request body streaming vs buffering** | `@0x24094b2` (`"upload failed: the server answered before all {} bytes of {} were sent"`) directly proves the upload path tracks bytes sent concurrently with waiting for the HTTP response — i.e., **streaming upload** (not a single buffered `Vec<u8>` PUT). | Exact chunk size and whether `download_attachment` streams directly to the temp file or buffers up to a cap in memory before writing are **not** yet decompiled. | **Verified** (upload streaming/byte tracking) / **Unknown** (download streaming vs buffering) |
| **Timeouts** | No timeout literal recovered in either cluster (`0x2406400..0x2409800` or `0x2514800..0x2517000`). | Current reconstruction uses 30s `TcpStream` read/write timeouts as a local safety default. | **Unknown** |
| **Size limits** | No attachment HTTP response cap string found in either cluster. | Current `MAX_HTTP_RESPONSE_BYTES = 64 MiB` is strictly a reconstruction safety guard. | **Unknown** |
| **Retry & proxy** | `reqwest-0.13.4/src/retry.rs` and `proxy.rs` are present in the binary. | Effective attachment-client retry/proxy configuration is **not** proven by module presence. | **Unknown** |

---

## 3. Recommended Stage 8.1.1 Readiness

Before replacing `TcpStream` with `reqwest` in `src-tauri/src/sync_batches.rs`:

1. **Already safe to align (verified by `.rodata` xrefs above):**
   - Exact upload errors: `range {start}..{end} is outside {path} ({size} bytes)` (`@0x2406855`), `size is {actual} bytes, intent declared {expected}` (`@0x2406cf7`), `file is empty, intent declared {expected}` (`@0x24073dc`), `invalid HTTP method: {method}` (`@0x24093bf`), `HTTP client unavailable: {err}` (`@0x2407d7e`), `upload failed: the server answered before all {n} bytes of {path} were sent` (`@0x24094b2`).
   - Exact download errors: `download failed: HTTP {status} ...` (`@0x25153d2`), `downloaded bytes hash to {actual}, expected {expected}` (`@0x2516723`).
2. **Still explicitly Unknown (do not claim 1:1 parity when implementing):**
   - Exact `ClientBuilder` redirect policy, timeouts, proxy settings, retry policy, download streaming vs buffering, and backend response size cap.
