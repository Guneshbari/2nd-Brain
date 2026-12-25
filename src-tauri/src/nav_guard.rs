use tauri::Url;

/// Reconstructs `src/nav_guard.rs` URL validation for remote dashboards.
///
/// Exact allowed hosts and error message recovered from `desktop` `.rodata` (`0x1bb0e91`):
/// - `claude.ai`, `claude.site`, `chatgpt.com`, `openai.com` (and subdomains)
/// - Error: `"Use an HTTPS dashboard link from a supported provider"`
pub const ALLOWED_DASHBOARD_HOSTS: &[&str] =
    &["claude.ai", "claude.site", "chatgpt.com", "openai.com"];

pub const UNSUPPORTED_DASHBOARD_URL_ERROR: &str =
    "Use an HTTPS dashboard link from a supported provider";

pub fn validate_dashboard_url(raw_url: &str) -> Result<String, String> {
    let trimmed = raw_url.trim();
    let parsed = Url::parse(trimmed).map_err(|_| UNSUPPORTED_DASHBOARD_URL_ERROR.to_string())?;
    if parsed.scheme() != "https" {
        return Err(UNSUPPORTED_DASHBOARD_URL_ERROR.to_string());
    }
    if parsed.authority().contains('@')
        || trimmed.contains('@')
            && trimmed
                .split(['/', '?', '#'])
                .nth(2)
                .is_some_and(|a| a.contains('@'))
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(UNSUPPORTED_DASHBOARD_URL_ERROR.to_string());
    }
    let Some(host) = parsed.host_str() else {
        return Err(UNSUPPORTED_DASHBOARD_URL_ERROR.to_string());
    };
    let normalized = host.trim_end_matches('.').to_ascii_lowercase();
    if normalized.is_empty() {
        return Err(UNSUPPORTED_DASHBOARD_URL_ERROR.to_string());
    }
    let allowed = ALLOWED_DASHBOARD_HOSTS
        .iter()
        .any(|h| normalized == *h || normalized.ends_with(&format!(".{h}")));
    if !allowed {
        return Err(UNSUPPORTED_DASHBOARD_URL_ERROR.to_string());
    }
    Ok(parsed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_https_supported_hosts_subdomains_and_ports() {
        assert!(validate_dashboard_url("https://claude.ai/artifacts/123").is_ok());
        assert!(validate_dashboard_url("https://app.claude.site/view").is_ok());
        assert!(validate_dashboard_url("https://chatgpt.com:443/share/abc").is_ok());
        assert!(validate_dashboard_url("https://platform.openai.com:8443/x").is_ok());
        assert!(validate_dashboard_url("https://claude.ai./artifacts/1").is_ok());
    }

    #[test]
    fn rejects_http_userinfo_malformed_authority_and_unlisted_hosts() {
        for bad in [
            "http://claude.ai/artifacts/123",
            "https://evil.example.com/x",
            "https://claude.ai.evil.com/x",
            "https://user:pass@claude.ai/x",
            "https://@claude.ai/x",
            "https://claude.ai:notaport/x",
            "https://[::1]/x",
            "https:///path-only",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(
                validate_dashboard_url(bad).unwrap_err(),
                UNSUPPORTED_DASHBOARD_URL_ERROR,
                "expected rejection for {bad}"
            );
        }
    }
}
