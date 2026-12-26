# Stage 6.1 — OAuth Loopback Implementation Report

**Baseline:** `d74db19c13b65f12eec64f1f814ea66b02db3338` (Stage 6.0 accepted)  
**Scope:** Strictly `src-tauri/src/oauth.rs`, `OAuthState` management in `src-tauri/src/lib.rs`, and replacing the 3 `google_oauth_*` stubs in `src-tauri/src/commands.rs`. Keychain, vault config, sync rules, lifecycle commands, and all Stage 1–5 accepted subsystems remain untouched.

## 1. Recovered Behaviour & Strings Implemented (`.rodata` `0x1bb1b00`–`0x1bb1d68`, `index-DmslMJJJ.js`)
- `google_oauth_listen()` binds exclusively to `127.0.0.1:0` (ephemeral port) and returns `{ port, state }`.
- `google_oauth_await()` awaits `/cb?state=...&code=...` on a blocking task (reporting `"oauth: await task failed: {e}"` on join failure), validates `state` before accepting/returning any code, percent-decodes query params, returns the authorization code string, and renders the recovered HTML titles/bodies:
  - Success (`200 OK`): `"Finishing sign-in"` / `"Agent Brain is completing sign-in and will return to the front automatically. If it doesn't, open Agent Brain yourself."`
  - Error (`400 Bad Request`): `"Sign-in failed"` / `"That didn't go through. Close this tab and try again from the app."`
  - State mismatch error: `"unexpected sign-in callback (state mismatch)"`
  - Missing code error: `"missing authorization code"`
- `google_oauth_return_to_app()` unminimizes/shows/focuses the `"main"` window and logs:
  - `"[oauth] sign-in completed but the main window was unavailable"`
  - `"[oauth] could not focus the app after sign-in: {e}"`

*(Total registered IPC handlers: **93** — **93** implemented, **0** stubs.)*

## 2. Stage 6.1 Security & Edge-Case Handling
- **CSPRNG `state`:** 64 hex chars from two `uuid::Uuid::new_v4()` values (security requirement; exact original RNG call is not independently verified).
- **Loopback only:** Binds exclusively to `127.0.0.1:0`; non-`/cb` paths return `404`, non-`GET` methods return `405`.
- **Single-use & replacement (updated Stage 6.1.1):** `await_code` takes ownership of the pending listener (so a duplicate await fails cleanly) while keeping the listener's `Arc<AtomicBool>` cancellation handle registered in `OAuthInner::in_flight` until the wait exits (cleared only via `Arc::ptr_eq` so an earlier exiting task cannot clear a newer listener's handle). Calling `listen()` cancels both queued and in-flight listeners.
  - Sequential replacement (`listen()` followed by `listen()`) is covered by `timeout_and_replacement_listener_cancel_cleanly`.
  - In-flight replacement cancellation (background `await_code()` cancelled by a new `listen()`, followed by valid callback on the replacement listener) is covered by `replacing_listener_cancels_in_flight_await_and_accepts_new_callback`.
- **No external network calls:** Tests use isolated local TCP requests to `127.0.0.1` only.

## 3. Preserved Partial / Unknown Details
- Exact original `state` RNG implementation.
- Exact original timeout duration (defaulted to `300s`).
- Whether the original listener aborts or continues waiting after a mismatched `state` callback (implemented to reject immediately and return `MSG_STATE_MISMATCH` so an invalid callback cannot hijack the session).
- Exact duplicate-await and timeout error strings.
- All Stage 1.1.1–6.0 limitations remain preserved in `RECONSTRUCTION-TRACEABILITY.md`.
