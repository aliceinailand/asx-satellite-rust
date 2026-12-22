//! Face event log — non-panic failures Alice expects to see on Fixes.
//!
//! Rust panic JSON (`crash-reports/`) only updates on `panic!`. YouTube /
//! WebKit SIGSEGV and web-process deaths never hit that hook, so the bug
//! screen looked frozen. This JSONL records process deaths / hard kills with
//! tab URL context so Fixes can show something live.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

const MAX_TAIL: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceEvent {
    pub timestamp: String,
    pub kind: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub app_version: String,
}

pub fn events_path() -> PathBuf {
    crate::features::asx_crash_report::reports_dir()
        .parent()
        .map(|p| p.join("face-events.jsonl"))
        .unwrap_or_else(|| PathBuf::from("/tmp/asx-satellite-face-events.jsonl"))
}

pub fn append(kind: &str, detail: &str, url: Option<&str>, title: Option<&str>) {
    let ev = FaceEvent {
        timestamp: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        kind: kind.to_string(),
        detail: detail.to_string(),
        url: url.map(|s| s.to_string()),
        title: title.map(|s| s.to_string()),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    };
    let path = events_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(mut line) = serde_json::to_vec(&ev) else {
        return;
    };
    if !line.ends_with(b"\n") {
        line.push(b'\n');
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = f.write_all(&line);
        let _ = f.flush();
    }
}

/// Newest-first tail for Fixes HTML.
pub fn recent(limit: usize) -> Vec<FaceEvent> {
    let Ok(raw) = std::fs::read_to_string(events_path()) else {
        return Vec::new();
    };
    let mut out: Vec<FaceEvent> = raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    out.reverse();
    out.truncate(limit.min(MAX_TAIL));
    out
}

pub fn recent_html(limit: usize) -> String {
    let events = recent(limit);
    if events.is_empty() {
        return r#"<p class="lead">No face events yet. Web-process deaths and memory hard-kills append here (YouTube SIGSEGV in the GPU stack may still only show in <code>journalctl</code>).</p>"#.into();
    }
    let mut rows = String::new();
    for e in events {
        let url = e.url.as_deref().unwrap_or("—");
        let title = e.title.as_deref().unwrap_or("");
        rows.push_str(&format!(
            r#"<div class="row">
  <div class="meta"><strong>{kind}</strong><span>{ts} · {detail}<br/><code>{url}</code> {title}</span></div>
</div>"#,
            kind = html_escape(&e.kind),
            ts = html_escape(&e.timestamp),
            detail = html_escape(&e.detail),
            url = html_escape(url),
            title = html_escape(title),
        ));
    }
    format!(r#"<div class="card">{rows}</div>"#)
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
