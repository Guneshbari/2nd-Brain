# Stage 8.1 — Attachment HTTPS/TLS Transport Evidence Audit

**Status:** Evidence-only audit (no attachment transport code changed in this checkpoint).  
**Target Binary:** Agent Brain `0.1.127` (`desktop` `SHA-256: f02cc08fb009b98d16d580ca9f27777c82696d5675d463ca135678e94d80315d`)  
**Primary Sources:** Original ELF `.rodata` (`extracted/squashfs-root/usr/bin/desktop`), original frontend bundle (`frontend/assets/index-DmslMJJJ.js`).

---

## 1. Crate & TLS Stack Evidence

| Component | Original Evidence | Classification |
| --- | --- | --- |
| HTTP client | `reqwest-0.13.4` (`async_impl/client.rs`, `request.rs`, `response.rs`, `body.rs`, `connect.rs`, `dns/gai.rs`, `proxy.rs`, `redirect.rs`, `retry.rs`, `util.rs`) | **Verified** |
| HTTP transport engine | `hyper-1.10.1`, `hyper-util-0.1.20`, `http-1.4.2` | **Verified** |
| TLS integration | `hyper-rustls-0.27.9`, `tokio-rustls-0.26.4`, `rustls-0.23.46`, `rustls-webpki-0.103.15` | **Verified** |
| Crypto provider | `ring-0.17.14` (no `aws-lc-rs`, `native-tls`, or `openssl` crate paths present) | **Verified** |
| Root CA verification | `rustls-platform-verifier-0.7.0` (OS trust store; no `webpki-roots` or `rustls-native-certs` paths present) | **Verified** |
| Compression crate | `flate2-1.1.9` is bundled (also used by ZIP/OOXML); whether `reqwest` gzip feature is enabled | **Unknown** |
| Original Rust module | `src/attachments.rs` present in `.rodata` | **Verified** |

---

## 2. IPC & Transport Behaviour Matrix

| Area | Evidence | Current Reconstruction | Classification |
| --- | --- | --- | --- |
| `upload_attachment` IPC args | `index-DmslMJJJ.js` `@461104` (`Dme`): `{ relPath, url, method: method ?? "PUT", headers: headers ?? {}, range: range ?? null, expectedSha256, expectedSize, expectedEpoch }` | Matches args | **Verified** |
| `download_attachment` IPC args | `index-DmslMJJJ.js` `@461409` (`_me`): `{ url, relPath, headers: headers ?? {}, expectedSha256, tree: tree ?? false, expectedEpoch }` (no `range` argument) | Matches args | **Verified** |
| Presigned direct URL auth headers | `index-DmslMJJJ.js` `@850294`: `const d = r.direct ? {} : authHeaders()` — omits auth headers for direct presigned URLs | Callers pass `headers` map | **Verified** (JS caller) |
| Webview fallback on Rust transport failure | `index-DmslMJJJ.js` `@846869` / `@850425`: disables `rustTransport` and falls back to `putBytes`/`fetchBytes` if `vQ(err)` is true; rethrows hash/type/path errors matched by `vwe` (`@811111`) | Not wired in reconstructed UI | **Verified** (JS) / **Partial** (UI) |
| Redirect policy | `reqwest-0.13.4/src/redirect.rs`, `tower_http::follow_redirect::RequestUri`, `"error following redirect"`, `"too many redirects"` exist in `.rodata`; exact max redirect count or custom policy (e.g., auth-header stripping on cross-origin redirect) | Plain HTTP client does not follow redirects | **Partial** (crate default vs custom policy **Unknown**) |
| Upload byte `range` | `.rodata` `0xec3a8`: `"range {start}..{end} is outside {path} ({size} bytes)"`; `upload_attachment` accepts `range` | Slices local file bytes; error wording differs slightly | **Verified** (arg & bounds concept) |
| Download `Range` requests | No `range` parameter on `download_attachment` IPC wrapper (`_me`); `content-range` / `accept-ranges` strings appear only in `http` header tables and `tauri::protocol::asset` | Unsupported in `download_attachment` | **Inferred** (not used by `download_attachment`) |
| Headers forwarding | Both wrappers forward caller-supplied `headers` map; `reqwest` builds request headers | Forwarded verbatim over plain HTTP | **Verified** |
| Streaming & response framing | `reqwest-0.13.4/src/async_impl/body.rs` & `response.rs` + `hyper-1.10.1`; `.rodata` `0xe7bca`: `"upload failed: the server answered before all {n} bytes of {path} were sent"` | Plain HTTP reads `Content-Length` / `Transfer-Encoding: chunked` into memory (`Vec<u8>`) | **Partial** (no true streaming upload/download yet) |
| Timeouts | `reqwest-0.13.4` has default timeout machinery; no attachment-specific timeout literal recovered in `.rodata` or JS | Hardcoded 30s `TcpStream` read/write timeout | **Unknown** (original exact values) |
| Size limits | No attachment-specific HTTP response size cap recovered from `.rodata` or JS | `MAX_HTTP_RESPONSE_BYTES = 64 MiB` reconstruction safety bound | **Unknown** (original backend limit) |
| Retry policy | `reqwest-0.13.4/src/retry.rs` present (standard `reqwest` module); app-level retry logic resides in JS caller | No automatic retry in Rust | **Partial** |
| Proxy support | `reqwest-0.13.4/src/proxy.rs` present (standard `reqwest` module) | No proxy support in plain `TcpStream` | **Partial** |

---

## 3. Recovered Error Strings (`.rodata`)

| Offset | Exact String / Pattern | Classification |
| --- | --- | --- |
| `0xd8213` | `"upload failed: "` | **Verified** |
| `0xe7bca` | `"upload failed: the server answered before all {n} bytes of {path} were sent"` | **Verified** |
| `0x1528f5` | `"file changed during upload"` | **Verified** |
| `0xec3a8` | `"range {start}..{end} is outside {path} ({size} bytes)"` | **Verified** |
| `0xe3b4b` | `"download failed: HTTP {status} ..."` | **Verified** |
| `0xe5fb6` | `"download failed: "` | **Verified** |
| `0xdeebe` | `"downloaded bytes hash to {actual}, expected {expected}"` | **Verified** |
| `0x1bb03e4` | `"invalid attachment path segment"` | **Verified** |
| `0x1bb0403` | `"attachment path must be under attachments/"` | **Verified** |
| `0x1bb042d` | `"not a syncable binary file type"` | **Verified** |
| `0x1bb044c` | `"invalid tree binary path"` | **Verified** |

---

## 4. Recommended Implementation Plan for Stage 8.1.1 (Pending Review)

1. Add `reqwest = { version = "0.13", default-features = false, features = ["rustls", "stream"] }` (or matching `rustls` + `rustls-platform-verifier` + `ring` stack — verify exact feature names for `reqwest 0.13.4` before locking `Cargo.toml`).
2. Replace `std::net::TcpStream` plain-HTTP helpers in `src-tauri/src/sync_batches.rs` with async `reqwest::Client` supporting `https://` and `http://`, redirects, and streaming body read/write.
3. Align the exact upload range error (`0xec3a8`) and premature-response error (`0xe7bca`) where observable.
4. Keep `timeout` and max-response-size clearly marked as explicit reconstruction defaults unless recovered via Ghidra.
5. Add local HTTP + TLS (or loopback `reqwest` integration) tests verifying:
   - `PUT` upload with `range`, `expectedSha256`, `expectedSize`, custom headers.
   - `GET` download with `tree: false` / `tree: true`, redirects, chunked/Content-Length framing, and exact SHA mismatch error string.
   - Preserving all existing `allowExcluded` / `.benaiosignore` fail-closed tests.
