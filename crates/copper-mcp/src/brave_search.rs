//! Brave Search API (`https://api.search.brave.com/res/v1/web/search`).
//!
//! Used by the `brave_search` MCP / agent-pane tool and by ASX SearchPack when
//! a subscription token is configured. Attribution required for free credit:
//! "Powered by Brave Search API".

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::{Content, Failure};

const ENDPOINT: &str = "https://api.search.brave.com/res/v1/web/search";
const ATTRIBUTION: &str = "Powered by Brave Search API";
/// Stay well under Brave's 50 req/s; one call every 2s is plenty for agents.
const MIN_INTERVAL: Duration = Duration::from_secs(2);
const DEFAULT_COUNT: u64 = 10;
const MAX_COUNT: u64 = 20;

static LAST_CALL: Mutex<Option<Instant>> = Mutex::new(None);

/// Resolve the subscription token: env first, then Settings `search.brave_api_key`.
pub fn api_key() -> Option<String> {
    for env in ["BRAVE_SEARCH_API_KEY", "BRAVE_API_KEY"] {
        if let Ok(v) = std::env::var(env) {
            let t = v.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    let path = copper_core::store::Paths::from_env()
        .config
        .join("settings.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    v.get(copper_core::settings::keys::BRAVE_SEARCH_API_KEY)
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

/// OpenAI / MCP tool schema for `brave_search`.
pub fn schema() -> Value {
    json!({
        "name": "brave_search",
        "description": "Search the web with Brave Search API. Returns titled results with URLs and snippets. Use for current events, unknown URLs, or when the user wants sources — not for ordinary facts you already know. Requires a Brave API key. If the key is missing, answer in words without this tool. Attribution: Powered by Brave Search API.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "Search query"
                },
                "count": {
                    "type": "integer",
                    "description": "Number of results (1–20). Default 10.",
                    "minimum": 1,
                    "maximum": 20,
                    "default": 10
                }
            },
            "required": ["query"]
        }
    })
}

/// Run a web search; returns agent-readable text (with attribution).
pub async fn search(args: &Map<String, Value>) -> Result<Vec<Content>, Failure> {
    let key = api_key().ok_or_else(|| {
        Failure::new(
            "brave_search needs a Brave Search API key — Settings › Agents › Brave Search, or set BRAVE_SEARCH_API_KEY. Sign up: https://api-dashboard.search.brave.com",
        )
    })?;
    let query = args
        .get("query")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Failure::new("brave_search needs a non-empty query"))?;
    let count = args
        .get("count")
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_COUNT)
        .clamp(1, MAX_COUNT);

    throttle().await;

    let client = reqwest::Client::builder()
        .user_agent("AlisonScorpionSatellite/0.8 (Brave Search; +https://alisonscorpion.com)")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| Failure::new(e.to_string()))?;

    let resp = client
        .get(ENDPOINT)
        .header("X-Subscription-Token", &key)
        .header("Accept", "application/json")
        .query(&[("q", query), ("count", &count.to_string())])
        .send()
        .await
        .map_err(|e| Failure::new(format!("Brave Search request failed: {e}")))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| Failure::new(format!("Brave Search body: {e}")))?;
    if !status.is_success() {
        let snip: String = body.chars().take(240).collect();
        return Err(Failure::new(format!(
            "Brave Search HTTP {status}: {snip}"
        )));
    }
    let v: Value = serde_json::from_str(&body)
        .map_err(|e| Failure::new(format!("Brave Search JSON: {e}")))?;
    Ok(vec![Content::text(format_results(query, &v))])
}

/// Structured hits for SearchPack (title / url / description).
pub async fn search_hits(query: &str, count: u8) -> Result<Vec<BraveHit>, String> {
    let key = api_key().ok_or_else(|| "no Brave Search API key".to_string())?;
    let count = (count as u64).clamp(1, MAX_COUNT);
    throttle().await;
    let client = reqwest::Client::builder()
        .user_agent("AlisonScorpionSatellite/0.8 (Brave Search; +https://alisonscorpion.com)")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(ENDPOINT)
        .header("X-Subscription-Token", &key)
        .header("Accept", "application/json")
        .query(&[("q", query), ("count", &count.to_string())])
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Brave Search HTTP {}", resp.status()));
    }
    let v: Value = resp.json().await.map_err(|e| e.to_string())?;
    Ok(parse_hits(&v))
}

/// Blocking variant of search_hits; use from std::thread context (not async).
/// Avoids "no reactor running" panic when called from glib::spawn_local.
pub fn search_hits_blocking(query: &str, count: u8) -> Result<Vec<BraveHit>, String> {
    let key = api_key().ok_or_else(|| "no Brave Search API key".to_string())?;
    let count = (count as u64).clamp(1, MAX_COUNT);
    
    // Simple blocking throttle (no async).
    if let Ok(guard) = LAST_CALL.lock() {
        if let Some(last) = *guard {
            let elapsed = last.elapsed();
            if elapsed < MIN_INTERVAL {
                std::thread::sleep(MIN_INTERVAL - elapsed);
            }
        }
    }
    if let Ok(mut guard) = LAST_CALL.lock() {
        *guard = Some(Instant::now());
    }
    
    let client = reqwest::blocking::Client::builder()
        .user_agent("AlisonScorpionSatellite/0.8 (Brave Search; +https://alisonscorpion.com)")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(ENDPOINT)
        .header("X-Subscription-Token", &key)
        .header("Accept", "application/json")
        .query(&[("q", query), ("count", &count.to_string())])
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Brave Search HTTP {}", resp.status()));
    }
    let v: Value = resp.json().map_err(|e| e.to_string())?;
    Ok(parse_hits(&v))
}

#[derive(Debug, Clone)]
pub struct BraveHit {
    pub title: String,
    pub url: String,
    pub description: String,
}

pub fn attribution() -> &'static str {
    ATTRIBUTION
}

fn format_results(query: &str, v: &Value) -> String {
    let hits = parse_hits(v);
    let mut out = String::new();
    out.push_str(&format!("Brave Search results for “{query}”\n"));
    out.push_str(&format!("({ATTRIBUTION})\n\n"));
    if hits.is_empty() {
        out.push_str("No web results.\n");
        return out;
    }
    for (i, h) in hits.iter().enumerate() {
        out.push_str(&format!(
            "{}. {} — {}\n   {}\n\n",
            i + 1,
            h.title,
            h.url,
            h.description
        ));
    }
    out
}

fn parse_hits(v: &Value) -> Vec<BraveHit> {
    let Some(arr) = v
        .pointer("/web/results")
        .and_then(|x| x.as_array())
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|r| {
            let url = r.get("url")?.as_str()?.trim();
            if url.is_empty() {
                return None;
            }
            Some(BraveHit {
                title: r
                    .get("title")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                url: url.to_string(),
                description: r
                    .get("description")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
            })
        })
        .collect()
}

async fn throttle() {
    let wait = {
        let guard = LAST_CALL.lock().unwrap_or_else(|e| e.into_inner());
        guard.and_then(|t| {
            let elapsed = t.elapsed();
            if elapsed < MIN_INTERVAL {
                Some(MIN_INTERVAL - elapsed)
            } else {
                None
            }
        })
    };
    if let Some(d) = wait {
        tokio::time::sleep(d).await;
    }
    if let Ok(mut guard) = LAST_CALL.lock() {
        *guard = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_sample_web_results() {
        let v = json!({
            "web": {
                "results": [
                    {
                        "title": "RULONA FAQs",
                        "url": "https://www.sos.nm.gov/rulona",
                        "description": "Remote online notarization."
                    },
                    {
                        "title": "Skip me",
                        "url": "",
                        "description": "empty url"
                    }
                ]
            }
        });
        let hits = parse_hits(&v);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://www.sos.nm.gov/rulona");
        let text = format_results("rulona", &v);
        assert!(text.contains(ATTRIBUTION));
        assert!(text.contains("RULONA FAQs"));
    }

    #[test]
    fn schema_names_brave_search() {
        assert_eq!(schema()["name"], "brave_search");
    }
}
