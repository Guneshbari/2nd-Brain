use crate::notefile::sha256_hex;
use std::sync::Mutex;

/// Tracks the SHA-256 of the most recent sensitive write so `clipboard_clear_if`
/// only clears the clipboard when it still matches what Agent Brain wrote.
#[derive(Debug, Default)]
pub struct ClipboardState {
    last_sha256: Mutex<Option<String>>,
}

impl ClipboardState {
    pub fn record_written(&self, text: &str) -> String {
        let sha = sha256_hex(text.as_bytes());
        if let Ok(mut guard) = self.last_sha256.lock() {
            *guard = Some(sha.clone());
        }
        sha
    }

    pub fn matches_sha(&self, expected_sha256: &str) -> bool {
        self.last_sha256
            .lock()
            .map(|guard| guard.as_deref() == Some(expected_sha256))
            .unwrap_or(false)
    }

    pub fn clear_tracked(&self, expected_sha256: &str) {
        if let Ok(mut guard) = self.last_sha256.lock() {
            if guard.as_deref() == Some(expected_sha256) {
                *guard = None;
            }
        }
    }

    /// Runs `clear_fn` only when the tracked hash matches, and consumes the
    /// tracked hash **only if** `clear_fn` succeeds.
    pub fn clear_if_with<F>(&self, expected_sha256: &str, clear_fn: F) -> Result<bool, String>
    where
        F: FnOnce() -> Result<(), String>,
    {
        if !self.matches_sha(expected_sha256) {
            return Ok(false);
        }
        clear_fn()?;
        self.clear_tracked(expected_sha256);
        Ok(true)
    }
}

pub fn clipboard_write(
    state: &ClipboardState,
    text: &str,
    html: Option<&str>,
) -> Result<String, String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("clipboard unavailable: {e}"))?;
    match html {
        Some(h) if !h.is_empty() => cb
            .set()
            .html(h, Some(text))
            .map_err(|e| format!("failed to write clipboard html: {e}"))?,
        _ => cb
            .set_text(text.to_string())
            .map_err(|e| format!("failed to write clipboard text: {e}"))?,
    }
    Ok(state.record_written(text))
}

pub fn clipboard_clear_if(state: &ClipboardState, expected_sha256: &str) -> Result<bool, String> {
    state.clear_if_with(expected_sha256, || {
        let mut cb =
            arboard::Clipboard::new().map_err(|e| format!("clipboard unavailable: {e}"))?;
        cb.clear()
            .map_err(|e| format!("failed to clear clipboard: {e}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_if_retains_hash_when_os_clear_fails_and_consumes_on_success() {
        let state = ClipboardState::default();
        let sha = state.record_written("secret-token");

        assert!(!state.clear_if_with("0000", || Ok(())).unwrap());
        assert!(state.matches_sha(&sha));

        // OS clear failure must NOT drop the tracked SHA-256.
        assert!(state
            .clear_if_with(&sha, || Err("clipboard busy".to_string()))
            .is_err());
        assert!(state.matches_sha(&sha));

        // Subsequent successful clear consumes it.
        assert!(state.clear_if_with(&sha, || Ok(())).unwrap());
        assert!(!state.matches_sha(&sha));
        assert!(!state.clear_if_with(&sha, || Ok(())).unwrap());
    }
}
