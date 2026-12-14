//! RDAP domain registration lookup (replaces WHOIS).
//!
//! IANA bootstrap → TLD → RDAP server → JSON. Cached in DomainStats (24h).
//! Stale-while-revalidate: callers show cache instantly, then refresh in
//! background. No API key. Failures are silent ("—" in UI).

use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const IANA_BOOTSTRAP: &str = "https://data.iana.org/rdap/dns.json";
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);
/// Re-query at most once per domain per 24h.
pub const RDAP_TTL_SECS: u64 = 24 * 3600;

#[derive(Debug, Clone, Default)]
pub struct RdapInfo {
    pub registrar: Option<String>,
    pub registered: Option<String>,
    pub expires: Option<String>,
    pub nameservers: Vec<String>,
    pub status: Vec<String>,
    /// Whole years since registration (floor).
    pub domain_age_years: Option<f64>,
}

static BOOTSTRAP: OnceLock<Mutex<Option<HashMap<String, String>>>> = OnceLock::new();

fn bootstrap_cache() -> &'static Mutex<Option<HashMap<String, String>>> {
    BOOTSTRAP.get_or_init(|| Mutex::new(None))
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(HTTP_TIMEOUT)
        .user_agent("ASX-Satellite/1.0 (research browser; RDAP)")
        .build()
        .map_err(|e| e.to_string())
}

/// Load IANA TLD → RDAP base URL map (session-cached).
async fn load_bootstrap(client: &reqwest::Client) -> Result<HashMap<String, String>, String> {
    {
        let guard = bootstrap_cache()
            .lock()
            .map_err(|_| "bootstrap lock".to_string())?;
        if let Some(ref map) = *guard {
            return Ok(map.clone());
        }
    }
    let resp = client
        .get(IANA_BOOTSTRAP)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("IANA bootstrap HTTP {}", resp.status()));
    }
    let body: Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut map = HashMap::new();
    let Some(services) = body.get("services").and_then(|s| s.as_array()) else {
        return Err("IANA bootstrap: no services".into());
    };
    for svc in services {
        let Some(arr) = svc.as_array() else { continue };
        if arr.len() < 2 {
            continue;
        }
        let tlds = arr[0].as_array().cloned().unwrap_or_default();
        let urls = arr[1].as_array().cloned().unwrap_or_default();
        let base = urls
            .iter()
            .filter_map(|u| u.as_str())
            .find(|u| u.starts_with("https://"))
            .or_else(|| urls.iter().filter_map(|u| u.as_str()).next());
        let Some(base) = base else { continue };
        let base = base.trim_end_matches('/').to_string();
        for t in tlds {
            if let Some(tld) = t.as_str() {
                map.insert(tld.to_ascii_lowercase(), base.clone());
            }
        }
    }
    if let Ok(mut guard) = bootstrap_cache().lock() {
        *guard = Some(map.clone());
    }
    Ok(map)
}

fn tld_of(domain: &str) -> Option<String> {
    let d = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    if d.is_empty() {
        return None;
    }
    // Multi-label: try longest public-looking suffix first (e.g. co.uk).
    let parts: Vec<&str> = d.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    Some(parts[parts.len() - 1].to_string())
}

fn year_of_iso(iso: &str) -> Option<i32> {
    let y = iso.get(..4)?.parse().ok()?;
    Some(y)
}

fn age_years(registered: &str) -> Option<f64> {
    let y = year_of_iso(registered)? as f64;
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Approximate UTC year from unix (good enough for "N yrs" display).
    let now_y = 1970.0 + (secs as f64) / (365.25 * 24.0 * 3600.0);
    let age = now_y - y;
    if age >= 0.0 && age < 200.0 {
        Some(age)
    } else {
        None
    }
}

fn entity_name(ent: &Value) -> Option<String> {
    // vcardArray: ["vcard", [ ["fn", {}, "text", "GoDaddy.com, LLC"], ... ]]
    if let Some(vcard) = ent.get("vcardArray").and_then(|v| v.as_array()) {
        for item in vcard.iter().skip(1) {
            let Some(rows) = item.as_array() else { continue };
            for row in rows {
                let Some(cells) = row.as_array() else { continue };
                if cells.first().and_then(|c| c.as_str()) == Some("fn")
                    && let Some(name) = cells.get(3).and_then(|c| c.as_str())
                {
                    let n = name.trim();
                    if !n.is_empty() {
                        return Some(n.to_string());
                    }
                }
            }
        }
    }
    ent.get("handle")
        .and_then(|h| h.as_str())
        .map(|s| s.to_string())
}

fn parse_rdap(body: &Value) -> RdapInfo {
    let mut info = RdapInfo::default();

    if let Some(events) = body.get("events").and_then(|e| e.as_array()) {
        for ev in events {
            let action = ev
                .get("eventAction")
                .and_then(|a| a.as_str())
                .unwrap_or("");
            let date = ev
                .get("eventDate")
                .and_then(|d| d.as_str())
                .map(|s| s.to_string());
            match action {
                "registration" => {
                    if info.registered.is_none() {
                        info.registered = date;
                    }
                }
                "expiration" => {
                    if info.expires.is_none() {
                        info.expires = date;
                    }
                }
                _ => {}
            }
        }
    }

    if let Some(entities) = body.get("entities").and_then(|e| e.as_array()) {
        for ent in entities {
            let roles = ent
                .get("roles")
                .and_then(|r| r.as_array())
                .cloned()
                .unwrap_or_default();
            let is_reg = roles.iter().any(|r| r.as_str() == Some("registrar"));
            if is_reg {
                info.registrar = entity_name(ent);
                break;
            }
        }
    }
    // Some registries put registrar as a top-level convenience field (non-standard).
    if info.registrar.is_none() {
        info.registrar = body
            .pointer("/registrar/name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
    }

    if let Some(ns) = body.get("nameservers").and_then(|n| n.as_array()) {
        for n in ns {
            if let Some(name) = n
                .get("ldhName")
                .or_else(|| n.get("unicodeName"))
                .and_then(|v| v.as_str())
            {
                info.nameservers.push(name.to_ascii_lowercase());
            }
        }
    }

    if let Some(st) = body.get("status").and_then(|s| s.as_array()) {
        for s in st {
            if let Some(t) = s.as_str() {
                info.status.push(t.to_string());
            }
        }
    }

    if let Some(ref reg) = info.registered {
        info.domain_age_years = age_years(reg);
    }
    info
}

/// Blocking-style async lookup. Returns None on any failure.
pub async fn lookup(domain: &str) -> Option<RdapInfo> {
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    if domain.is_empty() || domain.contains('/') {
        return None;
    }
    let tld = tld_of(&domain)?;
    let client = http_client().ok()?;
    let map = load_bootstrap(&client).await.ok()?;
    // Prefer exact TLD; also try last two labels for ccSLDs if bootstrap has them.
    let base = map.get(&tld).cloned().or_else(|| {
        let parts: Vec<&str> = domain.split('.').collect();
        if parts.len() >= 2 {
            let two = format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
            map.get(&two).cloned()
        } else {
            None
        }
    })?;
    let url = format!("{base}/domain/{domain}");
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        tracing::debug!(status = %resp.status(), domain = %domain, "RDAP miss");
        return None;
    }
    let body: Value = resp.json().await.ok()?;
    Some(parse_rdap(&body))
}

/// HEAD (or GET fallback) for sitemap presence. Returns the URL if found.
pub async fn probe_sitemap(domain: &str, try_wordpress: bool) -> Option<String> {
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    if domain.is_empty() {
        return None;
    }
    let client = http_client().ok()?;
    let candidates: Vec<String> = {
        let mut v = vec![format!("https://{domain}/sitemap.xml")];
        if try_wordpress {
            v.push(format!("https://{domain}/wp-sitemap.xml"));
        }
        v
    };
    for url in candidates {
        match client.head(&url).send().await {
            Ok(resp) if resp.status().is_success() => return Some(url),
            Ok(resp) if resp.status().as_u16() == 405 || resp.status().as_u16() == 403 => {
                // Some hosts disallow HEAD — try GET with small timeout.
                if let Ok(r) = client.get(&url).send().await
                    && r.status().is_success()
                {
                    return Some(url);
                }
            }
            _ => continue,
        }
    }
    None
}

/// Fetch a URL as text (sitemap XML/HTML). Caps body at `max_bytes`.
pub async fn fetch_text(url: &str, max_bytes: usize) -> Result<String, String> {
    let client = http_client()?;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let slice = if bytes.len() > max_bytes {
        &bytes[..max_bytes]
    } else {
        &bytes[..]
    };
    let mut text = String::from_utf8_lossy(slice).into_owned();
    if bytes.len() > max_bytes {
        text.push_str(&format!(
            "\n\n… truncated ({max_bytes} of {} bytes)",
            bytes.len()
        ));
    }
    Ok(text)
}

/// Whether cached RDAP is still fresh (within TTL).
pub fn is_fresh(last_rdap_at_unix: Option<u64>, now_unix: u64) -> bool {
    match last_rdap_at_unix {
        Some(t) => now_unix.saturating_sub(t) < RDAP_TTL_SECS,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_rdap_godaddy_shape() {
        let body = json!({
            "ldhName": "EXAMPLE.COM",
            "entities": [{
                "roles": ["registrar"],
                "vcardArray": ["vcard", [
                    ["fn", {}, "text", "GoDaddy.com, LLC"]
                ]]
            }],
            "events": [
                {"eventAction": "registration", "eventDate": "1995-08-14T04:00:00Z"},
                {"eventAction": "expiration", "eventDate": "2027-08-13T04:00:00Z"}
            ],
            "nameservers": [
                {"ldhName": "NS1.EXAMPLE.COM"},
                {"ldhName": "NS2.EXAMPLE.COM"}
            ],
            "status": ["clientTransferProhibited"]
        });
        let info = parse_rdap(&body);
        assert_eq!(info.registrar.as_deref(), Some("GoDaddy.com, LLC"));
        assert_eq!(info.registered.as_deref(), Some("1995-08-14T04:00:00Z"));
        assert_eq!(info.expires.as_deref(), Some("2027-08-13T04:00:00Z"));
        assert_eq!(info.nameservers.len(), 2);
        assert!(info.domain_age_years.unwrap_or(0.0) > 20.0);
    }

    #[test]
    fn tld_of_basic() {
        assert_eq!(tld_of("www.Example.com").as_deref(), Some("com"));
        assert!(tld_of("localhost").is_none());
    }
}
