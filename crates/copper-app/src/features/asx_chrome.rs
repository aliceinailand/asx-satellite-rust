//! Internal `asx://` chrome pages — type in the address bar:
//! `asx://stats` (Session · Hardware; Home / Alt+Home),
//! `asx://settings` (all preference toggles), `asx://games`, `asx://tools`,
//! `asx://about` (+ `/changelog|/help|/version|/welcome|/privacy|/terms`).
//! Alias: `asx://calculator` → built-in calculator tool page.
//! Aliases: `asx://home` / `asx://overview` → stats. `asx://dashboard` is its own page.
//! `asx://fixes` → settings/fixes, `asx://features` / `asx://flags` → settings/features,
//! `asx://vps` → settings/vps,
//! `asx://hardware` → stats/hardware.
//! `asx://quick-links` — directory of asx:// routes (Open + Copy).
//! `asx://stars` — virtual file shortcuts (`~/.local/share/copper/stars/stars.json`).
//! `asx://constitution` — ASXCAIC pack-only charter.
//! `asx://disclaimer` — pack-only companion to constitution Section VIII.
//! `asx://fms/{container-id}` — File Memory System page for that container
//! (alias `asx://container/{id}/fms`). Not a modal.
//!
//! Also accepts bare `asx:fixes` (normalized to `asx://fixes`).
//! Nav Home / Alt+Home opens `asx://stats`.

use crate::features::asx_safety;
use crate::features::asx_session_stats::{self, ContainerStats};
use crate::features::settings::privacy;
use crate::platform::Gtk;
use crate::shell::GtkShell;
use crate::shell::Shell;
use copper_shell_core::shell::OpenTab;
use copper_core::settings::keys;
use copper_core::{Browser, TabId};
use copper_engine::{Engine, PageView, SchemeBody, SchemeRequest, World};
use copper_engine_webkitgtk::WebKitPage;
use glib::prelude::*;
use gtk4::prelude::{GtkWindowExt, WidgetExt};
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

/// How chrome should open a user-facing tab (Quick Links, Settings, Stats).
/// Settings → Tabs → “Give tabs focus upon open” (default on).
pub fn user_open_tab(shell: &Shell) -> OpenTab {
    OpenTab {
        foreground: shell.settings().focus_tabs_on_open(),
        ..Default::default()
    }
}

/// Host/path identity for `asx://` and `copper://` chrome pages.
///
/// Aliases collapse (`quicklinks`/`links` → `quick-links`; `asx://fms/{id}`
/// and `asx://container/{id}/fms` → one FMS identity). Query and fragment
/// are ignored. `http(s)` returns `None` (those tabs are never reused here).
pub fn chrome_page_identity(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    let scheme = u.scheme().to_ascii_lowercase();
    if scheme != "asx" && scheme != "copper" {
        return None;
    }
    if scheme == "asx" {
        if let Some(id) = crate::features::asx_fms::parse_fms_route(url) {
            return Some(format!("asx://fms/{}", id.to_ascii_lowercase()));
        }
    }
    let host = u.host_str()?.to_ascii_lowercase();
    let path = u.path().trim_matches('/').to_ascii_lowercase();
    let (host, path) = if scheme == "asx" {
        match host.as_str() {
            "quick-links" | "quicklinks" | "links" => ("quick-links", String::new()),
            "stars" | "star" => ("stars", String::new()),
            "overview" | "home" | "" => ("stats", String::new()),
            "hardware" => ("stats", "hardware".into()),
            "help" => ("about", "help".into()),
            "welcome" => ("about", "welcome".into()),
            "changelog" => ("about", "changelog".into()),
            "version" => ("about", "version".into()),
            "calculator" => ("tools", "calculator".into()),
            "vps" | "vpn" => ("settings", "vps".into()),
            "fixes" => ("settings", "fixes".into()),
            "features" => ("settings", "features".into()),
            "flags" if path.is_empty() || path == "features" => ("settings", "features".into()),
            "accessibility" | "a11y" => ("settings", "accessibility".into()),
            "constitution" | "asxcaic" => ("constitution", path),
            other => (other, path),
        }
    } else {
        (host.as_str(), path)
    };
    if path.is_empty() {
        Some(format!("{scheme}://{host}"))
    } else {
        Some(format!("{scheme}://{host}/{path}"))
    }
}

/// Existing tab showing the same chrome identity, if any.
///
/// Matches canvas `tab_showing`: the active tab wins when it is a hit.
pub fn find_open_chrome_tab(browser: &Browser, url: &str) -> Option<TabId> {
    let want = chrome_page_identity(url)?;
    let active = browser.active_id();
    let mut hits: Vec<TabId> = browser
        .all_tabs()
        .filter(|t| chrome_page_identity(&t.url).as_deref() == Some(want.as_str()))
        .map(|t| t.id.clone())
        .collect();
    if let Some(a) = active
        && hits.contains(&a)
    {
        return Some(a);
    }
    hits.sort_by(|x, y| x.0.cmp(&y.0));
    hits.into_iter().next()
}

/// Open an `asx://` / `copper://` chrome page, reusing a tab when one
/// already has the same host/path identity (canvas `show` pattern).
///
/// - Matching tab open → select it and present the window.
/// - Already on that identity → stay, still present.
/// - None → new tab; focus follows `tabs.focus_on_open`.
pub fn show_asx_in_active(shell: &Shell, url: &str) {
    let existing = find_open_chrome_tab(&shell.browser(), url);
    if let Some(id) = existing {
        shell.select(&id);
        shell.window().present();
        return;
    }
    shell.open(url, user_open_tab(shell));
    if shell.settings().focus_tabs_on_open() {
        shell.window().present();
    }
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
            show_asx_in_active(&shell, "asx://settings/fixes");
        }
        "openFlags" | "openFeatures" => {
            show_asx_in_active(&shell, "asx://settings/features");
        }
        "statsCopy" | "statsExport" | "exportSessionStats" | "clearSessionStats" => {
            let _ = crate::features::asx_session_stats::chrome_message(shell, op, body);
            return;
        }
        "stripLayout" => {
            let _ = crate::features::asx_a11y::strip_layout_message(shell, body);
            if let Some(id) = shell.active_id() {
                shell.reload(&id);
            }
            return;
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
        "healGames" => {
            crate::features::asx_resources::heal_games_async(shell);
        }
        "clearToolsCache" => {
            ask_clear_tools_cache(shell);
        }
        "launchAsistSeek" => launch_asist_seek(shell),
        "scorpionReview" => {
            let verdict = body.get("verdict").and_then(|v| v.as_str()).unwrap_or("INCOMPLETE");
            let tier1 = body
                .get("tier1_hedge_hits")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let epistemic = body
                .get("epistemic_modal_hits")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let findings = body
                .get("findings_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let exhibits = body
                .get("exhibit_anchors")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let sha = body
                .get("input_sha256")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let detail = body.get("detail").cloned();
            match crate::features::asx_scorpion_review::append_run(
                verdict, tier1, epistemic, findings, exhibits, sha, detail,
            ) {
                Ok(id) => shell.toast(&format!("Alison Scorpion Review logged entry #{id}")),
                Err(e) => shell.toast(&format!("Review ledger: {e}")),
            }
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
                    show_asx_in_active(&shell, "asx://settings/accounts");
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
                    show_asx_in_active(&shell, "asx://settings/accounts");
                }
                Err(e) => shell.toast(&format!("Switch failed: {e}")),
            }
        }
        // Legacy name — Construct Settings, not GTK dialog.
        "openSettingsDialog" => {
            let page = body.get("page").and_then(|v| v.as_str());
            crate::features::asx_settings_chrome::open(&shell, page);
        }
        "fmsNewFile" => {
            let space_id = body
                .get("spaceId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let space_id = if space_id.is_empty() {
                shell.browser().current_space_id().to_string()
            } else {
                space_id.to_string()
            };
            crate::features::fms_ui::prompt_new_file_for_space(shell, &space_id);
        }
        "fmsOpenSeal" => {
            crate::features::fms_ui::open_sealed_payload_from_chrome(shell, body);
        }
        other => {
            if crate::features::asx_stars::on_chrome_message(shell, other, body) {
                return;
            }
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
        // Home → Stats (Overview removed). Old overview/home bookmarks land here.
        "overview" | "home" | "" => page_stats_family(&shell, ""),
        // Dashboard — foot / topbar grid icon. Distinct from Stats.
        "dashboard" => page_dashboard(&shell),
        "fixes" => crate::features::asx_settings_chrome::page(&shell, "fixes"),
        "features" => crate::features::asx_settings_chrome::page(&shell, "features"),
        // VPS / VPN — one Settings page (alias asx://vps → settings/vps).
        "vps" | "vpn" => crate::features::asx_settings_chrome::page(&shell, "vps"),
        // About family (+ bare aliases for old bookmarks). Features moved to Stats.
        "about" => page_about_family(&shell, &path),
        // asx://flags → Settings › Features; asx://flags/experimental stays experimental lane.
        "flags" => {
            if path.is_empty() || path == "features" {
                crate::features::asx_settings_chrome::page(&shell, "features")
            } else {
                page_flags(&shell, &path)
            }
        }
        "help" => page_about_family(&shell, "help"),
        "welcome" => page_about_family(&shell, "welcome"),
        "changelog" => page_about_family(&shell, "changelog"),
        "version" => page_about_family(&shell, "version"),
        // chrome://settings / brave://settings style — hub + /page path (all toggles).
        "accessibility" | "a11y" => {
            crate::features::asx_settings_chrome::page(&shell, "accessibility")
        }
        "settings" => crate::features::asx_settings_chrome::page(&shell, &path),
        "games" => page_games(&path),
        "tools" => page_tools(&path),
        "calculator" => page_tools_calculator(),
        // Quick Links — foot button left of Dashboard; directory of asx:// routes.
        "quick-links" | "quicklinks" | "links" => page_quick_links(&shell),
        "stars" | "star" => crate::features::asx_stars::page(&shell, uri),
        // Stats: Session · Hardware (Features / Fixes → Settings).
        "stats" => page_stats_family(&shell, &path),
        "hardware" => page_stats_family(&shell, "hardware"),
        "constitution" | "asxcaic" => crate::features::asx_constitution::page(&path),
        "disclaimer" => crate::features::asx_disclaimer::page(&path),
        "fms" => crate::features::asx_fms::page(&shell, uri),
        "container" => {
            if crate::features::asx_fms::parse_fms_route(uri).is_some() {
                crate::features::asx_fms::page(&shell, uri)
            } else {
                return Err(format!(
                    "nothing at asx://container/{path} — FMS is asx://container/{{id}}/fms or asx://fms/{{id}}"
                ));
            }
        }
        other => {
            return Err(format!(
                "nothing at asx://{other} — try dashboard, quick-links, stars, stats (home/overview), settings[/page] (features/fixes/accessibility), settings/vps (alias vps), games, tools[/calculator], calculator, about[/subsection], flags[/experimental], changelog, help, welcome, version, constitution, disclaimer, fms/{{container-id}}"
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
main.tools-main { max-width: 1100px; }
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
.card h2 { margin: 0 0 0.35rem; font-size: 1.15rem; }
.card p { margin: 0.35rem 0 0; color: var(--muted); font-size: 0.92rem; }
.card .actions { margin-top: 0.75rem; display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: center; }
.card .actions button.icon-only {
  padding: 0.45rem 0.5rem; min-width: 2.25rem; line-height: 0;
  display: inline-flex; align-items: center; justify-content: center;
}
.game-block pre.game-ascii {
  margin: 0.65rem 0; padding: 0.65rem 0.75rem;
  background: var(--bg); border: 1px solid var(--line); border-radius: 8px;
  white-space: pre; line-height: 1.2; font-size: 0.8rem; overflow: auto;
  color: var(--fg); max-height: 14rem;
}
a.btn.primary {
  display: inline-block; background: var(--accent); color: #12141a;
  border-color: var(--accent); font-weight: 600; text-decoration: none;
}
a.btn.asx-back {
  display: inline-block; margin: 0 0 0.85rem; padding: 0.5rem 0.95rem;
  background: var(--card); border: 1px solid var(--accent); color: var(--fg);
  border-radius: 8px; font-weight: 600; text-decoration: none;
}
a.btn.asx-back:hover { filter: brightness(1.1); border-color: var(--accent); }
.games-dl {
  margin: 0 0 1rem; padding: 0.75rem 0.9rem;
  background: var(--card); border: 1px solid var(--line); border-radius: 10px;
}
.games-dl-label { font-size: 0.92rem; margin: 0 0 0.45rem; color: var(--fg); }
.games-dl progress {
  width: 100%; height: 0.55rem; border-radius: 999px; overflow: hidden;
  accent-color: var(--accent);
}
button, .btn, a.btn {
  appearance: none; border: 1px solid var(--line); background: var(--bg);
  color: var(--fg); border-radius: 6px; padding: 0.4rem 0.85rem;
  font: inherit; cursor: pointer; text-decoration: none;
}
a.btn:hover { filter: brightness(1.08); border-color: var(--accent); }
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
.stats-chart { display: block; max-width: 100%; margin: 0.5rem 0 0.25rem; color: var(--fg); }
table.stats tr.domain-cap td { color: var(--muted); font-size: 0.78rem; padding-top: 0.75rem; border-bottom: none; }
.stats-container-panel h3.sec { margin-top: 1.25rem; }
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
.about-sub, .stats-sub {
  display: flex; flex-wrap: wrap; gap: 0.4rem; margin: 0 0 1rem;
}
.about-sub a, .stats-sub a {
  color: var(--fg); text-decoration: none;
  border: 1px solid var(--line); border-radius: 6px;
  padding: 0.3rem 0.65rem; font-size: 0.82rem; background: var(--card);
}
.about-sub a:hover, .stats-sub a:hover { border-color: var(--accent); }
.about-sub a[aria-current="page"], .stats-sub a[aria-current="page"] { border-color: var(--accent); }
.search-live {
  width: 100%; max-width: 28rem; margin: 0 0 0.85rem;
  padding: 0.55rem 0.75rem; border-radius: 8px;
  border: 1px solid var(--line); background: var(--card); color: var(--fg);
  font: inherit;
}
.card[hidden], .settings-row[hidden], .tools-card[hidden] { display: none !important; }
a.settings-row {
  display: flex; align-items: flex-start; justify-content: space-between; gap: 1rem;
  margin: 0.45rem 0; padding: 0.85rem 1rem; text-decoration: none; color: inherit;
  border: 1px solid var(--line); border-radius: 8px; background: var(--card);
}
a.settings-row:hover { border-color: var(--accent); }
a.settings-row .settings-row-meta { opacity: 0.75; margin-top: 0.25rem; font-size: 0.85rem; }
a.settings-row .settings-row-chevron { opacity: 0.55; font-size: 1.25rem; line-height: 1; }
.tools-card {
  display: flex; align-items: flex-start; justify-content: space-between; gap: 1rem;
  margin: 0.45rem 0; padding: 0.85rem 1rem;
  border: 1px solid var(--line); border-radius: 8px; background: var(--card);
  color: inherit; text-decoration: none;
}
a.tools-card:hover { border-color: var(--accent); }
.tools-card .tools-card-body { flex: 1; min-width: 0; text-align: left; }
.tools-card .tools-card-title {
  display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem 0.65rem;
  margin: 0 0 0.25rem; font-size: 1rem; font-weight: 600;
}
.tools-card .tools-card-desc { margin: 0; color: var(--muted); font-size: 0.88rem; line-height: 1.4; }
.tools-card .tools-card-actions { flex-shrink: 0; display: flex; align-items: center; gap: 0.4rem; }
.tool-status {
  display: inline-block; font-size: 0.72rem; font-weight: 600; letter-spacing: 0.04em;
  text-transform: uppercase; padding: 0.15rem 0.45rem; border-radius: 999px;
  border: 1px solid var(--line); color: var(--muted); background: var(--bg);
}
.tool-status.ready { color: var(--ok); border-color: color-mix(in srgb, var(--ok) 45%, var(--line)); }
.tool-status.partial { color: var(--warn); border-color: color-mix(in srgb, var(--warn) 45%, var(--line)); }
.tool-status.coming { color: var(--muted); }
.tools-card .btn.disabled, .tools-card span.btn.disabled {
  opacity: 0.45; cursor: default; pointer-events: none;
}
.tools-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: 0.85rem;
  margin: 0 0 1.25rem;
}
@media (min-width: 600px) {
  .tools-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
}
@media (min-width: 900px) {
  .tools-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); }
}
.tool-tile {
  display: flex; flex-direction: column; gap: 0.45rem;
  background: var(--card); border: 1px solid var(--line);
  border-radius: 10px; padding: 1rem 1.05rem;
  transition: transform 0.15s ease, border-color 0.15s ease, box-shadow 0.15s ease;
}
.tool-tile:hover {
  transform: translateY(-3px);
  border-color: var(--accent);
  box-shadow: 0 8px 18px rgba(0,0,0,0.18);
}
.tool-tile .tool-icon { font-size: 1.65rem; line-height: 1; }
.tool-tile .tool-title {
  margin: 0; font-size: 1.05rem; font-weight: 700; color: var(--fg);
  display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem;
}
.tool-tile .tool-desc {
  margin: 0; color: var(--muted); font-size: 0.88rem; line-height: 1.4;
  flex: 1 1 auto; min-height: 2.5em;
}
.tool-tile .tool-meta {
  margin: 0; color: var(--muted); font-size: 0.8rem;
  font-variant-numeric: tabular-nums;
}
.tool-tile .tool-cta {
  display: block; width: 100%; text-align: center; margin-top: 0.35rem;
  text-decoration: none;
}
.tool-tile .tool-cta.btn.primary { color: #12141a; }
.tool-tile .tool-cta.btn.disabled,
.tool-tile span.tool-cta.btn.disabled {
  opacity: 0.5; cursor: default; pointer-events: none;
}
.tool-status.open {
  color: var(--ok);
  border-color: color-mix(in srgb, var(--ok) 45%, var(--line));
}
.tools-strip {
  display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
  gap: 0.75rem; margin: 0 0 1rem; padding: 0.85rem 1rem;
  background: var(--card); border: 1px solid var(--line); border-radius: 10px;
}
.tools-strip.alert { border-color: var(--warn); }
.tools-strip .tools-strip-copy { flex: 1; min-width: 12rem; margin: 0; color: var(--muted); font-size: 0.9rem; }
.tools-strip .tools-strip-copy strong { color: var(--fg); }
label.settings-toggle {
  display: flex; gap: 1rem; align-items: flex-start;
  margin: 0.45rem 0; padding: 0.75rem 1rem; cursor: pointer;
  border: 1px solid var(--line); border-radius: 8px; background: var(--card);
}
label.settings-toggle input[type="checkbox"] {
  margin-top: 0.35rem; width: 1.15rem; height: 1.15rem; flex-shrink: 0;
}
</style>
"#
}

fn nav_html(active: &str) -> String {
    // Top chrome only — About / Games / Settings / Stats (ABC). Overview removed.
    // Features / Fixes / Hardware → Stats; Welcome/Changelog/Help/Version → About.
    let mut items = vec![
        ("about", "About"),
        ("games", "Games"),
        ("settings", "Settings"),
        ("stats", "Stats"),
        ("tools", "Tools"),
    ];
    items.sort_by(|a, b| a.1.cmp(b.1));
    let active_norm = match active {
        "home" | "overview" | "" | "hardware" | "fixes" | "features" | "flags" => {
            "stats"
        }
        "changelog" | "help" | "welcome" | "version" | "alison" | "privacy" | "terms" => "about",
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

/// About subsection strip: Alison Scorpion | Changelog | Help | Version | Welcome | Privacy | Terms
/// (Features moved under Stats.)
fn about_subnav(active: &str) -> String {
    let items = [
        ("", "Alison Scorpion"),
        ("changelog", "Changelog"),
        ("help", "Help"),
        ("version", "Version"),
        ("welcome", "Welcome"),
        ("privacy", "Privacy"),
        ("terms", "Terms"),
    ];
    let active_norm = match active {
        "alison" | "alison-scorpion" | "about" => "",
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

/// Stats subsection strip: Session | Hardware
fn stats_subnav(active: &str) -> String {
    let items = [("", "Session"), ("hardware", "Hardware")];
    let active_norm = match active {
        "session" | "stats" => "",
        other => other,
    };
    let links: String = items
        .iter()
        .map(|(path, label)| {
            let href = if path.is_empty() {
                "asx://stats".to_string()
            } else {
                format!("asx://stats/{path}")
            };
            let cur = if *path == active_norm {
                " aria-current=\"page\""
            } else {
                ""
            };
            format!("<a href=\"{href}\"{cur}>{label}</a>")
        })
        .collect();
    format!("<nav class=\"stats-sub\" aria-label=\"Stats\">{links}</nav>")
}

fn page_shell_stats(title: &str, sub: &str, body: &str) -> String {
    let wrapped = format!("{}{}", stats_subnav(sub), body);
    page_shell(title, "stats", &wrapped)
}

pub(crate) fn page_shell_public(title: &str, host: &str, body: &str) -> String {
    page_shell(title, host, body)
}

/// Feature toggles body only (Settings Construct embeds this).
pub(crate) fn page_features_body_public(shell: &Shell) -> String {
    page_features_body(shell)
}

pub(crate) fn page_fixes_body_public(shell: &Shell) -> String {
    page_fixes_body(shell)
}

/// Fixes body only (Settings Construct embeds this).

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
    let main_class = if host == "tools" { "tools-main" } else { "" };
    page_shell_custom_nav(title, main_class, &nav_html(host), subnav, body)
}

/// FMS container page — top chrome is About / Help / Files / Patterns (not global Games/Settings).
pub(crate) fn page_shell_fms_public(title: &str, space_id: &str, body: &str) -> String {
    let id_attr = html_escape_attr(space_id);
    let url = format!("asx://fms/{space_id}");
    let url_attr = html_escape_attr(&url);
    let nav = format!(
        r#"<nav class="links fms-chrome-nav" aria-label="File Memory System">
<a href="asx://about">About</a>
<a href="asx://about/help">Help</a>
<a href="{url_attr}#fms-files">Files</a>
<a href="{url_attr}#fms-patterns">Patterns</a>
</nav>"#,
        url_attr = url_attr,
    );
    let _ = id_attr;
    page_shell_custom_nav(title, "fms-main", &nav, "", body)
}

fn page_shell_custom_nav(
    title: &str,
    main_class: &str,
    nav: &str,
    subnav: &str,
    body: &str,
) -> String {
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
<main class="{main_class}">
{nav}
{subnav}
{body}
</main>
{js}
</body>
</html>"#,
        title = title,
        css = chrome_css(),
        nav = nav,
        subnav = subnav,
        body = body,
        js = shell_js(),
        main_class = main_class,
    )
}

fn page_fixes_body(shell: &Shell) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let _ = shell;
    let face_events = crate::features::asx_face_events::recent_html(12);
    let crash_note = {
        let dir = crate::features::asx_crash_report::reports_dir();
        let newest = std::fs::read_dir(&dir)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path()
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x == "json")
            })
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                let modified = meta.modified().ok()?;
                Some((modified, e.file_name().to_string_lossy().into_owned()))
            })
            .max_by_key(|(t, _)| *t);
        match newest {
            Some((_, name)) => format!(
                "Newest Rust panic JSON: <code>{}</code> under <code>{}</code>.",
                html_escape_lite(&name),
                html_escape_lite(&dir.display().to_string())
            ),
            None => format!(
                "No Rust panic JSON under <code>{}</code> yet.",
                html_escape_lite(&dir.display().to_string())
            ),
        }
    };
    format!(
        r#"
<h1>Fixes</h1>
<p class="lead">Common Satellite problems and what to do. Face <code>{ver}</code>. Settings submenu — actions below open the same confirms as Settings → Privacy.</p>

<div class="card">
  <h3>Live face events (web process / memory)</h3>
  <p>YouTube closes are often <strong>WebKit / NVIDIA SIGSEGV</strong>, not Rust <code>panic!</code> — so the old crash-report dialog stays stale. Face events below update when a web process dies or is hard-killed.</p>
  <p class="mono">{crash_note}</p>
</div>
{face_events}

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
  <li><a href="asx://settings/features"><code>asx://settings/features</code></a> — all feature toggles</li>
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
        if *key == keys::FEATURE_READING_LIST || *key == keys::FEATURE_REMEMBER_CONTAINERS {
            continue;
        }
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
<p class="lead">Every product feature toggle (Settings → Features). <strong>{on_count}</strong> on / <strong>{off}</strong> off · <strong>{total}</strong> total across {group_count} groups. Alias: <code>asx://flags</code>.</p>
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
        "" | "features" => crate::features::asx_settings_chrome::page(shell, "features"),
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
    // Prefer complete ASX / checkout packs before legacy copper/games (often stale).
    vec![
        home.join(".local/share/asx-satellite/games"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../games"),
        data.join("addons").join("pkg").join("games"),
        PathBuf::from(dirs_data()).join("games"),
        home.join(".local/share/copper/games"),
    ]
}

pub(crate) fn resolve_game_id_public(raw: &str) -> String {
    resolve_game_id(raw)
}

fn resolve_game_id(raw: &str) -> String {
    match raw {
        "2048" => "g2048".into(),
        "t-rex" | "trex" | "dinosaur" | "block-runner" | "blockrunner" => "dino".into(),
        "space-invaders" | "spaceinvaders" => "invaders".into(),
        "tic-tac-toe" | "ttt" => "tictactoe".into(),
        "breakout" | "brick" => "breakout".into(),
        "connect-four" | "connectfour" | "c4" => "connect4".into(),
        "lights-out" | "lights" => "lightsout".into(),
        "rr" | "roulette" | "russian-roulette" => "russian_roulette".into(),
        other => other.to_string(),
    }
}

/// Heal incomplete packs: copy missing HTML (+ manifest) into the ASX share root
/// from any other known root (checkout / copper / addons). Prefer complete trees.
fn ensure_games_pack_complete() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let dest = home.join(".local/share/asx-satellite/games");
    let _ = std::fs::create_dir_all(&dest);

    // Best manifest = most game entries among roots that have one.
    let mut best: Option<(PathBuf, JsonValue, usize)> = None;
    for root in games_roots() {
        let manifest = root.join("manifest.json");
        let Ok(raw) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<JsonValue>(&raw) else {
            continue;
        };
        let n = v
            .get("games")
            .and_then(|g| g.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        if n == 0 {
            continue;
        }
        if best.as_ref().map(|(_, _, bn)| n > *bn).unwrap_or(true) {
            best = Some((root, v, n));
        }
    }
    let Some((_src_root, v, _)) = best else {
        return;
    };
    let dest_manifest = dest.join("manifest.json");
    if let Ok(body) = serde_json::to_string_pretty(&v) {
        let _ = std::fs::write(&dest_manifest, body);
    }
    let Some(arr) = v.get("games").and_then(|g| g.as_array()) else {
        return;
    };
    for g in arr {
        let file = match g.get("file").and_then(|x| x.as_str()) {
            Some(f) if !f.is_empty() => f,
            _ => continue,
        };
        let dest_file = dest.join(file);
        if dest_file.is_file() {
            continue;
        }
        // Search every root for this HTML and copy the first hit.
        for root in games_roots() {
            let src = root.join(file);
            if src.is_file() && src != dest_file {
                if let Some(parent) = dest_file.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if std::fs::copy(&src, &dest_file).is_ok() {
                    break;
                }
            }
        }
    }
}

fn find_games_pack() -> Option<(PathBuf, JsonValue)> {
    ensure_games_pack_complete();
    // Prefer the pack with the most *present* HTML files (avoids stale copper/? sizes).
    let mut best: Option<(PathBuf, JsonValue, usize)> = None;
    for root in games_roots() {
        let manifest = root.join("manifest.json");
        let Ok(raw) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<JsonValue>(&raw) else {
            continue;
        };
        let Some(arr) = v.get("games").and_then(|g| g.as_array()) else {
            continue;
        };
        let present = arr
            .iter()
            .filter(|g| {
                g.get("file")
                    .and_then(|x| x.as_str())
                    .map(|f| root.join(f).is_file())
                    .unwrap_or(false)
            })
            .count();
        if present == 0 {
            continue;
        }
        if best
            .as_ref()
            .map(|(_, _, bp)| present > *bp)
            .unwrap_or(true)
        {
            best = Some((root, v, present));
        }
    }
    best.map(|(r, v, _)| (r, v))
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
<p><a class="btn asx-back" href="asx://games" role="button">Back to Games Index</a></p>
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
<p><a class="btn asx-back" href="asx://games" role="button">Back to Games Index</a></p>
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
<p><a class="btn asx-back" href="asx://games" role="button">Back to Games Index</a></p>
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
<p><a class="btn asx-back" href="asx://games" role="button">Back to Games Index</a></p>
<h1>Unreadable</h1>
<p class="lead">Could not read <code>{path}</code>.</p>
"#,
                path = html_escape_lite(&path.display().to_string()),
            ),
        ),
    }
}

/// One Game Block: name, size, ASCII preview, description, Play — not a bare hyperlink row.
fn game_block_html(
    id: &str,
    name: &str,
    desc: &str,
    preview: &str,
    size_label: &str,
) -> (String, String) {
    let href = format!("asx://games/{id}");
    let needle = format!("{name} {id} {desc}").to_ascii_lowercase();
    let jump = format!(
        r##"<a href="#game-{id}">{name}</a>"##,
        id = html_escape_attr(id),
        name = html_escape_lite(name),
    );
    let block = format!(
        r##"<div class="card game-card game-block" id="game-{id}" data-search="{needle}">
  <h2>{name}</h2>
  <p class="mono">Size: {size}</p>
  <pre class="mono game-ascii" aria-hidden="true">{preview}</pre>
  <p>Description: {desc}</p>
  <p class="actions"><a class="btn primary" href="{href}">Play</a></p>
</div>"##,
        id = html_escape_attr(id),
        name = html_escape_lite(name),
        size = html_escape_lite(size_label),
        preview = html_escape_lite(preview),
        desc = html_escape_lite(desc),
        href = html_escape_attr(&href),
        needle = html_escape_attr(&needle),
    );
    (jump, block)
}

fn format_game_file_size(path: &std::path::Path) -> String {
    if let Ok(bytes) = std::fs::metadata(path).map(|m| m.len()) {
        return crate::features::asx_resources::format_pack_size(bytes);
    }
    // Stale pack root: look up the same filename in other known roots.
    if let Some(name) = path.file_name() {
        for root in games_roots() {
            let alt = root.join(name);
            if alt == path {
                continue;
            }
            if let Ok(bytes) = std::fs::metadata(&alt).map(|m| m.len()) {
                return crate::features::asx_resources::format_pack_size(bytes);
            }
        }
    }
    "missing".into()
}

fn page_games_index_from_pack(root: PathBuf, v: JsonValue) -> String {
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
    let mut games_html = String::new();
    let mut jump = String::new();
    let mut total: u64 = 0;
    for g in &arr {
        let id = g.get("id").and_then(|x| x.as_str()).unwrap_or("game");
        let name = g.get("name").and_then(|x| x.as_str()).unwrap_or(id);
        let desc = g
            .get("description")
            .and_then(|x| x.as_str())
            .unwrap_or("Offline waiting-room game.");
        let preview = g
            .get("preview")
            .and_then(|x| x.as_str())
            .unwrap_or("····");
        let file = g.get("file").and_then(|x| x.as_str()).unwrap_or("");
        let path = root.join(file);
        if let Ok(meta) = std::fs::metadata(&path) {
            total = total.saturating_add(meta.len());
        }
        let size = format_game_file_size(&path);
        let (j, block) = game_block_html(id, name, desc, preview, &size);
        jump.push_str(&j);
        games_html.push_str(&block);
    }
    let total_label = crate::features::asx_resources::format_pack_size(total);
    let root_s = root.display().to_string();
    let body = games_index_body_with_filter(
        &format!(
            r#"<p class="lead">Every game ships as a small HTML block — no Install step. Pack total <strong>{total}</strong> under <code>{root}</code>. Use the filter below to narrow this list.</p>"#,
            total = html_escape_lite(&total_label),
            root = html_escape_lite(&root_s),
        ),
        &jump,
        &games_html,
    );
    page_shell("Games", "games", &body)
}

fn page_games_index() -> String {
    // Prefer on-disk pack with ASCII Game Blocks. Remote catalog Install rows
    // looked like hyperlink lists and hid the visual pattern Alice wants.
    if let Some((root, v)) = find_games_pack() {
        return page_games_index_from_pack(root, v);
    }
    let body = r#"
<h1>Games</h1>
<p class="lead">No local games pack found. Expected <code>manifest.json</code> + HTML under <code>~/.local/share/asx-satellite/addons/pkg/games/</code> or the face <code>games/</code> checkout.</p>
<div class="card">
  <p class="mono">Type <code>asx://games</code> after the pack is present.</p>
</div>
"#;
    page_shell("Games", "games", body)
}

/// Soft/hard tools cache ceiling (1 GiB). Clear tools cache before more growth.
const TOOLS_CACHE_LIMIT_BYTES: u64 = 1_073_741_824;

/// Product tools catalog — `asx://tools`; calculator at `asx://tools/calculator` (alias `asx://calculator`).
fn page_tools(path: &str) -> String {
    let id = path.trim().trim_matches('/');
    match id {
        "" => page_tools_index(),
        "calculator" => page_tools_calculator(),
        "scorpion-review" => page_tools_scorpion_review(),
        "summarizer" => page_tools_pack("summarizer.html", "Summarizer"),
        "timer" => page_tools_pack("timer.html", "Timer"),
        "calendar" => page_tools_pack("calendar.html", "Calendar"),
        "sticky-notes" => page_tools_pack("sticky-notes.html", "Sticky Notes"),
        "alarm" => page_tools_pack("alarm.html", "Alarm Clock"),
        "mindmap" | "mind-map" => page_tools_pack("mindmap.html", "Mind Map"),
        "paint" => page_tools_pack("paint.html", "Paint"),
        "editor" => page_tools_pack("editor.html", "Rich Text Editor"),
        "viewer" | "document-viewer" => page_tools_pack("viewer.html", "Document Viewer"),
        "asist-seek" => page_tools_asist_seek(),
        other => page_shell(
            "Tools",
            "tools",
            &format!(
                r#"
<p><a class="btn asx-back" href="asx://tools" role="button">Back to Tools Index</a></p>
<h1>Coming</h1>
<p class="lead">No tool route for <code>{other}</code> yet. See the <a href="asx://tools">tools index</a>.</p>
"#,
                other = html_escape_lite(other),
            ),
        ),
    }
}

fn tools_pack_roots() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    vec![
        home.join(".local/share/asx-satellite/tools"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools"),
    ]
}

fn asist_seek_desktop_entry() -> PathBuf {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                .join(".local/share")
        });
    data_home.join("applications/asxseek-app.desktop")
}

fn launch_asist_seek(shell: &Shell) {
    let desktop_entry = asist_seek_desktop_entry();
    if !desktop_entry.is_file() {
        tracing::warn!(path = %desktop_entry.display(), "ASIST Seek desktop entry is not installed");
        shell.toast("ASIST Seek is not installed for this account");
        return;
    }

    match std::process::Command::new("gio")
        .arg("launch")
        .arg(&desktop_entry)
        .status()
    {
        Ok(status) if status.success() => shell.toast("ASIST Seek is opening"),
        Ok(status) => {
            tracing::error!(%status, path = %desktop_entry.display(), "gio could not launch ASIST Seek");
            shell.toast("ASIST Seek did not start; check the desktop launcher");
        }
        Err(error) => {
            tracing::error!(%error, path = %desktop_entry.display(), "could not invoke gio for ASIST Seek");
            shell.toast("Could not launch ASIST Seek");
        }
    }
}

fn page_tools_asist_seek() -> String {
    let desktop_entry = asist_seek_desktop_entry();
    let (status, detail) = if desktop_entry.is_file() {
        (
            "Installed",
            "Uses the ASIST desktop launcher installed for this account.",
        )
    } else {
        (
            "Not installed",
            "Install ASIST Seek and its desktop launcher to use this tool.",
        )
    };
    let body = format!(
        r#"
<p><a class="btn asx-back" href="asx://tools" role="button">Back to Tools Index</a></p>
<h1>ASIST Seek</h1>
<p class="lead">Local indexed file search, limited to folders you select in ASIST Seek.</p>
<div class="card">
  <p><strong>Status:</strong> {status}</p>
  <p>{detail}</p>
  <button type="button" class="primary" onclick="asx('launchAsistSeek')">Launch ASIST Seek</button>
</div>
"#,
        status = html_escape_lite(status),
        detail = html_escape_lite(detail),
    );
    page_shell("ASIST Seek", "tools", &body)
}

/// Heal / refresh tools pack: copy checkout HTML into the ASX share root when
/// missing or when the checkout copy is newer / different size (games-pack pattern).
fn ensure_tools_pack_complete() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let dest = home.join(".local/share/asx-satellite/tools");
    let _ = std::fs::create_dir_all(&dest);
    // Pack-only tool HTML files (not Construct-embedded pages).
    const PACK_FILES: &[&str] = &[
        "summarizer.html",
        "timer.html",
        "calendar.html",
        "sticky-notes.html",
        "alarm.html",
        "mindmap.html",
        "paint.html",
        "editor.html",
        "viewer.html",
    ];
    let checkout = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools");
    for file in PACK_FILES {
        let dest_file = dest.join(file);
        let checkout_file = checkout.join(file);
        if checkout_file.is_file() {
            let need_copy = match (std::fs::metadata(&checkout_file), std::fs::metadata(&dest_file))
            {
                (Ok(src), Ok(dst)) => {
                    src.len() != dst.len()
                        || src
                            .modified()
                            .ok()
                            .zip(dst.modified().ok())
                            .map(|(a, b)| a > b)
                            .unwrap_or(true)
                }
                (Ok(_), Err(_)) => true,
                _ => false,
            };
            if need_copy {
                let _ = std::fs::copy(&checkout_file, &dest_file);
            }
            continue;
        }
        if dest_file.is_file() {
            continue;
        }
        for root in tools_pack_roots() {
            let src = root.join(file);
            if src.is_file() && src != dest_file && std::fs::copy(&src, &dest_file).is_ok() {
                break;
            }
        }
    }
}

fn resolve_tools_pack_file(file: &str) -> Option<PathBuf> {
    ensure_tools_pack_complete();
    for root in tools_pack_roots() {
        let path = root.join(file);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

fn page_tools_pack(file: &str, title: &str) -> String {
    match resolve_tools_pack_file(file) {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(html) => html,
            Err(_) => page_shell(
                title,
                "tools",
                &format!(
                    r#"
<p><a class="btn asx-back" href="asx://tools" role="button">Back to Tools Index</a></p>
<h1>Unreadable</h1>
<p class="lead">Could not read <code>{path}</code>.</p>
"#,
                    path = html_escape_lite(&path.display().to_string()),
                ),
            ),
        },
        None => page_shell(
            title,
            "tools",
            &format!(
                r#"
<p><a class="btn asx-back" href="asx://tools" role="button">Back to Tools Index</a></p>
<h1>Missing pack</h1>
<p class="lead">No <code>{file}</code> under <code>~/.local/share/asx-satellite/tools/</code>. Relaunch after pack heal.</p>
"#,
                file = html_escape_lite(file),
            ),
        ),
    }
}

fn asx_share_root() -> PathBuf {
    copper_mcp::local_profiles::profile_data_root(None)
}

/// Paths this tool owns under the ASX share root (pack HTML, ledger, cache, tmp).
fn tool_owned_paths(id: &str) -> Vec<PathBuf> {
    let root = asx_share_root();
    let tools = root.join("tools");
    match id {
        "calculator" => vec![], // Construct HTML lives in the face ELF
        "scorpion-review" => vec![root.join("scorpion-review"), tools.join("scorpion-review")],
        "canvas" => vec![tools.join("canvas")], // board Yjs under copper/ is not tools-cache
        "pdf-suite" | "document-viewer" => {
            vec![root.join("pdf"), tools.join("pdf")]
        }
        other => vec![tools.join(other)],
    }
}

fn dir_size_bytes(path: &std::path::Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    if path.is_file() {
        return std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0u64;
    let Ok(walker) = std::fs::read_dir(path) else {
        return 0;
    };
    for entry in walker.flatten() {
        let p = entry.path();
        if p.is_dir() {
            total = total.saturating_add(dir_size_bytes(&p));
        } else if let Ok(meta) = entry.metadata() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn tool_disk_bytes(id: &str) -> u64 {
    tool_owned_paths(id)
        .iter()
        .map(|p| dir_size_bytes(p))
        .fold(0u64, u64::saturating_add)
}

fn tool_disk_label(id: &str) -> String {
    let n = tool_disk_bytes(id);
    if n == 0 {
        "—".into()
    } else {
        crate::features::asx_resources::format_pack_size(n)
    }
}

/// Aggregate tools disk under share: `tools/` + `pdf/` + `scorpion-review/` (not games/FMS).
fn tools_aggregate_disk_bytes() -> u64 {
    let root = asx_share_root();
    ["tools", "pdf", "scorpion-review"]
        .iter()
        .map(|name| dir_size_bytes(&root.join(name)))
        .fold(0u64, u64::saturating_add)
}

fn tools_cache_clear_paths() -> Vec<PathBuf> {
    let root = asx_share_root();
    vec![
        root.join("tools").join("cache"),
        root.join("tools").join("tmp"),
        root.join("pdf").join("cache"),
        root.join("pdf").join("tmp"),
        root.join("scorpion-review").join("cache"),
        root.join("scorpion-review").join("tmp"),
    ]
}

fn clear_tools_cache_dirs() -> u64 {
    let mut removed = 0u64;
    for path in tools_cache_clear_paths() {
        if !path.exists() {
            continue;
        }
        let before = dir_size_bytes(&path);
        let _ = std::fs::remove_dir_all(&path);
        let _ = std::fs::create_dir_all(&path);
        removed = removed.saturating_add(before);
    }
    removed
}

fn ask_clear_tools_cache(shell: &Shell) {
    crate::features::settings::confirm(
        shell,
        "Clear tools cache?",
        "Deletes tool temp/cache folders under ~/.local/share/asx-satellite/tools|pdf|scorpion-review (cache/ and tmp/ only). Games pack, FMS library, profiles, and canvas boards stay.",
        "Clear tools cache",
        |s| {
            let n = clear_tools_cache_dirs();
            let label = crate::features::asx_resources::format_pack_size(n);
            s.toast(&format!("Tools cache cleared ({label})"));
            show_asx_in_active(&s, "asx://tools");
        },
    );
}

/// One Tools card — emoji + title + muted desc + Open/Coming badge + size + full-width CTA.
/// Open only when `href` is Some (route actually works today). No ASCII art.
fn tool_tile_html(
    id: &str,
    icon: &str,
    name: &str,
    desc: &str,
    size_label: &str,
    href: Option<&str>,
) -> String {
    let needle = format!("{name} {id} {desc}").to_ascii_lowercase();
    let open = href.is_some();
    let badge = if open {
        r##"<span class="tool-status open" aria-label="Status Open">Open</span>"##
    } else {
        r##"<span class="tool-status coming" aria-label="Status Coming">Coming</span>"##
    };
    let cta = if let Some(u) = href {
        format!(
            r##"<a class="btn primary tool-cta" href="{href}" aria-label="Open {name}">Open →</a>"##,
            href = html_escape_attr(u),
            name = html_escape_attr(name),
        )
    } else {
        format!(
            r##"<span class="btn disabled tool-cta" aria-disabled="true" aria-label="{name} Coming Soon">Coming Soon</span>"##,
            name = html_escape_attr(name),
        )
    };
    format!(
        r##"<article class="tool-tile" id="tool-{id}" data-search="{needle}">
  <div class="tool-icon" aria-hidden="true">{icon}</div>
  <h2 class="tool-title">{name} {badge}</h2>
  <p class="tool-desc">{desc}</p>
  <p class="tool-meta">Size: {size}</p>
  {cta}
</article>"##,
        id = html_escape_attr(id),
        icon = html_escape_lite(icon),
        name = html_escape_lite(name),
        badge = badge,
        desc = html_escape_lite(desc),
        size = html_escape_lite(size_label),
        needle = html_escape_attr(&needle),
        cta = cta,
    )
}

fn page_tools_index() -> String {
    // Card grid (Games/Settings chrome). Roulette stays on Games only.
    // Open = route works today; Coming = not implemented yet.
    ensure_tools_pack_complete();
    struct ToolEnt {
        id: &'static str,
        icon: &'static str,
        name: &'static str,
        desc: &'static str,
        href: Option<&'static str>,
    }
    let tools: &[ToolEnt] = &[
        ToolEnt {
            id: "stars",
            icon: "⭐",
            name: "Stars",
            desc: "Virtual file shortcuts in stars.json — not FMS, not Ctrl+D Star System.",
            href: Some("asx://stars"),
        },
        ToolEnt {
            id: "calculator",
            icon: "🧮",
            name: "Calculator",
            desc: "Offline basic + scientific keys. Alias asx://calculator.",
            href: Some("asx://tools/calculator"),
        },
        ToolEnt {
            id: "asist-seek",
            icon: "🔎",
            name: "ASIST Seek",
            desc: "Open local indexed file search scoped to folders you choose.",
            href: Some("asx://tools/asist-seek"),
        },
        ToolEnt {
            id: "summarizer",
            icon: "📝",
            name: "Summarizer",
            desc: "Extractive TF-IDF summarization — works offline, no LLM. Ported from ASX Satellite Rust.",
            href: Some("asx://tools/summarizer"),
        },
        ToolEnt {
            id: "scorpion-review",
            icon: "🦂",
            name: "Alison Scorpion Review",
            desc: "Paste-and-lint: hedges, [Ex. N] anchors, chrono cues. Structural gates only — no LLM.",
            href: Some("asx://tools/scorpion-review"),
        },
        ToolEnt {
            id: "canvas",
            icon: "🖼️",
            name: "Canvas",
            desc: "Whiteboard sketch (copper://canvas). Raster Paint is still coming.",
            href: Some("copper://canvas"),
        },
        ToolEnt {
            id: "pdf-suite",
            icon: "📄",
            name: "PDF Suite",
            desc: "P1 organize pending — nine sub-routes (~111 tools). Not built this cut.",
            href: None,
        },
        ToolEnt {
            id: "document-viewer",
            icon: "📑",
            name: "Document viewer",
            desc: "PDF.js viewer (CDN). View / zoom / thumbs / find. Pack-only.",
            href: Some("asx://tools/viewer"),
        },
        ToolEnt {
            id: "rich-text",
            icon: "✍️",
            name: "Rich text editor",
            desc: "Quill editor (CDN). Save HTML / MD / print-PDF. Pack-only.",
            href: Some("asx://tools/editor"),
        },
        ToolEnt {
            id: "paint",
            icon: "🎨",
            name: "Paint",
            desc: "Fabric.js canvas paint (CDN). Brush, shapes, undo, PNG/JSON. Pack-only.",
            href: Some("asx://tools/paint"),
        },
        ToolEnt {
            id: "deck",
            icon: "📽️",
            name: "DeckForge",
            desc: "Presentation editor — needs pptx crate (Rust).",
            href: None,
        },
        ToolEnt {
            id: "calendar",
            icon: "📅",
            name: "Calendar",
            desc: "Month grid + local events. Pack-only.",
            href: Some("asx://tools/calendar"),
        },
        ToolEnt {
            id: "sticky-notes",
            icon: "🗒️",
            name: "Sticky notes",
            desc: "Local sticky cards (localStorage). Pack-only.",
            href: Some("asx://tools/sticky-notes"),
        },
        ToolEnt {
            id: "alarm",
            icon: "⏰",
            name: "Alarm clock",
            desc: "Local alarms + Web Audio + notify. Pack-only.",
            href: Some("asx://tools/alarm"),
        },
        ToolEnt {
            id: "timer",
            icon: "⏱",
            name: "Timer",
            desc: "Countdown + elapsed. Pack-only HTML; Web Audio beep; localStorage last countdown.",
            href: Some("asx://tools/timer"),
        },
        ToolEnt {
            id: "audio-recorder",
            icon: "🎙️",
            name: "Audio recorder",
            desc: "Needs rodio/cpal (Rust).",
            href: None,
        },
        ToolEnt {
            id: "screen-recorder",
            icon: "🖥️",
            name: "Screen recorder",
            desc: "Needs Wayland/X11 capture crate (Rust).",
            href: None,
        },
        ToolEnt {
            id: "lynx",
            icon: "🌐",
            name: "Lynx",
            desc: "Needs second WebView (Rust).",
            href: None,
        },
        ToolEnt {
            id: "mind-map",
            icon: "🧠",
            name: "Mind map",
            desc: "Markdown → D3 tree (CDN). Pack-only.",
            href: Some("asx://tools/mindmap"),
        },
        ToolEnt {
            id: "notebook",
            icon: "📓",
            name: "Notebook",
            desc: "Needs gemini-rust + Smol Server (Rust).",
            href: None,
        },
        ToolEnt {
            id: "coder",
            icon: "💻",
            name: "Coder",
            desc: "Needs portable-pty + LSP (Rust).",
            href: None,
        },
    ];

    let mut tiles = String::new();
    let mut open_n = 0u32;
    let mut coming_n = 0u32;
    let mut total_bytes = 0u64;
    for t in tools {
        let bytes = tool_disk_bytes(t.id);
        total_bytes = total_bytes.saturating_add(bytes);
        let size = if t.id == "asist-seek" {
            "Installed desktop app".to_string()
        } else {
            tool_disk_label(t.id)
        };
        if t.href.is_some() {
            open_n += 1;
        } else {
            coming_n += 1;
        }
        tiles.push_str(&tool_tile_html(t.id, t.icon, t.name, t.desc, &size, t.href));
    }

    let aggregate = tools_aggregate_disk_bytes();
    let total_label = if total_bytes == 0 {
        "—".into()
    } else {
        crate::features::asx_resources::format_pack_size(total_bytes)
    };
    let agg_display = if aggregate == 0 {
        "0 B".to_string()
    } else {
        crate::features::asx_resources::format_pack_size(aggregate)
    };
    let over_limit = aggregate >= TOOLS_CACHE_LIMIT_BYTES;
    let strip = if over_limit {
        format!(
            r##"<div class="tools-strip alert" role="alert">
  <p class="tools-strip-copy">Tools disk <strong>{used}</strong> of 1&nbsp;GB — cache full. Clear temp/cache under tools|pdf|scorpion-review (games/FMS untouched).</p>
  <button type="button" class="primary" onclick="asx('clearToolsCache')" aria-label="Clear tools cache">Clear cache</button>
</div>"##,
            used = html_escape_lite(&agg_display),
        )
    } else {
        format!(
            r##"<div class="tools-strip">
  <p class="tools-strip-copy">Tools disk <strong>{used}</strong> of 1&nbsp;GB · pack total <strong>{total}</strong> · Open {open} · Coming {coming}</p>
  <button type="button" onclick="asx('clearToolsCache')" aria-label="Clear tools cache">Clear cache</button>
</div>"##,
            used = html_escape_lite(&agg_display),
            total = html_escape_lite(&total_label),
            open = open_n,
            coming = coming_n,
        )
    };

    let mut body = String::new();
    body.push_str(
        r##"
<h1>Tools</h1>
<p class="lead">Card grid matching Games/Settings chrome. <strong>Open</strong> means the route works today; <strong>Coming</strong> is not implemented yet. Russian Roulette stays on <a href="asx://games">asx://games</a>.</p>
"##,
    );
    body.push_str(&strip);
    body.push_str(
        r##"
<input class="search-live" id="tools-filter" type="search" placeholder="Live filter tools…" autocomplete="off" aria-label="Filter tools" />
<div class="tools-grid" id="tools-grid">
"##,
    );
    body.push_str(&tiles);
    body.push_str(
        r##"
</div>
<script>
(function(){
  var q=document.getElementById('tools-filter');
  if(!q) return;
  function apply(){
    var n=(q.value||'').trim().toLowerCase();
    document.querySelectorAll('.tool-tile').forEach(function(c){
      var hay=c.getAttribute('data-search')||'';
      c.hidden = n && hay.indexOf(n) < 0;
    });
  }
  q.addEventListener('input', apply);
})();
</script>
"##,
    );
    page_shell("Tools", "tools", &body)
}

fn page_tools_calculator() -> String {
    let body = r#"
<p><a class="btn asx-back" href="asx://tools" role="button">Back to Tools Index</a></p>
<h1>Calculator</h1>
<p class="lead">Basic + scientific modes — offline HTML, zero extra crates.</p>
<div class="card">
  <p>
    <label><input type="radio" name="mode" value="basic" checked> Basic</label>
    &nbsp;
    <label><input type="radio" name="mode" value="sci"> Scientific</label>
  </p>
  <input id="calc-in" type="text" inputmode="decimal" autocomplete="off" spellcheck="false"
    style="width:100%;max-width:28rem;font-size:1.35rem;padding:0.5rem;margin:0.5rem 0" />
  <div id="calc-keys"></div>
  <p id="calc-out" class="mono" style="min-height:1.5rem;margin-top:0.75rem"></p>
  <p style="margin-top:0.75rem">
    <button type="button" class="btn" id="calc-save">Save tape</button>
    <button type="button" class="btn" id="calc-clear-tape">Clear tape</button>
  </p>
  <pre id="calc-tape" class="mono" style="white-space:pre-wrap;margin-top:0.5rem;min-height:3rem;max-height:12rem;overflow:auto"></pre>
</div>
<script>
(function(){
  var inp=document.getElementById('calc-in');
  var out=document.getElementById('calc-out');
  var keys=document.getElementById('calc-keys');
  var tapeEl=document.getElementById('calc-tape');
  var TAPE_KEY='asx_calc_tape_v1';
  var mode='basic';
  var tape=[];
  try{tape=JSON.parse(localStorage.getItem(TAPE_KEY)||'[]');}catch(e){tape=[];}
  if(!Array.isArray(tape)) tape=[];
  function showTape(){tapeEl.textContent=tape.length?tape.join('\\n'):'(empty tape)';}
  function pushTape(line){
    tape.push(line);
    if(tape.length>200) tape=tape.slice(-200);
    try{localStorage.setItem(TAPE_KEY,JSON.stringify(tape));}catch(e){}
    showTape();
  }
  function render(){
    var basic=['7','8','9','/','4','5','6','*','1','2','3','-','0','.','=','+','C','⌫'];
    var sci=['sin','cos','tan','log','ln','√','^','π','e','(',')'].concat(basic);
    var list=mode==='sci'?sci:basic;
    keys.innerHTML='';
    keys.style.display='grid';
    keys.style.gridTemplateColumns='repeat(4, minmax(3rem, 1fr))';
    keys.style.gap='0.35rem';
  list.forEach(function(k){
      var b=document.createElement('button');
      b.type='button';
      b.textContent=k;
      b.className='btn';
      b.style.padding='0.55rem';
      b.onclick=function(){
        if(k==='C'){inp.value='';out.textContent='';return;}
        if(k==='⌫'){inp.value=inp.value.slice(0,-1);return;}
        if(k==='='){try{
          var exprRaw=inp.value;
          var expr=exprRaw.replace(/π/g,'Math.PI').replace(/√/g,'Math.sqrt').replace(/\^/g,'**')
            .replace(/sin/g,'Math.sin').replace(/cos/g,'Math.cos').replace(/tan/g,'Math.tan')
            .replace(/log/g,'Math.log10').replace(/ln/g,'Math.log');
          var v=Function('"use strict";return ('+expr+')')();
          out.textContent=String(v);
          pushTape(exprRaw+' = '+v);
        }catch(e){out.textContent='Error';}
        return;}
        inp.value+=k;
      };
      keys.appendChild(b);
    });
  }
  document.querySelectorAll('input[name=mode]').forEach(function(r){
    r.onchange=function(){mode=r.value;render();};
  });
  document.getElementById('calc-save').onclick=function(){
    var text=tape.length?tape.join('\\n'):'(empty)';
    var blob=new Blob([text+'\\n'],{type:'text/plain'});
    var a=document.createElement('a');
    a.href=URL.createObjectURL(blob);
    a.download='calculator-tape.txt';
    a.click();
    URL.revokeObjectURL(a.href);
  };
  document.getElementById('calc-clear-tape').onclick=function(){
    tape=[];
    try{localStorage.removeItem(TAPE_KEY);}catch(e){}
    showTape();
  };
  render();
  showTape();
})();
</script>
"#;
    page_shell("Calculator", "tools", body)
}

fn page_tools_scorpion_review() -> String {
    let body = r#"
<p><a class="btn asx-back" href="asx://tools" role="button">Back to Tools Index</a></p>
<h1>Alison Scorpion Review</h1>
<p class="lead">Deterministic legal drafting linter — CPU regex only, no LLM. Paste motion paragraphs or demand-letter text; output uses Scorpion voice (<strong>INCOMPLETE</strong> vs <strong>VERIFIED</strong> for these structural checks only).</p>
<div class="card">
  <label for="sr-in"><strong>Text</strong></label>
  <textarea id="sr-in" rows="14" style="width:100%;max-width:48rem;font-family:inherit;padding:0.5rem"
    placeholder="Paste draft text here…"></textarea>
  <p style="margin-top:0.75rem">
    <button type="button" class="btn" id="sr-run">Run review</button>
    <button type="button" class="btn" id="sr-save-draft">Save draft</button>
    <button type="button" class="btn" id="sr-save-report">Save report</button>
    <button type="button" class="btn" id="sr-clear">Clear</button>
  </p>
  <pre id="sr-out" class="mono" style="white-space:pre-wrap;margin-top:1rem;min-height:6rem"></pre>
</div>
<p class="muted mono">Tier1 hedge lexicon · unclassifiable modals → epistemic (conservative) · exhibit <code>[Ex. N]</code> · chrono dates · boolean <code>INCOMPLETE</code>/<code>VERIFIED</code> only (Rule 1). Runs append to <code>~/.local/share/asx-satellite/scorpion-review/review-runs.jsonl</code> (O_APPEND+fsync). Ed25519 checkpoints: not shipped.</p>
<script>
(function(){
  var TIER1=/\b(perhaps|maybe|possibly|might|could\b|appears?\s+to|seems?\s+to|may\s+have|allegedly|reportedly|approximately|arguably|it\s+is\s+believed|we\s+believe|in\s+our\s+view|suggests?\s+that|likely|presumably|ostensibly|purportedly|somewhat|i\s+think|i\s+believe|it\s+seems)\b/gi;
  var EPISTEMIC=/\b(may|can|could|would|should|might)\b/gi;
  var EXEMPT=/\[SV65H:EXEMPT[^\]]*\]|\/\/\s*scorpion:allow\b/gi;
  var EXH=/(\[Ex\.\s*\d+\]|\bExhibit\s+\d+\b)/gi;
  var DATE=/\b(January|February|March|April|May|June|July|August|September|October|November|December)\s+\d{1,2},?\s+\d{4}\b|\b\d{1,2}\/\d{1,2}\/\d{2,4}\b|\b\d{4}-\d{2}-\d{2}\b/gi;
  var CHRONO=/\b(on|before|after|during|when|dated|as\s+of)\b/i;
  function sentences(t){
    return t.split(/(?<=[.!?])\s+/).map(function(s){return s.trim();}).filter(Boolean);
  }
  function lineOf(text, idx){
    return text.slice(0, idx).split(/\n/).length;
  }
  function sha256hex(s){
    var enc=new TextEncoder().encode(s);
    return crypto.subtle.digest('SHA-256',enc).then(function(buf){
      return 'sha256:'+Array.from(new Uint8Array(buf)).map(function(b){return b.toString(16).padStart(2,'0')}).join('');
    });
  }
  function run(){
    var raw=(document.getElementById('sr-in').value||'').trim();
    var out=document.getElementById('sr-out');
    if(!raw){out.textContent='HOLD: empty input — paste record-backed draft text.';return;}
    var findings=[];
    var incomplete=false;
    var m, tier1=[], epistemic=[];
    TIER1.lastIndex=0;
    while((m=TIER1.exec(raw))!==null){tier1.push({word:m[0], line:lineOf(raw,m.index)});}
    EPISTEMIC.lastIndex=0;
    while((m=EPISTEMIC.exec(raw))!==null){
      if(TIER1.test(m[0])){TIER1.lastIndex=0;continue;}
      TIER1.lastIndex=0;
      epistemic.push({word:m[0], line:lineOf(raw,m.index)});
    }
    if(tier1.length){
      incomplete=true;
      tier1.forEach(function(h){
        findings.push('TIER1_HEDGE line '+h.line+': “'+h.word+'” — record anchor or HOLD.');
      });
    }
    if(epistemic.length){
      incomplete=true;
      epistemic.forEach(function(h){
        findings.push('EPISTEMIC_MODAL line '+h.line+': “'+h.word+'” — conservative hedge flag (no silent suppress).');
      });
    }
  var exemptHits=[];
    EXEMPT.lastIndex=0;
    while((m=EXEMPT.exec(raw))!==null){exemptHits.push(m[0]);}
    if(exemptHits.length){
      findings.push('EXEMPT_MARKER: '+exemptHits.length+' marker(s) present — auto ledger for exempt paths NOT shipped; do not treat as VERIFIED.');
      incomplete=true;
    }
    var exhibits=[];
    EXH.lastIndex=0;
    while((m=EXH.exec(raw))!==null){exhibits.push(m[0]);}
    var seenEx={};
    exhibits=exhibits.filter(function(x){if(seenEx[x])return false;seenEx[x]=1;return true;});
    sentences(raw).forEach(function(sent,i){
      if(sent.length<28) return;
      if(/^(WHEREAS|NOW,|IT IS|SECTION|ARTICLE|\d+\.)/i.test(sent)) return;
      var hasEx=EXH.test(sent); EXH.lastIndex=0;
      var looksFactual=/\b(is|was|were|did|denied|admitted|failed|violated|shall|must)\b/i.test(sent);
      if(looksFactual && !hasEx){
        incomplete=true;
        findings.push('EXHIBIT line ~'+(i+1)+': factual sentence without [Ex. N] / Exhibit N — '+sent.slice(0,120)+(sent.length>120?'…':''));
      }
      if(CHRONO.test(sent)){
        var hasDate=DATE.test(sent); DATE.lastIndex=0;
        if(!hasDate){
          incomplete=true;
          findings.push('CHRONO line ~'+(i+1)+': temporal cue without calendar date — '+sent.slice(0,100)+(sent.length>100?'…':''));
        }
      }
    });
    var verdict=incomplete?'INCOMPLETE':'VERIFIED';
    var recordLine=exhibits.length
      ? 'THE RECORD SHOWS exhibit anchors: '+exhibits.join(', ')+'.'
      : 'HOLD: no exhibit anchors detected in paste — SV65H needs RECORD support.';
    if(!exhibits.length) incomplete=true;
    if(incomplete) verdict='INCOMPLETE';
    var block=[
      'ALISON SCORPION REVIEW — deterministic linter (no LLM)',
      'VERDICT: '+verdict+' (boolean gate; structural checks only)',
      'STATUS: incomplete draft ≠ filed; divergent ≠ filed (Rule 1)',
      '---',
      recordLine,
      '---',
      findings.length ? 'FINDINGS:\n'+findings.join('\n') : 'FINDINGS: none on Tier1 / epistemic / exhibit / chrono rules.',
      '---',
      'Missing law, missing record, or failed match = 0.',
      'Litigation success rates: UNMEASURED (no N≥20 case record in tree).'
    ].join('\n');
    out.textContent=block;
    sha256hex(raw).then(function(hash){
      try{asx('scorpionReview',{verdict:verdict,tier1_hedge_hits:tier1.length,epistemic_modal_hits:epistemic.length,findings_count:findings.length,exhibit_anchors:exhibits.length,input_sha256:hash,detail:{exempt_markers:exemptHits.length}});}catch(e){out.textContent=block+'\n---\nLEDGER: append failed ('+e+').';}
    });
  }
  function downloadText(name, text){
    var blob=new Blob([text||''],{type:'text/plain;charset=utf-8'});
    var a=document.createElement('a');
    a.href=URL.createObjectURL(blob);
    a.download=name;
    a.click();
    URL.revokeObjectURL(a.href);
  }
  document.getElementById('sr-run').onclick=run;
  document.getElementById('sr-save-draft').onclick=function(){
    var raw=document.getElementById('sr-in').value||'';
    if(!raw.trim()){document.getElementById('sr-out').textContent='HOLD: empty draft — nothing to save.';return;}
    downloadText('scorpion-review-draft.txt', raw);
  };
  document.getElementById('sr-save-report').onclick=function(){
    var report=document.getElementById('sr-out').textContent||'';
    var draft=document.getElementById('sr-in').value||'';
    if(!report.trim()&&!draft.trim()){document.getElementById('sr-out').textContent='HOLD: run review or paste draft first.';return;}
    var body=['=== DRAFT ===', draft, '', '=== REPORT ===', report||'(no report yet — click Run review)','']
      .join('\\n');
    downloadText('scorpion-review-report.txt', body);
  };
  document.getElementById('sr-clear').onclick=function(){
    document.getElementById('sr-in').value='';
    document.getElementById('sr-out').textContent='';
  };
})();
</script>
"#;
    page_shell("Alison Scorpion Review", "tools", body)
}

fn games_index_body_with_filter(lead_and_actions: &str, jump: &str, games_html: &str) -> String {
    format!(
        r#"
<h1>Games</h1>
<div id="games-dl" class="games-dl" hidden>
  <div class="games-dl-label" id="games-dl-label">Checking games…</div>
  <progress id="games-dl-bar" max="1" value="0"></progress>
</div>
{lead}
<input class="search-live" id="games-filter" type="search" placeholder="Live filter games…" autocomplete="off" />
<h2 class="sec">Jump</h2>
<nav class="jump" id="games-jump">{jump}</nav>
{games}
<p class="mono"><a href="asx://games">asx://games</a></p>
<script>
(function(){{
  var q=document.getElementById('games-filter');
  if(q){{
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
  }}
  // Verify every catalog game file; redownload missing from asx-resources.
  try {{ asx('healGames',{{}}); }} catch (e) {{}}
}})();
</script>
"#,
        lead = lead_and_actions,
        jump = jump,
        games = games_html,
    )
}

/// Dashboard Construct — distinct from Stats (`asx://stats`).
fn page_dashboard(_shell: &Shell) -> String {
    page_dashboard_static()
}

fn page_dashboard_static() -> String {
    let body = r#"
<h1>Dashboard</h1>
<p class="lead">Satellite Construct hub. Session and hardware live on <a href="asx://stats"><code>asx://stats</code></a>. Home / Alt+Home still open Stats.</p>
<div class="card">
  <ul class="plain">
    <li><a href="asx://stats"><code>asx://stats</code></a> — Session · Hardware</li>
    <li><a href="asx://quick-links"><code>asx://quick-links</code></a> — every <code>asx://</code> route</li>
    <li><a href="asx://settings"><code>asx://settings</code></a> — preference toggles</li>
    <li><a href="asx://tools"><code>asx://tools</code></a> — built-in utilities</li>
    <li><a href="asx://stars"><code>asx://stars</code></a> — virtual file shortcuts (not File Cabinet)</li>
    <li><a href="asx://games"><code>asx://games</code></a> — games pack</li>
    <li><a href="asx://about"><code>asx://about</code></a> — Alison Scorpion</li>
    <li><a href="asx://constitution"><code>asx://constitution</code></a> — ASXCAIC charter (pack-only)</li>
    <li><a href="asx://disclaimer"><code>asx://disclaimer</code></a> — Disclaimer &amp; Safety Contract (pack-only)</li>
  </ul>
</div>
"#;
    page_shell("Dashboard", "dashboard", body)
}

/// Construct page: every known `asx://` route with Open + Copy (foot Quick Links).
fn page_quick_links(shell: &Shell) -> String {
    let mut rows = chrome_catalog(shell);
    // Aliases first (not always in catalog as separate destinations).
    let aliases: [(String, String, String); 7] = [
        (
            "Quick Links".into(),
            "This page".into(),
            "asx://quick-links".into(),
        ),
        (
            "Home (alias)".into(),
            "→ asx://stats".into(),
            "asx://home".into(),
        ),
        (
            "Overview (alias)".into(),
            "→ asx://stats".into(),
            "asx://overview".into(),
        ),
        (
            "Calculator (alias)".into(),
            "→ asx://tools/calculator".into(),
            "asx://calculator".into(),
        ),
        (
            "Flags (alias)".into(),
            "→ asx://settings/features".into(),
            "asx://flags".into(),
        ),
        (
            "VPS (alias)".into(),
            "→ asx://settings/vps".into(),
            "asx://vps".into(),
        ),
        (
            "Hardware (alias)".into(),
            "→ asx://stats/hardware".into(),
            "asx://hardware".into(),
        ),
    ];
    for a in aliases.into_iter().rev() {
        rows.insert(0, a);
    }
    // Deduplicate by URL (keep first).
    let mut seen = std::collections::HashSet::<String>::new();
    rows.retain(|(_, _, url)| {
        if !url.starts_with("asx://") {
            return false;
        }
        seen.insert(url.clone())
    });
    rows.sort_by(|a, b| {
        a.2.to_ascii_lowercase()
            .cmp(&b.2.to_ascii_lowercase())
            .then_with(|| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()))
    });

    let mut list = String::new();
    for (title, detail, url) in &rows {
        let t = html_escape_lite(title);
        let d = html_escape_lite(detail);
        let u = html_escape_lite(url);
        let q_attr = html_escape_attr(&format!("{title} {detail} {url}"));
        let u_attr = html_escape_attr(url);
        list.push_str(&format!(
            r#"<div class="card ql-row" data-q="{q_attr}">
  <div class="ql-main">
    <strong>{t}</strong>
    <div class="mono"><code>{u}</code></div>
    <p class="muted" style="margin:0.35rem 0 0">{d}</p>
  </div>
  <div class="ql-actions">
    <a class="btn" href="{u_attr}">Open</a>
    <button type="button" class="btn" data-copy="{u_attr}">Copy</button>
  </div>
</div>
"#,
            q_attr = q_attr,
            t = t,
            d = d,
            u = u,
            u_attr = u_attr,
        ));
    }
    let n = rows.len();
    let body = format!(
        r#"
<h1>Quick Links</h1>
<p class="lead">Every <code>asx://</code> Construct route — Open in this tab, or Copy the address. Foot button: left of Dashboard.</p>
<input class="search-live" id="ql-filter" type="search" placeholder="Filter links…" autocomplete="off" />
<p class="muted mono" id="ql-count">{n} routes</p>
<div id="ql-list">{list}</div>
<script>
(function(){{
  var q=document.getElementById('ql-filter');
  var list=document.getElementById('ql-list');
  var count=document.getElementById('ql-count');
  function apply(){{
    var needle=(q.value||'').trim().toLowerCase();
    var shown=0;
    list.querySelectorAll('.ql-row').forEach(function(row){{
      var hay=(row.getAttribute('data-q')||'').toLowerCase();
      var ok=!needle||hay.indexOf(needle)>=0;
      row.hidden=!ok;
      if(ok) shown++;
    }});
    count.textContent=shown+' route'+(shown===1?'':'s');
  }}
  q.addEventListener('input', apply);
  list.addEventListener('click', function(ev){{
    var b=ev.target.closest('[data-copy]');
    if(!b) return;
    var url=b.getAttribute('data-copy')||'';
    function done(ok){{
      var prev=b.textContent;
      b.textContent=ok?'Copied':'Copy failed';
      setTimeout(function(){{ b.textContent=prev; }}, 1200);
    }}
    if(navigator.clipboard&&navigator.clipboard.writeText){{
      navigator.clipboard.writeText(url).then(function(){{ done(true); }}).catch(function(){{ done(false); }});
    }} else {{
      try {{
        var ta=document.createElement('textarea');
        ta.value=url; document.body.appendChild(ta); ta.select();
        done(document.execCommand('copy'));
        document.body.removeChild(ta);
      }} catch(e) {{ done(false); }}
    }}
  }});
}})();
</script>
<style>
.ql-row {{ display:flex; gap:1rem; align-items:flex-start; justify-content:space-between; flex-wrap:wrap; }}
.ql-main {{ flex:1; min-width:14rem; }}
.ql-actions {{ display:flex; gap:0.45rem; flex-shrink:0; align-items:center; }}
.ql-actions .btn {{ margin:0; }}
.muted {{ color:var(--muted); font-size:0.9rem; }}
</style>
"#,
        n = n,
        list = list,
    );
    page_shell("Quick Links", "quick-links", &body)
}

/// Catalog rows for Construct live search (title, detail, url).
pub fn chrome_catalog(shell: &Shell) -> Vec<(String, String, String)> {
    let mut rows: Vec<(String, String, String)> = vec![
        (
            "Quick Links".into(),
            "Directory of asx:// routes".into(),
            "asx://quick-links".into(),
        ),
        ("Settings".into(), "All preference toggles".into(), "asx://settings".into()),
        (
            "Accounts".into(),
            "Local user accounts".into(),
            "asx://settings/accounts".into(),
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
        (
            "Tools".into(),
            "Built-in utilities catalog".into(),
            "asx://tools".into(),
        ),
        (
            "Stars".into(),
            "Virtual file shortcuts (stars.json; not FMS)".into(),
            "asx://stars".into(),
        ),
        (
            "Calculator".into(),
            "Basic + scientific".into(),
            "asx://tools/calculator".into(),
        ),
        (
            "ASIST Seek".into(),
            "Scoped local indexed file search".into(),
            "asx://tools/asist-seek".into(),
        ),
        (
            "Alison Scorpion Review".into(),
            "Hedge + exhibit + date linter".into(),
            "asx://tools/scorpion-review".into(),
        ),
        (
            "Timer".into(),
            "Countdown + elapsed".into(),
            "asx://tools/timer".into(),
        ),
        (
            "Calendar".into(),
            "Month grid + local events".into(),
            "asx://tools/calendar".into(),
        ),
        (
            "Sticky notes".into(),
            "Local sticky cards".into(),
            "asx://tools/sticky-notes".into(),
        ),
        (
            "Alarm".into(),
            "Local alarms".into(),
            "asx://tools/alarm".into(),
        ),
        (
            "Mind map".into(),
            "Markdown → D3 tree".into(),
            "asx://tools/mindmap".into(),
        ),
        (
            "Paint".into(),
            "Fabric.js canvas".into(),
            "asx://tools/paint".into(),
        ),
        (
            "Rich text editor".into(),
            "Quill editor".into(),
            "asx://tools/editor".into(),
        ),
        (
            "Document viewer".into(),
            "PDF.js viewer".into(),
            "asx://tools/viewer".into(),
        ),
        (
            "Dashboard".into(),
            "Construct hub".into(),
            "asx://dashboard".into(),
        ),
        ("Stats".into(), "Session + hardware".into(), "asx://stats".into()),
        (
            "Settings › Features".into(),
            "Feature toggles".into(),
            "asx://settings/features".into(),
        ),
        (
            "Settings › Fixes".into(),
            "Known traps".into(),
            "asx://settings/fixes".into(),
        ),
        (
            "Settings › Accessibility".into(),
            "Aa strip, Force dark (ASX theme), scroll".into(),
            "asx://settings/accessibility".into(),
        ),
        (
            "Stats › Hardware".into(),
            "Host facts".into(),
            "asx://stats/hardware".into(),
        ),
        (
            "About › Alison Scorpion".into(),
            "Brand about".into(),
            "asx://about".into(),
        ),
        (
            "Constitution".into(),
            "ASXCAIC public charter (pack-only)".into(),
            "asx://constitution".into(),
        ),
        (
            "Disclaimer".into(),
            "Safety contract companion (pack-only)".into(),
            "asx://disclaimer".into(),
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
        if p.id == "about" {
            continue;
        }
        let url = format!("asx://settings/{}", p.id);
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

/// About Construct — subsections under `asx://about[/…]`.
fn page_about_family(shell: &Shell, path: &str) -> String {
    let sub = path.trim().trim_matches('/');
    match sub {
        "" | "alison" | "alison-scorpion" => page_about_alison(shell),
        "changelog" => page_changelog(),
        "help" => page_help(),
        "features" | "flags" => crate::features::asx_settings_chrome::page(shell, "features"),
        "version" => page_version(shell),
        "welcome" => page_welcome(shell),
        "privacy" | "privacy-policy" => page_privacy_policy(),
        "terms" | "terms-of-use" | "tos" => page_terms_of_use(),
        other => {
            let body = format!(
                r#"
<h1>Unknown About page</h1>
<p class="lead">No subsection <code>{other}</code>. Try Alison Scorpion, Changelog, Help, Version, Welcome, Privacy, or Terms. Features lives under <a href="asx://settings/features">Settings › Features</a>.</p>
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
<p class="lead"><strong>{app_name}</strong> is a browser for everyone. It's fast, light, and does what you need without making you configure it, install it, or fight it. Your tabs go where you want them. Your reading direction is correct. Your contrast is readable. Your motion is respected. Your hardware is enough. The games are there for the kids. The reading mode is there for when you just want the words. The high contrast is there for when the page isn't. It's all here. It's all built in. You don't need to find it, install it, or configure it. It's just there. That's the whole design. Home is <a href="asx://stats"><code>asx://stats</code></a>.</p>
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
  <li><code>asx://stats</code> — Home (Session · Hardware + container telemetry)</li>
  <li><code>asx://settings</code> — all preference toggles</li>
  <li><code>asx://games</code> — Games</li>
  <li><code>asx://about/…</code> — this About strip (Changelog · Help · Version · Welcome · Privacy · Terms)</li>
  <li><code>asx://constitution</code> — ASXCAIC public charter (pack-only)</li>
  <li><code>asx://disclaimer</code> — Disclaimer &amp; Safety Contract (pack-only)</li>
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
  <li><code>asx://dashboard</code> — Dashboard (foot / topbar grid icon)</li>
  <li><code>asx://stats</code> — Home (Alt+Home): Session · Hardware · live container stats</li>
  <li><code>asx://settings/fixes</code> (alias <code>asx://fixes</code>) — live-session remedies</li>
  <li><code>asx://settings/features</code> (alias <code>asx://features</code> / <code>asx://flags</code>) — feature toggles</li>
  <li><code>asx://settings/accessibility</code> — Aa typeface / text size, strip, Force dark (ASX theme)</li>
  <li><code>asx://settings/vps</code> (alias <code>asx://vps</code>) — container VPS / VPN on one page</li>
  <li><code>asx://settings</code> — preference toggles; General has <strong>ASX Satellite Memory</strong></li>
  <li><code>asx://tools</code> — utilities card grid (Open vs Coming)</li>
  <li><code>asx://stars</code> — virtual file shortcuts (<code>~/.local/share/copper/stars/stars.json</code>). Page, not a modal. Not File Cabinet / FMS. Not Star System (Ctrl+D).</li>
  <li><code>asx://tools/calculator</code> (alias <code>asx://calculator</code>) — built-in calculator</li>
  <li><code>asx://tools/asist-seek</code> — launches the installed ASIST scoped file-search desktop app</li>
  <li><code>asx://tools/scorpion-review</code> — Alison Scorpion Review (paste-and-lint)</li>
  <li><code>asx://tools/timer</code> — countdown + elapsed (pack-only)</li>
  <li><code>asx://tools/calendar</code> — month grid (pack-only)</li>
  <li><code>asx://tools/sticky-notes</code> — local stickies (pack-only)</li>
  <li><code>asx://tools/alarm</code> — alarm clock (pack-only)</li>
  <li><code>asx://tools/mindmap</code> — markdown mind map (pack-only)</li>
  <li><code>asx://tools/paint</code> — Fabric paint (pack-only)</li>
  <li><code>asx://tools/editor</code> — Quill rich text (pack-only)</li>
  <li><code>asx://tools/viewer</code> — PDF.js viewer (pack-only)</li>
  <li><code>asx://games</code> — offline HTML games pack</li>
  <li><code>asx://about</code> — Alison Scorpion · Changelog · Help · Version · Welcome · Privacy · Terms</li>
  <li><code>asx://constitution</code> — ASXCAIC charter (pack-only; spec / manifest / SHA-256)</li>
  <li><code>asx://disclaimer</code> — Disclaimer &amp; Safety Contract (pack-only; companion to constitution Section VIII)</li>
  <li><code>asx://settings/accounts</code> — local user accounts (Brave-like; not cloud)</li>
</ul>
<h2>File Memory System (container, not Settings)</h2>
<p>FMS is not a Settings page and is not in top chrome. Open it from the foot <strong>File Cabinet</strong> icon (immediately left of Quick Links) or sidebar <strong>Files</strong> → <code>asx://fms/{that-container-id}</code> (alias <code>asx://container/{id}/fms</code>). <strong>New File</strong> seals a file into this container (OS chooser). Not a modal. A second click on the same chrome page (Quick Links, Help, About, Dashboard, Settings, constitution, disclaimer, this container’s FMS) focuses the existing tab.</p>
<h2>Tabs &amp; navigation</h2>
<ul class="plain">
  <li><kbd>Ctrl</kbd>+<kbd>T</kbd> new tab · <kbd>Ctrl</kbd>+<kbd>W</kbd> close</li>
  <li><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> private tab · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> pin</li>
  <li><kbd>Ctrl</kbd>+<kbd>L</kbd> focus address · <kbd>Alt</kbd>+← back · <kbd>F5</kbd> / <kbd>Ctrl</kbd>+<kbd>R</kbd> reload</li>
  <li><kbd>Ctrl</kbd>+<kbd>−</kbd> / <kbd>Ctrl</kbd>+= zoom · <kbd>Ctrl</kbd>+0 reset · also on <code>asx://settings</code> and the Aa strip</li>
  <li><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> hard reload · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>I</kbd> inspector · <kbd>Ctrl</kbd>+, Settings</li>
</ul>
<h2>Tab groups</h2>
<p>Nav folder icon or tab menu <strong>Group…</strong>. Toggle: <code>asx://settings/features</code> → Tab Groups (<code>features.tab_groups</code>).</p>
<ul class="plain">
  <li><strong>Establish Group</strong> opens a name field (this popup is kept on purpose). Confirm creates a group with a unique UUID. Every groupable tab in the <em>current container</em> sits under that label. Pinned and private tabs stay out. Satellite has no multi-select; BrowserOS groups selected tab ids — here the container's groupable tabs are the intended set.</li>
  <li><strong>Auto-Group by domain:</strong> when a second tab in this container shares a registrable domain (eTLD+1; <code>mail.google.com</code> → Google), both sit under that label. Settings → Tabs → <strong>Automatically group tabs by domain</strong> (<code>features.auto_group_by_domain</code>, default on). Off: <strong>Do not automatically group tabs</strong> — existing auto groups stay. Pinned, <code>asx://</code>, <code>chrome://</code>, <code>about:</code>, <code>file://</code>, and <code>view-source:</code> never auto-group. <strong>Ignore Auto-Grouping Patterns</strong> (<code>autogroup.ignore_domains</code>) is a global blacklist under that toggle: exact domain (<code>reddit.com</code>), subdomain wildcard (<code>*.example.com</code> does not match the apex), scheme prefix (<code>asx://</code>), or <code>host:port</code>. Not regex. Not a rule engine. Not per-container. <em>Only group listed domains</em> (whitelist) is not yet (0.9.x). Ignored tabs do not count toward the two-tab threshold and do not set sticky ungrouped. Drag out of an auto group keeps the tab ungrouped until you re-group or navigate to a new domain. Manual names are not mutated.</li>
  <li><strong>Drag and drop:</strong> drop a tab onto a grouped tab to join; drop onto an ungrouped tab to leave. Drop on the <em>group label</em> (leader pill, collapsed chip, or sidebar folder line) snaps the tab into that group. Pull before the leader (or below the last grouped row in the column) to take it out. Same tab-drag system as reorder — not a second drag stack.</li>
  <li>Join as child, add/remove children, Make Group Parent, Move to Group, collapse chevron, Disband remain on the Group modal after a group exists.</li>
</ul>
<h2>Research</h2>
<ul class="plain">
  <li>Star System <kbd>Ctrl</kbd>+<kbd>D</kbd> · Find in page · Summarize / Reason from page tools</li>
  <li>Header strip: <strong>Aa</strong> (Accessibility Options) far left, then tools (Reading Mode, Zoom±, Actual Size, Audio, Stop when Playing, CVD, contrast, motion, dyslexia font). Each icon maps to its own toggle — unchecking Reading Mode hides only Reading Mode.</li>
  <li><strong>Force dark (ASX theme):</strong> Settings › Accessibility + Aa contrast cycle. User stylesheet (User, all frames) gated on <code>html.asx-force-dark</code>; page JS in World::Page skips already-dark sites (luminance / <code>prefers-color-scheme</code> / <code>color-scheme</code> / <code>html.dark</code> / <code>data-theme=dark</code>). Universe-purple glass (#3C2446, #4A179E, #7E27ED) — not invert, not #121212. Default off. Face 0.8.155.</li>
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
            "2026-12-23",
            "Force dark (ASX theme)",
            "Accessibility force-dark uses universe-purple glass on every WebKit page, skips sites already dark, and never <code>filter:invert(1)</code>. Settings › Accessibility. Face 0.8.155.",
        ),
        (
            "2026-12-23",
            "Ignore Auto-Grouping Patterns",
            "Ignore Auto-Grouping Patterns: a global blacklist under Settings → Tabs (<code>autogroup.ignore_domains</code>). Exact domain, <code>*.example.com</code>, <code>asx://</code>, or <code>host:port</code>. Not regex. Whitelist is not yet (0.9.x). Face 0.8.154.",
        ),
        (
            "2026-12-23",
            "Auto-Group by domain",
            "Tabs from the same registrable domain in a container group themselves after the second tab. Settings → Tabs toggle <code>features.auto_group_by_domain</code> (default on). Face 0.8.153.",
        ),
        (
            "2026-12-23",
            "Establish Group names a label",
            "Establish Group opens a name field. Groupable tabs in the container sit under that UUID-backed label. Feature toggle <code>features.tab_groups</code> on <a href=\"asx://settings/features\">Settings › Features</a>. Face 0.8.152.",
        ),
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
            "2026-12-21",
            "Overview removed · Stats owns Features/Fixes",
            "Top chrome is About · Games · Settings · Stats. Home / Alt+Home opens <code>asx://stats</code>. Features and Fixes sit under Stats. All preference toggles live in Settings.",
        ),
        (
            "2026-12-16",
            "About strip + Settings Fixes",
            "Welcome lives under About. (Later: Fixes moved to Stats › Fixes; Overview retired.)",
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
            "<code>asx://home</code> = <code>asx://dashboard</code> = <code>asx://overview</code> → <code>asx://stats</code>. Menus are transitional — routes are the spine.",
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
    <a class="btn" href="asx://settings/fixes">Fixes</a>
    <a class="btn" href="asx://settings/features">Features</a>
    <a class="btn" href="asx://about/help">Help</a>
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

/// Stats Construct — Session · Hardware (Home / Alt+Home).
fn page_stats_family(shell: &Shell, path: &str) -> String {
    let sub = path.trim().trim_matches('/');
    match sub {
        "" | "session" => page_stats_session(shell),
        "hardware" => {
            let body = format!(
                r#"
<h1>Hardware</h1>
<p class="lead">Host facts — also embedded on Session. Alias <code>asx://hardware</code>.</p>
{hardware}
"#,
                hardware = hardware_section_html(),
            );
            page_shell_stats("Hardware", "hardware", &body)
        }
        "features" | "flags" | "fixes" => settings_moved_redirect(sub),
        other => {
            let body = format!(
                r#"
<h1>Unknown Stats page</h1>
<p class="lead">No subsection <code>{other}</code>. Try Session or Hardware. Features and Fixes moved to <a href="asx://settings/features">Settings › Features</a> and <a href="asx://settings/fixes">Settings › Fixes</a>.</p>
"#,
                other = html_escape_lite(other),
            );
            page_shell_stats("Stats", "", &body)
        }
    }
}

fn settings_moved_redirect(sub: &str) -> String {
    let (target, label) = if sub == "fixes" {
        ("asx://settings/fixes", "Settings › Fixes")
    } else {
        ("asx://settings/features", "Settings › Features")
    };
    let body = format!(
        r#"
<h1>Moved</h1>
<p class="lead">{label} is only under Settings now (not on the Stats strip).</p>
<div class="card"><div class="actions"><a class="btn primary" href="{target}">Open {label}</a></div></div>
<meta http-equiv="refresh" content="0;url={target}">
"#,
        label = label,
        target = target,
    );
    page_shell_stats("Stats", "", &body)
}

fn page_stats_session(shell: &Shell) -> String {
    asx_session_stats::prepare_display(shell);
    let b = shell.browser();
    let sp = b.current_space();
    let active_id = b.active_id().map(|t| t.0);
    let container_panel =
        asx_session_stats::construct_detail_html(shell, &sp.id, &sp.name, active_id.as_deref());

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
    let body = format!(
        r#"
<h1>Stats</h1>
<p class="lead">Local session stats only — never sent off-machine (not product telemetry). Container Info opens here — not a popup. Soft {soft}&nbsp;MiB VmRSS toast · hard {hard}&nbsp;MiB SIGKILL. Home: <code>asx://stats</code>. Features / Fixes / Accessibility: <a href="asx://settings/features">Settings</a>. Hardware: <a href="asx://stats/hardware">Stats › Hardware</a>.</p>

{export_actions}

{container_panel}

<h2 class="sec">Memory policy</h2>
<div class="stat-grid">
  <div class="stat"><span class="n">{rss}</span><span class="l">Active tab VmRSS</span></div>
  <div class="stat"><span class="n">{soft} MiB</span><span class="l">Soft toast</span></div>
  <div class="stat"><span class="n">{hard} MiB</span><span class="l">Hard SIGKILL</span></div>
</div>

<h2 class="sec">Rollup</h2>
<div class="stat-grid">
  <div class="stat"><span class="n">{cur}</span><span class="l">Active container</span></div>
  <div class="stat"><span class="n">{spaces}</span><span class="l">Open containers</span></div>
  <div class="stat"><span class="n">{tabs}</span><span class="l">Open tabs</span></div>
  <div class="stat"><span class="n">{loads}</span><span class="l">Page loads (disk)</span></div>
  <div class="stat"><span class="n">{downloads}</span><span class="l">Downloads</span></div>
  <div class="stat"><span class="n">{dlb}</span><span class="l">Download bytes</span></div>
</div>
<p class="mono">Disk: {files} container file(s) · {tab_rows} tab rows · {domain_rows} domain rows · offline {offline} · reading list {reading} · {stats_dir}</p>

<h2 class="sec">Other containers on disk</h2>
{container_cards}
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
        stats_dir = html_escape_lite(&stats_data_dir().display().to_string()),
        container_panel = container_panel,
        export_actions =
            asx_session_stats::stats_page_actions_html(&sp.id),
        container_cards = container_cards,
    );
    page_shell_stats("Stats", "", &body)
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
  <li><a href="asx://stats"><code>asx://stats</code></a> — session · hardware · features · fixes</li>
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
    let todo = crate::drafting::changelog_todo_html();
    let body = format!(
        r#"
<h1>Changelog</h1>
<p class="lead">Current face <strong>{ver}</strong>. About › Changelog — same notes embedded from <code>crates/copper-app/changelogs/</code> at compile time. Alias: <code>asx://changelog</code>.</p>

<h2 class="sec">Todo</h2>
<div class="card">{todo}</div>

<h2 class="sec">Outstanding items</h2>
<div class="card">
  <p class="lead">Menu retirement = old Settings-as-menu GTK surface → Construct <code>asx://settings</code> labeled rows. True dialogs kept: Edit Container + confirms only.</p>
  <ul class="plain">
    <li><strong>Done (0.8.128):</strong> Features / Fixes / Accessibility on Settings hub only; Stats strip Session · Hardware; Container Info → <code>asx://stats</code> + SVG domain chart; dark scroll strip + <code>a11y.page_scroll_strip</code>; <code>ui.tooltips</code> toggle (aria-labels unchanged).</li>
    <li><strong>Still GTK / needs Construct home or confirm-only exception:</strong> tab right-click <code>PopoverMenu</code>; Edit Container dialog (allowed); <strong>Establish Group name field</strong> (allowed — operator exception); other group actions still on the Group modal; complexity popovers; Aa accessibility options dialog; Reader style menu; Import / password / agents / cloud / extensions focused GTK editors; VPN GuardWire/Proton prompts; crash consent; privacy clear confirms; Restart uses Settings Construct button (no extra confirm yet); legacy <code>PreferencesDialog</code> helpers for vault lists.</li>
    <li><strong>Pending asks:</strong> rr1 Russian Roulette; sz1 ELF size write-up.</li>
  </ul>
  <p class="mono">Handoff store: <code>crates/copper-app/drafting/handoff.jsonl</code> (append JSONL lines; latest surfaces in Todo above).</p>
</div>

<h2 class="sec">Face notes</h2>
<ul>
{recent}
</ul>
<p class="mono">Also: <a href="asx://stats">asx://stats</a> · <a href="asx://games">asx://games</a> · <a href="asx://settings/fixes">asx://settings/fixes</a></p>
<p>Repo rollup: <code>CHANGELOG.md</code> at the public GitHub root.</p>
"#,
        ver = ver,
        recent = recent,
        todo = todo,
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
    fn asist_seek_is_open_in_tools_and_has_native_launch_route() {
        let tools = page_tools_index();
        assert!(
            tools.contains("ASIST Seek"),
            "ASIST Seek must be listed in Tools"
        );
        assert!(tools.contains("asx://tools/asist-seek"));
        let route = page_tools("asist-seek");
        assert!(
            route.contains("launchAsistSeek"),
            "the route must expose its native launch action"
        );
    }

    #[test]
    fn help_documents_establish_group_and_dnd() {
        let help = page_help();
        assert!(help.contains("Establish Group"));
        assert!(help.contains("features.tab_groups"));
        assert!(help.contains("Drag and drop"));
        assert!(help.contains("group label"));
        assert!(help.contains("Auto-Group by domain"));
        assert!(help.contains("features.auto_group_by_domain"));
        assert!(help.contains("Do not automatically group tabs"));
        assert!(help.contains("Ignore Auto-Grouping Patterns"));
        assert!(help.contains("autogroup.ignore_domains"));
        assert!(help.contains("not yet"));
    }

    #[test]
    fn fms_is_not_settings_or_dashboard_chrome() {
        let help = page_help();
        assert!(help.contains("asx://fms/{that-container-id}"));
        assert!(help.contains("not a Settings page"));
        assert!(help.contains("Not a modal"));
        assert!(help.contains("File Cabinet"));
        assert!(
            !page_dashboard_static().contains("asx://fms"),
            "FMS is container-scoped; Dashboard must not list it as app chrome"
        );
    }

    fn opts(foreground: bool) -> copper_core::OpenOptions {
        copper_core::OpenOptions {
            foreground,
            ..Default::default()
        }
    }

    #[test]
    fn chrome_identity_collapses_quick_links_aliases() {
        let a = chrome_page_identity("asx://quick-links").unwrap();
        let b = chrome_page_identity("asx://quicklinks").unwrap();
        let c = chrome_page_identity("asx://links").unwrap();
        assert_eq!(a, b);
        assert_eq!(a, c);
        assert_eq!(a, "asx://quick-links");
        assert!(chrome_page_identity("https://example.test/quick-links").is_none());
    }

    #[test]
    fn second_quick_links_click_focuses_existing_tab() {
        let mut b = Browser::new();
        let ql = b.open_tab("asx://quick-links", opts(true));
        let other = b.open_tab("https://example.test/", opts(true));
        assert_eq!(b.active_id(), Some(other));
        assert_eq!(b.all_tabs().count(), 2);
        let found = find_open_chrome_tab(&b, "asx://quicklinks").expect("reuse Quick Links");
        assert_eq!(found, ql);
        assert!(b.select(&found));
        assert_eq!(b.active_id(), Some(ql));
        assert_eq!(b.all_tabs().count(), 2, "second click must not open another tab");
    }

    #[test]
    fn chrome_identity_collapses_stars_folder_path() {
        let a = chrome_page_identity("asx://stars").unwrap();
        let b = chrome_page_identity("asx://star").unwrap();
        let c = chrome_page_identity("asx://stars/abc").unwrap();
        assert_eq!(a, b);
        assert_eq!(a, c);
        assert_eq!(a, "asx://stars");
    }

    #[test]
    fn second_stars_click_focuses_existing_tab() {
        let mut b = Browser::new();
        let stars = b.open_tab("asx://stars", opts(true));
        let other = b.open_tab("https://example.test/", opts(true));
        assert_eq!(b.active_id(), Some(other));
        let found = find_open_chrome_tab(&b, "asx://stars/nested").expect("reuse Stars");
        assert_eq!(found, stars);
        assert!(b.select(&found));
        assert_eq!(b.active_id(), Some(stars));
        assert_eq!(b.all_tabs().count(), 2, "second Stars click must not open another tab");
    }

    #[test]
    fn fms_different_container_ids_remain_two_tabs() {
        let mut b = Browser::new();
        let a_id = "AAAA1111-AAAA-1111-AAAA-111111111111";
        let b_id = "BBBB2222-BBBB-2222-BBBB-222222222222";
        let t_a = b.open_tab(&format!("asx://fms/{a_id}"), opts(true));
        let t_b = b.open_tab(&format!("asx://fms/{b_id}"), opts(true));
        assert_eq!(b.all_tabs().count(), 2);
        assert_ne!(
            chrome_page_identity(&format!("asx://fms/{a_id}")),
            chrome_page_identity(&format!("asx://fms/{b_id}"))
        );
        assert_eq!(
            find_open_chrome_tab(&b, &format!("asx://container/{a_id}/fms")),
            Some(t_a.clone())
        );
        assert_eq!(
            find_open_chrome_tab(&b, &format!("asx://container/{b_id}/fms")),
            Some(t_b.clone())
        );
        assert_ne!(t_a, t_b);
    }

    #[test]
    fn chrome_pages_are_nonempty_html() {
        // Static generators that do not need a live Shell.
        assert!(page_help().contains("asx://settings/fixes"));
        assert!(page_help().contains("asx://settings/vps"));
        assert!(page_help().contains("asx://stats"));
        assert!(page_help().contains("asx://dashboard"));
        let dash = page_dashboard_static();
        assert!(dash.contains("<h1>Dashboard</h1>"));
        assert!(dash.contains("asx://stats"));
        assert!(!dash.contains("Local session stats only"));
        assert!(page_help().contains("asx://settings/features"));
        assert!(page_help().contains("asx://settings"));
        assert!(page_help().contains("asx://constitution"));
        assert!(page_help().contains("asx://stars"));
        assert!(page_dashboard_static().contains("asx://stars"));
        assert!(
            !page_dashboard_static().contains("asx://fms"),
            "Stars on Dashboard must not drag FMS into app chrome"
        );
        assert!(page_help().contains("asx://disclaimer"));
        assert!(page_dashboard_static().contains("asx://disclaimer"));
        assert!(!page_help().contains("asx://overview"));
        assert!(page_help().contains("about-sub"));
        assert!(page_changelog().contains("0.8."));
        assert!(page_changelog().contains("about-sub"));
        let hw = hardware_section_html();
        assert!(hw.contains("Hardware"));
        assert!(hw.contains("/proc"));
        assert!(chrome_css().contains("--accent"));
        assert!(nav_html("overview").contains("asx://stats"));
        assert!(!nav_html("overview").contains("asx://overview"));
        assert!(nav_html("settings").contains("asx://settings"));
        // Quick Links is a Construct host (wired in on_request); static CSS/nav ok.
        let nav = nav_html("about");
        assert!(!nav.contains("ASX Welcome"));
        assert!(!nav.contains(">Fixes<"));
        assert!(!nav.contains(">Hardware<"));
        assert!(!nav.contains(">Overview<"));
        assert!(nav.contains(">About<"));
        assert!(nav.contains(">Games<"));
        assert!(nav.contains(">Settings<"));
        assert!(nav.contains(">Stats<"));
        assert!(nav.contains(">Tools<"));
        let tools_ix = page_tools_index();
        assert!(tools_ix.contains("asx://stars"));
        assert!(tools_ix.contains("asx://tools/calculator"));
        assert!(tools_ix.contains("asx://tools/asist-seek"));
        assert!(tools_ix.contains("asx://tools/scorpion-review"));
        assert!(tools_ix.contains("asx://tools/timer"));
        assert!(tools_ix.contains("asx://tools/calendar"));
        assert!(tools_ix.contains("asx://tools/sticky-notes"));
        assert!(tools_ix.contains("asx://tools/alarm"));
        assert!(tools_ix.contains("asx://tools/mindmap"));
        assert!(tools_ix.contains("asx://tools/paint"));
        assert!(tools_ix.contains("asx://tools/editor"));
        assert!(tools_ix.contains("asx://tools/viewer"));
        assert!(tools_ix.contains("copper://canvas"));
        assert!(tools_ix.contains("tools-grid"));
        assert!(tools_ix.contains("tool-tile"));
        assert!(tools_ix.contains("Alison Scorpion Review"));
        assert!(
            !tools_ix.contains("pre class=\"mono game-ascii\""),
            "Tools index must not embed game ASCII art"
        );
        assert!(!tools_ix.contains("═══════"));
        assert!(tools_ix.contains("Size:"));
        assert!(tools_ix.contains("1&nbsp;GB") || tools_ix.contains("1 GB"));
        assert!(tools_ix.contains("clearToolsCache"));
        assert!(tools_ix.contains("PDF Suite"));
        assert!(tools_ix.contains("P1 organize pending"));
        assert!(tools_ix.contains("tool-status open"));
        assert!(tools_ix.contains("Coming Soon"));
        assert!(!tools_ix.contains("<table"));
        assert!(!tools_ix.contains("russian_roulette"));
        assert!(tools_ix.contains("asx://games"));
        assert!(page_tools_calculator().contains("Calculator"));
        assert!(page_tools("asist-seek").contains("launchAsistSeek"));
        assert!(page_tools_scorpion_review().contains("ALISON SCORPION REVIEW"));
        assert!(page_tools_scorpion_review().contains("Alison Scorpion Review"));
        assert!(page_tools("scorpion-review").contains("hedge"));
        assert!(page_tools("timer").contains("Countdown") || page_tools("timer").contains("Timer"));
        assert!(page_tools("calendar").contains("Calendar"));
        assert!(page_tools("sticky-notes").contains("Sticky"));
        assert!(page_tools("alarm").contains("Alarm"));
        assert!(page_tools("mindmap").contains("Mind"));
        assert!(page_tools("paint").contains("Paint") || page_tools("paint").contains("canvas"));
        assert!(page_tools("editor").contains("editor") || page_tools("editor").contains("Quill") || page_tools("editor").contains("Rich"));
        assert!(page_tools("viewer").contains("Viewer") || page_tools("viewer").contains("pdf"));
        // About subsection strip order (Features lives under Settings).
        let sub = about_subnav("");
        assert!(sub.find("Alison Scorpion").unwrap() < sub.find("Changelog").unwrap());
        assert!(sub.find("Changelog").unwrap() < sub.find(">Help<").unwrap());
        assert!(sub.find(">Help<").unwrap() < sub.find(">Version<").unwrap());
        assert!(!sub.contains(">Features<"));
        assert!(sub.find(">Version<").unwrap() < sub.find(">Welcome<").unwrap());
        assert!(sub.find(">Welcome<").unwrap() < sub.find(">Privacy<").unwrap());
        assert!(sub.find(">Privacy<").unwrap() < sub.find(">Terms<").unwrap());
        let stats_sub = stats_subnav("");
        assert!(stats_sub.contains(">Session<"));
        assert!(stats_sub.contains(">Hardware<"));
        assert!(!stats_sub.contains(">Features<"));
        assert!(!stats_sub.contains(">Fixes<"));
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
