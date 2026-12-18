//! Face WebView `decide-policy` hardening for local content.
//!
//! **Security honesty:** this is defense-in-depth for `file://` navigations —
//! WebKitGTK sandbox already limits what a page can do, but unbounded
//! `file://` under `~/.local/share/copper/` would still let a page walk sibling
//! trees (cookies DB, session files). We allow only directory prefixes
//! `games/` and `docs/` (plus optional operator extras in `whitelist.json`).
//!
//! `https://` / `http://` stay on WebKit's default path so research browsing
//! still works. Set `ASX_DEBUG_WEB=1` (legacy alias `COPPER_DEBUG_WEB=1`) to
//! explicitly Allow external web in this layer (debug).

use crate::shell::Shell;
use copper_engine_webkitgtk::WebKitPage;
use gtk4::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use webkit6::prelude::*;
use webkit6::{NavigationPolicyDecision, PolicyDecisionType};

/// Preferred env gate: when set (and not `0` / empty), this policy layer
/// explicitly Allows `http`/`https` navigations for in-face debug.
pub const DEBUG_WEB_ENV: &str = "ASX_DEBUG_WEB";
/// Legacy alias — still honored so existing operator scripts keep working.
pub const DEBUG_WEB_ENV_LEGACY: &str = "COPPER_DEBUG_WEB";

/// Operator-editable extras: `~/.local/share/copper/whitelist.json`
/// (engine data dir — legacy path name; ASX face product name is ASX).
/// Shape: `{"prefixes":["/abs/path/", ...]}` or a bare JSON string array.
const WHITELIST_FILE: &str = "whitelist.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavVerdict {
    /// Leave WebKit / other handlers alone.
    Default,
    Allow,
    Refuse,
}

pub fn copper_data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(|p| PathBuf::from(p).join("copper"))
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/copper"))
        })
        .unwrap_or_else(|| PathBuf::from("/tmp/copper"))
}

/// Compiled defaults: only `games/` and `docs/` under the copper data dir.
pub fn default_file_prefixes() -> Vec<PathBuf> {
    let root = copper_data_dir();
    vec![root.join("games"), root.join("docs")]
}

/// Prefer `whitelist.json` prefixes when present and valid; else defaults.
pub fn file_allow_prefixes() -> Vec<PathBuf> {
    static CACHED: OnceLock<Vec<PathBuf>> = OnceLock::new();
    CACHED
        .get_or_init(|| load_whitelist_or_defaults())
        .clone()
}

fn load_whitelist_or_defaults() -> Vec<PathBuf> {
    let path = copper_data_dir().join(WHITELIST_FILE);
    match std::fs::read_to_string(&path) {
        Ok(raw) => match parse_whitelist_json(&raw) {
            Some(list) if !list.is_empty() => {
                tracing::info!(
                    path = %path.display(),
                    n = list.len(),
                    "file:// whitelist loaded from whitelist.json"
                );
                list
            }
            _ => {
                tracing::warn!(
                    path = %path.display(),
                    "whitelist.json unusable — using compiled games/ + docs/ defaults"
                );
                default_file_prefixes()
            }
        },
        Err(_) => default_file_prefixes(),
    }
}

/// Parse operator whitelist JSON (object with `prefixes` or bare array).
pub fn parse_whitelist_json(raw: &str) -> Option<Vec<PathBuf>> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    let arr = if let Some(a) = v.as_array() {
        a
    } else {
        v.get("prefixes")?.as_array()?
    };
    let mut out = Vec::new();
    for item in arr {
        let Some(s) = item.as_str() else { continue };
        let p = PathBuf::from(s.trim());
        if !p.as_os_str().is_empty() {
            out.push(p);
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn env_truthy(name: &str) -> bool {
    match std::env::var(name) {
        Ok(v) => {
            let t = v.trim();
            !t.is_empty() && t != "0" && !t.eq_ignore_ascii_case("false")
        }
        Err(_) => false,
    }
}

/// True when `ASX_DEBUG_WEB` (preferred) or legacy `COPPER_DEBUG_WEB` is set.
pub fn copper_debug_web() -> bool {
    env_truthy(DEBUG_WEB_ENV) || env_truthy(DEBUG_WEB_ENV_LEGACY)
}

/// Pure decision for a navigation URI (unit-tested).
pub fn decide_uri(uri: &str) -> NavVerdict {
    let Ok(u) = url::Url::parse(uri) else {
        return NavVerdict::Default;
    };
    match u.scheme() {
        "file" => {
            if file_uri_allowed(uri) {
                NavVerdict::Allow
            } else {
                NavVerdict::Refuse
            }
        }
        "http" | "https" => {
            if copper_debug_web() {
                // Explicit debug unlock — log once per process via tracing.
                NavVerdict::Allow
            } else {
                // Research browsing stays on WebKit default. Safer casual
                // browsing: use a separate browser; face Construct stays local.
                NavVerdict::Default
            }
        }
        // Internal chrome / engine schemes — do not interfere.
        "asx" | "about" | "data" | "blob" | "copper" | "copper-addon" => NavVerdict::Default,
        _ => NavVerdict::Default,
    }
}

/// True when `file://` resolves under an allow-listed directory prefix.
pub fn file_uri_allowed(uri: &str) -> bool {
    let Ok(u) = url::Url::parse(uri) else {
        return false;
    };
    if u.scheme() != "file" {
        return false;
    }
    let Ok(path) = u.to_file_path() else {
        return false;
    };
    path_under_prefixes(&path, &file_allow_prefixes())
        || user_opened_files()
            .lock()
            .is_ok_and(|paths| paths.contains(&normalize_for_compare(&path)))
}

fn user_opened_files() -> &'static std::sync::Mutex<std::collections::HashSet<PathBuf>> {
    static FILES: OnceLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> = OnceLock::new();
    FILES.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

pub fn allow_user_opened_file(path: &Path) {
    if let Ok(mut paths) = user_opened_files().lock() {
        paths.insert(normalize_for_compare(path));
    }
}

pub fn path_under_prefixes(path: &Path, prefixes: &[PathBuf]) -> bool {
    let path = normalize_for_compare(path);
    for prefix in prefixes {
        let pref = normalize_for_compare(prefix);
        if path.starts_with(&pref) {
            return true;
        }
    }
    false
}

fn normalize_for_compare(p: &Path) -> PathBuf {
    // Best-effort canonicalize; fall back to lexical clean so tests work
    // without the directories existing on disk.
    std::fs::canonicalize(p).unwrap_or_else(|_| {
        let mut out = PathBuf::new();
        for c in p.components() {
            match c {
                std::path::Component::ParentDir => {
                    out.pop();
                }
                std::path::Component::CurDir => {}
                other => out.push(other.as_os_str()),
            }
        }
        out
    })
}

pub fn register(_shell: &Shell) {}

pub fn dress(_shell: &Shell, page: &WebKitPage) {
    let widget = page.widget();
    let Some(view) = widget.downcast_ref::<webkit6::WebView>() else {
        return;
    };
    view.connect_decide_policy(move |_view, decision, kind| {
        if kind != PolicyDecisionType::NavigationAction {
            return false;
        }
        let Some(nav) = decision.downcast_ref::<NavigationPolicyDecision>() else {
            return false;
        };
        let Some(action) = nav.navigation_action() else {
            return false;
        };
        // Leave middle-click / ctrl-click new-tab handling to the engine.
        let mods = gdk4::ModifierType::from_bits_truncate(action.modifiers());
        let new_tab = action.navigation_type() == webkit6::NavigationType::LinkClicked
            && (action.mouse_button() == 2
                || mods.intersects(
                    gdk4::ModifierType::CONTROL_MASK | gdk4::ModifierType::META_MASK,
                ));
        if new_tab {
            return false;
        }
        let Some(uri) = action.request().and_then(|r| r.uri()) else {
            return false;
        };
        match decide_uri(&uri) {
            NavVerdict::Default => false,
            NavVerdict::Allow => {
                decision.use_();
                true
            }
            NavVerdict::Refuse => {
                tracing::warn!(%uri, "navigation refused by face file:// / web policy");
                decision.ignore();
                true
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_games_and_docs_only() {
        let prefs = default_file_prefixes();
        assert_eq!(prefs.len(), 2);
        assert!(prefs[0].ends_with("games"));
        assert!(prefs[1].ends_with("docs"));
        // Not the unbounded copper root alone.
        assert!(!prefs.iter().any(|p| p.ends_with("copper") && !p.ends_with("games") && !p.ends_with("docs")));
    }

    #[test]
    fn whitelist_json_object_and_array() {
        let a = parse_whitelist_json(r#"{"prefixes":["/tmp/a/","/tmp/b"]}"#).unwrap();
        assert_eq!(a.len(), 2);
        let b = parse_whitelist_json(r#"["/tmp/c"]"#).unwrap();
        assert_eq!(b[0], PathBuf::from("/tmp/c"));
        assert!(parse_whitelist_json("{}").is_none());
        assert!(parse_whitelist_json("[]").is_none());
    }

    #[test]
    fn path_prefix_match_lexical() {
        let prefs = vec![PathBuf::from("/home/u/.local/share/copper/games")];
        assert!(path_under_prefixes(
            Path::new("/home/u/.local/share/copper/games/snake.html"),
            &prefs
        ));
        assert!(!path_under_prefixes(
            Path::new("/home/u/.local/share/copper/cookies.sqlite"),
            &prefs
        ));
        assert!(!path_under_prefixes(
            Path::new("/home/u/.local/share/copper/games_evil/x"),
            &prefs
        ));
        assert!(!path_under_prefixes(Path::new("/etc/passwd"), &prefs));
    }

    #[test]
    fn decide_refuses_unlisted_file() {
        // Force defaults by ensuring decide uses path_under_prefixes logic
        // via file_uri_allowed — HOME may vary; use decide on http for shape.
        assert_eq!(
            decide_uri("https://example.com/"),
            if copper_debug_web() {
                NavVerdict::Allow
            } else {
                NavVerdict::Default
            }
        );
        assert_eq!(decide_uri("asx://games/snake"), NavVerdict::Default);
        assert_eq!(decide_uri("file:///etc/passwd"), NavVerdict::Refuse);
    }

    #[test]
    fn debug_web_env_gate() {
        // Function is pure over env; just assert bool shape.
        let _ = copper_debug_web();
    }
}
