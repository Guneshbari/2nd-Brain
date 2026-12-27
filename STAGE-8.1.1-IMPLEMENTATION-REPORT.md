# Stage 8.1.1 — Attachment HTTPS/TLS Transport Implementation Report

**Status:** Stage 8.1.1.2.1 complete and locally verified (**85/85** Rust unit tests + **1/1** E2E workflow test).
**Baseline:** `191b8121ac33c66b3e4994540f646c2411293f02` (`STAGE-8.1-EVIDENCE-SUPPLEMENT.md`).

---

## 1. Dependency Stack (`src-tauri/Cargo.toml`)

Verified via `cargo info reqwest@0.13.4` before editing `Cargo.toml`:

- `reqwest = { version = "=0.13.4", default-features = false, features = ["rustls-no-provider", "http2", "charset", "stream"] }`
  - `rustls-no-provider` avoids pulling `aws-lc-rs` (which `reqwest`'s `rustls` feature enables by default) and instead pairs `rustls-platform-verifier` with our explicit `ring` provider.
- `rustls = { version = "0.23", default-features = false, features = ["ring", "std", "tls12"] }`
  - Installs `rustls::crypto::ring::default_provider()` idempotently, matching the original binary's `ring-0.17.14` stack (no `aws-lc-rs`, no `native-tls`, no `openssl`).
- `futures-util = "0.3"` for incremental `stream::unfold` upload tracking and `resp.bytes_stream()` download streaming.
- Dev-only test dependencies: `rcgen = "0.13"` and `tokio-rustls = { version = "0.26", default-features = false, features = ["ring", "tls12"] }` for real local loopback HTTPS/TLS integration tests (zero production cloud endpoints contacted).

---

## 2. Evidence vs. Implementation Matrix

| Area | Original Evidence | Implementation (`src-tauri/src/sync_batches.rs`) | Status |
| --- | --- | --- | --- |
| Client construction | Fallible path (`@0x2407d7e`, `"HTTP client unavailable: {}"`) | Separate `build_attachment_client()` call per operation (does not assume upload & download share an instance) | **Verified** |
| HTTPS/TLS transport | `reqwest-0.13.4` + `rustls` + `ring-0.17.14` + `rustls-platform-verifier` | `https://` and `http://` supported via `reqwest 0.13.4` (`rustls-no-provider` + `ring`); other schemes rejected | **Verified** (stack) / **Unknown** (custom client TLS opts) |
| Upload `range` validation | `@0x2406855` → `"range {}..{} is outside {} ({} bytes)"` | Exact error format enforced before transmission | **Verified** |
| Upload `expectedSize` / empty guard | `@0x2406cf7`, `@0x24073dc` | Exact error formats enforced (`"file is empty, intent declared {n}"`, `"size is {actual} bytes, intent declared {n}"`) | **Verified** |
| Upload `expectedSha256` guard | `0x1528f5` → `"file changed during upload"` | Checked pre-upload and size re-checked post-read | **Verified** |
| Upload HTTP method validation | `@0x24093bf` → `"invalid HTTP method: {}"` | Validated via `reqwest::Method::from_bytes` | **Verified** |
| Incremental upload & early-response check | `@0x24094b2` → `"upload failed: the server answered before all {} bytes of {} were sent"` | Bounded **file-backed snapshot streaming**: `snapshot_and_hash_file_streaming()` copies the source into a private temp snapshot in `std::env::temp_dir()` (created with Unix mode `0600`; `TempSnapshotGuard` is constructed only after `create_new` succeeds) while hashing in `64 KiB` chunks (no whole-file `std::fs::read`). `tokio::fs::File` streams from the immutable snapshot starting at `range_start` (`64 KiB` chunks). Post-send `hash_file_streaming()` detects **persistent** source modifications (including same-size changes still present when the check runs) and returns `"file changed during upload"`; it cannot detect a modify-then-restore cycle completed before the check runs, though the snapshot still guarantees transmitted bytes match the validated snapshot. Full-file `sha256` is preserved for range uploads. `yielded` tracks **bytes yielded from the snapshot stream to the HTTP transport** (not kernel/socket-acknowledged transmission). | **Verified** (behaviour, snapshot integrity & tests) / **Partial** (exact original stream closure) |
| Download `tree` scope & atomic write | `Ut()` (`@811041`), `0x1bb03e4` | Enforces `attachments/` when `tree == false`; rejects symlinks; streams to `create_new(true)` sibling temp file, `sync_all()`, `rename()` with failure cleanup | **Verified** |
| Download SHA-256 verification | `@0x2516723` → `"downloaded bytes hash to {}, expected {}"` | Incremental SHA-256 hashing during stream; temp file removed on mismatch | **Verified** |
| Download HTTP error formatting | `@0x25153d2` → `"download failed: HTTP {} {}"` | Returns `"download failed: HTTP {status} {reason}"` on non-2xx | **Verified** |
| Caller headers (incl. `Range`) | JS `headers` map forwarded verbatim | Preserved verbatim via `HeaderMap`; no invented download-resume contract | **Verified** |
| Redirect policy | Crate module present; app policy **Unknown** | Reconstruction default: `reqwest::redirect::Policy::limited(10)` | **Unknown** (original policy) |
| Timeouts | No literal recovered; **Unknown** | Reconstruction defaults: `connect_timeout(15s)`, `timeout(60s)` | **Unknown** (original values) |
| Retry policy | Crate module present; app policy **Unknown** | No automatic retries in Rust (caller handles retries) | **Unknown** (original policy) |
| Response size cap | No literal recovered; **Unknown** | Reconstruction safety bound: `MAX_HTTP_RESPONSE_BYTES = 64 MiB` | **Unknown** (original limit) |
| `delete_files_batch` / `materialize_notes_batch` / `apply_bootstrap_batch` | Unchanged from Stage 7.3.2 | Preserved untouched (fail-closed `.benaiosignore`, `O_NOFOLLOW`, etc.) | **Preserved** |

---

## 3. Local Integration Tests Added

- `snapshot_and_hash_creates_owner_only_temp_file_and_cleans_up_on_drop` (`#[cfg(unix)]`): verifies the temp snapshot is created with mode `0600` and deleted when `TempSnapshotGuard` drops.
- `upload_attachment_rejects_same_size_mutation_and_sends_snapshot_bytes`: mutates the source file to different contents of the **exact same byte length** between validation and transmission; verifies upload returns `"file changed during upload"` and the server received only the original validated snapshot bytes.
- `upload_attachment_streams_multiple_chunks_with_range_and_sha`: uploads a multi-chunk subrange (`140,000` bytes across `64 KiB` chunks) from a `160,000`-byte file and verifies exact sliced bytes, `bytes_sent`, and full-file `sha256`.
- `upload_attachment_detects_early_server_response_before_full_body`: uses an `8 MiB` file against a local HTTP fixture that replies immediately after receiving headers; asserts the exact recovered error `"upload failed: the server answered before all {total} bytes of attachments/large.bin were sent"`.
- `upload_and_download_attachment_work_over_local_https_tls`: real loopback TLS handshake using `rcgen` self-signed cert + `tokio-rustls` + `reqwest::Client` trusting that local test root cert; verifies HTTPS `PUT` upload and `GET` download end-to-end. *(Note: this proves the transport performs TLS handshakes, not the default production client against the OS certificate store.)*
- `download_attachment_handles_chunked_and_redirects`: verifies `302 Found` redirect following and `Transfer-Encoding: chunked` streaming download.
- `upload_attachment_enforces_recovered_validation_errors`: verifies exact strings for empty file intent, size mismatch, out-of-bounds range, and invalid HTTP method.
- Preserved: `upload_and_download_attachment_work_against_local_http_fixture`, `download_attachment_enforces_tree_scope_and_original_sha_error_format`, and all Stage 7.3.2 fail-closed `.benaiosignore` tests.

**Note:** `rustls::crypto::ring::default_provider()` carries a deprecation warning in `rustls 0.23.49` regarding post-quantum algorithms; scoped `#[allow(deprecated)]` is used strictly to preserve parity with the original binary's `ring-0.17.14` provider.
