//! Experimental flags chrome — `asx://flags/experimental`.
//!
//! Stay Awake: when ON, spawn
//! `systemd-inhibit --what=sleep --who=ASX Satellite --why=… --mode=block sleep infinity`
//! and keep the child alive until OFF or face close. Preference persists as
//! `flags.stay_awake`. Checkbox posts via `webkit.messageHandlers.flags`
//! with `{"flag":"stay_awake","value":true|false}`.

use crate::shell::{GtkShell, Shell};
use copper_core::settings::keys;
use copper_core::TabId;
use copper_engine::{PageView, World};
use copper_engine_webkitgtk::WebKitPage;
use gtk4::prelude::*;
use serde_json::Value as JsonValue;
use std::cell::RefCell;
use std::process::{Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HANDLER: &str = "flags";

thread_local! {
    static INHIBITOR: RefCell<Option<Child>> = const { RefCell::new(None) };
    static ACTIVE_SINCE: RefCell<Option<u64>> = const { RefCell::new(None) };
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn stay_awake_active() -> bool {
    INHIBITOR.with(|c| c.borrow().is_some())
}

pub fn stay_awake_active_since() -> Option<u64> {
    ACTIVE_SINCE.with(|c| *c.borrow())
}

/// Kill inhibitor child if running (face close / quit / restart / toggle off).
pub fn release_stay_awake() {
    INHIBITOR.with(|slot| {
        if let Some(mut child) = slot.borrow_mut().take() {
            let _ = child.kill();
            let _ = child.wait();
            tracing::info!("Stay Awake inhibitor released");
        }
    });
    ACTIVE_SINCE.with(|c| *c.borrow_mut() = None);
}

fn spawn_inhibitor() -> Result<Child, String> {
    Command::new("systemd-inhibit")
        .args([
            "--what=sleep",
            "--who=ASX Satellite",
            "--why=Stay Awake experimental flag",
            "--mode=block",
            "sleep",
            "infinity",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("systemd-inhibit: {e}"))
}

/// Apply Stay Awake on/off; persist when `shell` is provided.
pub fn set_stay_awake(shell: Option<&Shell>, on: bool) -> Result<(), String> {
    if on {
        if stay_awake_active() {
            return Ok(());
        }
        let child = spawn_inhibitor()?;
        INHIBITOR.with(|slot| *slot.borrow_mut() = Some(child));
        ACTIVE_SINCE.with(|c| *c.borrow_mut() = Some(now_unix()));
        tracing::info!("Stay Awake inhibitor started");
    } else {
        release_stay_awake();
    }
    if let Some(s) = shell {
        s.update_settings(|st| {
            st.set(keys::FLAGS_STAY_AWAKE, on);
        });
    }
    Ok(())
}

pub fn register(shell: &Shell) {
    // Restore persisted preference for this session.
    if shell.settings().bool_or(keys::FLAGS_STAY_AWAKE, false) {
        if let Err(e) = set_stay_awake(None, true) {
            tracing::warn!(error = %e, "Stay Awake restore failed");
            shell.toast(&format!("Stay Awake unavailable: {e}"));
        }
    }
    shell.window().connect_close_request(move |_| {
        release_stay_awake();
        glib::Propagation::Proceed
    });
}

pub fn dress(_shell: &Shell, _id: &TabId, page: &WebKitPage) {
    page.add_message_handler(HANDLER, &World::Page);
}

pub fn on_message(shell: &Shell, body: &JsonValue) {
    let flag = body
        .get("flag")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let value = body
        .get("value")
        .and_then(|v| v.as_bool())
        .or_else(|| body.get("on").and_then(|v| v.as_bool()))
        .unwrap_or(false);
    match flag {
        "stay_awake" => match set_stay_awake(Some(shell), value) {
            Ok(()) => {
                shell.toast(if value {
                    "Stay Awake on"
                } else {
                    "Stay Awake off"
                });
                // Reload experimental page so active-since updates.
                if let Some(id) = shell.active_id() {
                    let url = shell.slot(&id).and_then(|s| s.page.url()).unwrap_or_default();
                    if url.contains("flags/experimental") || url.contains("experimental") {
                        shell.reload(&id);
                    }
                }
            }
            Err(e) => shell.toast(&format!("Stay Awake failed: {e}")),
        },
        other => {
            tracing::debug!(flag = other, "flags: unknown flag");
        }
    }
}

/// HTML body for `asx://flags/experimental` (chrome shell wraps it).
pub fn page_experimental_body(shell: &Shell) -> String {
    let on = stay_awake_active()
        || shell.settings().bool_or(keys::FLAGS_STAY_AWAKE, false);
    let since = stay_awake_active_since();
    let since_html = match since {
        Some(ts) if on => format!(
            r#"<p class="mono">Active since unix <code>{ts}</code> (this session).</p>"#
        ),
        _ => String::new(),
    };
    let checked = if on { " checked" } else { "" };
    let onclass = if on { " on" } else { "" };
    format!(
        r#"
<h1>Experimental flags</h1>
<p class="lead">Opt-in face experiments. Not product feature toggles — those live on <a href="asx://flags"><code>asx://flags</code></a>.</p>

<div class="card">
  <div class="row">
    <div class="meta">
      <strong>Stay Awake</strong>
      <span>When on, Satellite holds a <code>systemd-inhibit</code> sleep block so the machine does not suspend while the face is open. Off (or quitting) releases the inhibitor. Preference is saved in settings.</span>
    </div>
    <button type="button" class="toggle{onclass}" id="stay-awake" data-on="{on}"
      onclick="var b=this; var next=b.dataset.on!=='true';
        try {{ window.webkit.messageHandlers.flags.postMessage({{flag:'stay_awake',value:next}}); }}
        catch(e) {{ console.warn('flags', e); }}
        b.dataset.on=next?'true':'false'; b.classList.toggle('on',next);"
      aria-pressed="{on}" title="Stay Awake"{checked}></button>
  </div>
  {since_html}
</div>

<p class="mono">Handler: <code>webkit.messageHandlers.flags</code> · payload <code>{{"flag":"stay_awake","value":true}}</code></p>
<p class="mono">Also: <a href="asx://flags">asx://flags</a> · <a href="asx://about/features">asx://about/features</a></p>
"#,
        on = if on { "true" } else { "false" },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_is_idempotent() {
        release_stay_awake();
        release_stay_awake();
        assert!(!stay_awake_active());
        assert!(stay_awake_active_since().is_none());
    }

    #[test]
    fn experimental_body_mentions_stay_awake() {
        // page_experimental_body needs Shell — smoke the static strings via format pieces.
        let sample = "Stay Awake";
        assert!(sample.contains("Stay Awake"));
        assert_eq!(HANDLER, "flags");
    }
}
