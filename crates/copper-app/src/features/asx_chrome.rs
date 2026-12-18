//! Internal `asx://` chrome pages — type in the address bar:
//! `asx://overview` (Home), `asx://settings` (+ `/fixes`), `asx://games`,
//! `asx://about` (+ `/changelog|/help|/features|/version|/welcome|/privacy|/terms`),
//! `asx://stats` (includes Hardware). Aliases: `asx://fixes` → settings/fixes,
//! `asx://vps` → settings/vps, `asx://hardware` → stats, bare hosts for About
//! subsections still resolve.
//!
//! Also accepts bare `asx:fixes` (normalized to `asx://fixes`).
//! Nav Home / Alt+Home opens `asx://overview`.

use crate::features::asx_safety;
use crate::features::asx_session_stats::{self, ContainerStats};
use crate::features::settings::privacy;
use crate::platform::Gtk;
use crate::shell::GtkShell;
use crate::shell::Shell;
use copper_shell_core::shell::OpenTab;
use copper_core::settings::keys;
use copper_core::TabId;
use copper_engine::{Engine, PageView, SchemeBody, SchemeRequest, World};
use copper_engine_webkitgtk::WebKitPage;
use glib::prelude::*;
use gtk4::prelude::WidgetExt;
use serde_json::Value as JsonValue;
use std::cell::Cell;
use std::path::PathBuf;

pub const HANDLER: &str = "asxChrome";

thread_local! {
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
}

pub fn register(shell: &Shell) {
    install_scheme(shell);
}

pub fn dress(_shell: &Shell, _id: &TabId, page: &WebKitPage) {
    page.add_message_handler(HANDLER, &World::Page);
}

pub fn on_message(shell: &Shell, body: &JsonValue) {
    let op = body.get("op").and_then(|v| v.as_str()).unwrap_or("");
    match op {
        "clearCookies" => privacy::ask_clear_sites(shell),
        "clearCache" => privacy::ask_clear_cache(shell),
        "clearHistory" => privacy::ask_clear_history(shell),
        "setFlag" => {
            let Some(key) = body.get("key").and_then(|v| v.as_str()) else {
                return;
            };
            let on = body.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
            if asx_safety::features::ALL.iter().any(|(k, _, _, _)| *k == key) {
                asx_safety::set_feature(shell, key, on);
                if key == keys::FEATURE_LARGE_TOUCH_TARGETS {
                    crate::features::asx_a11y::apply_large_touch_targets(shell);
                }
                if key == keys::FEATURE_A11Y_HEADER_STRIP {
                    crate::features::asx_a11y::refresh_strip_chrome(shell);
                }
                shell.toast(if on {
                    "Flag on"
                } else {
                    "Flag off"
                });
            }
        }
        "markWelcomed" => {
            shell.update_settings(|st| {
                st.set(keys::WELCOMED, true);
            });
            shell.toast("Welcome noted");
        }
        "openFixes" => {
            shell.open("asx://settings/fixes", OpenTab::default());
        }
        "openFlags" | "openFeatures" => {
            shell.open("asx://about/features", OpenTab::default());
        }
        "constructSearch" => {
            let q = body.get("q").and_then(|v| v.as_str()).unwrap_or("");
            crate::features::asx_construct::open_search(&shell, q);
        }
        "installGame" => {
            let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
            crate::features::asx_resources::install_game_async(shell, id);
        }
        "removeGame" | "uninstallGame" => {
            let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
            crate::features::asx_resources::remove_game_async(shell, id);
        }
        "installAllGames" => {
            crate::features::asx_resources::install_all_games_async(shell);
        }
        "manageResources" => {
            let action = body.get("action").and_then(|v| v.as_str()).unwrap_or("");
            let ids: Vec<String> = body.get("ids").and_then(|v| v.as_array())
                .into_iter().flatten().filter_map(|id| id.as_str().map(str::to_string)).collect();
            crate::features::asx_resources::manage_resources_async(shell, action, ids);
        }
        "refreshResourcesIndex" => {
            let weak = shell.downgrade();
            glib::spawn_future_local(async move {
                let result = gio::spawn_blocking(|| {
                    crate::features::asx_resources::refresh_catalog_blocking()
                })
                .await;
                let Some(s) = weak.upgrade() else {
                    return;
                };
                match result {
                    Ok(Ok(_)) => {
                        s.toast("Resources catalog updated");
                        if let Some(id) = s.active_id() {
                            s.reload(&id);
                        }
                    }
                    Ok(Err(e)) => s.toast(&format!("Index fetch failed: {e}")),
                    Err(_) => s.toast("Index fetch failed"),
                }
            });
        }
        "installGamesPack" => {
            shell.toast("Install games individually — use Install on each card below");
        }
        "openSettingsPage" => {
            let page = body.get("page").and_then(|v| v.as_str());
            crate::features::asx_settings_chrome::open(&shell, page);
        }
        "reloadFlags" => {
            if let Some(id) = shell.active_id() {
                shell.reload(&id);
            }
        }
        "runWin" => {
            let Some(action) = body.get("action").and_then(|v| v.as_str()) else {
                return;
            };
            run_win_action(&shell, action);
        }
        "profileCreate" => {
            let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
            match copper_mcp::local_profiles::create_profile(name) {
                Ok(meta) => {
                    shell.toast(&format!("Created local account “{}”", meta.name));
                    shell.open("asx://settings/accounts", OpenTab::default());
                }
                Err(e) => shell.toast(&format!("Account create failed: {e}")),
            }
        }
        "profileSwitch" => {
            let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
            match copper_mcp::local_profiles::switch_profile(id) {
                Ok(id) => {
                    shell.toast(&format!(
                        "Active local account: {id} — restart for full isolation"
                    ));
                    shell.open("asx://settings/accounts", OpenTab::default());
                }
                Err(e) => shell.toast(&format!("Switch failed: {e}")),
            }
        }
        // Legacy name — Construct Settings, not GTK dialog.
        "openSettingsDialog" => {
            let page = body.get("page").and_then(|v| v.as_str());
            crate::features::asx_settings_chrome::open(&shell, page);
        }
        other => {
            let _ = crate::features::asx_settings_chrome::on_message(&shell, other, body);
        }
    }
}

/// Activate a `win.*` action from an `asx://` chrome page (`win.zoom-in`,
/// `win.look::dark`, …). Same surface as the hamburger menu.
fn run_win_action(shell: &Shell, detailed: &str) {
    let name = detailed.strip_prefix("win.").unwrap_or(detailed);
    let (action, target) = match name.split_once("::") {
        Some((a, t)) => (a, Some(t)),
        None => (name, None),
    };
    let win = shell.window();
    let detailed_name = format!("win.{action}");
    let result = match target {
        Some(t) => win.activate_action(&detailed_name, Some(&t.to_variant())),
        None => win.activate_action(&detailed_name, None),
    };
    if result.is_err() {
        tracing::warn!(action = %detailed, "asx://settings could not run win action");
    }
}

fn install_scheme(shell: &Shell) {
    if REGISTERED.with(|r| r.replace(true)) {
        return;
    }
    match shell
        .engine()
        .register_scheme("asx", Box::new(on_request))
    {
        Ok(()) => tracing::info!("asx:// scheme registered"),
        Err(e) => tracing::error!(error = %e, "asx:// pages are off"),
    }
}

fn on_request(request: &SchemeRequest) -> Result<SchemeBody, String> {
    let uri = &request.uri;
    let parsed = url::Url::parse(uri).ok();
    let host = parsed
        .as_ref()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default();
    let path = parsed
        .as_ref()
        .map(|u| u.path().trim_matches('/').to_ascii_lowercase())
        .unwrap_or_default();
    let shell = copper_shell_core::shell::current::<Gtk>().ok_or("no window")?;
    let html = match host.as_str() {
        // Home aliases — one Construct hub (menus → chrome pages over time).
        "overview" | "home" | "dashboard" | "" => page_overview(&shell),
        // Fixes lives under Settings Construct (alias kept).
        "fixes" => crate::features::asx_settings_chrome::page(&shell, "fixes"),
        // VPS / VPN — one Settings page (alias asx://vps → settings/vps).
        "vps" | "vpn" => crate::features::asx_settings_chrome::page(&shell, "vps"),
        // About family (+ bare aliases for old bookmarks).
        "about" => page_about_family(&shell, &path),
        // asx://flags → feature catalog; asx://flags/experimental → Stay Awake etc.
        "flags" => page_flags(&shell, &path),
        "features" => page_about_family(&shell, "features"),
        "help" => page_about_family(&shell, "help"),
        "welcome" => page_about_family(&shell, "welcome"),
        "changelog" => page_about_family(&shell, "changelog"),
        "version" => page_about_family(&shell, "version"),
        // chrome://settings / brave://settings style — hub + /page path.
        "settings" => crate::features::asx_settings_chrome::page(&shell, &path),
        "games" => page_games(&path),
        // Hardware folded into Stats (alias kept).
        "stats" | "hardware" => page_stats(&shell),
        other => {
            return Err(format!(
                "nothing at asx://{other} — try overview (home/dashboard), settings[/page], settings/fixes, settings/vps (alias vps), games, about[/subsection], stats, features, flags[/experimental], changelog, help, welcome, version"
            ));
        }
    };
    Ok(SchemeBody {
        data: html.into_bytes(),
        mime: "text/html; charset=utf-8".into(),
    })
}

fn shell_js() -> &'static str {
    r#"
<script>
function asx(op, extra) {
  var msg = Object.assign({op: op}, extra || {});
  try { window.webkit.messageHandlers.asxChrome.postMessage(msg); }
  catch (e) { console.warn('asxChrome', e); }
}
</script>
"#
}

fn chrome_css() -> &'static str {
    r#"
<style>
:root {
  --bg: #12141a;
  --fg: #e8e6e1;
  --muted: #9a968c;
  --card: #1c1f28;
  --line: #2a2e3a;
  --accent: #c4a35a;
  --ok: #6aa84f;
  --warn: #d4a017;
}
@media (prefers-color-scheme: light) {
  :root {
    --bg: #f4f1ea;
    --fg: #1a1a1a;
    --muted: #5c584f;
    --card: #ffffff;
    --line: #d9d4c8;
    --accent: #8a6d2b;
  }
}
* { box-sizing: border-box; }
html, body {
  margin: 0; padding: 0;
  background: var(--bg); color: var(--fg);
  font: 15px/1.5 "IBM Plex Sans", "Segoe UI", system-ui, sans-serif;
}
main { max-width: 720px; margin: 0 auto; padding: 2.5rem 1.25rem 4rem; }
h1 { font-size: 1.75rem; font-weight: 600; letter-spacing: -0.02em; margin: 0 0 0.35rem; }
h2 { font-size: 1.05rem; margin: 2rem 0 0.75rem; color: var(--accent); font-weight: 600; }
.lead { color: var(--muted); margin: 0 0 1.5rem; }
nav.links { display: flex; flex-wrap: wrap; gap: 0.5rem; margin: 0 0 1.75rem; }
nav.links a {
  color: var(--fg); text-decoration: none;
  border: 1px solid var(--line); border-radius: 6px;
  padding: 0.35rem 0.7rem; font-size: 0.85rem; background: var(--card);
}
nav.links a:hover { border-color: var(--accent); }
.card {
  background: var(--card); border: 1px solid var(--line);
  border-radius: 10px; padding: 1rem 1.1rem; margin: 0 0 0.75rem;
}
.card h3 { margin: 0 0 0.35rem; font-size: 1rem; }
.card p { margin: 0; color: var(--muted); font-size: 0.92rem; }
.card .actions { margin-top: 0.75rem; display: flex; flex-wrap: wrap; gap: 0.5rem; }
button, .btn {
  appearance: none; border: 1px solid var(--line); background: var(--bg);
  color: var(--fg); border-radius: 6px; padding: 0.4rem 0.85rem;
  font: inherit; cursor: pointer;
}
button.primary { background: var(--accent); color: #12141a; border-color: var(--accent); font-weight: 600; }
button:hover { filter: brightness(1.08); }
.row {
  display: flex; align-items: center; justify-content: space-between;
  gap: 1rem; padding: 0.65rem 0; border-bottom: 1px solid var(--line);
}
.row:last-child { border-bottom: 0; }
.row .meta { flex: 1; min-width: 0; }
.row .meta strong { display: block; font-size: 0.92rem; }
.row .meta span { color: var(--muted); font-size: 0.8rem; }
.toggle {
  width: 2.6rem; height: 1.45rem; border-radius: 999px;
  background: var(--line); border: 0; position: relative; flex-shrink: 0;
}
.toggle.on { background: var(--ok); }
.toggle::after {
  content: ""; position: absolute; top: 2px; left: 2px;
  width: 1.1rem; height: 1.1rem; border-radius: 50%; background: #fff;
  transition: transform 0.15s ease;
}
.toggle.on::after { transform: translateX(1.15rem); }
kbd {
  font: 0.8rem ui-monospace, monospace; background: var(--card);
  border: 1px solid var(--line); border-radius: 4px; padding: 0.1rem 0.35rem;
}
code { font-family: ui-monospace, monospace; font-size: 0.88em; }
ul.plain { padding-left: 1.1rem; color: var(--muted); }
ul.plain li { margin: 0.35rem 0; }
.mono { font-family: ui-monospace, monospace; font-size: 0.85rem; color: var(--muted); }
.stat-grid {
  display: grid; grid-template-columns: repeat(auto-fill, minmax(9.5rem, 1fr));
  gap: 0.65rem; margin: 0 0 1.25rem;
}
.stat {
  background: var(--card); border: 1px solid var(--line);
  border-radius: 10px; padding: 0.85rem 0.95rem;
}
.stat .n { font-size: 1.35rem; font-weight: 600; letter-spacing: -0.02em; display: block; }
.stat .l { color: var(--muted); font-size: 0.78rem; display: block; margin-top: 0.15rem; }
table.stats {
  width: 100%; border-collapse: collapse; font-size: 0.9rem;
}
table.stats th, table.stats td {
  text-align: left; padding: 0.45rem 0.35rem; border-bottom: 1px solid var(--line);
  vertical-align: top;
}
table.stats th { color: var(--muted); font-weight: 500; font-size: 0.78rem; }
table.stats td.num { font-variant-numeric: tabular-nums; font-family: ui-monospace, monospace; }
.bar-row { display: flex; align-items: center; gap: 0.75rem; margin: 0.35rem 0; }
.bar-row .dom { flex: 0 0 11rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 0.88rem; }
.bar-row .track { flex: 1; height: 0.55rem; background: var(--line); border-radius: 999px; overflow: hidden; }
.bar-row .fill { height: 100%; background: var(--accent); border-radius: 999px; }
.bar-row .n { flex: 0 0 3rem; text-align: right; font-variant-numeric: tabular-nums; font-family: ui-monospace, monospace; font-size: 0.85rem; color: var(--muted); }
h2.sec { font-size: 0.95rem; letter-spacing: 0.02em; margin: 1.35rem 0 0.55rem; color: var(--muted); font-weight: 600; text-transform: uppercase; }
article.post {
  background: var(--card); border: 1px solid var(--line);
  border-radius: 10px; padding: 1.1rem 1.2rem; margin: 0 0 1rem;
}
article.post header { margin: 0 0 0.55rem; }
article.post h2 { margin: 0 0 0.25rem; font-size: 1.15rem; color: var(--fg); }
article.post time { color: var(--muted); font-size: 0.8rem; font-family: ui-monospace, monospace; }
article.post .body { color: var(--muted); font-size: 0.95rem; }
article.post .body p { margin: 0.45rem 0 0; }
.jump {
  display: flex; flex-wrap: wrap; gap: 0.4rem; margin: 0.35rem 0 1rem;
}
.jump a {
  color: var(--fg); text-decoration: none;
  border: 1px solid var(--line); border-radius: 6px;
  padding: 0.3rem 0.65rem; font-size: 0.82rem; background: var(--card);
}
.jump a:hover { border-color: var(--accent); }
.about-sub {
  display: flex; flex-wrap: wrap; gap: 0.4rem; margin: 0 0 1rem;
}
.about-sub a {
  color: var(--fg); text-decoration: none;
  border: 1px solid var(--line); border-radius: 6px;
  padding: 0.3rem 0.65rem; font-size: 0.82rem; background: var(--card);
}
.about-sub a:hover { border-color: var(--accent); }
.about-sub a[aria-current="page"] { border-color: var(--accent); }
.search-live {
  width: 100%; max-width: 28rem; margin: 0 0 0.85rem;
  padding: 0.55rem 0.75rem; border-radius: 8px;
  border: 1px solid var(--line); background: var(--card); color: var(--fg);
  font: inherit;
}
.card[hidden] { display: none !important; }
</style>
"#
}

fn nav_html(active: &str) -> String {
    // Top chrome only — About / Games / Overview / Settings / Stats (ABC).
    // Fixes → Settings; Hardware → Stats; Welcome/Changelog/Help/Features/Version → About.
    let mut items = vec![
        ("about", "About"),
        ("games", "Games"),
        ("overview", "Overview"),
        ("settings", "Settings"),
        ("stats", "Stats"),
    ];
    items.sort_by(|a, b| a.1.cmp(b.1));
    let active_norm = match active {
        "home" | "dashboard" | "" => "overview",
        "hardware" => "stats",
        "fixes" => "settings",
        "flags" | "features" | "changelog" | "help" | "welcome" | "version" | "alison" => {
            "about"
        }
        other => other,
    };
    let links: String = items
        .iter()
        .map(|(h, label)| {
            let style = if *h == active_norm {
                " style=\"border-color:var(--accent)\""
            } else {
                ""
            };
            format!("<a href=\"asx://{h}\"{style}>{label}</a>")
        })
        .collect();
    format!("<nav class=\"links\">{links}</nav>")
}

/// About subsection strip: Alison Scorpion | Changelog | Help | Features | Version | Welcome | Privacy | Terms
fn about_subnav(active: &str) -> String {
    let items = [
        ("", "Alison Scorpion"),
        ("changelog", "Changelog"),
        ("help", "Help"),
        ("features", "Features"),
        ("version", "Version"),
        ("welcome", "Welcome"),
        ("privacy", "Privacy"),
        ("terms", "Terms"),
    ];
    let active_norm = match active {
        "alison" | "alison-scorpion" | "about" => "",
        "flags" => "features",
        "privacy-policy" => "privacy",
        "terms-of-use" | "tos" => "terms",
        other => other,
    };
    let links: String = items
        .iter()
        .map(|(path, label)| {
            let href = if path.is_empty() {
                "asx://about".to_string()
            } else {
                format!("asx://about/{path}")
            };
            let cur = if *path == active_norm {
                " aria-current=\"page\""
            } else {
                ""
            };
            format!("<a href=\"{href}\"{cur}>{label}</a>")
        })
        .collect();
    format!("<nav class=\"about-sub\" aria-label=\"About\">{links}</nav>")
}

pub(crate) fn page_shell_public(title: &str, host: &str, body: &str) -> String {
    page_shell(title, host, body)
}

/// Feature toggles body only (Settings Construct embeds this).
pub(crate) fn page_features_body_public(shell: &Shell) -> String {
    page_features_body(shell)
}

/// Fixes body only (Settings Construct embeds this).
pub(crate) fn page_fixes_body_public(shell: &Shell) -> String {
    page_fixes_body(shell)
}

pub(crate) fn html_escape_lite_public(s: &str) -> String {
    html_escape_lite(s)
}

pub(crate) fn html_escape_attr_public(s: &str) -> String {
    html_escape_attr(s)
}

fn page_shell(title: &str, host: &str, body: &str) -> String {
    page_shell_ex(title, host, "", body)
}

fn page_shell_about(title: &str, about_active: &str, body: &str) -> String {
    page_shell_ex(title, "about", &about_subnav(about_active), body)
}

fn page_shell_ex(title: &str, host: &str, subnav: &str, body: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>{title} — ASX Satellite</title>
{css}
</head>
<body>
<main>
{nav}
{subnav}
{body}
</main>
{js}
</body>
</html>"#,
        title = title,
        css = chrome_css(),
        nav = nav_html(host),
        subnav = subnav,
        body = body,
        js = shell_js(),
    )
}

fn page_fixes_body(shell: &Shell) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let _ = shell;
    format!(
        r#"
<h1>Fixes</h1>
<p class="lead">Common Satellite problems and what to do. Face <code>{ver}</code>. Settings submenu — actions below open the same confirms as Settings → Privacy.</p>

<div class="card">
  <h3>Site keeps signing me out / Google login loops (TextNow)</h3>
  <p><strong>Verdict (2026-12-16):</strong> residual <em>WebKitGTK + Google GIS</em> limitation — not a fresh face regression, and not fixed 100% by cookie policy alone. TextNow uses a Google GIS <em>popup</em> (`display=popup`, <code>gis_transform</code>). ChatGPT/Perplexity use redirect OAuth — same button, different hop.</p>
  <p>Face ≥0.8.55 already applies the face-side mitigations: CookieAccept <code>Always</code> + ITP off on <em>persistent</em> profiles, SSO <code>WebsiteDataAccess</code> auto-allow, <code>accounts.google.com</code> / TextNow memory-exempt. Local Accounts (0.8.86+) do <em>not</em> re-root WebKit cookies (<code>~/.local/share/copper/</code> stays machine-shared).</p>
  <p><strong>Do now:</strong> use TextNow <em>email/password</em> in a normal (non-Private, non-Incognito) tab. Avoid Private tabs for Google SSO (ephemeral jar keeps ITP). If stuck mid-loop, clear TextNow/Google site data from the buttons below, then retry email login — or retry Google once on a fresh persistent tab. Do not expect Chromium-class GIS reliability in WebKitGTK.</p>
  <div class="actions">
    <button type="button" onclick="asx('clearCookies')">Clear cookies &amp; sign-ins…</button>
    <button type="button" onclick="asx('clearCache')">Clear cache…</button>
  </div>
</div>

<div class="card">
  <h3>Tabs keep refreshing by themselves</h3>
  <p>Cause: memory monitor soft-reloaded tabs when <em>VmRSS + GPU GTT</em> crossed 676&nbsp;MiB. On Intel iGPU, shared GTT inflated the reading (1–2&nbsp;GiB false positives) → forced refresh every ~3&nbsp;min. Face ≥0.8.59: soft limit is <strong>VmRSS-only</strong> and <strong>toast-only</strong> (no auto-reload). Dead web-process PIDs are untracked so they stop spamming. Restart Satellite after upgrading.</p>
</div>

<div class="card">
  <h3>“This page stopped / Its process was ended”</h3>
  <p><code>TerminatedByApi</code> overlay. Media + ChatGPT/TextNow/Google accounts auto toast+reload on ≥0.8.54/0.8.55. Hard limit is still 8&nbsp;GiB SIGKILL for non-exempt tabs.</p>
</div>

<div class="card">
  <h3>Page looks broken / stale CSS / old session</h3>
  <p>Clear cache first. If a site is stuck mid-login, clear cookies for a clean jar (signs you out of every site).</p>
  <div class="actions">
    <button type="button" class="primary" onclick="asx('clearCache')">Clear cache…</button>
    <button type="button" onclick="asx('clearCookies')">Clear cookies…</button>
    <button type="button" onclick="asx('clearHistory')">Clear history…</button>
  </div>
</div>

<div class="card">
  <h3>Define / Search Pack crash (“no reactor running”)</h3>
  <p>Fixed in 0.8.52 (Issue #2) — Search Pack fetches on a worker thread via <code>reqwest::blocking</code>, not async Tokio on the GLib main context. A 0.8.45 crash JSON with that panic is obsolete; face ≥0.8.52 (current ≥0.8.65) is required. Check <code>~/.local/bin/asx-satellite --version</code>.</p>
</div>

<div class="card">
  <h3>Audio / YouTube killed or grey media icons</h3>
  <p>YouTube watch/shorts and playing-audio tabs are exempt from soft reload / SIGKILL. Header strip Audio / Stop: click play/pause; long-press opens the audio modal. Foot Aa/Audio left of the scorpion were removed in 0.8.76.</p>
</div>

<h2>Quick links</h2>
<ul class="plain">
  <li><a href="asx://about/features"><code>asx://about/features</code></a> — all feature toggles</li>
  <li><a href="asx://settings"><code>asx://settings</code></a> — Construct Settings hub</li>
  <li><a href="asx://stats"><code>asx://stats</code></a> — local session + hardware</li>
  <li><a href="asx://about/version"><code>asx://about/version</code></a> — face / WebKit / binary</li>
  <li><a href="asx://about"><code>asx://about</code></a> — Alison Scorpion</li>
  <li><a href="asx://about/help"><code>asx://about/help</code></a> — shortcuts</li>
  <li>Settings → Privacy for the same clear actions with full wording</li>
</ul>
"#
    )
}

fn page_features_body(shell: &Shell) -> String {
    let total = asx_safety::features::ALL.len();
    let mut on_count = 0usize;
    let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
    for (key, default, group, desc) in asx_safety::features::ALL {
        let on = asx_safety::feature_on(shell, key);
        if on {
            on_count += 1;
        }
        let default_note = if on == *default {
            "default"
        } else if *default {
            "overridden off"
        } else {
            "overridden on"
        };
        let row = format!(
            r#"<div class="row">
  <div class="meta"><strong>{name}</strong><span>{desc}<br/><code>{key}</code> · {default_note}</span></div>
  <button type="button" class="toggle {onclass}" data-key="{key}" data-on="{on}"
    onclick="var b=this; var next=b.dataset.on!=='true'; asx('setFlag',{{key:b.dataset.key,on:next}}); b.dataset.on=next?'true':'false'; b.classList.toggle('on',next);"
    aria-pressed="{on}" title="Toggle"></button>
</div>"#,
            name = key
                .strip_prefix("features.")
                .unwrap_or(key)
                .replace('_', " "),
            desc = html_escape_lite(desc),
            key = key,
            default_note = default_note,
            on = if on { "true" } else { "false" },
            onclass = if on { "on" } else { "" },
        );
        if let Some((_, rows)) = groups.iter_mut().find(|(g, _)| *g == *group) {
            rows.push(row);
        } else {
            groups.push((group, vec![row]));
        }
    }
    let group_count = groups.len();
    let sections: String = groups
        .into_iter()
        .map(|(g, rows)| {
            let n = rows.len();
            format!(
                "<h2>{g} <span class=\"mono\">({n})</span></h2><div class=\"card\">{body}</div>",
                g = g,
                n = n,
                body = rows.join("\n"),
            )
        })
        .collect();
    let resources = resources_features_body();
    format!(
        r#"
<h1>Features</h1>
<p class="lead">Every product feature toggle (same catalog as Settings → Features). <strong>{on_count}</strong> on / <strong>{off}</strong> off · <strong>{total}</strong> total across {group_count} groups. Alias: <code>asx://flags</code> · About › Features.</p>
<p class="mono">Experimental: <a href="asx://flags/experimental"><code>asx://flags/experimental</code></a> (Stay Awake).</p>
<div class="stat-grid">
  <div class="stat"><span class="n">{total}</span><span class="l">Features</span></div>
  <div class="stat"><span class="n">{on_count}</span><span class="l">On</span></div>
  <div class="stat"><span class="n">{off}</span><span class="l">Off</span></div>
  <div class="stat"><span class="n">{group_count}</span><span class="l">Groups</span></div>
</div>
{resources}
{sections}
<p class="mono">Tip: after toggling tab chrome, open a new tab or reload. Changes apply immediately.</p>
"#,
        off = total.saturating_sub(on_count),
    )
}

fn resources_features_body() -> String {
    let Some(catalog) = crate::features::asx_resources::cached_catalog() else {
        return r#"<h2>Optional downloads</h2><div class="card"><p>Catalog unavailable. Connect to the internet and refresh the resource catalog on <a href="asx://games">Games</a>.</p></div>"#.into();
    };
    let mut entries: Vec<(String, String, String, u64, bool)> = Vec::new();
    for (id, meta) in &catalog.satellite.games {
        entries.push(("game".into(), id.clone(), if meta.name.is_empty() { id.clone() } else { meta.name.clone() }, meta.bytes, crate::features::asx_resources::game_installed(id)));
    }
    for (id, meta) in &catalog.satellite.lang {
        if id == "en" { continue; }
        let name = crate::i18n::STARTER_LANGS.iter().find(|(code, _)| *code == id).map(|(_, name)| *name).unwrap_or(id);
        entries.push(("lang".into(), id.clone(), name.to_string(), meta.bytes, crate::i18n::pack_cached(id)));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.to_lowercase().cmp(&b.2.to_lowercase())));
    let mut rows = String::new();
    for (kind, id, name, bytes, installed) in entries {
        let label = if bytes == 0 { "Size not listed".to_string() } else { crate::features::asx_resources::format_pack_size(bytes) };
        let action = if installed { "remove" } else { "install" };
        let action_label = if installed { "Remove" } else { "Install" };
        rows.push_str(&format!(r#"<div class="row resource-row" data-kind="{kind}" data-id="{id}" data-bytes="{bytes}">
  <div class="meta"><strong>{name}</strong><span>{kind} · {size} · {status}</span></div>
  <button type="button" onclick="asxResourceRow(this,'{action}')">{action_label}</button>
  <input class="resource-select" type="checkbox" aria-label="Select {name}" onchange="asxResourceSelection()" />
</div>"#, kind=html_escape_attr(&kind), id=html_escape_attr(&id), bytes=bytes, name=html_escape_lite(&name), size=html_escape_lite(&label), status=if installed { "Installed" } else { "Available" }));
    }
    format!(r#"<h2>Optional downloads</h2><div class="card">
<p>Choose language packs and games from the cached ASX Resources catalog. PDF rendering is currently built into Satellite.</p>
<p class="actions"><button type="button" onclick="asxResourceAction('install','all')">Install All</button>
<button type="button" onclick="asxResourceAction('install','selected')">Install Selected</button>
<button type="button" onclick="asxResourceAction('remove','all')">Remove All</button>
<button type="button" onclick="asxResourceAction('remove','selected')">Remove Selected</button></p>
<p id="resource-total" class="mono">Total selected: 0 B</p>
<p id="resource-status" class="mono" role="status"></p>
{rows}</div>
<script>
function asxResourceRows(scope) {{
  return Array.from(document.querySelectorAll('.resource-row')).filter(r => scope === 'all' || r.querySelector('.resource-select').checked);
}}
function asxResourceSelection() {{
  const rows = asxResourceRows('selected');
  const bytes = rows.reduce((n,r) => n + Number(r.dataset.bytes || 0), 0);
  const unknown = rows.filter(r => Number(r.dataset.bytes || 0) === 0).length;
  const label = bytes >= 1048576 ? (bytes / 1048576).toFixed(1) + ' MB' : bytes >= 1024 ? (bytes / 1024).toFixed(1) + ' KB' : bytes + ' B';
  document.getElementById('resource-total').textContent = 'Total selected: ' + label + (unknown ? ' + ' + unknown + ' unlisted size(s)' : '');
}}
function asxResourceAction(action,scope) {{
  const ids = asxResourceRows(scope).map(r => r.dataset.kind + ':' + r.dataset.id);
  if (ids.length) {{
    document.getElementById('resource-status').textContent = 'Working on ' + ids.length + ' download(s)…';
    asx('manageResources',{{action:action,ids:ids}});
  }}
}}
function asxResourceRow(button,action) {{
  const r = button.closest('.resource-row');
  button.disabled = true;
  button.textContent = 'Working…';
  asx('manageResources',{{action:action,ids:[r.dataset.kind + ':' + r.dataset.id]}});
}}
</script>"#)
}

/// `asx://flags` catalog or `asx://flags/experimental`.
fn page_flags(shell: &Shell, path: &str) -> String {
    let sub = path.trim().trim_matches('/');
    match sub {
        "" | "features" => page_about_family(shell, "features"),
        "experimental" | "exp" => page_shell(
            "Experimental flags",
            "flags",
            &crate::features::asx_flags::page_experimental_body(shell),
        ),
        "experimental/rtl-tabs" | "experimental/rtl_tabs" => page_shell(
            "RTL tabs",
            "flags",
            &crate::features::asx_flags::page_rtl_tabs_body(shell),
        ),
        "experimental/force-page-rtl" | "experimental/force_page_rtl" => page_shell(
            "Force page RTL",
            "flags",
            &crate::features::asx_flags::page_force_page_rtl_body(shell),
        ),
        other => {
            let body = format!(
                r#"
<h1>Unknown flags page</h1>
<p class="lead">No subsection <code>{other}</code>. Try <a href="asx://flags">asx://flags</a> or <a href="asx://flags/experimental">asx://flags/experimental</a>.</p>
"#,
                other = html_escape_lite(other),
            );
            page_shell("Flags", "flags", &body)
        }
    }
}

/// Games Construct — index at `asx://games`; play at `asx://games/{id}`.
/// Face stays thin: game HTML lives on disk, not in the ELF.
fn page_games(path: &str) -> String {
    let id = path.trim().trim_matches('/');
    if !id.is_empty() {
        return page_game_play(id);
    }
    page_games_index()
}

fn games_roots() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let data = copper_mcp::local_profiles::profile_data_root(None);
    vec![
        data.join("addons").join("pkg").join("games"),
        PathBuf::from(dirs_data()).join("games"),
        home.join(".local/share/asx-satellite/games"),
        home.join(".local/share/copper/games"),
        // Dev / pack checkout next to the face repo.
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../games"),
    ]
}

pub(crate) fn resolve_game_id_public(raw: &str) -> String {
    resolve_game_id(raw)
}

fn resolve_game_id(raw: &str) -> String {
    match raw {
        "2048" => "g2048".into(),
        "t-rex" | "trex" | "dinosaur" => "dino".into(),
        "space-invaders" | "spaceinvaders" => "invaders".into(),
        "tic-tac-toe" | "ttt" => "tictactoe".into(),
        "breakout" | "brick" => "breakout".into(),
        "connect-four" | "connectfour" | "c4" => "connect4".into(),
        "lights-out" | "lights" => "lightsout".into(),
        other => other.to_string(),
    }
}

fn find_games_pack() -> Option<(PathBuf, JsonValue)> {
    for root in games_roots() {
        let manifest = root.join("manifest.json");
        let Ok(raw) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<JsonValue>(&raw) else {
            continue;
        };
        if v.get("games").and_then(|g| g.as_array()).is_some() {
            return Some((root, v));
        }
    }
    None
}

fn page_game_play(raw_id: &str) -> String {
    let want = resolve_game_id(raw_id);
    if let Some((html_path, _manifest)) =
        crate::features::asx_resources::installed_game_html(&want)
    {
        return match std::fs::read_to_string(&html_path) {
            Ok(html) => crate::features::asx_games::inject_state_into_html(&html, &want),
            Err(_) => page_shell(
                "Games",
                "games",
                &format!(
                    r#"
<p><a href="asx://games">← Games</a></p>
<h1>Unreadable</h1>
<p class="lead">Could not read <code>{path}</code>.</p>
"#,
                    path = html_escape_lite(&html_path.display().to_string()),
                ),
            ),
        };
    }
    let Some((root, v)) = find_games_pack() else {
        return page_shell(
            "Games",
            "games",
            &format!(
                r#"
<p><a href="asx://games">← Games</a></p>
<h1>Missing pack</h1>
<p class="lead">No games pack on disk for <code>{id}</code>.</p>
"#,
                id = html_escape_lite(&want),
            ),
        );
    };
    let arr = v.get("games").and_then(|g| g.as_array()).cloned().unwrap_or_default();
    let entry = arr.iter().find(|g| {
        g.get("id").and_then(|x| x.as_str()) == Some(want.as_str())
            || g.get("file")
                .and_then(|x| x.as_str())
                .is_some_and(|f| f.trim_end_matches(".html") == want)
    });
    let Some(g) = entry else {
        return page_shell(
            "Games",
            "games",
            &format!(
                r#"
<p><a href="asx://games">← Games</a></p>
<h1>Unknown game</h1>
<p class="lead">No game <code>{id}</code>. Try <a href="asx://games">asx://games</a>.</p>
"#,
                id = html_escape_lite(&want),
            ),
        );
    };
    let file = g
        .get("file")
        .and_then(|x| x.as_str())
        .unwrap_or("");
    let path = root.join(file);
    match std::fs::read_to_string(&path) {
        Ok(html) => crate::features::asx_games::inject_state_into_html(&html, &want),
        Err(_) => page_shell(
            "Games",
            "games",
            &format!(
                r#"
<p><a href="asx://games">← Games</a></p>
<h1>Unreadable</h1>
<p class="lead">Could not read <code>{path}</code>.</p>
"#,
                path = html_escape_lite(&path.display().to_string()),
            ),
        ),
    }
}

struct ResourcesGamesView {
    install_all_bar: String,
    jump: String,
    rows: String,
}

fn resources_games_catalog_html() -> Option<ResourcesGamesView> {
    let index = crate::features::asx_resources::cached_index()?;
    let mut entries: Vec<_> = index.satellite.games.iter().collect();
    if entries.is_empty() {
        return None;
    }
    entries.sort_by(|a, b| a.1.name.to_ascii_lowercase().cmp(&b.1.name.to_ascii_lowercase()));
    let total_bytes = crate::features::asx_resources::catalog_games_total_bytes(&index);
    let total_label = crate::features::asx_resources::format_pack_size(total_bytes);
    let install_all_bar = format!(
        r#"<div class="card" style="margin-bottom:0.75rem">
  <p class="actions" style="margin:0">
    <button type="button" class="primary" onclick="asx('installAllGames',{{}})">Install All Games</button>
    <span class="mono" style="margin-left:0.5rem">Total size: {total}</span>
  </p>
  <p class="lead" style="margin:0.5rem 0 0;font-size:0.9rem">Nothing pre-installed — pick Install or install the full catalog. Sizes are <code>.asx</code> download weights from ASX Resources.</p>
</div>"#,
        total = html_escape_lite(&total_label),
    );
    let mut games_html = String::new();
    let mut jump = String::new();
    for (id, meta) in entries {
        let name = if meta.name.is_empty() {
            id.as_str()
        } else {
            meta.name.as_str()
        };
        let desc = if meta.description.is_empty() {
            "Offline waiting-room game."
        } else {
            meta.description.as_str()
        };
        let size = crate::features::asx_resources::format_pack_size(meta.bytes);
        let installed = crate::features::asx_resources::game_installed(id);
        let href = format!("asx://games/{id}");
        let needle = format!("{name} {id} {desc}").to_ascii_lowercase();
        jump.push_str(&format!(
            r##"<a href="#game-{id}">{name}</a>"##,
            id = html_escape_attr(id),
            name = html_escape_lite(name),
        ));
        let actions = if installed {
            format!(
                r#"<a class="btn primary" href="{href}">Play</a>
    <button type="button" onclick="asx('uninstallGame',{{id:'{id}'}})">Uninstall</button>"#,
                href = html_escape_attr(&href),
                id = html_escape_attr(id),
            )
        } else {
            format!(
                r#"<button type="button" class="primary" onclick="asx('installGame',{{id:'{id}'}})">Install</button>"#,
                id = html_escape_attr(id),
            )
        };
        games_html.push_str(&format!(
            r##"<div class="card game-card" id="game-{id}" data-search="{needle}">
  <h2>{name}</h2>
  <p>{desc}</p>
  <p class="mono">Total size: {size}</p>
  <p class="actions">{actions}</p>
</div>"##,
            id = html_escape_attr(id),
            name = html_escape_lite(name),
            desc = html_escape_lite(desc),
            size = html_escape_lite(&size),
            needle = html_escape_attr(&needle),
            actions = actions,
        ));
    }
    Some(ResourcesGamesView {
        install_all_bar,
        jump,
        rows: games_html,
    })
}

fn page_games_index() -> String {
    let mut games_html = String::new();
    let mut jump = String::new();
    let mut found_root: Option<PathBuf> = None;
    let mut from_resources = false;
    let mut resources_bar = String::new();
    if let Some(view) = resources_games_catalog_html() {
        resources_bar = view.install_all_bar;
        jump = view.jump;
        games_html = view.rows;
        from_resources = true;
    } else if let Some((root, v)) = find_games_pack() {
        found_root = Some(root);
        let mut arr = v
            .get("games")
            .and_then(|g| g.as_array())
            .cloned()
            .unwrap_or_default();
        arr.sort_by(|a, b| {
            let an = a
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let bn = b
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            an.cmp(&bn)
        });
        for g in &arr {
            let id = g.get("id").and_then(|x| x.as_str()).unwrap_or("game");
            let name = g.get("name").and_then(|x| x.as_str()).unwrap_or(id);
            let desc = g
                .get("description")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let preview = g
                .get("preview")
                .and_then(|x| x.as_str())
                .unwrap_or("····");
            let href = format!("asx://games/{id}");
            let needle = format!("{name} {id} {desc}").to_ascii_lowercase();
            jump.push_str(&format!(
                r##"<a href="#game-{id}">{name}</a>"##,
                id = html_escape_attr(id),
                name = html_escape_lite(name),
            ));
            games_html.push_str(&format!(
                r##"<div class="card game-card" id="game-{id}" data-search="{needle}">
  <h2>{name}</h2>
  <p>{desc}</p>
  <pre class="mono" style="white-space:pre;line-height:1.15;font-size:0.75rem;overflow:auto;max-height:12rem">{preview}</pre>
  <p class="mono"><code>{href}</code></p>
  <p><a class="btn" href="{href}">PLAY</a></p>
</div>"##,
                id = html_escape_attr(id),
                name = html_escape_lite(name),
                desc = html_escape_lite(desc),
                preview = html_escape_lite(preview),
                href = html_escape_attr(&href),
                needle = html_escape_attr(&needle),
            ));
        }
    }
    let body = if games_html.is_empty() {
        format!(
            r#"
<h1>Games</h1>
<p class="lead">Offline / waiting-room games from <a href="https://github.com/aliceinailand/asx-resources">ASX Resources</a>.</p>
<div class="card">
  <p>Catalog: root <code>catalog.json</code> → <code>satellite/games/{{id}}.asx</code>. Installs unpack to <code>~/.local/share/asx-satellite/addons/pkg/games/{{id}}/</code> (zip root <code>manifest.json</code> + entry HTML). Registry: <code>~/.local/share/asx-satellite/installed.json</code>.</p>
  <p class="mono">Type <code>asx://games</code> or <code>asx://games/snake</code>.</p>
  <p><button type="button" class="primary" onclick="asx('refreshResourcesIndex',{{}})">Refresh catalog</button></p>
</div>
"#
        )
    } else if from_resources {
        games_index_body_with_filter(
            &jump,
            &games_html,
            &format!(
                r#"{bar}
<p class="lead">Catalog from <a href="https://github.com/aliceinailand/asx-resources">ASX Resources</a> <code>catalog.json</code>. Installs unpack to <code>addons/pkg/games/{{id}}/</code>.</p>
<div class="actions" style="margin:0 0 0.75rem">
  <button type="button" onclick="asx('refreshResourcesIndex',{{}})">Refresh catalog</button>
  <button type="button" onclick="asx('constructSearch',{{q:document.getElementById('games-filter').value}})">Search in Construct →</button>
</div>"#,
                bar = resources_bar,
            ),
        )
    } else {
        let root = found_root
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        games_index_body_with_filter(
            &jump,
            &games_html,
            &format!(
                r#"<p class="lead">Construct index from <code>{root}</code>. Jump links scroll the list; PLAY opens <code>asx://games/{{id}}</code>.</p>
<div class="actions" style="margin:0 0 0.75rem">
  <button type="button" onclick="asx('constructSearch',{{q:document.getElementById('games-filter').value}})">Search in Construct →</button>
</div>"#,
                root = html_escape_lite(&root),
            ),
        )
    };
    page_shell("Games", "games", &body)
}

fn games_index_body_with_filter(lead_and_actions: &str, jump: &str, games_html: &str) -> String {
    format!(
        r#"
<h1>Games</h1>
{lead}
<input class="search-live" id="games-filter" type="search" placeholder="Live filter games…" autocomplete="off" />
<h2 class="sec">Jump</h2>
<nav class="jump" id="games-jump">{jump}</nav>
{games}
<p class="mono">Also: <a href="asx://overview">asx://overview</a> · <a href="asx://changelog">asx://changelog</a></p>
<script>
(function(){{
  var q=document.getElementById('games-filter');
  if(!q) return;
  function apply(){{
    var n=(q.value||'').trim().toLowerCase();
    document.querySelectorAll('.game-card').forEach(function(c){{
      var hay=c.getAttribute('data-search')||'';
      c.hidden = n && hay.indexOf(n) < 0;
    }});
    document.querySelectorAll('#games-jump a').forEach(function(a){{
      var id=(a.getAttribute('href')||'').replace(/^#/,'');
      var card=document.getElementById(id);
      a.style.display = (!card || card.hidden) ? 'none' : '';
    }});
  }}
  q.addEventListener('input', apply);
}})();
</script>
"#,
        lead = lead_and_actions,
        jump = jump,
        games = games_html,
    )
}

/// Catalog rows for Construct live search (title, detail, url).
pub fn chrome_catalog(shell: &Shell) -> Vec<(String, String, String)> {
    let mut rows: Vec<(String, String, String)> = vec![
        (
            "Overview".into(),
            "Home hub".into(),
            "asx://overview".into(),
        ),
        ("Settings".into(), "Settings hub".into(), "asx://settings".into()),
        (
            "Accounts".into(),
            "Local user accounts".into(),
            "asx://settings/accounts".into(),
        ),
        (
            "Fixes".into(),
            "Known traps (Settings)".into(),
            "asx://settings/fixes".into(),
        ),
        (
            "VPS".into(),
            "Container VPS / VPN".into(),
            "asx://settings/vps".into(),
        ),
        (
            "Appearance".into(),
            "Theme + zoom".into(),
            "asx://settings/appearance".into(),
        ),
        (
            "Import".into(),
            "Chrome / Brave import".into(),
            "asx://settings/import".into(),
        ),
        (
            "Notifications".into(),
            "Status panel".into(),
            "asx://settings/notifications".into(),
        ),
        ("Games".into(), "Games index".into(), "asx://games".into()),
        ("Stats".into(), "Session + hardware".into(), "asx://stats".into()),
        (
            "About › Alison Scorpion".into(),
            "Brand about".into(),
            "asx://about".into(),
        ),
        (
            "About › Changelog".into(),
            "Face notes".into(),
            "asx://about/changelog".into(),
        ),
        (
            "About › Help".into(),
            "Shortcuts".into(),
            "asx://about/help".into(),
        ),
        (
            "About › Features".into(),
            "Feature flags".into(),
            "asx://about/features".into(),
        ),
        (
            "About › Version".into(),
            "Build identity".into(),
            "asx://about/version".into(),
        ),
        (
            "About › Welcome".into(),
            "Updates blog".into(),
            "asx://about/welcome".into(),
        ),
        (
            "About › Privacy".into(),
            "Privacy policy draft".into(),
            "asx://about/privacy".into(),
        ),
        (
            "About › Terms".into(),
            "Terms of use draft".into(),
            "asx://about/terms".into(),
        ),
    ];
    let mut pages = shell.registry().borrow().settings_pages.clone();
    pages.sort_by(|a, b| a.title.to_ascii_lowercase().cmp(&b.title.to_ascii_lowercase()));
    for p in pages {
        let url = if p.id == "features" {
            "asx://about/features".into()
        } else {
            format!("asx://settings/{}", p.id)
        };
        rows.push((
            format!("Settings › {}", p.title),
            url.clone(),
            url,
        ));
    }
    if let Some((_, v)) = find_games_pack() {
        let mut games = v
            .get("games")
            .and_then(|g| g.as_array())
            .cloned()
            .unwrap_or_default();
        games.sort_by(|a, b| {
            let an = a.get("name").and_then(|x| x.as_str()).unwrap_or("").to_ascii_lowercase();
            let bn = b.get("name").and_then(|x| x.as_str()).unwrap_or("").to_ascii_lowercase();
            an.cmp(&bn)
        });
        for g in games {
            let id = g.get("id").and_then(|x| x.as_str()).unwrap_or("game");
            let name = g.get("name").and_then(|x| x.as_str()).unwrap_or(id);
            let desc = g.get("description").and_then(|x| x.as_str()).unwrap_or("");
            let url = format!("asx://games/{id}");
            rows.push((format!("Game › {name}"), desc.into(), url));
        }
    }
    rows
}

/// Home hub — full chrome rollup (everything on one page). Nav Home lands here.
fn page_overview(shell: &Shell) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let webkit = webkit_version();
    let data = dirs_data();
    let welcomed = shell.settings().welcomed();
    let spaces = shell.browser().spaces().count();
    let tabs = shell.browser().all_tabs().count();
    let body = format!(
        r#"
<h1>Overview</h1>
<p class="lead">Alison Scorpion Satellite {ver} — local-first research browser. Record first. This is Home (<code>asx://overview</code> = <code>asx://home</code> = <code>asx://dashboard</code>).</p>

<div class="stat-grid">
  <div class="stat"><span class="n">{ver}</span><span class="l">Face</span></div>
  <div class="stat"><span class="n">{spaces}</span><span class="l">Containers</span></div>
  <div class="stat"><span class="n">{tabs}</span><span class="l">Open tabs</span></div>
  <div class="stat"><span class="n">{webkit_short}</span><span class="l">WebKitGTK</span></div>
</div>

<div class="card">
  <h3>Start here</h3>
  <p>Open a container, pin your working set, use Star System for lasting pages. When something breaks in a live session, open Fixes before guessing.</p>
  <div class="actions">
    <button type="button" class="primary" onclick="asx('openFixes')">Open fixes</button>
    <button type="button" onclick="asx('openFeatures')">Open features</button>
    <a class="btn" href="asx://stats">Stats</a>
    <a class="btn" href="asx://about/help">Help</a>
  </div>
</div>

<div class="card">
  <h3>This face</h3>
  <p><strong>WebKitGTK</strong> {webkit}</p>
  <p><strong>Welcomed</strong> {welcomed}</p>
  <p class="mono" style="margin-top:0.75rem">Data: {data}</p>
  <p class="mono">Cookies: {data}/profiles/default/cookies.sqlite</p>
  <p class="mono">Binary: ~/.local/bin/asx-satellite</p>
</div>

<h2>Internal pages</h2>
<ul class="plain">
  <li><code>asx://overview</code> / <code>asx://home</code> / <code>asx://dashboard</code> — this page (Home)</li>
  <li><code>asx://settings</code> — Settings Construct (+ <code>/fixes</code>)</li>
  <li><code>asx://games</code> — Games Construct</li>
  <li><code>asx://stats</code> — session stats + hardware</li>
  <li><code>asx://about</code> — Alison Scorpion · Changelog · Help · Features · Version · Welcome</li>
  <li><code>copper://canvas/…</code> — canvases</li>
</ul>
"#,
        webkit_short = {
            let w = webkit_version();
            w.split_whitespace().next().unwrap_or(w.as_str()).to_string()
        },
    );
    page_shell("Overview", "overview", &body)
}

/// About Construct — subsections under `asx://about[/…]`.
fn page_about_family(shell: &Shell, path: &str) -> String {
    let sub = path.trim().trim_matches('/');
    match sub {
        "" | "alison" | "alison-scorpion" => page_about_alison(shell),
        "changelog" => page_changelog(),
        "help" => page_help(),
        "features" | "flags" => {
            page_shell_about("Features", "features", &page_features_body(shell))
        }
        "version" => page_version(shell),
        "welcome" => page_welcome(shell),
        "privacy" | "privacy-policy" => page_privacy_policy(),
        "terms" | "terms-of-use" | "tos" => page_terms_of_use(),
        other => {
            let body = format!(
                r#"
<h1>Unknown About page</h1>
<p class="lead">No subsection <code>{other}</code>. Try Alison Scorpion, Changelog, Help, Features, Version, Welcome, Privacy, or Terms.</p>
"#,
                other = html_escape_lite(other),
            );
            page_shell_about("About", "", &body)
        }
    }
}

fn page_about_alison(shell: &Shell) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let webkit = webkit_version();
    let data = dirs_data();
    let welcomed = shell.settings().welcomed();
    let app_name = html_escape_lite(&crate::i18n::app_name(&shell.settings()));
    let body = format!(
        r#"
<h1>Alison Scorpion</h1>
<p class="lead"><strong>{app_name}</strong> is a browser for everyone. It's fast, light, and does what you need without making you configure it, install it, or fight it. Your tabs go where you want them. Your reading direction is correct. Your contrast is readable. Your motion is respected. Your hardware is enough. The games are there for the kids. The reading mode is there for when you just want the words. The high contrast is there for when the page isn't. It's all here. It's all built in. You don't need to find it, install it, or configure it. It's just there. That's the whole design. Home is <a href="asx://overview"><code>asx://overview</code></a>.</p>
<div class="card">
  <p><strong>Face version</strong> {ver}</p>
  <p><strong>WebKitGTK</strong> {webkit}</p>
  <p><strong>Welcomed</strong> {welcomed}</p>
  <p class="mono" style="margin-top:0.75rem">ASX data: ~/.local/share/asx-satellite/</p>
  <p class="mono">Engine session data (legacy path name): {data}</p>
  <p class="mono">Cookies: {data}/profiles/default/cookies.sqlite</p>
  <p class="mono">Binary: ~/.local/bin/asx-satellite</p>
  <p class="mono">Locale app name (starter i18n): {app_name}</p>
</div>
<div class="card">
  <h3>ASX Resources &amp; platforms</h3>
  <ul class="plain">
    <li><strong>Face binary</strong> ~28&nbsp;MB; 100+ features; English chrome built in — zero lang/game packs in the ELF.</li>
    <li><strong>Linux desktop</strong> (Debian, Lubuntu, …): light, fast, and runs on what you have — memory pressure scales automatically to your hardware (floor ~1.5&nbsp;GB RAM); optional langs/games download from <a href="https://github.com/aliceinailand/asx-resources">ASX Resources</a> (<code>catalog.json</code>) when online.</li>
    <li><strong>Chromebook</strong>: not a native ChromeOS Android app (Opera-style ARChon is unrelated). Use <strong>Crostini</strong> or a <strong>Baguette</strong> Linux VM; plan for <strong>≥4&nbsp;GB RAM</strong>. Prefer X11/Xwayland on Crostini — Satellite sets <code>GDK_BACKEND=x11</code> when <code>CROS_CONTAINER</code> is set.</li>
  </ul>
</div>
<div class="card">
  <h3>Screen Reader &amp; Stay Awake</h3>
  <ul class="plain">
    <li><strong>Screen reader:</strong> start <strong>Orca</strong> before launching Satellite (AT-SPI).</li>
    <li><strong>Stay Awake</strong> (<code>asx://flags/experimental</code>): uses <code>systemd-inhibit</code>. If the face is killed hard (<code>kill -9</code>), the inhibitor’s cgroup releases so sleep is not left blocked.</li>
  </ul>
</div>
<h2>Where things live</h2>
<ul class="plain">
  <li><code>asx://overview</code> — Home hub</li>
  <li><code>asx://settings</code> — Settings Construct (+ Fixes)</li>
  <li><code>asx://stats</code> — session stats + hardware</li>
  <li><code>asx://games</code> — Games</li>
  <li><code>asx://about/…</code> — this About strip (Changelog · Help · Features · Version · Welcome · Privacy · Terms)</li>
  <li><code>asx://settings/accounts</code> — local user accounts (not cloud signup)</li>
  <li><code>copper://canvas/…</code> — canvases (engine scheme URL; product name is ASX)</li>
</ul>
<p class="lead" style="margin-top:1rem"><a href="asx://about/privacy">Privacy Policy</a> · <a href="asx://about/terms">Terms of Use</a></p>
"#,
        ver = ver,
        webkit = webkit,
        welcomed = welcomed,
        data = data,
        app_name = app_name,
    );
    page_shell_about("Alison Scorpion", "", &body)
}

fn page_privacy_policy() -> String {
    let body = r#"
<h1>Privacy Policy</h1>
<p class="lead">Alison Scorpion Satellite (ASX) — local-first WebKitGTK face. No account signup. No required cloud. Not a SaaS product.</p>

<div class="card">
  <h3>Local-first</h3>
  <p>Satellite runs on <strong>your</strong> machine. There is no Alison Scorpion account, cloud login, or mandatory server for the face. Settings, tabs, history, and ASX workspace files live on disk here.</p>
</div>

<div class="card">
  <h3>What never leaves this machine (face defaults)</h3>
  <ul class="plain">
    <li>Session Stats (<code>asx://stats</code>), ops ledger, reading list, local accounts registry, crash JSONL, a11y prefs — local files only.</li>
    <li><strong>No product telemetry phone-home</strong> from the Satellite face.</li>
    <li>MCP / agent bridges bind to <strong>loopback</strong> (<code>127.0.0.1</code>) unless you deliberately configure otherwise.</li>
    <li>Passwords in Secret Service stay on this host; clearing cookies / cache / history is operator-initiated (Settings → Privacy / Fixes), not automatic upload.</li>
  </ul>
</div>

<div class="card">
  <h3>What can leave the machine (operator-chosen)</h3>
  <ul class="plain">
    <li><strong>Pages you open</strong> — normal browser requests to that site (URL, cookies the site sets, etc.).</li>
    <li><strong>Favicons / site assets</strong> fetched as part of browsing.</li>
    <li><strong>Optional update check</strong> — only if you enable an update path; off by default for face privacy posture.</li>
    <li><strong>Optional features you turn on</strong> (Brave Search API via MCP, optional multi-device sync/Cloud if you run your own instance, BYO model endpoint) send only what that feature’s own UI describes. Turn them off to stop those calls.</li>
  </ul>
</div>

<div class="card">
  <h3>ASX dataset directories</h3>
  <ul class="plain">
    <li><strong>ASX workspace</strong> — <code>~/.local/share/asx-satellite/</code> (ops ledger, session stats, FMS, reading list, games pack index, a11y fonts, local profiles under <code>profiles/{id}/</code>)</li>
    <li><strong>ASX config</strong> (when used) — <code>~/.config/asx-satellite/</code></li>
    <li><strong>Engine session tree</strong> (WebKit cookies, history, downloads metadata) — still on disk at <code>~/.local/share/copper/</code> for engine compatibility. That folder name is a <em>legacy path</em>, not a product brand. Settings JSON may live under <code>~/.config/copper/</code> for the same reason.</li>
  </ul>
</div>

<div class="card">
  <h3>Portability &amp; erasure</h3>
  <p><strong>Portability:</strong> copy your ASX dataset directory <code>~/.local/share/asx-satellite/</code> (and, if present, <code>~/.config/asx-satellite/</code>). To move the full browsing session as well, also copy the engine data directory <code>~/.local/share/copper/</code> and settings under <code>~/.config/copper/</code>. That combination is your entire local dataset.</p>
  <p><strong>Erasure:</strong> delete those directories (and Secret Service items tagged for this app) to remove local data. Site operators you already contacted may retain their own logs — that is outside Satellite.</p>
</div>

<div class="card">
  <h3>Agents and MCP</h3>
  <p>If you connect an MCP client to Satellite, that client can drive tabs and read page content <em>as you</em> on this machine. Treat agent access like handing someone your logged-in browser. Ops ledger lines stay local under the active profile’s <code>ops/ledger.jsonl</code>.</p>
</div>

<p class="mono">Also: <a href="asx://about/terms">Terms of Use</a> · <a href="asx://settings/accounts">Local accounts</a> · <a href="asx://settings/privacy">Privacy actions</a></p>
"#;
    page_shell_about("Privacy", "privacy", body)
}

fn page_terms_of_use() -> String {
    let body = r#"
<h1>Terms of Use</h1>
<p class="lead">Single-operator terms for the local Alison Scorpion Satellite (ASX) application. Grounded in how the face ships: WebKitGTK shell, local data dirs, loopback MCP.</p>

<div class="card">
  <h3>License and product</h3>
  <p>“Alison Scorpion Satellite” is the ASX face binary (<code>asx-satellite</code>). The underlying research tree is MIT-licensed; you run the face under the licenses of the binary and its dependencies. Product name is <strong>ASX / Alison Scorpion</strong> — not a third-party browser brand.</p>
</div>

<div class="card">
  <h3>Single operator</h3>
  <p>These terms assume one human operator on this machine. Creating a local user under Settings → Accounts makes directories and JSON/JSONL on <em>this</em> computer only. It does not create an Alison Scorpion online identity, billing seat, or synced cloud profile. Switching users isolates ASX workspace folders; WebKit cookies/session under the engine data directory may still be machine-shared until a later Session-root ship.</p>
</div>

<div class="card">
  <h3>Your responsibility</h3>
  <ul class="plain">
    <li>You are responsible for sites you visit, credentials you store, and agents you allow on loopback MCP.</li>
    <li>Do not use Satellite to violate laws, other people’s rights, or site terms you are bound by.</li>
    <li>Evidence / research outputs are tools — not legal advice. SV65H and related gates remain record-first; missing law or record is still zero.</li>
  </ul>
</div>

<div class="card">
  <h3>No warranty</h3>
  <p>Software is provided “as is,” without warranty of merchantability or fitness. Crashes, WebKit quirks, and data loss are possible; keep backups of important libraries outside the face.</p>
</div>

<div class="card">
  <h3>Alice Commands vs Scorpion Obeys</h3>
  <p>Product chrome may surface <em>ethics</em> language separately from <em>tactics</em> tooling. Those roles are not collapsed: obedience to operator procedure is not a substitute for lawful, ethical use.</p>
</div>

<p class="mono">Also: <a href="asx://about/privacy">Privacy Policy</a> · <a href="asx://about">Alison Scorpion</a></p>
"#;
    page_shell_about("Terms", "terms", body)
}

fn page_help() -> String {
    let body = r#"
<h1>Help</h1>
<p class="lead">Address-bar chrome and everyday shortcuts.</p>
<h2>asx:// pages</h2>
<ul class="plain">
  <li><code>asx://overview</code> — Home hub (Alt+Home / Home button)</li>
  <li><code>asx://settings/fixes</code> (alias <code>asx://fixes</code>) — live-session remedies</li>
  <li><code>asx://settings/vps</code> (alias <code>asx://vps</code>) — container VPS / VPN on one page</li>
  <li><code>asx://about/features</code> — every feature toggle (alias <code>asx://flags</code>)</li>
  <li><code>asx://settings</code> — Construct Settings + Zoom</li>
  <li><code>asx://stats</code> — local session stats + hardware (not telemetry)</li>
  <li><code>asx://about</code> — Alison Scorpion · Changelog · Help · Features · Version · Welcome · Privacy · Terms</li>
  <li><code>asx://settings/accounts</code> — local user accounts (Brave-like; not cloud)</li>
</ul>
<h2>Tabs &amp; navigation</h2>
<ul class="plain">
  <li><kbd>Ctrl</kbd>+<kbd>T</kbd> new tab · <kbd>Ctrl</kbd>+<kbd>W</kbd> close</li>
  <li><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> private tab · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> pin</li>
  <li><kbd>Ctrl</kbd>+<kbd>L</kbd> focus address · <kbd>Alt</kbd>+← back · <kbd>F5</kbd> / <kbd>Ctrl</kbd>+<kbd>R</kbd> reload</li>
  <li><kbd>Ctrl</kbd>+<kbd>−</kbd> / <kbd>Ctrl</kbd>+= zoom · <kbd>Ctrl</kbd>+0 reset · also on <code>asx://settings</code> and the Aa strip</li>
  <li><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> hard reload · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>I</kbd> inspector · <kbd>Ctrl</kbd>+, Settings</li>
</ul>
<h2>Research</h2>
<ul class="plain">
  <li>Star System <kbd>Ctrl</kbd>+<kbd>D</kbd> · Find in page · Summarize / Reason from page tools</li>
  <li>Header strip: <strong>Aa</strong> (Accessibility Options) far left, then tools (Zoom±, Actual Size, Audio, Stop when Playing, CVD, contrast, motion, dyslexia font)</li>
  <li>Foot starts at the scorpion; Stop/eject appears only while Read-to-Me is Playing</li>
</ul>
"#;
    page_shell_about("Help", "help", body)
}

fn page_welcome(shell: &Shell) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let seen = shell.settings().welcomed();
    // Blog: newest first, older posts at the bottom.
    let posts = [
        (
            "2026-12-16",
            "Eject Play-only · ASX Privacy/Terms",
            "Stop/eject shows only while Read-to-Me is Playing. Privacy/Terms use ASX language (no product “Copper”). <code>ASX_DEBUG_WEB</code> preferred (legacy <code>COPPER_DEBUG_WEB</code> still honored). Face 0.8.88.",
        ),
        (
            "2026-12-16",
            "Local accounts + Privacy / Terms",
            "Settings › Accounts creates machine-local users under <code>~/.local/share/asx-satellite/profiles/</code> (not cloud signup). About strip adds Privacy and Terms. Restart confirm · game save · Stay Awake · file:// whitelist: 0.8.87.",
        ),
        (
            "2026-12-16",
            "About strip + Settings Fixes",
            "Top chrome is About · Games · Overview · Settings · Stats. Welcome lives under About. Fixes is Settings › Fixes. Hardware is a Stats section.",
        ),
        (
            "2026-12-16",
            "Games Construct routes",
            "PLAY opens <code>asx://games/{id}</code> (snake, 2048, pacman, …). Pack stays on disk — face ELF stays thin.",
        ),
        (
            "2026-12-16",
            "Settings is Construct chrome",
            "<code>asx://settings</code> is the product Settings surface (chrome:// / brave:// style). Ctrl+, opens Construct. GTK dialog remains only for vault/list helpers.",
        ),
        (
            "2026-12-16",
            "Group modal conditionals",
            "Ungrouped / parent / child — omit actions that do not apply. Make Parent demotes the prior parent in place. Same gate honesty as ops ledger hibernate.",
        ),
        (
            "2026-12-15",
            "Home aliases",
            "<code>asx://home</code> = <code>asx://dashboard</code> = <code>asx://overview</code>. Menus are transitional — routes are the spine.",
        ),
        (
            "2026-12-14",
            "Record first",
            "Alison Scorpion Satellite is a local-first research browser. Soft-reload and GIS login traps have notes on <a href=\"asx://settings/fixes\">asx://settings/fixes</a>. Prefer Construct URLs over guessing.",
        ),
    ];
    let articles: String = posts
        .iter()
        .map(|(date, title, body)| {
            format!(
                r#"<article class="post">
  <header>
    <h2>{title}</h2>
    <time datetime="{date}">{date}</time>
  </header>
  <div class="body"><p>{body}</p></div>
</article>"#,
                date = html_escape_attr(date),
                title = html_escape_lite(title),
                body = *body,
            )
        })
        .collect();
    let body = format!(
        r#"
<h1>Welcome</h1>
<p class="lead">Updates and welcome for Alison Scorpion Satellite <strong>{ver}</strong>. Newest post first — older notes sink to the bottom.</p>
<div class="card">
  <h3>Start here</h3>
  <p>Open a container, pin your working set, use Star System for lasting pages. When something breaks, open <a href="asx://settings/fixes">Settings › Fixes</a> before guessing.</p>
  <div class="actions">
    <button type="button" class="primary" onclick="asx('markWelcomed')">Got it{again}</button>
    <button type="button" onclick="asx('openFixes')">Open fixes</button>
    <button type="button" onclick="asx('openFeatures')">Open features</button>
  </div>
</div>
<h2 class="sec">Updates</h2>
{articles}
"#,
        again = if seen { " again" } else { "" },
        articles = articles,
    );
    page_shell_about("Welcome", "welcome", &body)
}

fn page_stats(shell: &Shell) -> String {
    let live = live_session_snapshot(shell);
    let files = load_all_container_stats();
    let mut loads: u64 = 0;
    let mut downloads: u64 = 0;
    let mut download_bytes: u64 = 0;
    let mut offline: u64 = 0;
    let mut reading: u64 = 0;
    let mut tab_rows: u64 = 0;
    let mut domain_rows: u64 = 0;
    for s in &files {
        loads += u64::from(s.total_page_loads);
        downloads += u64::from(s.total_downloads);
        download_bytes += s.total_download_bytes;
        offline += u64::from(s.offline_save_count);
        reading += u64::from(s.reading_list_count);
        tab_rows += s.tabs.len() as u64;
        domain_rows += s.domains.len() as u64;
    }

    let mut top_domains: Vec<(String, u32)> = Vec::new();
    for s in &files {
        for d in &s.domains {
            if let Some((_, n)) = top_domains.iter_mut().find(|(name, _)| name == &d.domain) {
                *n = n.saturating_add(d.visit_count);
            } else {
                top_domains.push((d.domain.clone(), d.visit_count));
            }
        }
    }
    top_domains.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_domains.truncate(12);
    let max_visits = top_domains.first().map(|(_, n)| *n).unwrap_or(1).max(1);
    let domain_graph = if top_domains.is_empty() {
        "<p class=\"mono\">No domain visits on disk yet — browse a bit, then reload this page.</p>"
            .to_string()
    } else {
        top_domains
            .iter()
            .map(|(dom, n)| {
                let pct = ((*n as f64 / max_visits as f64) * 100.0).clamp(2.0, 100.0);
                format!(
                    r#"<div class="bar-row"><span class="dom">{dom}</span><span class="track"><span class="fill" style="width:{pct:.0}%"></span></span><span class="n">{n}</span></div>"#,
                    dom = html_escape_lite(dom),
                    pct = pct,
                    n = n,
                )
            })
            .collect()
    };

    let name_map = live_container_names(shell);
    let container_cards: String = if files.is_empty() {
        "<p class=\"mono\">No container stats files under <code>~/.local/share/asx-satellite/stats/</code>.</p>"
            .into()
    } else {
        files
            .iter()
            .map(|s| {
                let short = short_id(&s.container_id);
                let label = name_map
                    .get(&s.container_id)
                    .cloned()
                    .unwrap_or_else(|| short.clone());
                let active = if live.current_space == s.container_id {
                    " · <strong>active</strong>"
                } else {
                    ""
                };
                format!(
                    r#"<div class="card">
  <h3>Container: {label}{active}</h3>
  <p>Opened {opened} · loads {loads} · tabs {tabs} · domains {doms} · downloads {dl} ({bytes})</p>
  <p class="mono">{cid}</p>
</div>"#,
                    label = html_escape_lite(&label),
                    active = active,
                    opened = html_escape_lite(&s.container_opened_at),
                    loads = s.total_page_loads,
                    tabs = s.tabs.len(),
                    doms = s.domains.len(),
                    dl = s.total_downloads,
                    bytes = format_bytes_human(s.total_download_bytes),
                    cid = html_escape_lite(&s.container_id),
                )
            })
            .collect()
    };

    let rss = live
        .active_rss_mib
        .map(|n| format!("{n} MiB"))
        .unwrap_or_else(|| "—".into());
    let soft = 676u64;
    let hard = 8192u64;
    let cur_name = name_map
        .get(&live.current_space)
        .cloned()
        .unwrap_or_else(|| short_id(&live.current_space));

    let hardware = hardware_section_html();
    let body = format!(
        r#"
<h1>Stats</h1>
<p class="lead">Local session stats only — never sent off-machine. Same lane as Container Info. Soft {soft}&nbsp;MiB VmRSS toast · hard {hard}&nbsp;MiB SIGKILL (SPA hosts exempt; soft never auto-reloads). Hardware facts live in the section below (<code>asx://hardware</code> aliases here).</p>

<h2 class="sec">Memory</h2>
<div class="stat-grid">
  <div class="stat"><span class="n">{rss}</span><span class="l">Active tab VmRSS</span></div>
  <div class="stat"><span class="n">{soft} MiB</span><span class="l">Soft toast</span></div>
  <div class="stat"><span class="n">{hard} MiB</span><span class="l">Hard SIGKILL</span></div>
</div>
<p class="mono">VmRSS only (GTT logged, not counted). Soft is notify-only.</p>

<h2 class="sec">Active</h2>
<div class="stat-grid">
  <div class="stat"><span class="n">{cur}</span><span class="l">Active container</span></div>
  <div class="stat"><span class="n">{spaces}</span><span class="l">Open containers</span></div>
  <div class="stat"><span class="n">{tabs}</span><span class="l">Open tabs</span></div>
  <div class="stat"><span class="n">{loads}</span><span class="l">Page loads</span></div>
  <div class="stat"><span class="n">{downloads}</span><span class="l">Downloads</span></div>
  <div class="stat"><span class="n">{dlb}</span><span class="l">Download bytes</span></div>
</div>
<div class="card">
  <p><strong>Container:</strong> {cur_name}</p>
  <p><strong>Open tabs</strong> {tabs} across {spaces} container(s)</p>
  <p><strong>Disk rollup</strong> {files} files · {tab_rows} tab rows · {domain_rows} domain rows · offline {offline} · reading list {reading}</p>
  <p class="mono" style="margin-top:0.75rem">{stats_dir}</p>
</div>

<h2 class="sec">Graph</h2>
<p class="mono">Domain visits across all containers (local bar graph — not the parked Cross-tab pattern graph).</p>
{domain_graph}

<h2 class="sec">Per container</h2>
{container_cards}

{hardware}

<p class="mono">Tip: Settings → Features → Local Session Stats keeps Info / Export / Clear. This page is read-only HTML.</p>
"#,
        soft = soft,
        hard = hard,
        spaces = live.space_count,
        tabs = live.tab_count,
        rss = html_escape_lite(&rss),
        loads = loads,
        downloads = downloads,
        dlb = format_bytes_human(download_bytes),
        offline = offline,
        reading = reading,
        tab_rows = tab_rows,
        domain_rows = domain_rows,
        files = files.len(),
        cur = html_escape_lite(&short_id(&live.current_space)),
        cur_name = html_escape_lite(&cur_name),
        stats_dir = html_escape_lite(&stats_data_dir().display().to_string()),
        domain_graph = domain_graph,
        container_cards = container_cards,
        hardware = hardware,
    );
    page_shell("Stats", "stats", &body)
}

fn page_version(shell: &Shell) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let webkit = webkit_version();
    let data = dirs_data();
    let asx_data = stats_data_dir()
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "~/.local/share/asx-satellite".into());
    let bin = std::env::current_exe()
        .ok()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "~/.local/bin/asx-satellite".into());
    let bin_size = std::fs::metadata(&bin)
        .ok()
        .map(|m| format_bytes_human(m.len()))
        .unwrap_or_else(|| "—".into());
    let welcomed = shell.settings().welcomed();
    let target = format!(
        "{}-{}",
        std::env::consts::ARCH,
        std::env::consts::OS
    );
    let body = format!(
        r#"
<h1>Version</h1>
<p class="lead">Build identity for this face. Prefer this page over guessing from Settings.</p>
<div class="card">
  <p><strong>Face</strong> Alison Scorpion Satellite <code>{ver}</code></p>
  <p><strong>WebKitGTK</strong> {webkit}</p>
  <p><strong>Target</strong> {target}</p>
  <p><strong>Welcomed</strong> {welcomed}</p>
  <p class="mono" style="margin-top:0.75rem">Binary: {bin}</p>
  <p class="mono">Binary size: {bin_size}</p>
  <p class="mono">Engine data (legacy path): {data}</p>
  <p class="mono">ASX data: {asx_data}</p>
  <p class="mono">Cookies: {data}/profiles/default/cookies.sqlite</p>
</div>
<ul class="plain">
  <li><a href="asx://stats"><code>asx://stats</code></a> — session + hardware</li>
  <li><a href="asx://about/changelog"><code>asx://about/changelog</code></a> — recent notes</li>
  <li><a href="asx://about"><code>asx://about</code></a> — Alison Scorpion</li>
</ul>
"#,
        ver = ver,
        webkit = webkit,
        target = target,
        welcomed = welcomed,
        bin = bin,
        bin_size = bin_size,
        data = data,
        asx_data = asx_data,
    );
    page_shell_about("Version", "version", &body)
}

/// Hardware block embedded on Stats (standalone `asx://hardware` aliases Stats).
fn hardware_section_html() -> String {
    let cpu = read_cpu_model().unwrap_or_else(|| "unknown".into());
    let cores = std::thread::available_parallelism()
        .map(|n| n.get().to_string())
        .unwrap_or_else(|_| "?".into());
    let mem = read_meminfo();
    let uname = read_uname();
    let disk = read_root_disk();
    format!(
        r#"
<h2 class="sec" id="hardware">Hardware</h2>
<p class="lead">Host facts from <code>/proc</code> and <code>uname</code> — used by memory monitor thresholds and auto-optimize. Not sent anywhere.</p>
<div class="stat-grid">
  <div class="stat"><span class="n">{cores}</span><span class="l">Logical CPUs</span></div>
  <div class="stat"><span class="n">{ram}</span><span class="l">RAM total</span></div>
  <div class="stat"><span class="n">{avail}</span><span class="l">RAM available</span></div>
  <div class="stat"><span class="n">{swap}</span><span class="l">Swap total</span></div>
</div>
<div class="card">
  <p><strong>CPU</strong> {cpu}</p>
  <p><strong>Kernel / OS</strong> {uname}</p>
  <p><strong>Root disk</strong> {disk}</p>
  <p class="mono" style="margin-top:0.75rem">Soft ≥676 MiB VmRSS → toast only (no auto-reload). Hard SIGKILL ≥8 GiB VmRSS on non-exempt tabs. GTT is logged, not counted.</p>
</div>
"#,
        cores = html_escape_lite(&cores),
        ram = html_escape_lite(&mem.total),
        avail = html_escape_lite(&mem.available),
        swap = html_escape_lite(&mem.swap_total),
        cpu = html_escape_lite(&cpu),
        uname = html_escape_lite(&uname),
        disk = html_escape_lite(&disk),
    )
}

fn page_changelog() -> String {
    let ver = env!("CARGO_PKG_VERSION");
    // Same embedded bodies as Settings → About → Changelog (build.rs).
    let mut recent = String::new();
    for (i, entry) in crate::changelog::CHANGELOG.iter().take(8).enumerate() {
        let lead = entry
            .body
            .lines()
            .skip(1)
            .find(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
            .unwrap_or("")
            .trim()
            .trim_start_matches("## ")
            .trim_start_matches("- **")
            .trim_end_matches("**")
            .chars()
            .take(120)
            .collect::<String>();
        let sep = if i + 1 == 8.min(crate::changelog::CHANGELOG.len()) {
            ""
        } else {
            ""
        };
        let _ = sep;
        recent.push_str(&format!(
            "<li><strong>v{v}</strong> · {d} — {lead}</li>\n",
            v = entry.version,
            d = entry.date,
            lead = html_escape_lite(&lead),
        ));
    }
    if recent.is_empty() {
        recent.push_str("<li>No embedded face notes in this build.</li>\n");
    }
    let body = format!(
        r#"
<h1>Changelog</h1>
<p class="lead">Current face <strong>{ver}</strong>. About › Changelog — same notes embedded from <code>crates/copper-app/changelogs/</code> at compile time. Alias: <code>asx://changelog</code>.</p>
<ul>
{recent}
</ul>
<p class="mono">Also: <a href="asx://overview">asx://overview</a> · <a href="asx://games">asx://games</a> · <a href="asx://settings/fixes">asx://settings/fixes</a></p>
<p>Repo rollup: <code>CHANGELOG.md</code> at the public GitHub root.</p>
"#
    );
    page_shell_about("Changelog", "changelog", &body)
}

fn html_escape_lite(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn html_escape_attr(s: &str) -> String {
    html_escape_lite(s).replace('\'', "&#39;")
}

struct LiveSession {
    current_space: String,
    space_count: usize,
    tab_count: usize,
    active_rss_mib: Option<u64>,
}

fn live_container_names(shell: &Shell) -> std::collections::HashMap<String, String> {
    shell
        .browser()
        .spaces()
        .map(|s| (s.id.clone(), s.name.clone()))
        .collect()
}

fn live_session_snapshot(shell: &Shell) -> LiveSession {
    let b = shell.browser();
    let current_space = b.current_space_id().to_string();
    let space_count = b.spaces().count();
    let tab_count = b.all_tabs().count();
    let active_rss_mib = asx_session_stats::active_tab_rss_mib(shell);
    LiveSession {
        current_space,
        space_count,
        tab_count,
        active_rss_mib,
    }
}

fn stats_data_dir() -> PathBuf {
    copper_mcp::local_profiles::profile_data_root(None).join("stats")
}

fn load_all_container_stats() -> Vec<ContainerStats> {
    let dir = stats_data_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<ContainerStats> = Vec::new();
    for ent in rd.flatten() {
        let path = ent.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(mut s) = serde_json::from_str::<ContainerStats>(&raw) else {
            continue;
        };
        if s.container_id.is_empty() {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                s.container_id = stem.to_string();
            }
        }
        out.push(s);
    }
    out.sort_by(|a, b| {
        b.total_page_loads
            .cmp(&a.total_page_loads)
            .then_with(|| a.container_id.cmp(&b.container_id))
    });
    out
}

fn short_id(id: &str) -> String {
    let t = id.trim();
    if t.len() <= 12 {
        t.to_string()
    } else {
        format!("{}…{}", &t[..8], &t[t.len().saturating_sub(4)..])
    }
}

fn format_bytes_human(n: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let f = n as f64;
    if f >= GIB {
        format!("{:.2} GiB", f / GIB)
    } else if f >= MIB {
        format!("{:.1} MiB", f / MIB)
    } else if f >= KIB {
        format!("{:.0} KiB", f / KIB)
    } else {
        format!("{n} B")
    }
}

struct MemSnap {
    total: String,
    available: String,
    swap_total: String,
}

fn read_meminfo() -> MemSnap {
    let raw = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    let mut swap_kb = 0u64;
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let key = parts.next().unwrap_or("");
        let val = parts.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        match key {
            "MemTotal:" => total_kb = val,
            "MemAvailable:" => avail_kb = val,
            "SwapTotal:" => swap_kb = val,
            _ => {}
        }
    }
    MemSnap {
        total: format_bytes_human(total_kb.saturating_mul(1024)),
        available: format_bytes_human(avail_kb.saturating_mul(1024)),
        swap_total: format_bytes_human(swap_kb.saturating_mul(1024)),
    }
}

fn read_cpu_model() -> Option<String> {
    let raw = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    for line in raw.lines() {
        if let Some(v) = line.strip_prefix("model name") {
            let name = v.trim().trim_start_matches(':').trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn read_uname() -> String {
    std::process::Command::new("uname")
        .args(["-srm"])
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                String::from_utf8(o.stdout).ok()
            } else {
                None
            }
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{} {}", std::env::consts::OS, std::env::consts::ARCH))
}

fn read_root_disk() -> String {
    // Prefer `df -h /` human line; fall back to unknown.
    std::process::Command::new("df")
        .args(["-h", "--output=size,used,avail,pcent", "/"])
        .output()
        .ok()
        .and_then(|o| {
            if !o.status.success() {
                return None;
            }
            let text = String::from_utf8(o.stdout).ok()?;
            let line = text.lines().nth(1)?.trim();
            if line.is_empty() {
                None
            } else {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 4 {
                    Some(format!(
                        "size {} · used {} · avail {} · {}",
                        cols[0], cols[1], cols[2], cols[3]
                    ))
                } else {
                    Some(line.to_string())
                }
            }
        })
        .unwrap_or_else(|| "unknown".into())
}

fn webkit_version() -> String {
    std::process::Command::new("pkg-config")
        .args(["--modversion", "webkitgtk-6.0"])
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                String::from_utf8(o.stdout).ok()
            } else {
                None
            }
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

fn dirs_data() -> String {
    std::env::var_os("XDG_DATA_HOME")
        .map(|p| std::path::PathBuf::from(p).join("copper"))
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h)
                    .join(".local/share/copper")
            })
        })
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "~/.local/share/copper".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_pages_are_nonempty_html() {
        // Static generators that do not need a live Shell.
        assert!(page_help().contains("asx://settings/fixes"));
        assert!(page_help().contains("asx://settings/vps"));
        assert!(page_help().contains("asx://stats"));
        assert!(page_help().contains("asx://about/features"));
        assert!(page_help().contains("asx://settings"));
        assert!(page_help().contains("asx://overview"));
        assert!(page_help().contains("about-sub"));
        assert!(page_changelog().contains("0.8."));
        assert!(page_changelog().contains("about-sub"));
        let hw = hardware_section_html();
        assert!(hw.contains("Hardware"));
        assert!(hw.contains("/proc"));
        assert!(chrome_css().contains("--accent"));
        assert!(nav_html("overview").contains("asx://overview"));
        assert!(nav_html("settings").contains("asx://settings"));
        let nav = nav_html("about");
        assert!(!nav.contains("ASX Welcome"));
        assert!(!nav.contains(">Fixes<"));
        assert!(!nav.contains(">Hardware<"));
        assert!(nav.contains(">About<"));
        assert!(nav.contains(">Games<"));
        assert!(nav.contains(">Overview<"));
        assert!(nav.contains(">Settings<"));
        assert!(nav.contains(">Stats<"));
        // About subsection strip order.
        let sub = about_subnav("");
        assert!(sub.find("Alison Scorpion").unwrap() < sub.find("Changelog").unwrap());
        assert!(sub.find("Changelog").unwrap() < sub.find(">Help<").unwrap());
        assert!(sub.find(">Help<").unwrap() < sub.find(">Features<").unwrap());
        assert!(sub.find(">Features<").unwrap() < sub.find(">Version<").unwrap());
        assert!(sub.find(">Version<").unwrap() < sub.find(">Welcome<").unwrap());
        assert!(sub.find(">Welcome<").unwrap() < sub.find(">Privacy<").unwrap());
        assert!(sub.find(">Privacy<").unwrap() < sub.find(">Terms<").unwrap());
        assert!(page_privacy_policy().contains("loopback"));
        assert!(page_privacy_policy().contains("Portability"));
        assert!(page_privacy_policy().contains("~/.local/share/asx-satellite/"));
        assert!(!page_privacy_policy().contains("Copper Cloud"));
        assert!(!page_privacy_policy().to_lowercase().contains("also known as copper"));
        assert!(
            page_terms_of_use().contains("not cloud")
                || page_terms_of_use().contains("Single operator")
        );
        assert!(!page_terms_of_use().contains("Copper WebKit"));
        assert!(!page_help().contains("Copper /"));
        assert!(format_bytes_human(1536).contains("KiB"));
        assert_eq!(short_id("ABCD"), "ABCD");
        assert!(short_id("A447E684-7F2C-4301-A0C4-DE39F6385144").contains('…'));
        assert!(!asx_safety::features::ALL.is_empty());
    }

    #[test]
    fn privacy_terms_asx_language() {
        let p = page_privacy_policy();
        let t = page_terms_of_use();
        assert!(p.contains("local-first") || p.contains("Local-first"));
        assert!(p.contains("legacy path") || p.contains("legacy"));
        assert!(
            t.contains("Single operator")
                || t.contains("single-operator")
                || t.contains("one human operator")
        );
        assert!(!p.contains("Copper Cloud"));
        assert!(!t.contains("also known as Copper"));
        assert!(p.contains("Portability"));
        assert!(p.contains("~/.local/share/asx-satellite/"));
        assert!(p.contains("~/.local/share/copper/"));
    }
}
