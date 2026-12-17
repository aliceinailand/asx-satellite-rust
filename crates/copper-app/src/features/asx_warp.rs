//! Free / custom VPN backends for Compatibility Containers.
//!
//! Providers (pick one; stored in `vpn.provider`):
//! - **Cloudflare WARP** (default) — SOCKS5 proxy on `127.0.0.1:40000`,
//!   per-container via `NetworkSession`.
//! - **Proton VPN free** — whole-device via the installed Proton VPN app;
//!   Satellite opens the app and marks the container; no SOCKS hop.
//! - **GuardWire (custom)** — user SOCKS URI in `vpn.custom_proxy`
//!   (default `socks5://127.0.0.1:1080`); WireGuard or any local SOCKS forwarder.
//!
//! Construct: **`asx://settings/vps`** (alias `asx://vps`) holds every
//! provider option as sections on one page. Options that need input or a
//! confirm (GuardWire SOCKS, Proton whole-device, missing install) open a
//! popup. Also Edit Container, Ctrl+Alt+V, Settings → Privacy.

use crate::actions::{Command, register_action, register_command};
use crate::features::asx_safety;
use crate::shell::{GtkShell, Shell};
use copper_core::settings::keys;
use copper_core::TabId;
use copper_engine_webkitgtk::WebKitPage;
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::process::Command as Proc;
use webkit6::prelude::*;
use webkit6::{NetworkProxyMode, NetworkProxySettings};

pub const PROXY_HOST: &str = "127.0.0.1";
pub const PROXY_PORT: u16 = 40000;
const PROXY_URI: &str = "socks5://127.0.0.1:40000";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Warp,
    Proton,
    GuardWire,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::Warp, Provider::Proton, Provider::GuardWire];

    pub fn as_str(self) -> &'static str {
        match self {
            Provider::Warp => "warp",
            Provider::Proton => "proton",
            Provider::GuardWire => "guardwire",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::Warp => "Cloudflare WARP (free)",
            Provider::Proton => "Proton VPN (free)",
            Provider::GuardWire => "GuardWire (custom)",
        }
    }

    /// Short label for the container VPN submenu.
    pub fn menu_label(self) -> &'static str {
        match self {
            Provider::Warp => "Cloudflare WARP",
            Provider::Proton => "Proton VPN",
            Provider::GuardWire => "GuardWire (custom)",
        }
    }

    /// Tiny chrome badge / foot suffix: WARP · Proton · GuardWire.
    pub fn badge(self) -> &'static str {
        match self {
            Provider::Warp => "WARP",
            Provider::Proton => "Proton",
            Provider::GuardWire => "GuardWire",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "proton" => Provider::Proton,
            "guardwire" | "custom" | "wireguard" => Provider::GuardWire,
            _ => Provider::Warp,
        }
    }

    pub fn uses_socks(self) -> bool {
        matches!(self, Provider::Warp | Provider::GuardWire)
    }
}

pub const DEFAULT_CUSTOM_PROXY: &str = "socks5://127.0.0.1:1080";

pub fn custom_proxy_uri(shell: &Shell) -> String {
    shell
        .settings()
        .string(keys::VPN_CUSTOM_PROXY)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| DEFAULT_CUSTOM_PROXY.into())
}

pub fn set_custom_proxy(shell: &Shell, uri: &str) {
    let trimmed = uri.trim();
    let value = if trimmed.is_empty() {
        DEFAULT_CUSTOM_PROXY
    } else {
        trimmed
    };
    shell.update_settings(|s| {
        s.set(keys::VPN_CUSTOM_PROXY, value);
    });
    if provider(shell) == Provider::GuardWire {
        let spaces: Vec<(String, bool)> = shell
            .browser()
            .spaces()
            .map(|s| (s.id.clone(), s.vpn_enabled))
            .collect();
        for (id, on) in spaces {
            apply_space_routing(shell, &id, on);
        }
        refresh_badge(shell);
    }
}

pub fn provider(shell: &Shell) -> Provider {
    let s = shell
        .settings()
        .string(keys::VPN_PROVIDER)
        .unwrap_or("warp")
        .to_string();
    Provider::parse(&s)
}

pub fn set_provider(shell: &Shell, p: Provider) {
    let prev = provider(shell);
    if prev == p {
        return;
    }
    shell.update_settings(|s| {
        s.set(keys::VPN_PROVIDER, p.as_str());
    });
    // Only one backend at a time.
    match p {
        Provider::Warp => {
            // Leave Proton / GuardWire alone; WARP SOCKS takes the hop when applied.
        }
        Provider::Proton | Provider::GuardWire => {
            disconnect_warp();
        }
    }
    // Re-apply if any container is VPN-on.
    let spaces: Vec<(String, bool)> = shell
        .browser()
        .spaces()
        .map(|s| (s.id.clone(), s.vpn_enabled))
        .collect();
    for (id, on) in &spaces {
        if *on {
            let _ = ensure_backend(shell);
            apply_space_routing(shell, id, true);
        } else {
            apply_space_routing(shell, id, false);
        }
    }
    sync_menu_actions(shell);
    refresh_badge(shell);
    shell
        .ui()
        .refresh(shell, &crate::window::Refresh::spaces());
    shell.toast(&format!("VPN provider: {}", p.label()));
}

pub fn register(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_WARP) {
        return;
    }
    shell.update_settings(|s| {
        if s.get(keys::VPN_PROVIDER).is_none() {
            s.set(keys::VPN_PROVIDER, "warp");
        }
        if s.get(keys::VPN_CUSTOM_PROXY).is_none() {
            s.set(keys::VPN_CUSTOM_PROXY, DEFAULT_CUSTOM_PROXY);
        }
    });

    register_action(shell, "warp-toggle", &["<Control><Alt>v"], toggle_active);
    register_command(
        shell,
        Command::new(
            "warp-toggle",
            "Toggle VPN for This Container",
            "network-wireless-encrypted-symbolic",
            toggle_active,
        )
        .shortcut("Ctrl+Alt+V"),
    );

    // Stateful prime-menu actions (checkbox + radio).
    let vpn_on = shell
        .browser()
        .current_space()
        .vpn_enabled;
    let vpn = gio::SimpleAction::new_stateful("vpn", None, &vpn_on.to_variant());
    let weak = shell.downgrade();
    vpn.connect_activate(move |a, _| {
        let Some(s) = weak.upgrade() else { return };
        toggle_active(&s);
        let on = s.browser().current_space().vpn_enabled;
        a.change_state(&on.to_variant());
    });
    shell.window().add_action(&vpn);

    let prov = provider(shell).as_str().to_variant();
    let vpn_provider = gio::SimpleAction::new_stateful(
        "vpn-provider",
        Some(glib::VariantTy::STRING),
        &prov,
    );
    let weak = shell.downgrade();
    vpn_provider.connect_activate(move |a, arg| {
        let Some(v) = arg.and_then(|v| v.get::<String>()) else {
            return;
        };
        let Some(s) = weak.upgrade() else { return };
        set_provider(&s, Provider::parse(&v));
        a.change_state(&v.to_variant());
    });
    shell.window().add_action(&vpn_provider);

    glib::idle_add_local_once({
        let weak = shell.downgrade();
        move || {
            if let Some(s) = weak.upgrade() {
                refresh_all(&s);
                sync_menu_actions(&s);
            }
        }
    });
}

/// Keep prime-menu checkbox / radio in sync with the active container.
pub fn sync_menu_actions(shell: &Shell) {
    let on = shell.browser().current_space().vpn_enabled;
    if let Some(a) = shell
        .window()
        .lookup_action("vpn")
        .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
    {
        a.change_state(&on.to_variant());
    }
    let p = provider(shell).as_str().to_variant();
    if let Some(a) = shell
        .window()
        .lookup_action("vpn-provider")
        .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
    {
        a.change_state(&p);
    }
}

pub fn dress(shell: &Shell, id: &TabId, page: &WebKitPage) {
    if !asx_safety::feature_on(shell, keys::FEATURE_WARP) {
        return;
    }
    let vpn = shell.browser().space_vpn_of(id);
    apply_page_routing(shell, page, vpn);
}

pub fn toggle_active(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_WARP) {
        shell.toast("VPN is off in Settings → Features");
        return;
    }
    let space_id = shell.browser().current_space_id().to_string();
    let on = !shell
        .browser()
        .space(&space_id)
        .is_some_and(|s| s.vpn_enabled);
    set_vpn(shell, &space_id, on);
}

pub fn set_vpn(shell: &Shell, space_id: &str, on: bool) {
    if !asx_safety::feature_on(shell, keys::FEATURE_WARP) {
        return;
    }
    let p = provider(shell);
    if on {
        ensure_own_profile(shell, space_id);
        if let Err(e) = ensure_backend(shell) {
            popup_vpn_error(shell, space_id, p, &e);
            return;
        }
    }
    shell.set_space_vpn(space_id, on);
    apply_space_routing(shell, space_id, on);
    if !on && !shell.browser().any_space_vpn() {
        match p {
            Provider::Warp => disconnect_warp(),
            Provider::Proton | Provider::GuardWire => {
                // Leave Proton / custom forwarder running for other apps.
            }
        }
    }
    sync_menu_actions(shell);
    refresh_badge(shell);
    // Foot VPN badge (WARP / Proton / GuardWire) + container name suffix.
    shell
        .ui()
        .refresh(shell, &crate::window::Refresh::spaces());
    match (on, p) {
        (true, Provider::Warp) => {
            shell.toast("VPN on — this container routes through Cloudflare WARP")
        }
        (true, Provider::Proton) => {
            shell.toast("VPN on — connect in Proton VPN if needed (free; whole device)")
        }
        (true, Provider::GuardWire) => shell.toast(&format!(
            "VPN on — this container routes through GuardWire ({})",
            custom_proxy_uri(shell)
        )),
        (false, _) => shell.toast("VPN off — this container uses a direct connection"),
    }
}

/// Pick a provider for `space_id` and enable VPN.
/// Use `set_vpn(..., false)` / menu **Off** to disable.
/// GuardWire / Proton open a popup first.
pub fn pick_for_space(shell: &Shell, space_id: &str, p: Provider) {
    if !asx_safety::feature_on(shell, keys::FEATURE_WARP) {
        shell.toast("VPN is off in Settings → Features");
        return;
    }
    let already = shell
        .browser()
        .space(space_id)
        .is_some_and(|sp| sp.vpn_enabled);
    // Same provider while already on → treat as Off (toggle).
    if already && provider(shell) == p {
        set_vpn(shell, space_id, false);
        return;
    }
    match p {
        Provider::GuardWire => popup_guardwire(shell, space_id),
        Provider::Proton => popup_proton(shell, space_id),
        Provider::Warp => {
            set_provider(shell, Provider::Warp);
            set_vpn(shell, space_id, true);
        }
    }
}

/// GuardWire needs a SOCKS URI — always popup before connect.
fn popup_guardwire(shell: &Shell, space_id: &str) {
    let dialog = adw::AlertDialog::new(
        Some("GuardWire (custom)"),
        Some(
            "Enter the local SOCKS proxy for your WireGuard / custom forwarder.\nDefault: socks5://127.0.0.1:1080",
        ),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("connect", "Connect");
    dialog.set_response_appearance("connect", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("connect"));
    dialog.set_close_response("cancel");

    let entry = gtk::Entry::new();
    entry.set_text(&custom_proxy_uri(shell));
    entry.set_placeholder_text(Some(DEFAULT_CUSTOM_PROXY));
    entry.set_hexpand(true);
    entry.set_width_chars(36);
    dialog.set_extra_child(Some(&entry));

    let weak = shell.downgrade();
    let sid = space_id.to_string();
    dialog.connect_response(None, move |_, response| {
        if response != "connect" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        set_custom_proxy(&s, &entry.text());
        set_provider(&s, Provider::GuardWire);
        set_vpn(&s, &sid, true);
    });
    dialog.present(Some(shell.window()));
}

/// Proton is whole-device — confirm before opening the app / enabling.
fn popup_proton(shell: &Shell, space_id: &str) {
    let body = if proton_app_present() {
        "Proton VPN routes the whole device (not just this container). Satellite will open the Proton VPN app if needed. Continue?"
    } else {
        "Proton VPN app was not found (protonvpn-app). Install proton-vpn-gtk-app, or pick Cloudflare WARP / GuardWire instead.\n\nOpen install instructions?"
    };
    let dialog = adw::AlertDialog::new(Some("Proton VPN"), Some(body));
    dialog.add_response("cancel", "Cancel");
    if proton_app_present() {
        dialog.add_response("connect", "Connect");
        dialog.set_response_appearance("connect", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("connect"));
    } else {
        dialog.add_response("settings", "Open Privacy Settings");
        dialog.set_response_appearance("settings", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("settings"));
    }
    dialog.set_close_response("cancel");

    let weak = shell.downgrade();
    let sid = space_id.to_string();
    dialog.connect_response(None, move |_, response| {
        let Some(s) = weak.upgrade() else { return };
        match response {
            "connect" => {
                set_provider(&s, Provider::Proton);
                set_vpn(&s, &sid, true);
            }
            "settings" => {
                crate::features::asx_settings_chrome::open(&s, Some("privacy"));
            }
            _ => {}
        }
    });
    dialog.present(Some(shell.window()));
}

/// Missing install / SOCKS down — popup with next step (not toast-only).
fn popup_vpn_error(shell: &Shell, space_id: &str, p: Provider, err: &str) {
    let (heading, detail, retry_guardwire) = match p {
        Provider::Warp => (
            "Cloudflare WARP",
            format!("{err}\n\nInstall cloudflare-warp, or pick Proton / GuardWire in VPN ▸."),
            false,
        ),
        Provider::Proton => (
            "Proton VPN",
            format!("{err}\n\nInstall proton-vpn-gtk-app, or pick another VPN provider."),
            false,
        ),
        Provider::GuardWire => (
            "GuardWire (custom)",
            format!("{err}\n\nStart your SOCKS forwarder, or edit the URI."),
            true,
        ),
    };
    let dialog = adw::AlertDialog::new(Some(heading), Some(&detail));
    dialog.add_response("ok", "OK");
    if retry_guardwire {
        dialog.add_response("edit", "Edit SOCKS URI");
        dialog.set_response_appearance("edit", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("edit"));
    } else {
        dialog.add_response("privacy", "Privacy Settings");
        dialog.set_default_response(Some("ok"));
    }
    dialog.set_close_response("ok");

    let weak = shell.downgrade();
    let sid = space_id.to_string();
    dialog.connect_response(None, move |_, response| {
        let Some(s) = weak.upgrade() else { return };
        match response {
            "edit" => popup_guardwire(&s, &sid),
            "privacy" => {
                crate::features::asx_settings_chrome::open(&s, Some("privacy"));
            }
            _ => {}
        }
    });
    dialog.present(Some(shell.window()));
}

fn ensure_backend(shell: &Shell) -> Result<(), String> {
    match provider(shell) {
        Provider::Warp => ensure_warp_proxy(),
        Provider::Proton => ensure_proton(),
        Provider::GuardWire => ensure_guardwire(shell),
    }
}

fn ensure_own_profile(shell: &Shell, space_id: &str) {
    let needs = shell
        .browser()
        .space(space_id)
        .is_some_and(|s| s.profile.is_none());
    if !needs {
        return;
    }
    let name = shell
        .browser()
        .space(space_id)
        .map(|s| {
            let n = s.name.trim();
            if n.is_empty() {
                format!("vpn-{space_id}")
            } else {
                n.to_string()
            }
        })
        .unwrap_or_else(|| format!("vpn-{space_id}"));
    shell.set_space_profile(space_id, Some(&name));
}

fn refresh_all(shell: &Shell) {
    let spaces: Vec<(String, bool)> = shell
        .browser()
        .spaces()
        .map(|s| (s.id.clone(), s.vpn_enabled))
        .collect();
    let any_on = spaces.iter().any(|(_, on)| *on);
    if any_on {
        if let Err(e) = ensure_backend(shell) {
            tracing::warn!("VPN ensure on startup: {e}");
        }
    }
    for (id, on) in spaces {
        apply_space_routing(shell, &id, on);
    }
    refresh_badge(shell);
}

fn apply_space_routing(shell: &Shell, space_id: &str, on: bool) {
    let tab_ids: Vec<TabId> = shell
        .browser()
        .all_tabs()
        .filter(|t| t.space == space_id)
        .map(|t| t.id.clone())
        .collect();
    for tid in tab_ids {
        if let Some(page) = shell.page(&tid) {
            apply_page_routing(shell, &page, on);
        }
    }
}

fn apply_page_routing(shell: &Shell, page: &WebKitPage, on: bool) {
    let widget = page.widget();
    let Ok(view) = widget.downcast::<webkit6::WebView>() else {
        return;
    };
    let Some(session) = view.network_session() else {
        return;
    };
    // WARP + GuardWire use an explicit SOCKS hop. Proton is whole-device (Default).
    let p = provider(shell);
    if on && p.uses_socks() {
        let uri = match p {
            Provider::Warp => PROXY_URI.to_string(),
            Provider::GuardWire => custom_proxy_uri(shell),
            Provider::Proton => PROXY_URI.to_string(),
        };
        let settings = NetworkProxySettings::new(Some(uri.as_str()), &[]);
        session.set_proxy_settings(NetworkProxyMode::Custom, Some(&settings));
    } else {
        session.set_proxy_settings(NetworkProxyMode::Default, None::<&NetworkProxySettings>);
    }
}

fn ensure_warp_proxy() -> Result<(), String> {
    if !warp_cli_present() {
        return Err(
            "cloudflare-warp not installed — install WARP or switch provider to Proton VPN".into(),
        );
    }
    run_warp(&["mode", "proxy"])?;
    run_warp(&["proxy", "port", &PROXY_PORT.to_string()])?;
    if !warp_connected() {
        let _ = run_warp(&["registration", "new"]);
        run_warp(&["connect"])?;
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    if !warp_connected() {
        return Err("warp-cli connect did not reach Connected".into());
    }
    Ok(())
}

fn ensure_proton() -> Result<(), String> {
    // Prefer not to fight WARP's tunnel while Proton owns the device.
    disconnect_warp();
    if proton_app_present() {
        let _ = Proc::new("protonvpn-app")
            .arg("--start-minimized")
            .spawn();
    } else {
        return Err(
            "Proton VPN app not found — install proton-vpn-gtk-app or switch to Cloudflare WARP"
                .into(),
        );
    }
    Ok(())
}

fn ensure_guardwire(shell: &Shell) -> Result<(), String> {
    disconnect_warp();
    let uri = custom_proxy_uri(shell);
    let lower = uri.to_ascii_lowercase();
    if !(lower.starts_with("socks5://") || lower.starts_with("socks://")) {
        return Err(
            "GuardWire needs socks5://host:port — set it in Settings → Privacy".into(),
        );
    }
    let Some((host, port)) = parse_socks_host_port(&uri) else {
        return Err(format!(
            "GuardWire proxy URI looks wrong ({uri}) — use socks5://127.0.0.1:1080"
        ));
    };
    if !socks_port_open(&host, port) {
        return Err(format!(
            "GuardWire SOCKS not listening on {host}:{port} — start your WireGuard/SOCKS forwarder, or change Settings → Privacy"
        ));
    }
    Ok(())
}

fn parse_socks_host_port(uri: &str) -> Option<(String, u16)> {
    let rest = uri
        .split_once("://")
        .map(|(_, r)| r)
        .unwrap_or(uri)
        .split('/')
        .next()
        .unwrap_or("");
    let authority = rest.rsplit('@').next().unwrap_or(rest);
    if let Some(host) = authority.strip_prefix('[') {
        let (host, port) = host.split_once("]:")?;
        return Some((host.to_string(), port.parse().ok()?));
    }
    let (host, port) = authority.rsplit_once(':')?;
    Some((host.to_string(), port.parse().ok()?))
}

fn socks_port_open(host: &str, port: u16) -> bool {
    use std::net::{TcpStream, ToSocketAddrs};
    use std::time::Duration;
    let Ok(mut addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    let Some(addr) = addrs.next() else {
        return false;
    };
    TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok()
}

fn disconnect_warp() {
    let _ = Proc::new("warp-cli")
        .args(["--accept-tos", "disconnect"])
        .output();
}

pub fn disconnect() {
    disconnect_warp();
}

fn warp_connected() -> bool {
    let Ok(out) = Proc::new("warp-cli")
        .args(["--accept-tos", "status"])
        .output()
    else {
        return false;
    };
    let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
    text.contains("connected") && !text.contains("disconnected")
}

fn proton_likely_connected() -> bool {
    let Ok(out) = Proc::new("nmcli")
        .args(["-t", "-f", "TYPE,NAME", "connection", "show", "--active"])
        .output()
    else {
        return false;
    };
    let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
    text.lines().any(|l| {
        let vpnish = l.starts_with("vpn:") || l.starts_with("wireguard:");
        vpnish && (l.contains("proton") || l.contains("pvpn") || vpnish)
    })
}

fn warp_cli_present() -> bool {
    Proc::new("warp-cli")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn proton_app_present() -> bool {
    Proc::new("protonvpn-app")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
        || std::path::Path::new("/usr/bin/protonvpn-app").exists()
}

fn run_warp(args: &[&str]) -> Result<(), String> {
    let mut cmd = Proc::new("warp-cli");
    cmd.arg("--accept-tos");
    cmd.args(args);
    let out = cmd
        .output()
        .map_err(|e| format!("warp-cli {}: {e}", args.join(" ")))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let out_s = String::from_utf8_lossy(&out.stdout);
    let msg = if err.trim().is_empty() {
        out_s.trim().to_string()
    } else {
        err.trim().to_string()
    };
    if msg.to_lowercase().contains("already") {
        return Ok(());
    }
    Err(format!("warp-cli {}: {msg}", args.join(" ")))
}

fn refresh_badge(shell: &Shell) {
    crate::features::asx_connectivity::refresh_vpn_badge(shell);
}

/// Active container VPN badge: on when enabled and backend looks live.
pub fn active_vpn(shell: &Shell) -> bool {
    let id = shell.browser().current_space_id().to_string();
    if !shell
        .browser()
        .space(&id)
        .is_some_and(|s| s.vpn_enabled)
    {
        return false;
    }
    match provider(shell) {
        Provider::Warp => warp_connected(),
        // Proton is whole-device; badge follows the container flag while the
        // user finishes connecting in the Proton app.
        Provider::Proton => {
            let _ = proton_likely_connected();
            true
        }
        Provider::GuardWire => {
            let uri = custom_proxy_uri(shell);
            parse_socks_host_port(&uri)
                .map(|(h, p)| socks_port_open(&h, p))
                .unwrap_or(false)
        }
    }
}
