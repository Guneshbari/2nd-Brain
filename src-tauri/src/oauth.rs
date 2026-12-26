//! Stage 6.1 — OAuth Loopback Listener (`src/oauth.rs`).
//!
//! Replaces the 3 `google_oauth_*` stubs with a `127.0.0.1:0` loopback listener,
//! CSPRNG `state` validation, `/cb?state=...&code=...` parsing, HTML response
//! rendering using verified `.rodata` strings (`0x1bb1b00`–`0x1bb1d68`), and
//! main-window refocusing.
//!
//! Security & reconstruction notes:
//! - CSPRNG `state` generation (`uuid::Uuid::new_v4()`) is a security requirement;
//!   the exact original RNG call is not independently verified.
//! - Exact original timeout duration, duplicate-callback handling, and whether a
//!   state mismatch aborts or keeps listening are explicitly marked Partial / Unknown.

use serde::Serialize;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

pub const OAUTH_BIND_ADDR: &str = "127.0.0.1:0";
pub const OAUTH_CALLBACK_PATH: &str = "/cb";
pub const DEFAULT_OAUTH_TIMEOUT: Duration = Duration::from_secs(300);

const MSG_MISSING_CODE: &str = "missing authorization code";
const MSG_STATE_MISMATCH: &str = "unexpected sign-in callback (state mismatch)";
const MSG_SIGN_IN_FAILED_TITLE: &str = "Sign-in failed";
const MSG_SIGN_IN_FAILED_BODY: &str =
    "That didn't go through. Close this tab and try again from the app.";
const MSG_FINISHING_TITLE: &str = "Finishing sign-in";
const MSG_FINISHING_BODY: &str =
    "Agent Brain is completing sign-in and will return to the front automatically. If it doesn't, open Agent Brain yourself.";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OAuthListenResult {
    pub port: u16,
    pub state: String,
}

struct PendingOAuth {
    listener: TcpListener,
    state: String,
    active: Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Default)]
struct OAuthInner {
    pending: Option<PendingOAuth>,
    in_flight: Option<Arc<std::sync::atomic::AtomicBool>>,
}

#[derive(Clone, Default)]
pub struct OAuthState(Arc<Mutex<OAuthInner>>);

impl OAuthState {
    /// Binds `127.0.0.1:0`, generates a fresh CSPRNG `state`, and cancels any
    /// previously queued OR in-flight OAuth listener.
    pub fn listen(&self) -> Result<OAuthListenResult, String> {
        let listener = TcpListener::bind(OAUTH_BIND_ADDR)
            .map_err(|e| format!("failed to bind OAuth loopback listener: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("failed to read OAuth listener address: {e}"))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("failed to configure OAuth listener: {e}"))?;

        let state = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let pending = PendingOAuth {
            listener,
            state: state.clone(),
            active: Arc::new(std::sync::atomic::AtomicBool::new(true)),
        };

        let mut guard = self
            .0
            .lock()
            .map_err(|_| "OAuth state lock poisoned".to_string())?;
        if let Some(prev) = guard.pending.take() {
            prev.active
                .store(false, std::sync::atomic::Ordering::SeqCst);
        }
        if let Some(prev_in_flight) = guard.in_flight.take() {
            prev_in_flight.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        guard.pending = Some(pending);

        Ok(OAuthListenResult { port, state })
    }

    /// Takes ownership of the pending listener and waits for a single valid
    /// `/cb?state=...&code=...` request until `timeout`.
    /// Keeps the cancellation handle registered in `OAuthState` for the full
    /// duration of the wait so a subsequent `listen()` call cancels it in flight.
    pub fn await_code(&self, timeout: Duration) -> Result<String, String> {
        let (pending, active_ref) = {
            let mut guard = self
                .0
                .lock()
                .map_err(|_| "OAuth state lock poisoned".to_string())?;
            let pending = guard
                .pending
                .take()
                .ok_or_else(|| "no pending OAuth sign-in listener".to_string())?;
            let active_ref = pending.active.clone();
            guard.in_flight = Some(active_ref.clone());
            (pending, active_ref)
        };
        let result = await_callback_on_listener(pending, timeout);
        if let Ok(mut guard) = self.0.lock() {
            if let Some(cur) = guard.in_flight.as_ref() {
                if Arc::ptr_eq(cur, &active_ref) {
                    guard.in_flight = None;
                }
            }
        }
        result
    }
}

fn await_callback_on_listener(pending: PendingOAuth, timeout: Duration) -> Result<String, String> {
    let deadline = Instant::now() + timeout;
    loop {
        if !pending.active.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("OAuth sign-in listener was cancelled".to_string());
        }
        match pending.listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

                let Some(req) = read_http_request_head(&mut stream) else {
                    continue;
                };
                let Some(first_line) = req.lines().next() else {
                    continue;
                };
                let mut parts = first_line.split_whitespace();
                let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
                    let _ = write_http_response(&mut stream, 400, "Bad Request", "text/plain", "");
                    continue;
                };
                if method != "GET" {
                    let _ = write_http_response(
                        &mut stream,
                        405,
                        "Method Not Allowed",
                        "text/plain",
                        "",
                    );
                    continue;
                }

                let (path, query) = match target.split_once('?') {
                    Some((p, q)) => (p, q),
                    None => (target, ""),
                };
                if path != OAUTH_CALLBACK_PATH {
                    let _ = write_http_response(&mut stream, 404, "Not Found", "text/plain", "");
                    continue;
                }

                let params = parse_query(query);
                let got_state = params
                    .iter()
                    .find(|(k, _)| k == "state")
                    .map(|(_, v)| v.as_str());
                let got_code = params
                    .iter()
                    .find(|(k, _)| k == "code")
                    .map(|(_, v)| v.as_str())
                    .filter(|s| !s.is_empty());

                // Reject state mismatch before accepting or returning any code.
                if got_state != Some(pending.state.as_str()) {
                    let html = render_html(MSG_SIGN_IN_FAILED_TITLE, MSG_SIGN_IN_FAILED_BODY);
                    let _ =
                        write_http_response(&mut stream, 400, "Bad Request", "text/html", &html);
                    return Err(MSG_STATE_MISMATCH.to_string());
                }

                let Some(code) = got_code else {
                    let html = render_html(MSG_SIGN_IN_FAILED_TITLE, MSG_SIGN_IN_FAILED_BODY);
                    let _ =
                        write_http_response(&mut stream, 400, "Bad Request", "text/html", &html);
                    return Err(MSG_MISSING_CODE.to_string());
                };

                let html = render_html(MSG_FINISHING_TITLE, MSG_FINISHING_BODY);
                let _ = write_http_response(&mut stream, 200, "OK", "text/html", &html);
                return Ok(code.to_string());
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err("OAuth sign-in timed out".to_string());
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(e) => {
                return Err(format!("loopback accept failed: {e}"));
            }
        }
    }
}

fn read_http_request_head(stream: &mut impl Read) -> Option<String> {
    let mut out = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while out.len() < 8192 {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                out.extend_from_slice(&chunk[..n]);
                if out.windows(4).any(|w| w == b"\r\n\r\n") || out.windows(2).any(|w| w == b"\n\n")
                {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    if out.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&out).to_string())
}

fn write_http_response(
    stream: &mut impl Write,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn render_html(title: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{title} — Agent Brain</title></head><body><main class=\"card\"><h1>{title}</h1><p>{body}</p></main></body></html>"
    )
}

fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((k, v)) => (percent_decode(k), percent_decode(v)),
            None => (percent_decode(pair), String::new()),
        })
        .collect()
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                    continue;
                }
                out.push(bytes[i]);
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Focuses the main window after sign-in, preserving the recovered log strings
/// when the window is unavailable or focusing fails.
pub fn return_to_app(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        eprintln!("[oauth] sign-in completed but the main window was unavailable");
        return;
    };
    let _ = window.unminimize();
    let _ = window.show();
    if let Err(e) = window.set_focus() {
        eprintln!("[oauth] could not focus the app after sign-in: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    fn send_get(port: u16, path_and_query: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let req = format!(
            "GET {path_and_query} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        s.write_all(req.as_bytes()).unwrap();
        s.flush().unwrap();
        let mut resp = String::new();
        let _ = s.read_to_string(&mut resp);
        resp
    }

    #[test]
    fn valid_callback_returns_code_and_finishing_html() {
        let oauth = OAuthState::default();
        let info = oauth.listen().unwrap();
        assert_ne!(info.port, 0);
        assert_eq!(info.state.len(), 64);

        let oauth_bg = oauth.clone();
        let handle = std::thread::spawn(move || oauth_bg.await_code(Duration::from_secs(5)));

        // Non-callback path gets 404 and listener keeps waiting.
        let r404 = send_get(info.port, "/favicon.ico");
        assert!(r404.starts_with("HTTP/1.1 404"));

        let resp = send_get(
            info.port,
            &format!("/cb?state={}&code=auth%2Bcode%3D123", info.state),
        );
        assert!(resp.starts_with("HTTP/1.1 200"));
        assert!(resp.contains(MSG_FINISHING_TITLE));
        assert_eq!(handle.join().unwrap().unwrap(), "auth+code=123");

        // Second await fails because listener has already been consumed.
        assert_eq!(
            oauth.await_code(Duration::from_millis(50)).unwrap_err(),
            "no pending OAuth sign-in listener"
        );
    }

    #[test]
    fn rejects_state_mismatch_and_missing_code() {
        let oauth = OAuthState::default();
        let info = oauth.listen().unwrap();
        let oauth_bg = oauth.clone();
        let handle = std::thread::spawn(move || oauth_bg.await_code(Duration::from_secs(5)));

        let resp = send_get(info.port, "/cb?state=wrong&code=stolen");
        assert!(resp.starts_with("HTTP/1.1 400"));
        assert!(resp.contains(MSG_SIGN_IN_FAILED_TITLE));
        assert_eq!(handle.join().unwrap().unwrap_err(), MSG_STATE_MISMATCH);

        let info2 = oauth.listen().unwrap();
        let oauth_bg2 = oauth.clone();
        let handle2 = std::thread::spawn(move || oauth_bg2.await_code(Duration::from_secs(5)));
        let resp2 = send_get(info2.port, &format!("/cb?state={}", info2.state));
        assert!(resp2.starts_with("HTTP/1.1 400"));
        assert!(resp2.contains(MSG_SIGN_IN_FAILED_TITLE));
        assert_eq!(handle2.join().unwrap().unwrap_err(), MSG_MISSING_CODE);
    }

    #[test]
    fn timeout_and_replacement_listener_cancel_cleanly() {
        let oauth = OAuthState::default();
        let _ = oauth.listen().unwrap();
        assert_eq!(
            oauth.await_code(Duration::from_millis(60)).unwrap_err(),
            "OAuth sign-in timed out"
        );

        let s1 = oauth.listen().unwrap();
        let s2 = oauth.listen().unwrap();
        assert_ne!(s1.state, s2.state);
        assert_ne!(s1.port, s2.port);
    }

    #[test]
    fn replacing_listener_cancels_in_flight_await_and_accepts_new_callback() {
        let oauth = OAuthState::default();
        let first = oauth.listen().unwrap();

        let oauth_bg = oauth.clone();
        let first_handle = std::thread::spawn(move || oauth_bg.await_code(Duration::from_secs(5)));

        // Wait briefly so the background thread has moved `PendingOAuth` into `in_flight`.
        std::thread::sleep(Duration::from_millis(40));

        // Replace listener while the first `await_code()` is actively waiting.
        let second = oauth.listen().unwrap();
        assert_ne!(first.port, second.port);
        assert_ne!(first.state, second.state);

        assert_eq!(
            first_handle.join().unwrap().unwrap_err(),
            "OAuth sign-in listener was cancelled"
        );

        // Replacement listener remains usable and accepts its own valid callback.
        let oauth_bg2 = oauth.clone();
        let second_handle =
            std::thread::spawn(move || oauth_bg2.await_code(Duration::from_secs(5)));
        let resp = send_get(
            second.port,
            &format!("/cb?state={}&code=second-code", second.state),
        );
        assert!(resp.starts_with("HTTP/1.1 200"));
        assert_eq!(second_handle.join().unwrap().unwrap(), "second-code");
    }
}
