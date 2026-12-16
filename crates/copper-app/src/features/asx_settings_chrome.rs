//! `asx://settings` Construct — chrome://settings-style hub + subpages.
//!
//! GTK `PreferencesDialog` is retired as the product Settings surface.
//! Entry points open these pages. Complex list editors (passwords vault,
//! agent model rows) may still pop a focused helper; the Settings *area*
//! itself is addressable chrome.

use crate::features::asx_safety;
use crate::features::settings::general as settings_general;
use crate::shell::{GtkShell, Shell};
use copper_core::address::ENGINES;
use copper_core::settings::{Look, keys};
use copper_shell_core::shell::OpenTab;
use libadwaita::prelude::*;
use serde_json::Value as JsonValue;

/// Open Settings Construct (`asx://settings` or `asx://settings/<page>`).
pub fn open(shell: &Shell, page: Option<&str>) {
    let page = page.map(str::trim).filter(|p| !p.is_empty());
    if let Some(p) = page {
        shell.update_settings(|st| st.set(keys::SETTINGS_PAGE, p));
    }
    let url = match page {
        Some(p) => format!("asx://settings/{p}"),
        None => {
            let last = shell
                .settings()
                .string(keys::SETTINGS_PAGE)
                .map(str::to_string)
                .unwrap_or_default();
            if last.is_empty() {
                "asx://settings".into()
            } else {
                format!("asx://settings/{last}")
            }
        }
    };
    shell.open(&url, OpenTab::default());
}

/// Route path under host `settings` (`""` = hub, `"privacy"` = subpage).
pub fn page(shell: &Shell, path: &str) -> String {
    let id = path.trim().trim_matches('/');
    if id.is_empty() {
        return hub(shell);
    }
    shell.update_settings(|st| st.set(keys::SETTINGS_PAGE, id));
    match id {
        "general" => page_general(shell),
        "tabs" => page_tabs(shell),
        "privacy" => page_privacy(shell),
        "features" | "flags" => {
            // Canonical feature Construct.
            crate::features::asx_chrome::page_features_public(shell)
        }
        "accessibility" => page_accessibility(shell),
        "intelligence" => page_intelligence(shell),
        "agents" => page_agents(shell),
        "passwords" => page_passwords(shell),
        "cloud" => page_cloud(shell),
        "extensions" => page_extensions(shell),
        "about" => page_about_settings(shell),
        other => unknown(shell, other),
    }
}

fn shell_escape_nav() -> &'static str {
    "settings"
}

fn wrap(title: &str, body: &str) -> String {
    crate::features::asx_chrome::page_shell_public(title, shell_escape_nav(), body)
}

fn hub(shell: &Shell) -> String {
    let mut pages = shell.registry().borrow().settings_pages.clone();
    pages.sort_by(|a, b| {
        a.title
            .to_ascii_lowercase()
            .cmp(&b.title.to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    let cards: String = pages
        .iter()
        .map(|p| {
            let href = if p.id == "features" {
                "asx://features".into()
            } else {
                format!("asx://settings/{}", p.id)
            };
            format!(
                r#"<a class="card settings-card" href="{href}" style="display:block;text-decoration:none;color:inherit;margin:0.55rem 0;padding:0.85rem 1rem">
  <strong>{title}</strong>
  <div class="mono" style="margin-top:0.25rem;opacity:0.75">{href}</div>
</a>"#,
                href = crate::features::asx_chrome::html_escape_attr_public(&href),
                title = crate::features::asx_chrome::html_escape_lite_public(&p.title),
            )
        })
        .collect();

    let body = format!(
        r#"
<h1>Settings</h1>
<p class="lead">Construct Settings — same role as <code>chrome://settings</code> / <code>brave://settings</code>. Type <code>asx://settings</code> or a page path. The GTK Settings dialog is retired from the product path.</p>

<h2>Quick</h2>
<div class="card">
  <div class="actions">
    <button type="button" class="primary" onclick="asx('runWin',{{action:'win.zoom-out'}})">Zoom −</button>
    <button type="button" class="primary" onclick="asx('runWin',{{action:'win.zoom-reset'}})">100%</button>
    <button type="button" class="primary" onclick="asx('runWin',{{action:'win.zoom-in'}})">Zoom +</button>
    <button type="button" onclick="asx('runWin',{{action:'win.look::light'}})">Light</button>
    <button type="button" onclick="asx('runWin',{{action:'win.look::dark'}})">Dark</button>
    <button type="button" onclick="asx('runWin',{{action:'win.look::system'}})">System</button>
  </div>
</div>

<h2>Pages</h2>
{cards}

<p class="mono">Also: <a href="asx://features">asx://features</a> · <a href="asx://changelog">asx://changelog</a> · <a href="asx://overview">asx://overview</a></p>
"#
    );
    wrap("Settings", &body)
}

fn bool_row(shell: &Shell, key: &str, title: &str, subtitle: &str, default: bool) -> String {
    let on = if key.starts_with("features.") {
        asx_safety::feature_on(shell, key)
    } else {
        shell.settings().bool_or(key, default)
    };
    format!(
        r#"<label class="card" style="display:flex;gap:1rem;align-items:flex-start;margin:0.45rem 0;padding:0.75rem 1rem;cursor:pointer">
  <input type="checkbox" data-key="{key}" onchange="asx('setBool',{{key:this.dataset.key,on:this.checked}})" {checked} style="margin-top:0.35rem;width:1.15rem;height:1.15rem" />
  <span><strong>{title}</strong><br/><span class="mono" style="opacity:0.8">{subtitle}</span></span>
</label>"#,
        key = crate::features::asx_chrome::html_escape_attr_public(key),
        title = crate::features::asx_chrome::html_escape_lite_public(title),
        subtitle = crate::features::asx_chrome::html_escape_lite_public(subtitle),
        checked = if on { "checked" } else { "" },
    )
}

fn page_general(shell: &Shell) -> String {
    let look = match shell.look() {
        Look::Light => "Light",
        Look::Dark => "Dark",
        Look::System => "System",
    };
    let settings = shell.settings();
    let engine = settings
        .string(keys::SEARCH_ENGINE)
        .map(|s| s.to_string())
        .unwrap_or_else(|| "duckduckgo".into());
    let engines: String = ENGINES
        .iter()
        .take(8)
        .map(|e| {
            let sel = if e.id.eq_ignore_ascii_case(&engine)
                || e.name.eq_ignore_ascii_case(&engine)
            {
                " class=\"primary\""
            } else {
                ""
            };
            format!(
                r#"<button type="button"{sel} onclick="asx('setString',{{key:'{key}',value:'{id}'}})">{name}</button>"#,
                key = keys::SEARCH_ENGINE,
                id = crate::features::asx_chrome::html_escape_attr_public(e.id),
                name = crate::features::asx_chrome::html_escape_lite_public(e.name),
                sel = sel,
            )
        })
        .collect::<Vec<_>>()
        .join("\n    ");

    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>General</h1>
<p class="lead">Appearance, search, downloads, spell check. Current look: <strong>{look}</strong>.</p>

<div class="card">
  <h2>Appearance</h2>
  <div class="actions">
    <button type="button" onclick="asx('runWin',{{action:'win.look::light'}})">Light</button>
    <button type="button" onclick="asx('runWin',{{action:'win.look::dark'}})">Dark</button>
    <button type="button" onclick="asx('runWin',{{action:'win.look::system'}})">System</button>
  </div>
</div>

{splash}
{spell}
{ask}

<div class="card">
  <h2>Search engine</h2>
  <div class="actions">
    {engines}
  </div>
</div>

<div class="card">
  <h2>Default browser</h2>
  <p class="mono">Desktop id: {desk}</p>
  <div class="actions">
    <button type="button" class="primary" onclick="asx('makeDefaultBrowser',{{}})">Make ASX default</button>
  </div>
</div>
"#,
        look = crate::features::asx_chrome::html_escape_lite_public(look),
        splash = bool_row(
            shell,
            keys::SPLASH_ANIMATION,
            "Launch animation",
            "Orbit splash on startup",
            true,
        ),
        spell = bool_row(
            shell,
            keys::AUTOCORRECT,
            "Spell Check",
            "Underline misspellings in form fields",
            true,
        ),
        ask = bool_row(
            shell,
            keys::DOWNLOADS_ASK,
            "Ask where to save downloads",
            "Chooser each time a file downloads",
            false,
        ),
        engines = engines,
        desk = crate::features::asx_chrome::html_escape_lite_public(&settings_general::desktop_id()),
    );
    wrap("General", &body)
}

fn page_tabs(shell: &Shell) -> String {
    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Tabs</h1>
<p class="lead">Layout and sleeping tabs.</p>
<div class="card">
  <h2>Layout</h2>
  <div class="actions">
    <button type="button" onclick="asx('runWin',{{action:'win.layout::left'}})">Tabs on Left</button>
    <button type="button" onclick="asx('runWin',{{action:'win.layout::top'}})">Tabs on Top</button>
    <button type="button" onclick="asx('runWin',{{action:'win.layout::right'}})">Tabs on Right</button>
  </div>
</div>
{sleep}
{home}
"#,
        sleep = bool_row(
            shell,
            keys::TABS_SLEEP,
            "Put idle tabs to sleep",
            "Unload background tabs after a while",
            true,
        ),
        home = bool_row(
            shell,
            keys::FEATURE_HOME_BUTTON,
            "Home button",
            "Show Home on Nav (asx://overview)",
            true,
        ),
    );
    wrap("Tabs", &body)
}

fn page_privacy(shell: &Shell) -> String {
    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Privacy</h1>
<p class="lead">Blocker, clear data, VPN feature flag.</p>
{shield}
{warp}
<div class="card">
  <h2>Clear browsing data</h2>
  <div class="actions">
    <button type="button" onclick="asx('clearCookies',{{}})">Clear cookies / site data…</button>
    <button type="button" onclick="asx('clearCache',{{}})">Clear cache</button>
    <button type="button" onclick="asx('clearHistory',{{}})">Clear history…</button>
  </div>
</div>
<p class="mono">VPN provider details: turn on <a href="asx://features">features.warp</a>, then use Privacy helpers from the old dialog path only if needed — Construct owns Settings.</p>
"#,
        shield = bool_row(
            shell,
            keys::SHIELD,
            "Ad blocker",
            "Block known ad / tracker hosts",
            true,
        ),
        warp = bool_row(
            shell,
            keys::FEATURE_WARP,
            "VPN (WARP / Proton / GuardWire)",
            "Feature flag — providers configured when enabled",
            false,
        ),
    );
    wrap("Privacy", &body)
}

fn page_accessibility(shell: &Shell) -> String {
    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Accessibility</h1>
<p class="lead">Header strip and large targets. Full Aa panel stays on the strip.</p>
{strip}
{touch}
<div class="card">
  <div class="actions">
    <button type="button" class="primary" onclick="asx('runWin',{{action:'win.accessibility'}})">Open Accessibility Options</button>
  </div>
</div>
"#,
        strip = bool_row(
            shell,
            keys::FEATURE_A11Y_HEADER_STRIP,
            "Header accessibility strip",
            "Aa + tools in the address-bar start",
            true,
        ),
        touch = bool_row(
            shell,
            keys::FEATURE_LARGE_TOUCH_TARGETS,
            "Large touch targets",
            "WCAG-ish ≥44×44 chrome controls",
            false,
        ),
    );
    wrap("Accessibility", &body)
}

fn page_intelligence(_shell: &Shell) -> String {
    wrap(
        "Intelligence",
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Intelligence</h1>
<p class="lead">Model keys and router live under Agents / intelligence.json.</p>
<div class="card">
  <div class="actions">
    <a class="btn" href="asx://settings/agents">Open Agents</a>
  </div>
  <p class="mono" style="margin-top:0.75rem">BYOAI bindings stay out of the face ELF — JSON + env names only.</p>
</div>
"#,
    )
}

fn page_agents(_shell: &Shell) -> String {
    wrap(
        "Agents",
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Agents</h1>
<p class="lead">Let agents drive this window (MCP :4123) and model registry.</p>
<div class="card">
  <div class="actions">
    <button type="button" class="primary" onclick="asx('openAgentsSettings',{})">Open Agents editor</button>
  </div>
  <p class="mono" style="margin-top:0.75rem">Editor is a focused helper — Settings Construct remains the addressable home.</p>
</div>
"#,
    )
}

fn page_passwords(shell: &Shell) -> String {
    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Passwords</h1>
<p class="lead">Save / fill preferences. Vault list opens a focused helper.</p>
{save}
{fill}
<div class="card">
  <div class="actions">
    <button type="button" class="primary" onclick="asx('openPasswordsSettings',{{}})">Manage saved passwords</button>
  </div>
</div>
"#,
        save = bool_row(
            shell,
            keys::PASSWORDS_SAVE,
            "Offer to save passwords",
            "Prompt when a login form submits",
            true,
        ),
        fill = bool_row(
            shell,
            keys::PASSWORDS_FILL,
            "Autofill passwords",
            "Fill known logins on matching sites",
            true,
        ),
    );
    wrap("Passwords", &body)
}

fn page_cloud(_shell: &Shell) -> String {
    wrap(
        "Cloud",
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Cloud</h1>
<p class="lead">Copper Cloud / SSO — focused editor.</p>
<div class="card">
  <div class="actions">
    <button type="button" class="primary" onclick="asx('openCloudSettings',{})">Open Cloud editor</button>
  </div>
</div>
"#,
    )
}

fn page_extensions(_shell: &Shell) -> String {
    wrap(
        "Extensions",
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Extensions</h1>
<p class="lead">ASX Cloud addons (Agent sidebar). WebKitGTK has no Chrome-style web extensions.</p>
<div class="card">
  <div class="actions">
    <button type="button" class="primary" onclick="asx('openExtensionsSettings',{})">Manage addons</button>
  </div>
  <p class="mono" style="margin-top:0.75rem">List editor is a focused helper — Construct stays the addressable home.</p>
</div>
"#,
    )
}

fn page_about_settings(_shell: &Shell) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>About</h1>
<p class="lead">Alison Scorpion Satellite <strong>{ver}</strong>.</p>
<div class="card">
  <div class="actions">
    <a class="btn" href="asx://version">Version</a>
    <a class="btn" href="asx://changelog">Changelog</a>
    <a class="btn" href="asx://hardware">Hardware</a>
    <a class="btn" href="asx://about">About</a>
    <a class="btn" href="asx://fixes">Fixes</a>
  </div>
</div>
"#,
        ver = crate::features::asx_chrome::html_escape_lite_public(ver),
    );
    wrap("About", &body)
}

fn unknown(shell: &Shell, id: &str) -> String {
    let _ = shell;
    wrap(
        "Settings",
        &format!(
            r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Unknown page</h1>
<p class="lead">No Construct for <code>{id}</code> yet.</p>
"#,
            id = crate::features::asx_chrome::html_escape_lite_public(id),
        ),
    )
}

/// Handle Construct settings messages (bool/string + focused editors).
pub fn on_message(shell: &Shell, op: &str, body: &JsonValue) -> bool {
    match op {
        "setBool" => {
            let Some(key) = body.get("key").and_then(|v| v.as_str()) else {
                return true;
            };
            let on = body.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
            if !bool_key_allowed(key) {
                shell.toast("Setting not allowed from chrome");
                return true;
            }
            if key.starts_with("features.")
                || asx_safety::features::ALL.iter().any(|(k, _, _, _)| *k == key)
            {
                asx_safety::set_feature(shell, key, on);
            } else {
                shell.update_settings(|st| st.set(key, on));
            }
            if key == keys::AUTOCORRECT {
                settings_general::apply_spell_checking(shell);
            }
            if key == keys::FEATURE_LARGE_TOUCH_TARGETS {
                crate::features::asx_a11y::apply_large_touch_targets(shell);
            }
            if key == keys::FEATURE_A11Y_HEADER_STRIP {
                crate::features::asx_a11y::refresh_strip_chrome(shell);
            }
            shell.toast(if on { "On" } else { "Off" });
            if let Some(id) = shell.active_id() {
                shell.reload(&id);
            }
            true
        }
        "setString" => {
            let Some(key) = body.get("key").and_then(|v| v.as_str()) else {
                return true;
            };
            let Some(value) = body.get("value").and_then(|v| v.as_str()) else {
                return true;
            };
            if !string_key_allowed(key) {
                shell.toast("Setting not allowed from chrome");
                return true;
            }
            shell.update_settings(|st| st.set(key, value));
            shell.toast("Saved");
            if let Some(id) = shell.active_id() {
                shell.reload(&id);
            }
            true
        }
        "makeDefaultBrowser" => {
            shell.toast("Use your desktop’s Default Applications to set ASX Satellite");
            true
        }
        "openAgentsSettings" => {
            crate::agents::settings::present(shell);
            true
        }
        "openPasswordsSettings" => {
            crate::forms::settings::present(shell);
            true
        }
        "openCloudSettings" => {
            // Cloud page builder expects dialog context.
            let d = crate::window::settings::dialog(shell);
            d.set_visible_page_name("cloud");
            true
        }
        "openExtensionsSettings" => {
            crate::addons::settings::present_editor(shell);
            true
        }
        _ => false,
    }
}

fn bool_key_allowed(key: &str) -> bool {
    matches!(
        key,
        keys::SPLASH_ANIMATION
            | keys::AUTOCORRECT
            | keys::DOWNLOADS_ASK
            | keys::TABS_SLEEP
            | keys::FEATURE_HOME_BUTTON
            | keys::SHIELD
            | keys::FEATURE_WARP
            | keys::FEATURE_A11Y_HEADER_STRIP
            | keys::FEATURE_LARGE_TOUCH_TARGETS
            | keys::PASSWORDS_SAVE
            | keys::PASSWORDS_FILL
    ) || asx_safety::features::ALL.iter().any(|(k, _, _, _)| *k == key)
}

fn string_key_allowed(key: &str) -> bool {
    matches!(key, keys::SEARCH_ENGINE | keys::SEARCH_CUSTOM_URL | keys::TTS_PIPER_VOICE)
}
