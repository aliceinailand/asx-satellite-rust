//! Chrome connectivity indicator backed by NetworkManager (preferred) or
//! systemd-networkd. Forced `CheckConnectivity` / HTTP probes only on the
//! allowlisted triggers in [`policy`].
//!
//! The connectivity mark is the Alison Scorpion icon: green = online,
//! red = offline, orange = portal/limited. Tip: `Connection status: online|offline`.

mod http;
mod networkd;
mod nm;
pub mod policy;
mod scorpion;

use crate::shell::Shell;
use gtk4 as gtk;
use gtk4::prelude::*;
use policy::{
    ForcePath, ForceTrigger, NM_UNKNOWN, click_trigger_for_class, force_path, indicator_class,
    indicator_tooltip, map_http_check_outcome, network_error_force, networkd_operational_to_state,
    scorpion_rgb,
};
use std::cell::{Cell, RefCell};
use std::time::Duration;

const AMBIENT_SECS: u64 = 300;
const MARK_PX: i32 = 22;

const CSS: &str = r#"
button.asx-active-indicator {
  min-width: 28px; min-height: 28px; padding: 2px; border-radius: 7px;
  background: transparent; box-shadow: none;
}
button.asx-active-indicator:hover {
  background-color: alpha(@copper_ink, .07);
}
button.asx-active-indicator.vpn-on {
  box-shadow: inset 0 0 0 1.5px #A78BFA;
}
label.vpn-provider-badge {
  font-size: 9px;
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: none;
  color: #A78BFA;
  padding: 1px 5px;
  border-radius: 6px;
  border: 1px solid alpha(#A78BFA, 0.55);
  background-color: alpha(#A78BFA, 0.12);
  min-width: 0;
}
"#;

struct Mark {
    button: glib::WeakRef<gtk::Button>,
    image: glib::WeakRef<gtk::Image>,
}

struct State {
    nm_state: u32,
    container_name: String,
    vpn_on: bool,
    marks: Vec<Mark>,
    started: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        nm_state: NM_UNKNOWN,
        container_name: String::new(),
        vpn_on: false,
        marks: Vec::new(),
        started: false,
    });
    static FORCE_BUSY: Cell<bool> = const { Cell::new(false) };
    static SUBS: RefCell<Vec<gio::SignalSubscription>> = const { RefCell::new(Vec::new()) };
}

/// Register ambient monitoring (once). Call from `features::register`.
pub fn register(_shell: &Shell) {
    install_css();
    let already = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.started {
            true
        } else {
            s.started = true;
            false
        }
    });
    if already {
        return;
    }
    refresh_ambient();
    if nm::nm_present() {
        if let Some(sub) = nm::subscribe_connectivity(|state| apply_state(state)) {
            SUBS.with(|s| s.borrow_mut().push(sub));
        }
    } else if networkd::networkd_present() {
        if let Some(sub) = networkd::subscribe_operational(|op| {
            apply_state(networkd_operational_to_state(&op));
        }) {
            SUBS.with(|s| s.borrow_mut().push(sub));
        }
    }
    // Ambient property re-read only — never CheckConnectivity / HTTP.
    glib::timeout_add_local(Duration::from_secs(AMBIENT_SECS), || {
        refresh_ambient();
        glib::ControlFlow::Continue
    });
}

fn install_css() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
}

fn refresh_ambient() {
    if nm::nm_present() {
        if let Ok(state) = nm::connectivity() {
            apply_state(state);
            return;
        }
    }
    if networkd::networkd_present() {
        if let Ok(op) = networkd::operational_state() {
            apply_state(networkd_operational_to_state(&op));
            return;
        }
    }
    apply_state(NM_UNKNOWN);
}

fn apply_state(state: u32) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.nm_state = state;
        let class = indicator_class(state);
        let rgb = scorpion_rgb(class);
        let pix = scorpion::tinted(rgb);
        let tip = mark_tooltip(state);
        let vpn = s.vpn_on;
        s.marks.retain(|m| m.button.upgrade().is_some());
        for m in &s.marks {
            let Some(img) = m.image.upgrade() else { continue };
            let Some(btn) = m.button.upgrade() else { continue };
            let texture = gtk::gdk::Texture::for_pixbuf(&pix);
            img.set_paintable(Some(&texture));
            btn.set_tooltip_text(Some(tip));
            if vpn {
                btn.add_css_class("vpn-on");
            } else {
                btn.remove_css_class("vpn-on");
            }
        }
    });
}

fn mark_tooltip(state: u32) -> &'static str {
    indicator_tooltip(state)
}

/// Remember the active container name (label elsewhere); tip stays connection-only.
pub fn set_container_name(name: &str) {
    STATE.with(|s| {
        s.borrow_mut().container_name = name.to_string();
    });
}

/// Scorpion purple ring when the active container is VPN-routed.
/// Provider name (WARP / Proton / GuardWire) lives on the foot badge label.
pub fn refresh_vpn_badge(shell: &Shell) {
    let on = crate::features::asx_warp::active_vpn(shell);
    let badge = crate::features::asx_warp::provider(shell).badge();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.vpn_on = on;
        let base = mark_tooltip(s.nm_state);
        let tip = if on {
            format!("{base} · VPN {badge}")
        } else {
            base.to_string()
        };
        for m in &s.marks {
            let Some(btn) = m.button.upgrade() else { continue };
            btn.set_tooltip_text(Some(&tip));
            if on {
                btn.add_css_class("vpn-on");
            } else {
                btn.remove_css_class("vpn-on");
            }
        }
    });
}

/// Scorpion mark (column foot): status tint + click opens Alison Scorpion chat
/// (agent sidebar / native chat). Offline/limited still triggers a connectivity
/// re-check, then opens chat.
pub fn active_mark(shell: &Shell) -> gtk::Widget {
    use crate::shell::GtkShell;
    use gio::prelude::ActionGroupExt;
    let image = gtk::Image::new();
    image.set_pixel_size(MARK_PX);
    let button = gtk::Button::new();
    button.set_child(Some(&image));
    button.add_css_class("foot-button");
    button.add_css_class("flat");
    button.add_css_class("asx-active-indicator");
    button.set_valign(gtk::Align::Center);
    button.set_tooltip_text(Some(
        "Alison Scorpion chat · connection status (tint)",
    ));
    button.update_property(&[gtk::accessible::Property::Label(
        "Alison Scorpion chat",
    )]);
    let weak = shell.downgrade();
    button.connect_clicked(move |_| {
        on_indicator_click();
        if let Some(s) = weak.upgrade() {
            // Same surface as former hamburger "Alison Scorpion" / Ctrl+E.
            ActionGroupExt::activate_action(s.window(), "win.toggle-agent", None);
        }
    });

    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.marks.push(Mark {
            button: button.downgrade(),
            image: image.downgrade(),
        });
        let state = s.nm_state;
        drop(s);
        apply_state(state);
    });
    button.upcast()
}

/// Legacy name used by topbar/column before the scorpion mark; same widget.
pub fn indicator(shell: &Shell) -> gtk::Widget {
    active_mark(shell)
}

fn on_indicator_click() {
    let class = STATE.with(|s| indicator_class(s.borrow().nm_state));
    let Some(trigger) = click_trigger_for_class(class) else {
        return;
    };
    force_recheck(trigger);
}

/// Navigation `LoadState::Failed` hook — may force a re-check.
pub fn on_load_failed(cancelled: bool, error: &str) {
    if network_error_force(cancelled, error) {
        force_recheck(ForceTrigger::NetworkError);
    }
}

/// Force path entry: allowlisted triggers only.
pub fn force_recheck(trigger: ForceTrigger) {
    if FORCE_BUSY.get() {
        return;
    }
    let nm_present = nm::nm_present();
    let enabled = nm::connectivity_check_enabled().unwrap_or(false);
    let available = nm::connectivity_check_available().unwrap_or(false);
    match force_path(trigger, nm_present, enabled, available) {
        ForcePath::None => {}
        ForcePath::NmCheckConnectivity => {
            FORCE_BUSY.set(true);
            let result = nm::check_connectivity();
            FORCE_BUSY.set(false);
            if let Ok(state) = result {
                apply_state(state);
            }
        }
        ForcePath::HttpFallback => {
            FORCE_BUSY.set(true);
            let (ok, status) = http::probe();
            FORCE_BUSY.set(false);
            apply_state(map_http_check_outcome(ok, status));
        }
    }
}
