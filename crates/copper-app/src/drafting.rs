//! Agent handoff notes (`crates/copper-app/drafting/handoff.jsonl`).

use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
pub struct HandoffRecord {
    pub ts: String,
    pub agent: String,
    pub status: String,
    #[serde(default)]
    pub face_version: String,
    pub summary: String,
    #[serde(default)]
    pub pending: Vec<String>,
    #[serde(default)]
    pub next_steps: Vec<String>,
    #[serde(default)]
    pub files: Vec<String>,
}

fn handoff_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("drafting/handoff.jsonl")
}

/// Latest non-empty line from `drafting/handoff.jsonl` (compile-time tree path).
pub fn latest_handoff() -> Option<HandoffRecord> {
    let raw = std::fs::read_to_string(handoff_path()).ok()?;
    let line = raw.lines().filter(|l| !l.trim().is_empty()).last()?;
    serde_json::from_str(line).ok()
}

pub fn changelog_todo_html() -> String {
    let Some(h) = latest_handoff() else {
        return "<p class=\"mono\">No drafting/handoff.jsonl entry in this build tree.</p>".into();
    };
    let mut out = format!(
        "<p><strong>Agent:</strong> {} · <strong>Status:</strong> {} · <strong>Face:</strong> {} · <code>{}</code></p><p>{}</p>",
        crate::features::asx_chrome::html_escape_lite_public(&h.agent),
        crate::features::asx_chrome::html_escape_lite_public(&h.status),
        crate::features::asx_chrome::html_escape_lite_public(&h.face_version),
        crate::features::asx_chrome::html_escape_lite_public(&h.ts),
        crate::features::asx_chrome::html_escape_lite_public(&h.summary),
    );
    if !h.pending.is_empty() {
        out.push_str("<ul>");
        for p in &h.pending {
            out.push_str(&format!(
                "<li>{}</li>",
                crate::features::asx_chrome::html_escape_lite_public(p)
            ));
        }
        out.push_str("</ul>");
    }
  if !h.next_steps.is_empty() {
        out.push_str("<p class=\"mono\">Next:</p><ul>");
        for p in &h.next_steps {
            out.push_str(&format!(
                "<li>{}</li>",
                crate::features::asx_chrome::html_escape_lite_public(p)
            ));
        }
        out.push_str("</ul>");
    }
    out
}