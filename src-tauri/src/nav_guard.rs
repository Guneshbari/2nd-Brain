/// Reconstructs `src/nav_guard.rs` URL validation for remote dashboards.
///
/// Exact allowed hosts and error message recovered from `desktop` `.rodata` (`0x1bb0e91`):
/// - `claude.ai`, `claude.site`, `chatgpt.com`, `openai.com` (and subdomains)
/// - Error: `"Use an HTTPS dashboard link from a supported provider"`
pub const ALLOWED_DASHBOARD_HOSTS: &[&str] =
    &["claude.ai", "claude.site", "chatgpt.com", "openai.com"];

pub const UNSUPPORTED_DASHBOARD_URL_ERROR: &str =
    "Use an HTTPS dashboard link from a supported provider";

fn extract_host(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = authority.split(':').next()?;
    if host.is_empty() {
        return None;
    }
    Some(host)
}

pub fn validate_dashboard_url(raw_url: &str) -> Result<String, String> {
    let trimmed = raw_url.trim();
    let Some(host) = extract_host(trimmed) else {
        return Err(UNSUPPORTED_DASHBOARD_URL_ERROR.to_string());
    };
    let lower = host.to_ascii_lowercase();
    let allowed = ALLOWED_DASHBOARD_HOSTS
        .iter()
        .any(|h| lower == *h || lower.ends_with(&format!(".{h}")));
    if !allowed {
        return Err(UNSUPPORTED_DASHBOARD_URL_ERROR.to_string());
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_https_supported_hosts_and_subdomains() {
        assert!(validate_dashboard_url("https://claude.ai/artifacts/123").is_ok());
        assert!(validate_dashboard_url("https://app.claude.site/view").is_ok());
        assert!(validate_dashboard_url("https://chatgpt.com/share/abc").is_ok());
        assert!(validate_dashboard_url("https://platform.openai.com/x").is_ok());
    }

    #[test]
    fn rejects_http_userinfo_and_unlisted_hosts() {
        for bad in [
            "http://claude.ai/artifacts/123",
            "https://evil.example.com/x",
            "https://claude.ai.evil.com/x",
            "https://user:pass@claude.ai/x",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(
                validate_dashboard_url(bad).unwrap_err(),
                UNSUPPORTED_DASHBOARD_URL_ERROR
            );
        }
    }
}
