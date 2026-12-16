//! SSO / Google GIS login hosts.
//!
//! TextNow (and ChatGPT) sign-in uses Google Identity Services popups
//! (`accounts.google.com`, `gis_transform`, Storage Access). WebKit ITP and
//! third-party cookie blocks make those flows bounce back to the login
//! screen as if no cookie was written — even when first-party cookies exist.

/// Host (no scheme/path) after lowercasing and stripping a leading `www.`.
pub fn host_of(url_or_host: &str) -> String {
    let u = url_or_host.to_ascii_lowercase();
    let host = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))
        .unwrap_or(&u);
    let host = host.split(['/', '?', '#']).next().unwrap_or(host);
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

/// Google / Microsoft / Apple account hosts used by GIS and similar popups.
pub fn is_sso_auth_host(url_or_host: &str) -> bool {
    let h = host_of(url_or_host);
    h == "accounts.google.com"
        || h == "account.google.com"
        || h == "accounts.youtube.com"
        || h.ends_with(".googleusercontent.com")
        || h == "login.microsoftonline.com"
        || h == "login.live.com"
        || h == "appleid.apple.com"
        || h == "auth0.com"
        || h.ends_with(".auth0.com")
}

/// Apps that rely on cross-site SSO cookies / Storage Access with the hosts
/// above. Soft-reloading these mid-login clears the session and looks like
/// “cookies never stuck.”
pub fn is_sso_app_host(url_or_host: &str) -> bool {
    let h = host_of(url_or_host);
    // Do not match bare openai.com — marketing/docs paths are not SSO apps.
    // Chat lives on chatgpt.com / chat.openai.com; openai.com/chat is handled
    // in is_memory_sensitive_host separately.
    h == "textnow.com"
        || h.ends_with(".textnow.com")
        || h == "chatgpt.com"
        || h.ends_with(".chatgpt.com")
        || h == "chat.openai.com"
}

/// True when a WebsiteDataAccess prompt is for an SSO pair (auto-allow).
pub fn is_sso_storage_access(
    requesting_domain: Option<&str>,
    current_domain: Option<&str>,
) -> bool {
    let req = requesting_domain.map(is_sso_auth_host).unwrap_or(false)
        || requesting_domain.map(is_sso_app_host).unwrap_or(false);
    let cur = current_domain.map(is_sso_auth_host).unwrap_or(false)
        || current_domain.map(is_sso_app_host).unwrap_or(false);
    // Either side is SSO-shaped: GIS iframe on TextNow, or TextNow talking to Google.
    req || cur
}

/// Memory-monitor exemption: heavy SPAs + SSO auth hosts (login popups).
pub fn is_memory_sensitive_host(url: &str) -> bool {
    if is_sso_auth_host(url) || is_sso_app_host(url) {
        return true;
    }
    let u = url.to_ascii_lowercase();
    let h = host_of(&u);
    h == "openai.com" && u.contains("/chat")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_accounts_is_sso_auth() {
        assert!(is_sso_auth_host("https://accounts.google.com/v3/signin"));
        assert!(is_sso_auth_host("accounts.google.com"));
    }

    #[test]
    fn textnow_is_sso_app() {
        assert!(is_sso_app_host("https://www.textnow.com/login"));
        assert!(is_memory_sensitive_host("https://www.textnow.com/login"));
        assert!(is_memory_sensitive_host(
            "https://accounts.google.com/gsi/transform"
        ));
    }

    #[test]
    fn storage_access_pair() {
        assert!(is_sso_storage_access(
            Some("accounts.google.com"),
            Some("www.textnow.com")
        ));
        assert!(is_sso_storage_access(
            Some("textnow.com"),
            Some("accounts.google.com")
        ));
        assert!(!is_sso_storage_access(
            Some("tracker.example"),
            Some("news.example")
        ));
    }

    #[test]
    fn github_not_sensitive() {
        assert!(!is_memory_sensitive_host("https://github.com/"));
        assert!(!is_sso_app_host("https://www.perplexity.ai/"));
    }
}
