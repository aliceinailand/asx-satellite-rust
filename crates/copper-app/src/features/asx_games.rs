//! Face-side game state persistence via `webkit.messageHandlers.save`.
//!
//! `file://` + WebKitGTK sandbox = no `localStorage` / IndexedDB. Games post
//! JSON state to the face; the face writes operator-owned files under
//! `~/.local/share/copper/games/{game}_state.json` (local only, no network).
//! On load, `window.__COPPER_STATE__` is injected before game JS runs.
//! Query-param scores remain fine for non-secret scores; in-memory remains
//! the default when nothing was saved. No FMS seal for scores.

use crate::shell::Shell;
use copper_core::TabId;
use copper_engine::{InjectionTime, PageView, UserScript, World};
use copper_engine_webkitgtk::WebKitPage;
use serde_json::Value as JsonValue;
use std::path::PathBuf;

pub const HANDLER: &str = "save";

/// Safe game id for a state filename (`snake`, `g2048`, …).
pub fn sanitize_game_id(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 64 {
        return None;
    }
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        Some(s.to_ascii_lowercase())
    } else {
        None
    }
}

pub fn games_state_dir() -> PathBuf {
    crate::features::asx_nav_policy::copper_data_dir().join("games")
}

pub fn state_path(game_id: &str) -> Option<PathBuf> {
    let id = sanitize_game_id(game_id)?;
    Some(games_state_dir().join(format!("{id}_state.json")))
}

/// Load saved state JSON, if any.
pub fn load_state(game_id: &str) -> Option<JsonValue> {
    let path = state_path(game_id)?;
    let raw = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Persist state. Returns false when id/path invalid or write fails.
pub fn save_state(game_id: &str, state: &JsonValue) -> bool {
    let Some(path) = state_path(game_id) else {
        tracing::warn!(game_id, "save: refused unsafe game id");
        return false;
    };
    if let Err(e) = std::fs::create_dir_all(games_state_dir()) {
        tracing::warn!(error = %e, "save: mkdir games state dir");
        return false;
    }
    let Ok(body) = serde_json::to_string_pretty(state) else {
        return false;
    };
    match std::fs::write(&path, body) {
        Ok(()) => {
            tracing::debug!(path = %path.display(), "game state saved");
            true
        }
        Err(e) => {
            tracing::warn!(error = %e, path = %path.display(), "save: write failed");
            false
        }
    }
}

/// DocumentStart helpers + optional restored state for game authors.
pub fn copper_state_bootstrap_js(game_id: &str, state: &JsonValue) -> String {
    let id_json = serde_json::to_string(game_id).unwrap_or_else(|_| "\"\"".into());
    let state_json = serde_json::to_string(state).unwrap_or_else(|_| "null".into());
    format!(
        r#"(function(){{
  window.__COPPER_GAME_ID__ = {id_json};
  window.__COPPER_STATE__ = {state_json};
  window.loadState = function() {{ return window.__COPPER_STATE__; }};
  window.saveState = function(s) {{
    try {{
      window.webkit.messageHandlers.save.postMessage({{
        game: window.__COPPER_GAME_ID__,
        state: s
      }});
    }} catch (e) {{ console.warn('saveState', e); }}
  }};
}})();"#
    )
}

/// Prepend bootstrap into served game HTML (scheme `asx://games/{id}`).
pub fn inject_state_into_html(html: &str, game_id: &str) -> String {
    let state = load_state(game_id).unwrap_or(JsonValue::Null);
    let boot = copper_state_bootstrap_js(game_id, &state);
    let tag = format!("<script>{boot}</script>");
    if let Some(i) = html.find("<head>") {
        let insert_at = i + "<head>".len();
        let mut out = String::with_capacity(html.len() + tag.len() + 8);
        out.push_str(&html[..insert_at]);
        out.push_str(&tag);
        out.push_str(&html[insert_at..]);
        out
    } else if let Some(i) = html.find("<HEAD>") {
        let insert_at = i + "<HEAD>".len();
        let mut out = String::with_capacity(html.len() + tag.len() + 8);
        out.push_str(&html[..insert_at]);
        out.push_str(&tag);
        out.push_str(&html[insert_at..]);
        out
    } else {
        format!("{tag}{html}")
    }
}

pub fn register(_shell: &Shell) {}

pub fn dress(_shell: &Shell, _id: &TabId, page: &WebKitPage) {
    page.add_message_handler(HANDLER, &World::Page);
    // DocumentStart stub so saveState/loadState exist even before scheme inject
    // (file:// game opens, reload mid-play). State payload filled on committed.
    let stub = UserScript::new(
        r#"(function(){
  if (typeof window.loadState !== 'function') {
    window.__COPPER_STATE__ = window.__COPPER_STATE__ || null;
    window.loadState = function(){ return window.__COPPER_STATE__; };
  }
  if (typeof window.saveState !== 'function') {
    window.saveState = function(s){
      try {
        var id = window.__COPPER_GAME_ID__ || (location.pathname||'').split('/').pop() || 'game';
        window.webkit.messageHandlers.save.postMessage({game:id,state:s});
      } catch(e) { console.warn('saveState', e); }
    };
  }
})();"#,
    )
    .at(InjectionTime::DocumentStart);
    let _ = page.add_user_script(&stub);
}

pub fn on_message(shell: &Shell, body: &JsonValue) {
    let game = body
        .get("game")
        .and_then(|v| v.as_str())
        .or_else(|| body.get("id").and_then(|v| v.as_str()))
        .unwrap_or("");
    let state = body.get("state").cloned().unwrap_or_else(|| body.clone());
    // Ignore bare handler probes that are not objects with state.
    if game.is_empty() {
        tracing::debug!("save: missing game id");
        return;
    }
    if !save_state(game, &state) {
        shell.toast("Game save failed");
    }
}

/// After commit on `asx://games/{id}`, re-assert `__COPPER_STATE__` via eval.
pub fn on_navigated(shell: &Shell, id: &TabId) {
    let Some(page) = shell.ensure_page(id) else {
        return;
    };
    let Some(url) = page.url() else {
        return;
    };
    let Ok(u) = url::Url::parse(&url) else {
        return;
    };
    if u.scheme() != "asx" {
        return;
    }
    if u.host_str().map(str::to_ascii_lowercase).as_deref() != Some("games") {
        return;
    }
    let game = u
        .path()
        .trim_matches('/')
        .split('/')
        .next()
        .unwrap_or("")
        .to_string();
    let Some(game) = sanitize_game_id(&crate::features::asx_chrome::resolve_game_id_public(
        &game,
    ))
    else {
        return;
    };
    let state = load_state(&game).unwrap_or(JsonValue::Null);
    let js = copper_state_bootstrap_js(&game, &state);
    glib::spawn_future_local(async move {
        let _ = page.eval(&js, &World::Page).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sanitize_rejects_path_traversal() {
        assert_eq!(sanitize_game_id("snake"), Some("snake".into()));
        assert_eq!(sanitize_game_id("G2048"), Some("g2048".into()));
        assert!(sanitize_game_id("../etc").is_none());
        assert!(sanitize_game_id("a/b").is_none());
        assert!(sanitize_game_id("").is_none());
    }

    #[test]
    fn state_roundtrip_tmp() {
        // Use a unique id; write under real copper dir if HOME exists.
        let id = "test_save_roundtrip";
        let state = json!({"score": 7, "board": [1, 2, 3]});
        assert!(save_state(id, &state));
        let loaded = load_state(id).expect("loaded");
        assert_eq!(loaded["score"], 7);
        assert_eq!(loaded["board"][2], 3);
        // Cleanup best-effort.
        if let Some(p) = state_path(id) {
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn bootstrap_mentions_handlers() {
        let js = copper_state_bootstrap_js("snake", &json!({"x": 1}));
        assert!(js.contains("__COPPER_STATE__"));
        assert!(js.contains("messageHandlers.save"));
        assert!(js.contains("saveState"));
        assert!(js.contains("loadState"));
    }

    #[test]
    fn inject_into_head() {
        let html = "<!DOCTYPE html><html><head><title>x</title></head><body></body></html>";
        let out = inject_state_into_html(html, "snake");
        assert!(out.contains("__COPPER_STATE__"));
        assert!(out.find("<head>").unwrap() < out.find("__COPPER_STATE__").unwrap());
    }
}
