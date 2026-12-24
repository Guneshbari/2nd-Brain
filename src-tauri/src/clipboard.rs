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

    pub fn should_clear(&self, expected_sha256: &str) -> bool {
        let Ok(mut guard) = self.last_sha256.lock() else {
            return false;
        };
        if guard.as_deref() == Some(expected_sha256) {
            *guard = None;
            true
        } else {
            false
        }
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
    if !state.should_clear(expected_sha256) {
        return Ok(false);
    }
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("clipboard unavailable: {e}"))?;
    cb.clear()
        .map_err(|e| format!("failed to clear clipboard: {e}"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_if_matches_recorded_sha_only() {
        let state = ClipboardState::default();
        let sha = state.record_written("secret-token");
        assert!(!state.should_clear("0000"));
        assert!(state.should_clear(&sha));
        // Second call no longer matches once cleared.
        assert!(!state.should_clear(&sha));
    }
}
