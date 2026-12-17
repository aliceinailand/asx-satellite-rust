//! Per-container append-only activity JSONL (ops trail).
//!
//! Path: `{asx-satellite config}/containers/{container_id}/activity.jsonl`
//!
//! Records tab open / navigate / close and container create / switch with
//! timestamps. **No Edit UI section yet** — the file is the source of truth
//! for a later History panel (see container-model ops_ledger).
//!
//! Skips Incognito / private tabs. Gated by `features.activity_log` (default ON).

use crate::features::asx_safety;
use crate::shell::{GtkShell, Shell};
use copper_core::settings::keys;
use copper_core::TabId;
use serde::Serialize;
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Serialize)]
struct Entry {
    at: String,
    action: String,
    container_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    tab: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    actor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<Value>,
}

static WRITE_LOCK: Mutex<()> = Mutex::new(());

fn enabled(shell: &Shell) -> bool {
    asx_safety::feature_on(shell, keys::FEATURE_ACTIVITY_LOG)
}

fn rfc3339_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_utc(secs)
}

fn format_utc(secs: i64) -> String {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let tod = secs.rem_euclid(86_400) as u32;
    let hh = tod / 3600;
    let mm = (tod % 3600) / 60;
    let ss = tod % 60;
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// `{config}/containers/{container_id}/activity.jsonl`
pub fn activity_path(container_id: &str) -> PathBuf {
    asx_safety::config_dir()
        .join("containers")
        .join(container_id)
        .join("activity.jsonl")
}

fn skip_private(shell: &Shell, tab: Option<&TabId>) -> bool {
    let b = shell.browser();
    if b.current_space().incognito {
        return true;
    }
    if let Some(id) = tab {
        if b.tab(id).is_some_and(|t| t.private || t.incognito) {
            return true;
        }
    }
    false
}

fn append(container_id: &str, entry: &Entry) {
    let line = match serde_json::to_string(entry) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(error = %e, "container_activity: serialize failed");
            return;
        }
    };
    let path = activity_path(container_id);
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(parent) = path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            tracing::warn!(error = %e, path = %parent.display(), "container_activity: mkdir failed");
            return;
        }
    }
    match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(mut f) => {
            if let Err(e) = writeln!(f, "{line}") {
                tracing::warn!(error = %e, "container_activity: append failed");
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, path = %path.display(), "container_activity: open failed")
        }
    }
}

fn record(
    shell: &Shell,
    container_id: &str,
    action: &str,
    tab: Option<&str>,
    url: Option<&str>,
    title: Option<&str>,
    detail: Option<Value>,
) {
    if !enabled(shell) {
        return;
    }
    append(
        container_id,
        &Entry {
            at: rfc3339_now(),
            action: action.into(),
            container_id: container_id.into(),
            tab: tab.map(str::to_string),
            url: url.map(str::to_string),
            title: title.map(str::to_string),
            actor: "user".into(),
            detail,
        },
    );
}

fn current_container_id(shell: &Shell) -> String {
    shell
        .browser()
        .current_space()
        .resolved_container_id()
        .to_string()
}

fn tab_url_title(shell: &Shell, id: &TabId) -> (String, String) {
    let b = shell.browser();
    match b.tab(id) {
        Some(t) => (t.url.clone(), t.title.clone()),
        None => (String::new(), String::new()),
    }
}

/// New container created (Edit / + chip).
pub fn on_container_created(shell: &Shell, space_id: &str) {
    if !enabled(shell) {
        return;
    }
    let (cid, name) = {
        let b = shell.browser();
        let Some(sp) = b.space(space_id) else {
            return;
        };
        (sp.resolved_container_id().to_string(), sp.name.clone())
    };
    append(
        &cid,
        &Entry {
            at: rfc3339_now(),
            action: "container_created".into(),
            container_id: cid.clone(),
            tab: None,
            url: None,
            title: None,
            actor: "user".into(),
            detail: Some(serde_json::json!({ "name": name, "space_id": space_id })),
        },
    );
}

/// Committed navigation URL for a tab in the active container.
pub fn on_navigated(shell: &Shell, tab: &TabId, url: Option<&str>) {
    if skip_private(shell, Some(tab)) {
        return;
    }
    let cid = current_container_id(shell);
    let (fallback_url, title) = tab_url_title(shell, tab);
    let url = url.filter(|u| !u.is_empty()).unwrap_or(fallback_url.as_str());
    if url.is_empty() || url == "about:blank" {
        return;
    }
    record(
        shell,
        &cid,
        "navigated",
        Some(&tab.0),
        Some(url),
        Some(title.as_str()).filter(|t| !t.is_empty()),
        None,
    );
}

/// Subscribe to tab / space shell events (open, close, switch).
pub fn register(shell: &Shell) {
    let weak = shell.downgrade();
    let mut rx = shell.hub().subscribe();
    glib::spawn_future_local(async move {
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            let Some(s) = weak.upgrade() else { break };
            if !enabled(&s) {
                continue;
            }
            match ev {
                copper_shell_core::control::ShellEvent::TabOpened(id) => {
                    if skip_private(&s, Some(&id)) {
                        continue;
                    }
                    let cid = current_container_id(&s);
                    let (url, title) = tab_url_title(&s, &id);
                    record(
                        &s,
                        &cid,
                        "tab_opened",
                        Some(&id.0),
                        Some(url.as_str()).filter(|u| !u.is_empty()),
                        Some(title.as_str()).filter(|t| !t.is_empty()),
                        None,
                    );
                }
                copper_shell_core::control::ShellEvent::TabClosed(id) => {
                    if skip_private(&s, None) {
                        continue;
                    }
                    let cid = current_container_id(&s);
                    record(&s, &cid, "tab_closed", Some(&id.0), None, None, None);
                }
                copper_shell_core::control::ShellEvent::SpaceSwitched(id) => {
                    let (cid, name) = {
                        let b = s.browser();
                        let Some(sp) = b.space(&id) else {
                            continue;
                        };
                        if sp.incognito {
                            continue;
                        }
                        (sp.resolved_container_id().to_string(), sp.name.clone())
                    };
                    record(
                        &s,
                        &cid,
                        "container_switched",
                        None,
                        None,
                        None,
                        Some(serde_json::json!({ "name": name, "space_id": id })),
                    );
                }
                _ => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_utc_epoch_zero() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn activity_path_nests_under_containers() {
        let p = activity_path("ABC-123");
        let s = p.to_string_lossy();
        assert!(s.contains("containers"));
        assert!(s.contains("ABC-123"));
        assert!(s.ends_with("activity.jsonl"));
    }
}
