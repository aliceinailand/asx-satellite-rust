//! Internal `asx://` chrome pages — type in the address bar:
//! `asx://fixes`, `asx://flags`, `asx://about`, `asx://help`, `asx://welcome`.
//!
//! Also accepts bare `asx:fixes` (normalized to `asx://fixes`).

use crate::features::asx_safety;
use crate::features::settings::privacy;
use crate::platform::Gtk;
use crate::shell::Shell;
use copper_shell_core::shell::OpenTab;
use copper_core::settings::keys;
use copper_core::TabId;
use copper_engine::{Engine, PageView, SchemeBody, SchemeRequest, World};
use copper_engine_webkitgtk::WebKitPage;
use serde_json::Value as JsonValue;
use std::cell::Cell;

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
            shell.open("asx://fixes", OpenTab::default());
        }
        "openFlags" => {
            shell.open("asx://flags", OpenTab::default());
        }
        "reloadFlags" => {
            if let Some(id) = shell.active_id() {
                shell.reload(&id);
            }
        }
        _ => {}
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
    let host = url::Url::parse(uri)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default();
    let shell = copper_shell_core::shell::current::<Gtk>().ok_or("no window")?;
    let html = match host.as_str() {
        "fixes" => page_fixes(&shell),
        "flags" => page_flags(&shell),
        "about" => page_about(&shell),
        "help" => page_help(),
        "welcome" => page_welcome(&shell),
        "changelog" => page_changelog(),
        "" => page_about(&shell),
        other => {
            return Err(format!(
                "nothing at asx://{other} — try fixes, flags, about, help, welcome"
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
</style>
"#
}

fn nav_html(active: &str) -> String {
    let items = [
        ("fixes", "Fixes"),
        ("flags", "Flags"),
        ("about", "About"),
        ("help", "Help"),
        ("welcome", "Welcome"),
    ];
    let links: String = items
        .iter()
        .map(|(h, label)| {
            let style = if *h == active {
                " style=\"border-color:var(--accent)\""
            } else {
                ""
            };
            format!("<a href=\"asx://{h}\"{style}>{label}</a>")
        })
        .collect();
    format!("<nav class=\"links\">{links}</nav>")
}

fn page_shell(title: &str, host: &str, body: &str) -> String {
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
{body}
</main>
{js}
</body>
</html>"#,
        title = title,
        css = chrome_css(),
        nav = nav_html(host),
        body = body,
        js = shell_js(),
    )
}

fn page_fixes(shell: &Shell) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let _ = shell;
    let body = format!(
        r#"
<h1>Fixes</h1>
<p class="lead">Common Satellite problems and what to do. Face <code>{ver}</code>. Actions below open the same confirms as Settings → Privacy.</p>

<div class="card">
  <h3>Site keeps signing me out / Google login loops (TextNow)</h3>
  <p>TextNow uses a Google GIS <em>popup</em> (`display=popup`). ChatGPT/Perplexity use redirect OAuth — same button, different hop. Face ≥0.8.55: cookies Always + ITP off on persistent profiles, SSO storage access auto-allowed, <code>accounts.google.com</code> memory-exempt.</p>
  <div class="actions">
    <button type="button" onclick="asx('clearCookies')">Clear cookies &amp; sign-ins…</button>
    <button type="button" onclick="asx('clearCache')">Clear cache…</button>
  </div>
</div>

<div class="card">
  <h3>ChatGPT / TextNow endless refresh</h3>
  <p>Memory monitor soft-reloaded any tab over 676&nbsp;MiB every 5&nbsp;s. Face ≥0.8.54: 180&nbsp;s cooldown + SPA exemption. Restart Satellite after upgrading (<code>~/.local/bin/asx-satellite --version</code>).</p>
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
  <p>Fixed in 0.8.52 (Issue #2) — UI HTTP no longer calls async reqwest on the GLib thread. Upgrade if you are still on ≤0.8.45.</p>
</div>

<div class="card">
  <h3>Audio / YouTube killed or grey media icons</h3>
  <p>YouTube watch/shorts and playing-audio tabs are exempt from soft reload / SIGKILL. Foot speaker: click play/pause; long-press opens the audio modal. Grey strip icons were removed in 0.8.51.</p>
</div>

<h2>Quick links</h2>
<ul class="plain">
  <li><a href="asx://flags"><code>asx://flags</code></a> — experimental feature toggles</li>
  <li><a href="asx://about"><code>asx://about</code></a> — version &amp; paths</li>
  <li><a href="asx://help"><code>asx://help</code></a> — shortcuts</li>
  <li>Settings → Privacy for the same clear actions with full wording</li>
</ul>
"#
    );
    page_shell("Fixes", "fixes", &body)
}

fn page_flags(shell: &Shell) -> String {
    let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
    for (key, default, group, desc) in asx_safety::features::ALL {
        let on = asx_safety::feature_on(shell, key);
        let row = format!(
            r#"<div class="row">
  <div class="meta"><strong>{name}</strong><span>{desc} · <code>{key}</code></span></div>
  <button type="button" class="toggle {onclass}" data-key="{key}" data-on="{on}"
    onclick="var b=this; var next=b.dataset.on!=='true'; asx('setFlag',{{key:b.dataset.key,on:next}}); b.dataset.on=next?'true':'false'; b.classList.toggle('on',next);"
    aria-pressed="{on}" title="Toggle"></button>
</div>"#,
            name = key
                .strip_prefix("features.")
                .unwrap_or(key)
                .replace('_', " "),
            desc = desc,
            key = key,
            on = if on { "true" } else { "false" },
            onclass = if on { "on" } else { "" },
        );
        if let Some((_, rows)) = groups.iter_mut().find(|(g, _)| *g == *group) {
            rows.push(row);
        } else {
            groups.push((group, vec![row]));
        }
        let _ = default;
    }
    let sections: String = groups
        .into_iter()
        .map(|(g, rows)| {
            format!(
                "<h2>{g}</h2><div class=\"card\">{}</div>",
                rows.join("\n")
            )
        })
        .collect();
    let body = format!(
        r#"
<h1>Flags</h1>
<p class="lead">Experimental and product feature toggles (same keys as Settings → Features). Changes apply immediately; reload a page if UI chrome does not update.</p>
{sections}
<p class="mono">Tip: after toggling tab chrome, open a new tab or reload.</p>
"#
    );
    page_shell("Flags", "flags", &body)
}

fn page_about(shell: &Shell) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let webkit = webkit_version();
    let data = dirs_data();
    let welcomed = shell.settings().welcomed();
    let body = format!(
        r#"
<h1>About</h1>
<p class="lead">Alison Scorpion Satellite — Copper / WebKitGTK research browser.</p>
<div class="card">
  <p><strong>Face version</strong> {ver}</p>
  <p><strong>WebKitGTK</strong> {webkit}</p>
  <p><strong>Welcomed</strong> {welcomed}</p>
  <p class="mono" style="margin-top:0.75rem">Data: {data}</p>
  <p class="mono">Cookies: {data}/profiles/default/cookies.sqlite</p>
  <p class="mono">Binary: ~/.local/bin/asx-satellite</p>
</div>
<h2>Internal pages</h2>
<ul class="plain">
  <li><code>asx://fixes</code> — common bugs &amp; remedies</li>
  <li><code>asx://flags</code> — feature flags</li>
  <li><code>asx://help</code> — shortcuts</li>
  <li><code>asx://welcome</code> — welcome screen</li>
  <li><code>asx://about</code> — this page</li>
  <li><code>copper://canvas/…</code> — canvases</li>
</ul>
"#
    );
    page_shell("About", "about", &body)
}

fn page_help() -> String {
    let body = r#"
<h1>Help</h1>
<p class="lead">Address-bar chrome and everyday shortcuts.</p>
<h2>asx:// pages</h2>
<ul class="plain">
  <li>Type <code>asx://fixes</code> (or <code>asx:fixes</code>) for live-session remedies</li>
  <li><code>asx://flags</code> — toggle features without digging Settings</li>
  <li><code>asx://welcome</code> — brand welcome</li>
</ul>
<h2>Tabs &amp; navigation</h2>
<ul class="plain">
  <li><kbd>Ctrl</kbd>+<kbd>T</kbd> new tab · <kbd>Ctrl</kbd>+<kbd>W</kbd> close</li>
  <li><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> private tab · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> pin</li>
  <li><kbd>Ctrl</kbd>+<kbd>L</kbd> focus address · <kbd>Alt</kbd>+← back · <kbd>F5</kbd> / <kbd>Ctrl</kbd>+<kbd>R</kbd> reload</li>
  <li><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> hard reload · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>I</kbd> inspector</li>
</ul>
<h2>Research</h2>
<ul class="plain">
  <li>Star System <kbd>Ctrl</kbd>+<kbd>D</kbd> · Find in page · Summarize / Reason from page tools</li>
  <li>Foot speaker: Read to Me; long-press for audio modal (YouTube transport)</li>
</ul>
"#;
    page_shell("Help", "help", body)
}

fn page_welcome(shell: &Shell) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let seen = shell.settings().welcomed();
    let body = format!(
        r#"
<h1>Welcome</h1>
<p class="lead">Alison Scorpion Satellite {ver} — local-first research browser. Record first. Soft-reload and GIS login traps have dedicated notes on <a href="asx://fixes">asx://fixes</a>.</p>
<div class="card">
  <h3>Start here</h3>
  <p>Open a container, pin your working set, use Star System for lasting pages. When something breaks in a live session, type <code>asx://fixes</code> before guessing.</p>
  <div class="actions">
    <button type="button" class="primary" onclick="asx('markWelcomed')">Got it{again}</button>
    <button type="button" onclick="asx('openFixes')">Open fixes</button>
    <button type="button" onclick="asx('openFlags')">Open flags</button>
  </div>
</div>
"#,
        again = if seen { " again" } else { "" },
    );
    page_shell("Welcome", "welcome", &body)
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
<p class="lead">Current face <strong>{ver}</strong>. Full text is also under Settings → About → Changelog (same markdown embedded at compile time from <code>crates/copper-app/changelogs/</code>).</p>
<ul>
{recent}
</ul>
<p>Repo rollup: <code>CHANGELOG.md</code> at the public GitHub root. Remedies: <a href="asx://fixes">asx://fixes</a>.</p>
"#
    );
    page_shell("Changelog", "about", &body)
}

fn html_escape_lite(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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
        assert!(page_help().contains("asx://fixes"));
        assert!(page_changelog().contains("0.8."));
        assert!(chrome_css().contains("--accent"));
    }
}
