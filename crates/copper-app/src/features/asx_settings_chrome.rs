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
use copper_core::settings::{Look, ReadingDirection, SessionMemory, keys};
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
    shell.open(&url, crate::features::asx_chrome::user_open_tab(shell));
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
        "accounts" | "users" | "profiles" => page_accounts(shell),
        "about" => {
            // About Construct owns the strip — open asx://about.
            crate::features::asx_chrome::page_shell_public(
                "About",
                "settings",
                &format!(
                    r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>About</h1>
<p class="lead">About lives as Construct chrome with its own subsection strip.</p>
<div class="card">
  <div class="actions">
    <a class="btn" href="asx://about">Open About</a>
  </div>
</div>
"#
                ),
            )
        }
        "appearance" => page_appearance(shell),
        "tabs" => page_tabs(shell),
        "privacy" => page_privacy(shell),
        "vps" | "vpn" => page_vps(shell),
        "features" | "flags" => page_features_settings(shell),
        "fixes" => page_fixes_settings(shell),
        "accessibility" => page_accessibility(shell),
        "intelligence" | "ai" => page_intelligence(shell),
        "agents" => page_agents(shell),
        "passwords" => page_passwords(shell),
        "cloud" => page_cloud(shell),
        "extensions" => page_extensions(shell),
        "import" => page_import(shell),
        "notifications" => page_notifications(shell),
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
    // Construct-only pages not in GTK registry. About / Games / Stats stay off
    // this hub — About strip, Games chrome, Stats (Session · Hardware).
    let extras: Vec<(&str, &str, &str)> = vec![
        ("accounts", "Accounts", "Local user accounts on this machine"),
        ("accessibility", "Accessibility", "Aa strip, Force dark (ASX theme), scroll"),
        ("agents", "Agents", "Agent bridge helpers"),
        ("appearance", "Appearance", "Theme, look, zoom"),
        ("cloud", "Cloud", "Optional cloud helpers"),
        ("extensions", "Extensions", "Add-ons lane"),
        ("fixes", "Fixes", "Live-session remedies and traps"),
        ("import", "Import", "Chrome / Brave import"),
        ("notifications", "Notifications", "Status panel"),
        ("passwords", "Passwords", "Secret Service vault"),
        ("vps", "VPS", "Container VPS / VPN"),
    ];
    let mut jump = String::new();
    let mut card_rows: Vec<(String, String, String, String)> = pages
        .iter()
        .filter(|p| p.id != "about") // About is asx://about strip
        .map(|p| {
            let subtitle = match p.id.as_str() {
                "general" => "Look, search, ASX Satellite Memory",
                "tabs" => "Layout, switching, calendar pin",
                "privacy" => "Cookies, cache, history, shields",
                "intelligence" => "Model keys and AI helpers",
                "features" => "Feature flags and experimental toggles",
                other => other,
            };
            (
                p.id.clone(),
                p.title.clone(),
                subtitle.to_string(),
                format!("asx://settings/{}", p.id),
            )
        })
        .collect();
    for (id, title, subtitle) in extras {
        if !card_rows.iter().any(|(i, _, _, _)| i == id) {
            card_rows.push((
                id.into(),
                title.into(),
                subtitle.into(),
                format!("asx://settings/{id}"),
            ));
        }
    }
    card_rows.sort_by(|a, b| a.1.to_ascii_lowercase().cmp(&b.1.to_ascii_lowercase()));
    let cards: String = card_rows
        .iter()
        .map(|(id, title, subtitle, href)| {
            let needle = format!("{title} {subtitle} {id} {href}").to_ascii_lowercase();
            jump.push_str(&format!(
                r##"<a href="#settings-{id}">{title}</a>"##,
                id = crate::features::asx_chrome::html_escape_attr_public(id),
                title = crate::features::asx_chrome::html_escape_lite_public(title),
            ));
            format!(
                r##"<a class="settings-row settings-card" id="settings-{id}" data-search="{needle}" href="{href}">
  <span><strong>{title}</strong><div class="settings-row-meta mono">{subtitle}</div></span>
  <span class="settings-row-chevron" aria-hidden="true">›</span>
</a>"##,
                id = crate::features::asx_chrome::html_escape_attr_public(id),
                href = crate::features::asx_chrome::html_escape_attr_public(href),
                title = crate::features::asx_chrome::html_escape_lite_public(title),
                subtitle = crate::features::asx_chrome::html_escape_lite_public(subtitle),
                needle = crate::features::asx_chrome::html_escape_attr_public(&needle),
            )
        })
        .collect();

    let new_win = crate::features::asx_single_instance::hub_new_window_button(shell);

    let body = format!(
        r#"
<h1>Settings</h1>
<p class="lead">All preference toggles — same role as the original Settings dialog / <code>chrome://settings</code>. About, Games, and Stats (Session · Hardware) stay in top chrome. <strong>Features</strong>, <strong>Fixes</strong>, and <strong>Accessibility</strong> live here as their own pages.</p>

<input class="search-live" id="settings-filter" type="search" placeholder="Filter settings…" autocomplete="off" />

<nav class="jump" id="settings-jump" aria-label="Jump">{jump}</nav>

{cards}

<div class="card" style="margin-top:1.25rem">
  <div class="actions">
    {new_win}
    <button type="button" class="primary" onclick="asx('runWin',{{action:'win.restart'}})">Restart</button>
  </div>
</div>

<p class="mono">Also: <a href="asx://stats">asx://stats</a> · <a href="asx://about">asx://about</a> · <a href="asx://games">asx://games</a> · <a href="asx://tools">asx://tools</a></p>
<script>
(function(){{
  var q=document.getElementById('settings-filter');
  if(!q) return;
  function apply(){{
    var n=(q.value||'').trim().toLowerCase();
    document.querySelectorAll('.settings-card').forEach(function(c){{
      var hay=c.getAttribute('data-search')||'';
      c.hidden = n && hay.indexOf(n) < 0;
    }});
    document.querySelectorAll('#settings-jump a').forEach(function(a){{
      var id=(a.getAttribute('href')||'').replace(/^#/,'');
      var card=document.getElementById(id);
      a.style.display = (!card || card.hidden) ? 'none' : '';
    }});
  }}
  q.addEventListener('input', apply);
}})();
</script>
"#,
        jump = jump,
        cards = cards,
        new_win = new_win,
    );
    wrap("Settings", &body)
}

fn bool_row(shell: &Shell, key: &str, title: &str, subtitle: &str, default: bool) -> String {
    let on = if key == keys::ALLOW_MULTIPLE_INSTANCES {
        shell.settings().allow_multiple_instances()
    } else if key.starts_with("features.") {
        asx_safety::feature_on(shell, key)
    } else {
        shell.settings().bool_or(key, default)
    };
    format!(
        r#"<label class="settings-toggle">
  <input type="checkbox" data-key="{key}" onchange="asx('setBool',{{key:this.dataset.key,on:this.checked}})" {checked} />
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

{memory}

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
{scroll}
{tooltips}

<div class="card">
  <h2>Windows</h2>
  {multi}
</div>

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

<p class="mono">Face <strong>{ver}</strong> · About strip: <a href="asx://about">asx://about</a> · Stats: <a href="asx://stats">asx://stats</a> · Features: <a href="asx://settings/features">asx://settings/features</a> · Fixes: <a href="asx://settings/fixes">asx://settings/fixes</a></p>
"#,
        look = crate::features::asx_chrome::html_escape_lite_public(look),
        ver = crate::features::asx_chrome::html_escape_lite_public(env!("CARGO_PKG_VERSION")),
        memory = satellite_memory_section(shell),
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
        scroll = scroll_strip_row(shell),
        tooltips = tooltips_row(shell),
        multi = bool_row(
            shell,
            keys::ALLOW_MULTIPLE_INSTANCES,
            "Allow multiple instances of ASX",
            "Off (default): one process; outside launches focus this window. On: New window spawns another Satellite.",
            false,
        ),
        engines = engines,
        desk = crate::features::asx_chrome::html_escape_lite_public(&settings_general::desktop_id()),
    );
    wrap("General", &body)
}

fn satellite_memory_section(shell: &Shell) -> String {
    let current = shell.settings().session_memory();
    let mut actions = String::new();
    for (mode, title, detail) in [
        (
            SessionMemory::Off,
            "Do not remember session changes",
            "Window size, tabs, and other session state are never remembered. Next launch starts clean. Your Settings (including this choice and Aa) still persist.",
        ),
        (
            SessionMemory::Tabs,
            "Only remember session tabs",
            "Restore tabs only. Do not remember window size, geometry, zoom, split, or other non-tab session state.",
        ),
        (
            SessionMemory::Full,
            "Remember session",
            "Remember window size, tabs, splits, and sidebar geometry (current default).",
        ),
    ] {
        let sel = if mode == current { " class=\"primary\"" } else { "" };
        actions.push_str(&format!(
            r#"<p><button type="button"{sel} onclick="asx('setString',{{key:'{key}',value:'{val}'}})">{title}</button><br/><span class="mono" style="opacity:0.8">{detail}</span></p>"#,
            key = keys::SESSION_MEMORY,
            val = mode.as_str(),
            title = title,
            detail = detail,
            sel = sel,
        ));
    }
    format!(
        r#"
<div class="card" id="sec-satellite-memory">
  <h2>ASX Satellite Memory</h2>
  <p class="lead">What to restore on next launch. Settings prefs always persist. Key <code>{key}</code>.</p>
  {actions}
</div>
"#,
        key = keys::SESSION_MEMORY,
        actions = actions,
    )
}

fn language_pack_buttons(shell: &Shell) -> String {
    let current = crate::i18n::effective_language_code(&shell.settings());
    let mut out = r#"<div class="card">
  <h2>Language pack</h2>
  <p class="lead">UI strings download from <a href="https://github.com/aliceinailand/asx-resources">ASX Resources</a> (<code>satellite/lang/{{code}}.jsonl</code>) on demand — not embedded in the face binary. Cached under <code>addons/pkg/lang/</code>. Legacy <code>.po</code> / <code>i18n/</code> caches still load. Offline until cached: English chrome only.</p>
  <div class="actions">"#
        .to_string();
    for (code, label) in crate::i18n::STARTER_LANGS {
        let sel = if *code == current.as_str() {
            " class=\"primary\""
        } else {
            ""
        };
        let cached = if crate::i18n::pack_cached(code) {
            " ✓"
        } else {
            ""
        };
        out.push_str(&format!(
            r#"<button type="button"{sel} onclick="asx('pickLanguagePack',{{code:'{code}'}})">{label}{cached}</button>"#,
            code = code,
            label = label,
            cached = cached,
            sel = sel,
        ));
    }
    out.push_str(&format!(
        r#"</div>
  <p class="mono">Key <code>{key}</code> · cache <code>{cache}</code>/ · fetch <code>{url}</code></p>
</div>"#,
        key = keys::UI_LANGUAGE_PACK,
        cache = crate::features::asx_chrome::html_escape_lite_public(
            &crate::i18n::cache_dir().display().to_string()
        ),
        url = crate::features::asx_chrome::html_escape_lite_public(&format!(
            "{}/…/satellite/lang/{{code}}.jsonl",
            crate::i18n::RESOURCES_RAW_BASE
        )),
    ));
    out
}

fn reading_direction_buttons(shell: &Shell) -> String {
    let current = shell.settings().reading_direction();
    let effective = crate::features::asx_rtl_tabs::effective(shell);
    let gtk_rtl = crate::features::asx_rtl_tabs::gtk_locale_is_rtl();
    let status = if effective {
        "RTL tab chrome is <strong>on</strong>."
    } else {
        "RTL tab chrome is <strong>off</strong>."
    };
    let mut out = r#"<div class="card">
  <h2>Reading position</h2>
  <p class="lead">Tab strip and open-tab order for left-to-right and right-to-left reading. <code>auto</code> follows GTK locale direction (Settings key <code>ui.reading_direction</code>).</p>
  <div class="actions">"#
        .to_string();
    for (dir, label) in [
        (ReadingDirection::Ltr, "Left-to-Right"),
        (ReadingDirection::Rtl, "Right-to-Left"),
        (ReadingDirection::Auto, "Auto"),
    ] {
        let sel = if dir == current { " class=\"primary\"" } else { "" };
        out.push_str(&format!(
            r#"<button type="button"{sel} onclick="asx('setString',{{key:'{key}',value:'{val}'}})">{label}</button>"#,
            key = keys::UI_READING_DIRECTION,
            val = dir.as_str(),
            label = label,
            sel = sel,
        ));
    }
    out.push_str(&format!(
        r#"</div>
  <p class="mono">GTK locale RTL: <code>{gtk}</code> · {status} Experimental overrides: <a href="asx://flags/experimental/rtl-tabs">asx://flags/experimental/rtl-tabs</a>.</p>
</div>"#,
        gtk = if gtk_rtl { "true" } else { "false" },
        status = status,
    ));
    out
}

fn page_appearance(shell: &Shell) -> String {
    let look = match shell.look() {
        Look::Light => "Light",
        Look::Dark => "Dark",
        Look::System => "System",
    };
    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Appearance</h1>
<p class="lead">Dark is the normal look. Light stays available. Current look: <strong>{look}</strong>. Zoom tools also live on the header strip (Zoom − / Actual Size / Zoom +).</p>
<div class="card">
  <h2>Theme</h2>
  <div class="actions">
    <button type="button" onclick="asx('runWin',{{action:'win.look::light'}})">Light</button>
    <button type="button" onclick="asx('runWin',{{action:'win.look::dark'}})">Dark</button>
    <button type="button" onclick="asx('runWin',{{action:'win.look::system'}})">Match System</button>
  </div>
</div>
{reading}
{language}
<div class="card">
  <h2>Zoom</h2>
  <div class="actions">
    <button type="button" class="primary" onclick="asx('runWin',{{action:'win.zoom-out'}})">Zoom −</button>
    <button type="button" class="primary" onclick="asx('runWin',{{action:'win.zoom-reset'}})">Actual Size (100%)</button>
    <button type="button" onclick="asx('runWin',{{action:'win.zoom-in'}})">Zoom +</button>
  </div>
</div>
<div class="card">
  <h2>User stylesheet</h2>
  <p>For advanced users who need specific contrast or layout fixes for specific sites, place CSS rules in <code>~/.config/asx-satellite/user-styles.css</code>. Satellite injects it at the user cascade level on every page.</p>
</div>
"#,
        look = crate::features::asx_chrome::html_escape_lite_public(look),
        reading = reading_direction_buttons(shell),
        language = language_pack_buttons(shell),
    );
    wrap("Appearance", &body)
}

fn page_import(_shell: &Shell) -> String {
    wrap(
        "Import",
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Import</h1>
<p class="lead">Bring bookmarks, history, and passwords from Chrome, Chromium, or Brave.</p>
<div class="card">
  <div class="actions">
    <button type="button" class="primary" onclick="asx('openImport',{})">Open Import…</button>
  </div>
  <p class="mono" style="margin-top:0.75rem">Opens the focused import sheet (same as the old Menu → Import).</p>
</div>
"#,
    )
}

fn page_notifications(_shell: &Shell) -> String {
    wrap(
        "Notifications",
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Notifications</h1>
<p class="lead">Quiet status line and hand-off alerts. Opens the Notifications side panel.</p>
<div class="card">
  <div class="actions">
    <button type="button" class="primary" onclick="asx('openNotifications',{})">Open Notifications</button>
  </div>
  <p class="mono" style="margin-top:0.75rem">Shortcut: Ctrl+Shift+N</p>
</div>
"#,
    )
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
{focus}
{home}
{inactive}
"#,
        sleep = bool_row(
            shell,
            keys::TABS_SLEEP,
            "Put idle tabs to sleep",
            "Unload background tabs after a while",
            true,
        ),
        focus = bool_row(
            shell,
            keys::TABS_FOCUS_ON_OPEN,
            "Give tabs focus upon open",
            "Newly opened tabs become the active tab",
            true,
        ),
        home = bool_row(
            shell,
            keys::FEATURE_HOME_BUTTON,
            "Home button",
            "Show Home on Nav (asx://stats)",
            true,
        ),
        inactive = bool_row(
            shell,
            keys::FEATURE_SHOW_INACTIVE_CHROME,
            "Show inactive buttons as disabled",
            "Back / Forward / Reopen stay visible but greyed when they can't act (off = hide them)",
            false,
        ),
    );
    wrap("Tabs", &body)
}

fn page_accounts(_shell: &Shell) -> String {
    let reg = copper_mcp::local_profiles::load_registry();
    let active = reg.active.clone();
    let root = copper_mcp::local_profiles::machine_root();
    let rows: String = reg
        .profiles
        .iter()
        .map(|p| {
            let is_active = p.id == active;
            let data = copper_mcp::local_profiles::profile_data_root(Some(&p.id));
            let badge = if is_active {
                r#" <span class="mono">(active)</span>"#
            } else {
                ""
            };
            let switch = if is_active {
                String::new()
            } else {
                format!(
                    r#"<button type="button" onclick="asx('profileSwitch',{{id:'{id}'}})">Switch</button>"#,
                    id = crate::features::asx_chrome::html_escape_attr_public(&p.id),
                )
            };
            format!(
                r#"<div class="card" style="margin:0.55rem 0">
  <strong>{name}</strong>{badge}
  <div class="mono" style="margin-top:0.35rem">id: {id}</div>
  <div class="mono">data: {data}</div>
  <div class="mono">created: {created}</div>
  <div class="actions" style="margin-top:0.55rem">{switch}</div>
</div>"#,
                name = crate::features::asx_chrome::html_escape_lite_public(&p.name),
                badge = badge,
                id = crate::features::asx_chrome::html_escape_lite_public(&p.id),
                data = crate::features::asx_chrome::html_escape_lite_public(&data.display().to_string()),
                created = crate::features::asx_chrome::html_escape_lite_public(&p.created),
                switch = switch,
            )
        })
        .collect();
    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Accounts</h1>
<p class="lead">Local user accounts on this machine — like Brave profiles. <strong>Not</strong> cloud signup. Each named account gets its own ASX folders (ops ledger, stats, workspace). WebKit cookies under the engine data directory <code>~/.local/share/copper/</code> (legacy path name) stay machine-shared until a later Session-root ship.</p>

<div class="card">
  <h2>Create local account</h2>
  <p class="mono">Creates <code>{root}/profiles/{{id}}/</code> with ops · stats · workspace · reading-list.</p>
  <div class="actions" style="flex-wrap:wrap;gap:0.5rem;align-items:center">
    <input id="asx-profile-name" type="text" placeholder="Display name (e.g. Work)" style="min-width:12rem;padding:0.4rem 0.55rem" autocomplete="off" />
    <button type="button" class="primary" onclick="asx('profileCreate',{{name:document.getElementById('asx-profile-name').value}})">Create</button>
  </div>
</div>

<h2>On this machine</h2>
{rows}

<div class="card">
  <h2>Honest gap</h2>
  <ul class="plain">
    <li>Active id is stored in <code>{root}/profiles/registry.json</code>.</li>
    <li>Override for a process: <code>ASX_SATELLITE_PROFILE=id</code>.</li>
    <li>PIN / argon2 lock and full engine Session re-root remain PARK (see multi-user profiles design note).</li>
    <li>After Switch, restart Satellite so long-lived paths and MCP ledger pick up the active root cleanly.</li>
  </ul>
</div>
<p class="mono"><a href="asx://about/privacy">Privacy</a> · <a href="asx://about/terms">Terms</a></p>
"#,
        root = crate::features::asx_chrome::html_escape_lite_public(&root.display().to_string()),
        rows = rows,
    );
    wrap("Accounts", &body)
}

fn page_privacy(shell: &Shell) -> String {
    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Privacy</h1>
<p class="lead">Blocker, clear data, VPS feature flag. Policy prose: <a href="asx://about/privacy">asx://about/privacy</a>.</p>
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
<p class="mono">Container VPS / VPN options live on one page: <a href="asx://settings/vps">asx://settings/vps</a> (alias <code>asx://vps</code>).</p>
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
            "VPS / VPN (WARP / Proton / GuardWire)",
            "Feature flag — open Settings › VPS for providers",
            false,
        ),
    );
    wrap("Privacy", &body)
}

/// All VPS / VPN options on one Construct page (container menu VPN retired).
fn page_vps(shell: &Shell) -> String {
    let warp_on = asx_safety::feature_on(shell, keys::FEATURE_WARP);
    let space = shell.browser().current_space().clone();
    let current = crate::features::asx_warp::provider(shell);
    let custom = crate::features::asx_warp::custom_proxy_uri(shell);
    let space_name = crate::features::asx_chrome::html_escape_lite_public(&space.name);
    let custom_esc = crate::features::asx_chrome::html_escape_attr_public(&custom);

    let mut provider_btns = String::new();
    let off_sel = if !space.vpn_enabled {
        " class=\"primary\""
    } else {
        ""
    };
    provider_btns.push_str(&format!(
        r#"<button type="button"{off_sel} onclick="asx('vpsPick',{{provider:'off'}})">Off</button>"#,
        off_sel = off_sel,
    ));
    for p in crate::features::asx_warp::Provider::ALL {
        let sel = if space.vpn_enabled && current == p {
            " class=\"primary\""
        } else {
            ""
        };
        provider_btns.push_str(&format!(
            r#"<button type="button"{sel} onclick="asx('vpsPick',{{provider:'{id}'}})">{label}</button>"#,
            sel = sel,
            id = p.as_str(),
            label = crate::features::asx_chrome::html_escape_lite_public(p.menu_label()),
        ));
    }

    let status = if !warp_on {
        "Feature flag off — enable below, then pick a provider.".to_string()
    } else if space.vpn_enabled {
        format!(
            "Container “{space_name}” routes through {}.",
            current.label()
        )
    } else {
        "Container routing is Off.".into()
    };

    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>VPS</h1>
<p class="lead">Container routing — Cloudflare WARP, Proton VPN, or GuardWire (custom SOCKS). All options on this one page (no separate navigations). Alias: <code>asx://vps</code>.</p>

<div class="card">
  <h2>Status</h2>
  <p class="mono">{status}</p>
  <p class="mono">Active container: <strong>{space_name}</strong></p>
</div>

{feature}

<div class="card">
  <h2>This container</h2>
  <p>Route the active container through the selected provider. Same effect as the old container-menu VPN radios.</p>
  <div class="actions" style="flex-wrap:wrap;gap:0.45rem">
    {provider_btns}
  </div>
</div>

<div class="card">
  <h2>Cloudflare WARP</h2>
  <p>Free per-container SOCKS5 on <code>127.0.0.1:40000</code>. Install <code>cloudflare-warp</code> if missing.</p>
  <div class="actions">
    <button type="button" onclick="asx('vpsPick',{{provider:'warp'}})">Use WARP for this container</button>
  </div>
</div>

<div class="card">
  <h2>Proton VPN</h2>
  <p>Whole-device routing via the installed Proton VPN app (not SOCKS-per-container). Satellite opens the app when needed.</p>
  <div class="actions">
    <button type="button" onclick="asx('vpsPick',{{provider:'proton'}})">Use Proton for this container</button>
  </div>
</div>

<div class="card">
  <h2>GuardWire (custom SOCKS)</h2>
  <p>Point at your own SOCKS forwarder / WireGuard local hop. Default <code>socks5://127.0.0.1:1080</code>.</p>
  <div class="actions" style="flex-wrap:wrap;gap:0.5rem;align-items:center">
    <input id="asx-vps-custom" type="text" value="{custom_esc}" placeholder="socks5://127.0.0.1:1080" style="min-width:16rem;padding:0.4rem 0.55rem" autocomplete="off" />
    <button type="button" onclick="asx('setString',{{key:'{custom_key}',value:document.getElementById('asx-vps-custom').value}})">Save SOCKS URI</button>
    <button type="button" class="primary" onclick="asx('vpsPick',{{provider:'guardwire'}})">Use GuardWire for this container</button>
  </div>
</div>

<div class="card">
  <h2>Also</h2>
  <ul class="plain">
    <li>Foot VPN badge opens this page when routing is on.</li>
    <li>Edit Container dialog has a single VPN selector (None / provider) for the same space.</li>
    <li>Policy: <a href="asx://about/privacy">asx://about/privacy</a> · clear data on <a href="asx://settings/privacy">Privacy</a>.</li>
  </ul>
</div>
"#,
        status = crate::features::asx_chrome::html_escape_lite_public(&status),
        space_name = space_name,
        feature = bool_row(
            shell,
            keys::FEATURE_WARP,
            "Enable VPS / VPN feature",
            "Required before container routing works",
            false,
        ),
        provider_btns = provider_btns,
        custom_esc = custom_esc,
        custom_key = keys::VPN_CUSTOM_PROXY,
    );
    wrap("VPS", &body)
}

fn tooltips_row(shell: &Shell) -> String {
    bool_row(
        shell,
        keys::UI_TOOLTIPS,
        "Show tooltips",
        "Hover hints on chrome controls (aria-labels always stay on)",
        true,
    )
}

fn scroll_strip_row(shell: &Shell) -> String {
    bool_row(
        shell,
        keys::A11Y_PAGE_SCROLL_STRIP,
        "Right scroll strip",
        "Home / Page Up / Down / End on the page edge (dark chrome)",
        true,
    )
}

fn page_accessibility(shell: &Shell) -> String {
    let body = crate::features::asx_a11y::accessibility_menu_construct_body(
        shell,
        &scroll_strip_row(shell),
        &tooltips_row(shell),
        &bool_row(
            shell,
            keys::FEATURE_A11Y_HEADER_STRIP,
            "Enable header accessibility strip",
            "Master feature — when off, hides Aa and every strip icon. Per-icon toggles (Reading Mode, zoom, …) never hide the whole strip.",
            true,
        ),
        &bool_row(
            shell,
            keys::FEATURE_LARGE_TOUCH_TARGETS,
            "Large touch targets",
            "WCAG-ish ≥44×44 chrome controls",
            false,
        ),
    );
    wrap("Accessibility Menu", &body)
}

fn page_intelligence(_shell: &Shell) -> String {
    wrap(
        "Intelligence",
        r#"
<p><a href="asx://settings">← Settings</a></p>
<h1>Intelligence / AI</h1>
<p class="lead">Model keys, router, and page Summarize. BYOAI stays in JSON + env — not the face ELF.</p>
<div class="card">
  <div class="actions">
    <a class="btn" href="asx://settings/agents">Open Agents</a>
    <button type="button" class="primary" onclick="asx('runWin',{action:'win.summarize-page'})">Summarize this page</button>
  </div>
  <p class="mono" style="margin-top:0.75rem">Summarize also: tab menu · Ctrl+Alt+M</p>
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
<p class="lead">Optional multi-device sync / SSO — focused editor. Run your own instance if you use it; not required for local ASX.</p>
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

fn page_features_settings(shell: &Shell) -> String {
    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
{inner}
"#,
        inner = crate::features::asx_chrome::page_features_body_public(shell),
    );
    wrap("Features", &body)
}

fn page_fixes_settings(shell: &Shell) -> String {
    let body = format!(
        r#"
<p><a href="asx://settings">← Settings</a></p>
{inner}
"#,
        inner = crate::features::asx_chrome::page_fixes_body_public(shell),
    );
    wrap("Fixes", &body)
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
        "newWindow" => {
            crate::features::asx_single_instance::spawn_new_window(shell);
            true
        }
        "setBool" => {
            let Some(key) = body.get("key").and_then(|v| v.as_str()) else {
                return true;
            };
            let on = body.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
            if !bool_key_allowed(key) {
                shell.toast("Setting not allowed from chrome");
                return true;
            }
            if key == keys::ALLOW_MULTIPLE_INSTANCES {
                crate::features::asx_single_instance::set_allow_multiple(shell, on);
                shell.toast(if on {
                    "Multiple instances on — restart for outside launches"
                } else {
                    "Single instance — restart for outside launches"
                });
            } else if key.starts_with("features.")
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
            if key == keys::A11Y_PAGE_SCROLL_STRIP {
                crate::features::asx_scroll_arrows::apply_global_preference(shell);
            }
            if key == keys::UI_TOOLTIPS {
                crate::features::asx_tooltips::apply_preference(shell);
            }
            if key == keys::FEATURE_SHOW_INACTIVE_CHROME
                || key == keys::FEATURE_HOME_BUTTON
                || key == keys::FEATURE_TAB_GROUPS
            {
                shell
                    .ui()
                    .refresh(shell, &crate::window::Refresh::spaces());
            }
            if key != keys::ALLOW_MULTIPLE_INSTANCES {
                shell.toast(if on { "On" } else { "Off" });
            }
            let reload = key != keys::A11Y_PAGE_SCROLL_STRIP && key != keys::UI_TOOLTIPS;
            if reload {
                if let Some(id) = shell.active_id() {
                    shell.reload(&id);
                }
            }
            true
        }
        "stripLayout" => {
            crate::features::asx_a11y::strip_layout_message(shell, body);
            if let Some(id) = shell.active_id() {
                shell.reload(&id);
            }
            true
        }
        "a11yStrip" => {
            crate::features::asx_a11y::strip_chrome_message(shell, body);
            if let Some(id) = shell.active_id() {
                shell.reload(&id);
            }
            true
        }
        "openA11yAdvanced" => {
            crate::features::asx_a11y::present_advanced_dialog(shell);
            true
        }
        "a11yForceDark" => {
            crate::features::asx_a11y::force_dark_message(shell, body);
            true
        }
        "a11yPref" => {
            crate::features::asx_a11y::pref_message(shell, body);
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
            if key == keys::VPN_CUSTOM_PROXY {
                crate::features::asx_warp::set_custom_proxy(shell, value);
            } else if key == keys::VPN_PROVIDER {
                crate::features::asx_warp::set_provider(
                    shell,
                    crate::features::asx_warp::Provider::parse(value),
                );
            } else if key == keys::UI_READING_DIRECTION {
                crate::features::asx_rtl_tabs::set_reading_direction(shell, value);
                return true;
            } else if key == keys::SESSION_MEMORY {
                let memory = SessionMemory::parse(value).unwrap_or(SessionMemory::Full);
                shell.update_settings(|st| st.set_session_memory(memory));
                if !memory.remembers_tabs() {
                    shell.save_now();
                }
                shell.toast(match memory {
                    SessionMemory::Off => "Session changes will not be remembered",
                    SessionMemory::Tabs => "Only session tabs will be remembered",
                    SessionMemory::Full => "Full session will be remembered",
                });
                if let Some(id) = shell.active_id() {
                    shell.reload(&id);
                }
                return true;
            } else {
                shell.update_settings(|st| st.set(key, value));
            }
            shell.toast("Saved");
            if let Some(id) = shell.active_id() {
                shell.reload(&id);
            }
            true
        }
        "pickLanguagePack" => {
            let Some(code) = body.get("code").and_then(|v| v.as_str()) else {
                shell.toast("Missing language code");
                return true;
            };
            crate::i18n::pick_language_pack(shell, code);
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
        "openImport" => {
            crate::forms::import::present(shell);
            true
        }
        "openNotifications" => {
            use gio::prelude::ActionGroupExt;
            ActionGroupExt::activate_action(shell.window(), "win.show-notifications", None);
            true
        }
        "vpsPick" => {
            let provider = body
                .get("provider")
                .and_then(|v| v.as_str())
                .unwrap_or("off");
            let space = shell.browser().current_space_id().to_string();
            if provider.eq_ignore_ascii_case("off") {
                crate::features::asx_warp::set_vpn(shell, &space, false);
            } else {
                crate::features::asx_warp::pick_for_space(
                    shell,
                    &space,
                    crate::features::asx_warp::Provider::parse(provider),
                );
            }
            if let Some(id) = shell.active_id() {
                shell.reload(&id);
            }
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
            | keys::TABS_FOCUS_ON_OPEN
            | keys::FEATURE_HOME_BUTTON
            | keys::SHIELD
            | keys::FEATURE_WARP
            | keys::FEATURE_A11Y_HEADER_STRIP
            | keys::A11Y_PAGE_SCROLL_STRIP
            | keys::UI_TOOLTIPS
            | keys::FEATURE_LARGE_TOUCH_TARGETS
            | keys::PASSWORDS_SAVE
            |         keys::PASSWORDS_FILL
            | keys::ALLOW_MULTIPLE_INSTANCES
    ) || asx_safety::features::ALL.iter().any(|(k, _, _, _)| *k == key)
}

fn string_key_allowed(key: &str) -> bool {
    matches!(
        key,
        keys::SEARCH_ENGINE
            | keys::SEARCH_CUSTOM_URL
            | keys::TTS_PIPER_VOICE
            | keys::VPN_CUSTOM_PROXY
            | keys::VPN_PROVIDER
            | keys::UI_READING_DIRECTION
            | keys::SESSION_MEMORY
    )
}
