//! Selection **Search** → new tab on Settings default engine **and** a structured
//! hit pack shown in **Construct** (side panel).
//!
//! Primary UX: open a SERP tab with the selected text via `search_template`.
//! Then pull organic results (DuckDuckGo HTML provider — no API key) into a typed
//! [`SearchPack`] and open Construct with the hit list (Copy / Download / Open SERP).

use crate::actions::{Command, register_command};
use crate::addons;
use crate::features::asx_construct;
use crate::features::asx_deep_thought::ResearchInput;
use crate::features::asx_safety;
use crate::shell::Shell;
use asx_fact::{Confidence, FactSheet, FactSheetBuilder};
use copper_core::address;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_HITS: usize = 10;
const MAX_QUERY_CHARS: usize = 200;
const PROVIDER: &str = "duckduckgo_html";

thread_local! {
    static LATEST: RefCell<Option<SearchPack>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SearchHit {
    pub position: u32,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchPack {
    pub query: String,
    /// Settings search-engine id (brave, google, …) — browse target.
    pub engine: String,
    pub engine_name: String,
    /// How structured hits were fetched.
    pub provider: String,
    pub created: String,
    pub hits: Vec<SearchHit>,
}

impl SearchPack {
    pub fn to_fact_sheet(&self) -> FactSheet {
        let n = self.hits.len();
        let mut b = FactSheetBuilder::new(
            Confidence::Speculation,
            format!(
                "Web search pack for “{}” — {n} hit{}. Snippets are unverified SERP text.",
                self.query,
                if n == 1 { "" } else { "s" }
            ),
        )
        .category("web_search")
        .checker("search_pack")
        .outcome("serp_pack")
        .holding(format!(
            "Pack from {PROVIDER}; engine browse target = {}.",
            self.engine_name
        ))
        .missing(["primary_source_verification", "full_page_extract"]);
        for h in &self.hits {
            let quote = if h.snippet.trim().is_empty() {
                h.title.clone()
            } else {
                h.snippet.clone()
            };
            b = b.source(h.url.clone(), Some(h.position), quote);
        }
        b.build()
    }

    pub fn to_research_inputs(&self) -> Vec<ResearchInput> {
        self.hits
            .iter()
            .map(|h| ResearchInput {
                title: h.title.clone(),
                url: h.url.clone(),
                note: {
                    let s = h.snippet.trim();
                    if s.is_empty() {
                        None
                    } else {
                        Some(s.to_string())
                    }
                },
                private: false,
                incognito: false,
            })
            .collect()
    }

    pub fn reason_context_json(&self) -> String {
        let sheet = self.to_fact_sheet();
        let value = serde_json::json!({
            "web_search": {
                "query": self.query,
                "engine": self.engine,
                "provider": self.provider,
                "hits": self.hits,
            },
            "fact_sheet_seed": sheet,
        });
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".into())
    }

    pub fn panel_body(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("# Search pack\n\n"));
        out.push_str(&format!("**Query:** {}\n", self.query));
        out.push_str(&format!(
            "**Engine (browse):** {} · **Provider (hits):** {}\n",
            self.engine_name, self.provider
        ));
        out.push_str(&format!("**Created:** {}\n\n", self.created));
        if self.hits.is_empty() {
            out.push_str("_No organic hits parsed._\n");
            return out;
        }
        for h in &self.hits {
            out.push_str(&format!("## {}. {}\n", h.position, h.title));
            out.push_str(&format!("- {}\n", h.url));
            if !h.snippet.trim().is_empty() {
                out.push_str(&format!("- {}\n", h.snippet.trim()));
            }
            out.push('\n');
        }
        out.push_str("---\n\n");
        out.push_str("_Construct artifact — verify sources before relying on snippets._\n");
        if self.provider.contains("brave") {
            out.push_str(&format!(
                "\n_{}_\n",
                copper_mcp::brave_search::attribution()
            ));
        }
        out
    }
}

fn packs_dir() -> PathBuf {
    asx_safety::config_dir().join("search-packs")
}

fn now_stamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".into())
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

/// Parse DuckDuckGo HTML `/html/` result cards (`result__a` / `result__snippet`).
pub fn parse_ddg_html(html: &str) -> Vec<SearchHit> {
    let mut hits = Vec::new();
    let bytes = html.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && hits.len() < MAX_HITS {
        let rest = &html[i..];
        let Some(a_rel) = rest.find("result__a") else {
            break;
        };
        let a_at = i + a_rel;
        let after_a = &html[a_at..];
        let Some(href_rel) = after_a.find("href=\"") else {
            i = a_at + 9;
            continue;
        };
        let href_start = a_at + href_rel + 6;
        let Some(href_end_rel) = html[href_start..].find('"') else {
            break;
        };
        let href = &html[href_start..href_start + href_end_rel];
        let title_start = href_start + href_end_rel + 1;
        let title_start = if html[title_start..].starts_with('>') {
            title_start + 1
        } else if let Some(gt) = html[title_start..].find('>') {
            title_start + gt + 1
        } else {
            i = href_start;
            continue;
        };
        let Some(title_end_rel) = html[title_start..].find('<') else {
            break;
        };
        let title = decode_html_entities(html[title_start..title_start + title_end_rel].trim());
        let url = normalize_ddg_url(href);
        // Snippet: next result__snippet after this anchor, before the next result__a.
        let search_from = title_start + title_end_rel;
        let next_a = html[search_from..]
            .find("result__a")
            .map(|r| search_from + r)
            .unwrap_or(html.len());
        let window = &html[search_from..next_a];
        let snippet = if let Some(sn_rel) = window.find("result__snippet") {
            let sn_at = sn_rel;
            if let Some(gt) = window[sn_at..].find('>') {
                let s0 = sn_at + gt + 1;
                let s1 = window[s0..]
                    .find('<')
                    .map(|r| s0 + r)
                    .unwrap_or(window.len());
                decode_html_entities(window[s0..s1].trim())
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        if !url.is_empty() && !title.is_empty() && !url.contains("duckduckgo.com") {
            hits.push(SearchHit {
                position: (hits.len() as u32) + 1,
                title,
                url,
                snippet,
            });
        }
        i = next_a;
    }
    hits
}

fn normalize_ddg_url(href: &str) -> String {
    let href = href.trim();
    // Absolute result links are preferred; uddg= redirect unwrap.
    if let Some(idx) = href.find("uddg=") {
        let enc = &href[idx + 5..];
        let enc = enc.split('&').next().unwrap_or(enc);
        return urlencoding_decode(enc);
    }
    if href.starts_with("http://") || href.starts_with("https://") {
        return href.to_string();
    }
    String::new()
}

fn urlencoding_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let h = |c: u8| -> Option<u8> {
                    match c {
                        b'0'..=b'9' => Some(c - b'0'),
                        b'a'..=b'f' => Some(c - b'a' + 10),
                        b'A'..=b'F' => Some(c - b'A' + 10),
                        _ => None,
                    }
                };
                if let (Some(hi), Some(lo)) = (h(bytes[i + 1]), h(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Fetch a search pack from DuckDuckGo HTML. This runs synchronously to avoid Tokio reactor context issues.
/// The caller (run_query) will wrap it in glib::spawn_blocking() to keep the
/// GLib main thread unblocked.
fn fetch_pack_blocking_ddg(query: &str, engine_id: &str, engine_name: &str) -> Result<SearchPack, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("Empty query".into());
    }
    if q.chars().count() > MAX_QUERY_CHARS {
        return Err(format!("Query too long (max {MAX_QUERY_CHARS} chars)"));
    }

    // Note: brave_search::search_hits is async and cannot be called here.
    // If Brave API is needed, it must be handled separately via spawn_future_local.
    // For now, prefer the HTML-based approach which is synchronous.

    let client = reqwest::blocking::Client::builder()
        .user_agent("AlisonScorpionSatellite/0.8 (research; +https://alisonscorpion.com)")
        .timeout(std::time::Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post("https://html.duckduckgo.com/html/")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(format!("q={}", form_encode(q)))
        .send()
        .map_err(|e| format!("Search fetch failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Search HTTP {}", resp.status()));
    }
    let html = resp.text().map_err(|e| e.to_string())?;
    let hits = parse_ddg_html(&html);
    Ok(SearchPack {
        query: q.to_string(),
        engine: engine_id.to_string(),
        engine_name: engine_name.to_string(),
        provider: PROVIDER.into(),
        created: now_stamp(),
        hits,
    })
}

fn form_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn persist(pack: &SearchPack) -> std::io::Result<PathBuf> {
    let dir = packs_dir();
    std::fs::create_dir_all(&dir)?;
    let slug: String = pack
        .query
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(48)
        .collect();
    let path = dir.join(format!("{}-{}.json", pack.created, slug.trim_matches('-')));
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(pack).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, e)
    })?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, &path)?;
    let latest = dir.join("latest.json");
    let _ = std::fs::copy(&path, &latest);
    Ok(path)
}

pub fn latest() -> Option<SearchPack> {
    LATEST.with(|c| c.borrow().clone()).or_else(|| {
        let p = packs_dir().join("latest.json");
        let raw = std::fs::read_to_string(p).ok()?;
        serde_json::from_str(&raw).ok()
    })
}

pub fn register(shell: &Shell) {
    let _ = std::fs::create_dir_all(packs_dir());
    register_command(
        shell,
        Command::new(
            "show-search-pack",
            "Search Pack",
            "system-search-symbolic",
            |s| {
                if let Some(pack) = latest() {
                    show_pack_panel(s, &pack);
                } else {
                    s.toast("No search pack yet — select text → Search");
                }
            },
        ),
    );
    register_command(
        shell,
        Command::new(
            "search-pack-open-engine",
            "Search Pack → Open in Engine",
            "web-browser-symbolic",
            open_engine_tab,
        ),
    );
}

/// Run selection Search:
/// 1. Open a **new tab** on the Settings default search engine with the query.
/// 2. Fetch a structured SearchPack in the background → panel / FactSheet / Deep Thought.
pub fn run_query(shell: &Shell, query: &str) {
    let engine = shell.settings().search_engine();
    let engine_id = engine.id.to_string();
    let engine_name = engine.name.to_string();
    let q = query.trim().to_string();
    if q.is_empty() {
        shell.toast("Select a word or phrase to search.");
        return;
    }

    // Primary UX: new tab with selected text on the default engine.
    let template = shell.settings().search_template();
    if let Some(url) = address::url_for_template(&template, &q) {
        addons::view::open_tab(shell, url.as_str());
    } else {
        shell.toast("Could not build a search URL.");
        return;
    }

    shell.toast(&format!(
        "Searching “{}” with {}…",
        truncate(&q, 40),
        engine_name
    ));
    
    let weak = shell.downgrade();
    
    // Check if Brave Search API is configured; prefer async Brave if available.
    if copper_mcp::brave_search::api_key().is_some() {
        let q_clone = q.clone();
        let engine_id_clone = engine_id.clone();
        let engine_name_clone = engine_name.clone();
        
        glib::spawn_future_local(async move {
            let result = match copper_mcp::brave_search::search_hits(&q_clone, MAX_HITS as u8).await {
                Ok(brave_hits) if !brave_hits.is_empty() => {
                    let hits: Vec<SearchHit> = brave_hits
                        .into_iter()
                        .enumerate()
                        .map(|(i, h)| SearchHit {
                            position: (i as u32) + 1,
                            title: h.title,
                            url: h.url,
                            snippet: h.description,
                        })
                        .collect();
                    Ok(SearchPack {
                        query: q_clone.to_string(),
                        engine: engine_id_clone.to_string(),
                        engine_name: engine_name_clone.to_string(),
                        provider: format!(
                            "brave_search_api — {}",
                            copper_mcp::brave_search::attribution()
                        ),
                        created: now_stamp(),
                        hits,
                    })
                }
                Ok(_) => {
                    tracing::warn!("Brave Search returned no hits; falling back to DDG HTML");
                    // Fall back to DuckDuckGo in blocking context
                    fetch_pack_blocking_ddg(&q_clone, &engine_id_clone, &engine_name_clone)
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Brave Search failed; falling back to DDG HTML");
                    // Fall back to DuckDuckGo in blocking context
                    fetch_pack_blocking_ddg(&q_clone, &engine_id_clone, &engine_name_clone)
                }
            };
            
            let Some(s) = weak.upgrade() else { return };
            match result {
                Ok(pack) => {
                    LATEST.with(|c| *c.borrow_mut() = Some(pack.clone()));
                    match persist(&pack) {
                        Ok(_) => {}
                        Err(e) => tracing::warn!(error = %e, "search pack persist failed"),
                    }
                    show_pack_panel(&s, &pack);
                    s.toast(&format!(
                        "Search pack · {} hit{}",
                        pack.hits.len(),
                        if pack.hits.len() == 1 { "" } else { "s" }
                    ));
                }
                Err(e) => {
                    s.toast(&format!("Search pack skipped: {e}"));
                }
            }
        });
        return;
    }
    
    // No Brave API configured; use blocking DuckDuckGo fetch on background thread.
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let result = fetch_pack_blocking_ddg(&q, &engine_id, &engine_name);
        let _ = tx.send(result);
    });
    
    // Set up a callback to receive the result when it's ready (nonblocking).
    glib::spawn_future_local(async move {
        // Await the oneshot receiver without blocking the GLib main thread.
        match rx.await {
            Ok(Ok(pack)) => {
                let Some(s) = weak.upgrade() else { return };
                LATEST.with(|c| *c.borrow_mut() = Some(pack.clone()));
                match persist(&pack) {
                    Ok(_) => {}
                    Err(e) => tracing::warn!(error = %e, "search pack persist failed"),
                }
                show_pack_panel(&s, &pack);
                s.toast(&format!(
                    "Search pack · {} hit{}",
                    pack.hits.len(),
                    if pack.hits.len() == 1 { "" } else { "s" }
                ));
            }
            Ok(Err(e)) => {
                let Some(s) = weak.upgrade() else { return };
                s.toast(&format!("Search pack skipped: {e}"));
            }
            Err(_) => {
                // Channel closed (sender dropped before sending); treat as error.
                let Some(s) = weak.upgrade() else { return };
                s.toast("Search pack fetch was cancelled");
            }
        }
    });

}

fn show_pack_panel(shell: &Shell, pack: &SearchPack) {
    let body = pack.panel_body();
    let subtitle = format!("{} hits · {}", pack.hits.len(), pack.engine_name);
    let status = format!(
        "{} hits · provider {} · read-only in Construct",
        pack.hits.len(),
        pack.provider
    );
    let template = shell.settings().search_template();
    let serp_url = address::url_for_template(&template, &pack.query).map(|u| u.to_string());
    asx_construct::show_artifact(
        shell,
        &format!("Construct — Search “{}”", truncate(&pack.query, 40)),
        &subtitle,
        &body,
        serp_url.as_deref(),
        &status,
    );
}

/// Open the Settings-engine SERP page for the latest pack query (browse, not pack).
pub fn open_engine_tab(shell: &Shell) {
    let Some(pack) = latest() else {
        shell.toast("No search pack yet");
        return;
    };
    let template = shell.settings().search_template();
    if let Some(url) = address::url_for_template(&template, &pack.query) {
        addons::view::open_tab(shell, url.as_str());
    } else {
        shell.toast("Could not build search URL");
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let cut: String = s.chars().take(n.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ddg_sample_cards() {
        let html = r#"
            <a class="result__a" href="https://example.com/a">Alpha &amp; Beta</a>
            <a class="result__snippet" href="https://example.com/a">Snippet one about law.</a>
            <a class="result__a" href="https://example.org/b">Second Hit</a>
            <a class="result__snippet" href="https://example.org/b">More text here.</a>
        "#;
        let hits = parse_ddg_html(html);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "Alpha & Beta");
        assert_eq!(hits[0].url, "https://example.com/a");
        assert!(hits[0].snippet.contains("Snippet one"));
        assert_eq!(hits[1].position, 2);
    }

    #[test]
    fn pack_builds_fact_sheet_sources() {
        let pack = SearchPack {
            query: "rulona".into(),
            engine: "brave".into(),
            engine_name: "Brave".into(),
            provider: PROVIDER.into(),
            created: "1".into(),
            hits: vec![SearchHit {
                position: 1,
                title: "RULONA FAQs".into(),
                url: "https://www.sos.nm.gov/rulona".into(),
                snippet: "Remote online notarization…".into(),
            }],
        };
        let sheet = pack.to_fact_sheet();
        assert_eq!(sheet.confidence, Confidence::Speculation);
        assert_eq!(sheet.sources.len(), 1);
        assert_eq!(sheet.checker.as_deref(), Some("search_pack"));
        assert!(!sheet.missing.is_empty());
        let inputs = pack.to_research_inputs();
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0].note.as_deref(), Some("Remote online notarization…"));
    }

    #[test]
    fn uddg_unwrap() {
        let html = r#"<a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.sos.nm.gov%2Frulona&amp;rut=x">Title</a>"#;
        let hits = parse_ddg_html(html);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://www.sos.nm.gov/rulona");
    }
}
