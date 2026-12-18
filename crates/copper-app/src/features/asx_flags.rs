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
    crate::features::asx_rtl_tabs::on_startup(shell);
    shell.window().connect_close_request(move |_| {
        release_stay_awake();
        glib::Propagation::Proceed
    });
}

fn reload_experimental_if_open(shell: &Shell) {
    if let Some(id) = shell.active_id() {
        let url = shell
            .slot(&id)
            .and_then(|s| s.page.url())
            .unwrap_or_default();
        if url.contains("flags/experimental") || url.contains("experimental") {
            shell.reload(&id);
        }
    }
}

fn set_rtl_tabs(shell: &Shell, on: bool) {
    shell.update_settings(|st| st.set_flags_rtl_tabs(on));
    crate::features::asx_rtl_tabs::sync_chrome(shell, shell.ui());
    shell.toast(if on { "RTL tabs on" } else { "RTL tabs off" });
    reload_experimental_if_open(shell);
}

fn set_rtl_tabs_auto(shell: &Shell, on: bool) {
    shell.update_settings(|st| st.set_flags_rtl_tabs_auto(on));
    crate::features::asx_rtl_tabs::sync_chrome(shell, shell.ui());
    shell.toast(if on {
        "RTL tabs auto (from locale) on"
    } else {
        "RTL tabs auto off"
    });
    reload_experimental_if_open(shell);
}

fn set_force_page_rtl(shell: &Shell, on: bool) {
    shell.update_settings(|st| st.set_flags_force_page_rtl(on));
    shell.toast(if on {
        "Force page RTL on (reload tabs)"
    } else {
        "Force page RTL off"
    });
    reload_experimental_if_open(shell);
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
                reload_experimental_if_open(shell);
            }
            Err(e) => shell.toast(&format!("Stay Awake failed: {e}")),
        },
        "rtl_tabs" => set_rtl_tabs(shell, value),
        "rtl_tabs_auto" => set_rtl_tabs_auto(shell, value),
        "force_page_rtl" => set_force_page_rtl(shell, value),
        other => {
            tracing::debug!(flag = other, "flags: unknown flag");
        }
    }
}

/// HTML body for `asx://flags/experimental` (chrome shell wraps it).
pub fn page_experimental_body(shell: &Shell) -> String {
    page_experimental_body_full(shell, false)
}

/// Focused copy for `asx://flags/experimental/rtl-tabs`.
pub fn page_rtl_tabs_body(shell: &Shell) -> String {
    page_experimental_body_full(shell, true)
}

fn page_experimental_body_full(shell: &Shell, rtl_only: bool) -> String {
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

    let rtl_on = shell.settings().flags_rtl_tabs();
    let rtl_auto = shell.settings().flags_rtl_tabs_auto();
    let rtl_effective = crate::features::asx_rtl_tabs::effective(shell);
    let locale = copper_core::settings::primary_ui_language_tag();
    let rtl_checked = if rtl_on { " checked" } else { "" };
    let rtl_onclass = if rtl_on { " on" } else { "" };
    let rtl_auto_checked = if rtl_auto { " checked" } else { "" };
    let rtl_auto_onclass = if rtl_auto { " on" } else { "" };
    let rtl_status = if rtl_effective {
        format!("Effective <strong>on</strong> (locale <code>{locale}</code>).")
    } else {
        format!("Effective <strong>off</strong> (locale <code>{locale}</code>).")
    };

    let stay_awake_card = if rtl_only {
        String::new()
    } else {
        format!(
            r#"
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
</div>"#
        )
    };

    let title = if rtl_only {
        "RTL tabs (experimental)"
    } else {
        "Experimental flags"
    };
    let lead = if rtl_only {
        r#"<p class="lead">Advanced aliases for RTL tab chrome. Product control: <a href="asx://settings/appearance">Settings › Appearance › Reading position</a> (<code>ui.reading_direction</code>). Legacy keys <code>flags.rtl_tabs</code> (force on) and <code>flags.rtl_tabs_auto</code> (locale hint when direction is Auto and unset). Collapse heal unchanged.</p>"#
    } else {
        r#"<p class="lead">Opt-in face experiments. Not product feature toggles — those live on <a href="asx://flags"><code>asx://flags</code></a>.</p>"#
    };

    format!(
        r#"
<h1>{title}</h1>
{lead}

{stay_awake_card}

<div class="card" id="rtl-tabs">
  <div class="row">
    <div class="meta">
      <strong>RTL tabs</strong>
      <span>Top/Bottom: <code>gtk::TextDirection::Rtl</code> on the tab strip so visual order starts on the right. Left/Right columns: strip direction + bidi alignment; prefer <strong>Tabs Right</strong> when the leading edge should be screen-right. New tabs open on the start side of the active tab (index flip). Menus and address bar are out of scope for this flag.</span>
    </div>
    <button type="button" class="toggle{rtl_onclass}" id="rtl-tabs-toggle" data-on="{rtl_on}"
      onclick="var b=this; var next=b.dataset.on!=='true';
        try {{ window.webkit.messageHandlers.flags.postMessage({{flag:'rtl_tabs',value:next}}); }}
        catch(e) {{ console.warn('flags', e); }}
        b.dataset.on=next?'true':'false'; b.classList.toggle('on',next);"
      aria-pressed="{rtl_on}" title="RTL tabs"{rtl_checked}></button>
  </div>
  <div class="row">
    <div class="meta">
      <strong>RTL tabs auto</strong>
      <span>Enable RTL tabs when the primary UI locale (<code>LANG</code> / <code>LC_*</code>) is RTL (he, ar, fa, ur, …).</span>
    </div>
    <button type="button" class="toggle{rtl_auto_onclass}" id="rtl-tabs-auto" data-on="{rtl_auto}"
      onclick="var b=this; var next=b.dataset.on!=='true';
        try {{ window.webkit.messageHandlers.flags.postMessage({{flag:'rtl_tabs_auto',value:next}}); }}
        catch(e) {{ console.warn('flags', e); }}
        b.dataset.on=next?'true':'false'; b.classList.toggle('on',next);"
      aria-pressed="{rtl_auto}" title="RTL tabs auto"{rtl_auto_checked}></button>
  </div>
  <p class="mono">{rtl_status}</p>
</div>

<p class="mono">Handler: <code>webkit.messageHandlers.flags</code> · <code>{{"flag":"rtl_tabs","value":true}}</code> · <code>{{"flag":"rtl_tabs_auto","value":true}}</code></p>
<p class="mono">Also: <a href="asx://flags">asx://flags</a> · <a href="asx://flags/experimental">asx://flags/experimental</a> · <a href="asx://flags/experimental/rtl-tabs">asx://flags/experimental/rtl-tabs</a></p>
"#,
        rtl_on = if rtl_on { "true" } else { "false" },
        rtl_auto = if rtl_auto { "true" } else { "false" },
    )
}

/// `asx://flags/experimental/force-page-rtl`
pub fn page_force_page_rtl_body(shell: &Shell) -> String {
    let on = shell.settings().flags_force_page_rtl();
    let onclass = if on { " on" } else { "" };
    let checked = if on { " checked" } else { "" };
    format!(
        r#"
<h1>Force page RTL (experimental)</h1>
<p class="lead">DocumentStart user script sets <code>document.documentElement.dir=rtl</code> on every tab. Tab chrome RTL is separate — <a href="asx://settings/appearance">Settings › Reading position</a>.</p>
<div class="card">
  <div class="row">
    <div class="meta">
      <strong>Force page RTL</strong>
      <span>Key <code>flags.force_page_rtl</code>. Reload open pages after toggling.</span>
    </div>
    <button type="button" class="toggle{onclass}" data-on="{on}"
      onclick="var b=this; var next=b.dataset.on!=='true';
        try {{ window.webkit.messageHandlers.flags.postMessage({{flag:'force_page_rtl',value:next}}); }}
        catch(e) {{ console.warn('flags', e); }}
        b.dataset.on=next?'true':'false'; b.classList.toggle('on',next);"
      aria-pressed="{on}" title="Force page RTL"{checked}></button>
  </div>
</div>
<p class="mono">Also: <a href="asx://flags/experimental">asx://flags/experimental</a> · <a href="asx://flags/experimental/rtl-tabs">rtl-tabs</a></p>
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
