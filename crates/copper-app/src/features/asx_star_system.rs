//! Star System — the one save-for-later surface (Chrome Ctrl+D).
//!
//! Store: `$XDG_DATA_HOME/asx-satellite/star-system.json` + optional article
//! sidecars under `star-system/{sha}.article.html`. Reading List was merged
//! here (0.8.0): one panel, one data file, one toolbar star.
//! Pure helpers (`load` / `save` / `upsert_star` / `remove_star` / `is_starred` /
//! `group_by_domain` / `migrate_reading_list_into`) are unit-testable without Shell/GTK.

use crate::actions::{
    Command, Panel, register_action, register_action_with_id, register_command, register_panel,
};
use crate::features::asx_safety;
use crate::features::asx_sessions;
use crate::features::panels;
use crate::features::ui;
use crate::shell::{GtkShell, Shell};
use copper_core::addons::bundle::sha256_hex;
use copper_core::settings::keys;
use copper_core::TabId;
use copper_engine::{PageView, World};
use gtk4 as gtk;
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use webkit6::prelude::*;

const PANEL_ID: &str = "star-system";
const SOFT_CAP: usize = 500;
const ARTICLE_MAX: usize = 500 * 1024;
const LAZY_TIMEOUT_SECS: u64 = 10;

/// Clone-before-strip so the live tab stays intact.
const EXTRACT_JS: &str = r#"(function(){
  let el = document.querySelector('article');
  if (!el) {
    let best = null, bestScore = 0;
    document.querySelectorAll('div, section, main').forEach(d => {
      const text = d.innerText || '';
      const links = d.querySelectorAll('a').length;
      const score = text.length / Math.max(links, 1);
      if (text.length > 500 && score > bestScore) { bestScore = score; best = d; }
    });
    el = best || document.body;
  }
  if (!el) return '';
  const clone = el.cloneNode(true);
  clone.querySelectorAll('nav, aside, footer, header, form, iframe, script, style, noscript')
    .forEach(n => n.remove());
  return clone.outerHTML || '';
})()"#;

const READ_CSS: &str = r#"
  html, body { margin: 0; padding: 0; background: #F5EDD8; color: #0A0809; }
  body {
    font-family: "Noto Serif", "Source Serif 4", Georgia, serif;
    max-width: 65ch; margin: 2rem auto; line-height: 1.6;
    padding: 0 1rem 3rem; font-size: 18px;
  }
  img, video { max-width: 100%; height: auto; }
  a { color: #7C3AED; }
  h1, h2, h3 {
    font-family: Inter, Cantarell, system-ui, sans-serif; line-height: 1.25;
  }
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Star {
    pub id: String,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub favicon: String,
    #[serde(default)]
    pub domain: String,
    pub starred_at: String,
    #[serde(default)]
    pub note: String,
    /// True when a sidecar `.article.html` exists for this URL.
    #[serde(default)]
    pub article_cached: bool,
    #[serde(default)]
    pub offline_saved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Store {
    pub stars: Vec<Star>,
}

thread_local! {
    static PANEL: RefCell<Option<(glib::WeakRef<gtk::Widget>, Rc<dyn Fn(&Shell)>)>> =
        const { RefCell::new(None) };
    static READ_DIALOG: RefCell<Option<glib::WeakRef<adw::Dialog>>> =
        const { RefCell::new(None) };
}

fn data_dir() -> PathBuf {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| copper_core::platform::home_dir().map(|h| h.join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        return base.join("asx-satellite");
    }
    #[allow(unreachable_code)]
    {
        asx_safety::config_dir()
    }
}

fn store_path() -> PathBuf {
    data_dir().join("star-system.json")
}

fn url_key(url: &str) -> String {
    asx_sessions::normalize_url(url)
}

/// Hostname for grouping; strips scheme if missing so normalized keys still parse.
pub fn domain_of(url: &str) -> String {
    let full = if url.contains("://") {
        url.to_string()
    } else {
        format!("https://{url}")
    };
    url::Url::parse(&full)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

fn now_iso() -> String {
    if let Ok(d) = glib::DateTime::now_utc()
        && let Ok(s) = d.format("%Y-%m-%dT%H:%M:%SZ")
    {
        return s.to_string();
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

fn starred_unix(starred_at: &str) -> f64 {
    let t = starred_at.trim();
    if t.is_empty() {
        return 0.0;
    }
    if let Ok(secs) = t.parse::<u64>() {
        return secs as f64;
    }
    glib::DateTime::from_iso8601(t, None)
        .ok()
        .map(|d| d.to_unix() as f64)
        .unwrap_or(0.0)
}

fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("star-{nanos}")
}

/// Load Star System JSON from `path` (missing / invalid → empty).
pub fn load(path: &Path) -> Store {
    if !path.is_file() {
        return Store::default();
    }
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Store::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Persist Star System JSON atomically.
pub fn save(path: &Path, store: &Store) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(store)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Upsert by normalized URL. Soft-cap rejects a *new* star at 500.
pub fn upsert_star(
    store: &mut Store,
    url: &str,
    title: &str,
    favicon: &str,
    note: &str,
) -> Result<Star, String> {
    let key = url_key(url);
    if key.is_empty() {
        return Err("empty URL".into());
    }
    let domain = domain_of(&key);
    if let Some(existing) = store
        .stars
        .iter_mut()
        .find(|s| asx_sessions::normalize_url(&s.url) == key)
    {
        if !title.is_empty() {
            existing.title = title.to_string();
        }
        if !favicon.is_empty() {
            existing.favicon = favicon.to_string();
        }
        if !note.is_empty() {
            existing.note = note.to_string();
        }
        if existing.domain.is_empty() {
            existing.domain = domain;
        }
        if existing.starred_at.trim().is_empty() {
            existing.starred_at = now_iso();
        }
        return Ok(existing.clone());
    }
    if store.stars.len() >= SOFT_CAP {
        return Err(format!("Star System soft-cap ({SOFT_CAP}) reached"));
    }
    let star = Star {
        id: new_id(),
        url: key,
        title: if title.is_empty() {
            url.to_string()
        } else {
            title.to_string()
        },
        favicon: favicon.to_string(),
        domain,
        starred_at: now_iso(),
        note: note.to_string(),
        article_cached: false,
        offline_saved: false,
    };
    store.stars.insert(0, star.clone());
    Ok(star)
}

/// Remove by normalized URL. Returns true when something was removed.
pub fn remove_star(store: &mut Store, url: &str) -> bool {
    let key = url_key(url);
    let before = store.stars.len();
    store
        .stars
        .retain(|s| asx_sessions::normalize_url(&s.url) != key);
    store.stars.len() != before
}

pub fn is_starred(store: &Store, url: &str) -> bool {
    let key = url_key(url);
    store
        .stars
        .iter()
        .any(|s| asx_sessions::normalize_url(&s.url) == key)
}

/// Domains ordered by newest star in that domain; stars within each domain newest-first.
pub fn group_by_domain(store: &Store) -> Vec<(String, Vec<Star>)> {
    let mut map: BTreeMap<String, Vec<Star>> = BTreeMap::new();
    for star in &store.stars {
        let dom = if star.domain.is_empty() {
            domain_of(&star.url)
        } else {
            star.domain.clone()
        };
        map.entry(dom).or_default().push(star.clone());
    }
    let mut groups: Vec<(String, Vec<Star>)> = map.into_iter().collect();
    for (_, stars) in &mut groups {
        stars.sort_by(|a, b| {
            starred_unix(&b.starred_at)
                .partial_cmp(&starred_unix(&a.starred_at))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    groups.sort_by(|a, b| {
        let a_new = a
            .1
            .first()
            .map(|s| starred_unix(&s.starred_at))
            .unwrap_or(0.0);
        let b_new = b
            .1
            .first()
            .map(|s| starred_unix(&s.starred_at))
            .unwrap_or(0.0);
        b_new
            .partial_cmp(&a_new)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    groups
}

fn load_disk() -> Store {
    let path = store_path();
    let mut store = load(&path);
    if migrate_reading_list_into(&mut store) {
        let _ = save(&path, &store);
    }
    store
}

fn save_disk(store: &Store) -> std::io::Result<()> {
    save(&store_path(), store)
}

fn articles_dir() -> PathBuf {
    data_dir().join("star-system")
}

fn sidecar_stem(url: &str) -> String {
    let hex = sha256_hex(url_key(url).as_bytes());
    hex.chars().take(16).collect()
}

fn sidecar_path(url: &str) -> PathBuf {
    articles_dir().join(format!("{}.article.html", sidecar_stem(url)))
}

fn write_sidecar(url: &str, html: &str) -> std::io::Result<PathBuf> {
    let mut body = html.trim().to_string();
    if body.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "empty article",
        ));
    }
    if body.len() > ARTICLE_MAX {
        body.truncate(ARTICLE_MAX);
        if let Some(i) = body.rfind('>') {
            body.truncate(i + 1);
        }
    }
    std::fs::create_dir_all(articles_dir())?;
    let path = sidecar_path(url);
    let tmp = path.with_extension("html.tmp");
    std::fs::write(&tmp, &body)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

fn read_sidecar(url: &str) -> Option<String> {
    let raw = std::fs::read_to_string(sidecar_path(url)).ok()?;
    if raw.trim().is_empty() {
        None
    } else {
        Some(raw)
    }
}

fn wrap_article(fragment: &str) -> String {
    format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8"/><style>{READ_CSS}</style></head><body>{fragment}</body></html>"#
    )
}

fn ensure_http_url(url: &str) -> String {
    if url.contains("://") {
        url.to_string()
    } else {
        format!("https://{url}")
    }
}

fn set_article_cached(star_id: &str, cached: bool) {
    let mut store = load_disk();
    if let Some(s) = store.stars.iter_mut().find(|s| s.id == star_id) {
        s.article_cached = cached;
        let _ = save_disk(&store);
    }
}

/// One-time / idempotent: fold legacy Reading List JSON into Star System.
/// Returns true when the in-memory store changed (caller should persist).
pub fn migrate_reading_list_into(store: &mut Store) -> bool {
    let legacy_global = data_dir().join("reading-list.json");
    let legacy_dir = data_dir().join("reading-list");
    let mut imported: Vec<(String, String, String, String, String, bool, bool)> = Vec::new();

    let mut ingest_file = |path: &Path| {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
            return;
        };
        let entries = v
            .get("entries")
            .and_then(|e| e.as_array())
            .cloned()
            .unwrap_or_default();
        for e in entries {
            let url = e
                .get("url")
                .and_then(|u| u.as_str())
                .unwrap_or("")
                .to_string();
            if url.trim().is_empty() {
                continue;
            }
            let title = e
                .get("title")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string();
            let favicon = e
                .get("favicon")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string();
            let note = e
                .get("note")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string();
            let when = e
                .get("starred_at")
                .or_else(|| e.get("saved_at"))
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string();
            let article_cached = e
                .get("article_cached")
                .and_then(|b| b.as_bool())
                .unwrap_or(false);
            let offline_saved = e
                .get("offline_saved")
                .and_then(|b| b.as_bool())
                .unwrap_or(false);
            imported.push((
                url,
                title,
                favicon,
                note,
                when,
                article_cached,
                offline_saved,
            ));
        }
    };

    if legacy_global.is_file() {
        ingest_file(&legacy_global);
    }
    if legacy_dir.is_dir() {
        if let Ok(rd) = std::fs::read_dir(&legacy_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|e| e.to_str()) == Some("json") {
                    ingest_file(&p);
                }
            }
        }
        // Move article sidecars into star-system/
        let dest = articles_dir();
        let _ = std::fs::create_dir_all(&dest);
        if let Ok(rd) = std::fs::read_dir(&legacy_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                let name = p.file_name().map(|n| n.to_owned());
                if p.extension().and_then(|e| e.to_str()) == Some("html") {
                    if let Some(name) = name {
                        let _ = std::fs::rename(&p, dest.join(name));
                    }
                }
            }
        }
    }

    if imported.is_empty() {
        return false;
    }

    let mut changed = false;
    let mut n = 0usize;
    for (url, title, favicon, note, when, article_cached, offline_saved) in imported {
        let key = url_key(&url);
        if key.is_empty() {
            continue;
        }
        if let Some(existing) = store
            .stars
            .iter_mut()
            .find(|s| asx_sessions::normalize_url(&s.url) == key)
        {
            let newer = starred_unix(&when) > starred_unix(&existing.starred_at);
            if newer && !when.is_empty() {
                existing.starred_at = when;
            }
            if existing.note.is_empty() && !note.is_empty() {
                existing.note = note;
            }
            existing.article_cached |= article_cached;
            existing.offline_saved |= offline_saved;
            changed = true;
            n += 1;
            continue;
        }
        if store.stars.len() >= SOFT_CAP {
            break;
        }
        let domain = domain_of(&url);
        store.stars.push(Star {
            id: new_id(),
            url: key,
            title: if title.is_empty() { url } else { title },
            favicon,
            domain,
            starred_at: if when.is_empty() { now_iso() } else { when },
            note,
            article_cached,
            offline_saved,
        });
        changed = true;
        n += 1;
    }

    if changed {
        eprintln!("Migrated reading-list → star-system.json ({n} entries).");
        // Best-effort cleanup of legacy global file after successful merge.
        let _ = std::fs::remove_file(legacy_global);
    }
    changed
}

pub fn register(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_STAR_SYSTEM) {
        return;
    }
    register_panel_ui(shell);
    // Chrome Ctrl+D → Star System (Bookmarks no longer own this shortcut).
    register_action(shell, "toggle-star", &["<Control>d"], |s| {
        if let Some(id) = s.active_id() {
            toggle_tab(s, &id);
        } else {
            s.toast("No active tab");
        }
    });
    register_action_with_id(shell, "tab-toggle-star", |s, id| {
        toggle_tab(s, &TabId(id.to_string()));
    });
    register_action_with_id(shell, "tab-star-read", |s, id| {
        read_tab(s, &TabId(id.to_string()));
    });
    register_action(shell, "show-star-system", &[], |s| {
        panels::toggle(s, PANEL_ID);
    });
    register_action(shell, "export-star-system", &[], |s| {
        export_txt_dialog(s);
    });
    register_command(
        shell,
        Command::new(
            "toggle-star",
            "Star / Unstar",
            "non-starred-symbolic",
            |s| {
                if let Some(id) = s.active_id() {
                    toggle_tab(s, &id);
                } else {
                    s.toast("No active tab");
                }
            },
        )
        .shortcut("Ctrl+D")
        .when(|s| s.active_id().is_some()),
    );
    register_command(
        shell,
        Command::new(
            "show-star-system",
            "Star System",
            "starred-symbolic",
            |s| panels::toggle(s, PANEL_ID),
        ),
    );
    register_command(
        shell,
        Command::new(
            "export-star-system",
            "Export Star System",
            "document-save-as-symbolic",
            |s| export_txt_dialog(s),
        ),
    );
}

pub fn toggle_tab(shell: &Shell, id: &TabId) {
    if !asx_safety::feature_on(shell, keys::FEATURE_STAR_SYSTEM) {
        shell.toast("Star System is off in Settings → Features");
        return;
    }
    let (url, title) = {
        let b = shell.browser();
        let Some(tab) = b.tab(id) else {
            shell.toast("Tab gone");
            return;
        };
        if tab.private || tab.incognito {
            shell.toast("Incognito / private tabs stay out of the Star System");
            return;
        }
        (tab.url.clone(), tab.title.clone())
    };
    if url.is_empty() || url == "about:blank" {
        shell.toast("Open a page before starring");
        return;
    }

    let mut store = load_disk();
    if is_starred(&store, &url) {
        remove_star(&mut store, &url);
        if let Err(e) = save_disk(&store) {
            shell.toast(&format!("Unstar failed: {e}"));
            return;
        }
        shell.toast("Removed from Star System.");
        refresh_panel_if_open(shell);
        return;
    }

    let star = match upsert_star(&mut store, &url, &title, "", "") {
        Ok(s) => s,
        Err(e) => {
            shell.toast(&format!("Star failed: {e}"));
            return;
        }
    };
    if let Err(e) = save_disk(&store) {
        shell.toast(&format!("Star failed: {e}"));
        return;
    }
    shell.toast("Added to Star System.");
    panels::show(shell, PANEL_ID);
    refresh_panel_if_open(shell);

    // Cache-on-star: extract article from the already-loaded page.
    let Some(page) = shell.ensure_page(id) else {
        return;
    };
    let star_id = star.id.clone();
    let url_c = star.url.clone();
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let html = match page.eval(EXTRACT_JS, &World::Page).await {
            Ok(v) => v.as_str().unwrap_or("").to_string(),
            Err(e) => {
                tracing::warn!(error = %e, "star-system extract failed");
                String::new()
            }
        };
        let Some(shell) = weak.upgrade() else { return };
        if html.trim().is_empty() {
            set_article_cached(&star_id, false);
            return;
        }
        match write_sidecar(&url_c, &html) {
            Ok(_) => {
                set_article_cached(&star_id, true);
                refresh_panel_if_open(&shell);
            }
            Err(e) => {
                tracing::warn!(error = %e, "star-system sidecar write failed");
                set_article_cached(&star_id, false);
            }
        }
    });
}

/// Read starred article for this tab's URL (star first if needed).
pub fn read_tab(shell: &Shell, id: &TabId) {
    let (url, title) = {
        let b = shell.browser();
        let Some(tab) = b.tab(id) else {
            shell.toast("Tab gone");
            return;
        };
        (tab.url.clone(), tab.title.clone())
    };
    if url.is_empty() || url == "about:blank" {
        shell.toast("Nothing to read on this page");
        return;
    }
    let key = url_key(&url);
    let store = load_disk();
    if let Some(star) = store
        .stars
        .iter()
        .find(|s| asx_sessions::normalize_url(&s.url) == key)
        .cloned()
    {
        open_read_modal(shell, &star);
        return;
    }
    toggle_tab(shell, id);
    let store = load_disk();
    let star = store
        .stars
        .into_iter()
        .find(|s| asx_sessions::normalize_url(&s.url) == key)
        .unwrap_or(Star {
            id: new_id(),
            url: key,
            title,
            favicon: String::new(),
            domain: domain_of(&url),
            starred_at: now_iso(),
            note: String::new(),
            article_cached: false,
            offline_saved: false,
        });
    open_read_modal(shell, &star);
}

fn refresh_panel_if_open(shell: &Shell) {
    PANEL.with(|p| {
        if let Some((w, r)) = p.borrow().as_ref()
            && let Some(w) = w.upgrade()
            && w.is_mapped()
        {
            r(shell);
        }
    });
}

fn register_panel_ui(shell: &Shell) {
    register_panel(
        shell,
        Panel {
            id: PANEL_ID.into(),
            title: "Star System".into(),
            icon: "starred-symbolic".into(),
            build: Rc::new(|s| {
                let (w, refresh) = build_panel(s);
                PANEL.with(|p| {
                    *p.borrow_mut() = Some((w.downgrade(), refresh.clone()));
                });
                let weak = s.downgrade();
                let r = refresh.clone();
                w.connect_map(move |_| {
                    if let Some(s) = weak.upgrade() {
                        r(&s);
                    }
                });
                w
            }),
        },
    );
}

fn build_panel(shell: &Shell) -> (gtk::Widget, Rc<dyn Fn(&Shell)>) {
    let weak = shell.downgrade();
    let frame = ui::frame("Star System", move || {
        if let Some(s) = weak.upgrade() {
            panels::close(&s);
        }
    });
    frame.subtitle.set_text("Global · grouped by domain · click opens");
    frame.subtitle.set_visible(true);

    let list = ui::list();
    frame.body.append(&ui::scroller(&list));

    let count = ui::count("0 stars");
    count.set_hexpand(true);
    frame.foot.append(&count);

    let export = ui::pill("Export", false);
    export.set_tooltip_text(Some("Export Star System as a .txt file"));
    let weak_e = shell.downgrade();
    export.connect_clicked(move |_| {
        if let Some(s) = weak_e.upgrade() {
            export_txt_dialog(&s);
        }
    });
    frame.foot.append(&export);

    let clear = ui::pill_danger("Clear All");
    clear.add_css_class("danger");
    let weak = shell.downgrade();
    clear.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        confirm_clear_all(&s);
    });
    frame.foot.append(&clear);
    panels::escape_closes(shell, &frame.root);

    let list_w = list.clone();
    let count_w = count.clone();
    let refresh: Rc<dyn Fn(&Shell)> = Rc::new(move |s: &Shell| {
        rebuild_list(s, &list_w, &count_w);
    });
    (frame.root.upcast(), refresh)
}

fn rebuild_list(shell: &Shell, list: &gtk::ListBox, count: &gtk::Label) {
    ui::clear_list(list);
    let mut store = load_disk();
    for s in &mut store.stars {
        s.article_cached = sidecar_path(&s.url).is_file();
    }
    let n = store.stars.len();
    let domains = group_by_domain(&store).len();
    count.set_text(&if n == 0 {
        "0 stars".into()
    } else if n == 1 {
        format!("1 star across {domains} domain{}", if domains == 1 { "" } else { "s" })
    } else {
        format!("{n} stars across {domains} domain{}", if domains == 1 { "" } else { "s" })
    });
    if store.stars.is_empty() {
        let empty_row = gtk::ListBoxRow::new();
        empty_row.set_activatable(false);
        empty_row.set_selectable(false);
        empty_row.set_child(Some(&ui::empty(
            "No stars yet.\nUse Star (☆ / Ctrl+D) on a tab to add it.",
        )));
        list.append(&empty_row);
        return;
    }
    for (domain, stars) in group_by_domain(&store) {
        let header = gtk::ListBoxRow::new();
        header.set_activatable(false);
        header.set_selectable(false);
        let cap = ui::caption(&format!("◆ {domain}"));
        cap.set_margin_start(12);
        cap.set_margin_top(8);
        cap.set_margin_bottom(2);
        header.set_child(Some(&cap));
        list.append(&header);
        for star in stars {
            list.append(&row_for(shell, &star));
        }
    }
}

fn row_for(shell: &Shell, star: &Star) -> gtk::ListBoxRow {
    let title = if star.title.trim().is_empty() {
        star.url.as_str()
    } else {
        star.title.as_str()
    };
    let mark = gtk::Image::from_icon_name("starred-symbolic");
    mark.add_css_class("file-mark");
    let r = ui::row(&mark, title, &star.url);
    r.row.set_tooltip_text(Some(&star.url));
    r.row.set_activatable(true);

    let when = gtk::Label::new(Some(&format_starred(&star.starred_at)));
    when.add_css_class("row-side");
    when.set_xalign(1.0);
    when.set_width_chars(10);
    when.set_tooltip_text(Some(&star.starred_at));
    r.end.append(&when);

    let read_tip = if star.article_cached {
        "Read — cached article (no network)"
    } else {
        "Read — extract article (may need network once)"
    };
    let read_btn = ui::icon_button("view-reader-symbolic", read_tip);
    let star_c = star.clone();
    let weak = shell.downgrade();
    read_btn.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        open_read_modal(&s, &star_c);
    });
    r.end.append(&read_btn);

    let offline_icon = if star.offline_saved {
        "emblem-ok-symbolic"
    } else {
        "folder-download-symbolic"
    };
    let offline_tip = if star.offline_saved {
        "Saved for offline"
    } else {
        "Save for Offline"
    };
    let offline_btn = ui::icon_button(offline_icon, offline_tip);
    let weak = shell.downgrade();
    offline_btn.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        s.toast("Save for Offline is not available yet.");
    });
    r.end.append(&offline_btn);

    let remove = ui::icon_button("user-trash-symbolic", "Unstar");
    let url = star.url.clone();
    let weak = shell.downgrade();
    remove.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        let mut store = load_disk();
        if remove_star(&mut store, &url) {
            if let Err(e) = save_disk(&store) {
                s.toast(&format!("Remove failed: {e}"));
            } else {
                s.toast("Removed from Star System.");
                refresh_panel_if_open(&s);
            }
        }
    });
    r.end.append(&remove);

    let open_url = star.url.clone();
    let weak = shell.downgrade();
    r.row.connect_activate(move |_| {
        let Some(s) = weak.upgrade() else { return };
        open_entry(&s, &open_url);
    });

    r.row
}

fn format_starred(starred_at: &str) -> String {
    let t = starred_at.trim();
    if t.is_empty() {
        return String::new();
    }
    if let Ok(dt) = glib::DateTime::from_iso8601(t, None) {
        if let Ok(local) = dt.to_local() {
            if let Ok(s) = local.format("%b %-d") {
                return s.to_string();
            }
        }
    }
    t.chars().take(10).collect()
}

fn open_entry(shell: &Shell, url: &str) {
    let full = ensure_http_url(url);
    shell.open(
        &full,
        crate::shell::OpenTab {
            foreground: true,
            ..Default::default()
        },
    );
}

fn close_read_dialog() {
    READ_DIALOG.with(|c| {
        if let Some(d) = c.borrow_mut().take().and_then(|w| w.upgrade()) {
            d.close();
        }
    });
}

fn open_read_modal(shell: &Shell, star: &Star) {
    close_read_dialog();

    let dialog = adw::Dialog::new();
    dialog.set_title(&star.title);
    dialog.set_content_width(720);
    dialog.set_content_height(820);

    let view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);
    let title_lab = gtk::Label::new(Some(&star.title));
    title_lab.add_css_class("heading");
    title_lab.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title_lab.set_max_width_chars(48);
    header.set_title_widget(Some(&title_lab));
    view.add_top_bar(&header);

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);

    let loading = gtk::Box::new(gtk::Orientation::Vertical, 12);
    loading.set_valign(gtk::Align::Center);
    loading.set_halign(gtk::Align::Center);
    let spinner = gtk::Spinner::new();
    spinner.set_spinning(true);
    spinner.set_size_request(32, 32);
    loading.append(&spinner);
    let loading_lab = gtk::Label::new(Some("Loading article…"));
    loading_lab.add_css_class("dim-label");
    loading.append(&loading_lab);
    stack.add_named(&loading, Some("loading"));

    let err_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
    err_box.set_valign(gtk::Align::Center);
    err_box.set_halign(gtk::Align::Center);
    err_box.set_margin_start(24);
    err_box.set_margin_end(24);
    let err_lab = gtk::Label::new(Some(
        "Could not extract article. Try again or open the full page.",
    ));
    err_lab.set_wrap(true);
    err_lab.set_justify(gtk::Justification::Center);
    err_box.append(&err_lab);
    stack.add_named(&err_box, Some("error"));

    let web = article_webview();
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_child(Some(&web));
    stack.add_named(&scroll, Some("article"));

    view.set_content(Some(&stack));

    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    foot.set_margin_start(12);
    foot.set_margin_end(12);
    foot.set_margin_top(8);
    foot.set_margin_bottom(12);

    let open_full = gtk::Button::with_label("Open Full Page");
    open_full.add_css_class("pill");
    let weak = shell.downgrade();
    let url = star.url.clone();
    let d_close = dialog.clone();
    open_full.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        open_entry(&s, &url);
        d_close.close();
    });
    foot.append(&open_full);

    let save_off = gtk::Button::with_label("Save for Offline");
    save_off.add_css_class("pill");
    let weak = shell.downgrade();
    save_off.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        s.toast("Save for Offline is not available yet.");
    });
    foot.append(&save_off);

    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    foot.append(&spacer);

    let close = gtk::Button::with_label("Close");
    close.add_css_class("pill");
    let d = dialog.clone();
    close.connect_clicked(move |_| {
        d.close();
    });
    foot.append(&close);

    view.add_bottom_bar(&foot);
    dialog.set_child(Some(&view));

    READ_DIALOG.with(|c| *c.borrow_mut() = Some(glib::object::ObjectExt::downgrade(&dialog)));
    dialog.connect_closed(|_| {
        READ_DIALOG.with(|c| *c.borrow_mut() = None);
    });
    dialog.present(Some(shell.window()));

    let cached = star.article_cached;
    let url = star.url.clone();
    let star_id = star.id.clone();
    let base = ensure_http_url(&star.url);

    if cached {
        if let Some(frag) = read_sidecar(&url) {
            web.load_html(&wrap_article(&frag), Some(&base));
            stack.set_visible_child_name("article");
            return;
        }
        set_article_cached(&star_id, false);
    }

    stack.set_visible_child_name("loading");
    lazy_extract_into(shell, &star_id, &url, &base, &web, &stack);
}

fn article_webview() -> webkit6::WebView {
    let session = webkit6::NetworkSession::new_ephemeral();
    let web = webkit6::WebView::builder()
        .network_session(&session)
        .hexpand(true)
        .vexpand(true)
        .build();
    if let Some(settings) = WebViewExt::settings(&web) {
        settings.set_enable_javascript(false);
        settings.set_enable_developer_extras(false);
        settings.set_enable_write_console_messages_to_stdout(false);
        settings.set_javascript_can_access_clipboard(false);
        settings.set_javascript_can_open_windows_automatically(false);
    }
    web
}

fn lazy_extract_into(
    shell: &Shell,
    star_id: &str,
    url: &str,
    base: &str,
    article_web: &webkit6::WebView,
    stack: &gtk::Stack,
) {
    let session = webkit6::NetworkSession::new_ephemeral();
    let hidden = webkit6::WebView::builder()
        .network_session(&session)
        .build();
    if let Some(settings) = WebViewExt::settings(&hidden) {
        settings.set_enable_javascript(true);
        settings.set_enable_developer_extras(false);
    }

    let article_web = article_web.clone();
    let stack = stack.clone();
    let star_id = star_id.to_string();
    let url = url.to_string();
    let base = base.to_string();
    let weak = shell.downgrade();
    let hidden_keep = Rc::new(RefCell::new(Some(hidden.clone())));
    let done = Rc::new(Cell::new(false));

    {
        let stack = stack.clone();
        let done = done.clone();
        let hidden_keep = hidden_keep.clone();
        glib::timeout_add_local_once(Duration::from_secs(LAZY_TIMEOUT_SECS), move || {
            if done.get() {
                return;
            }
            done.set(true);
            let _ = hidden_keep.borrow_mut().take();
            stack.set_visible_child_name("error");
        });
    }

    let done_c = done.clone();
    let hidden_keep_c = hidden_keep.clone();
    let load_url = base.clone();
    hidden.connect_load_changed(move |view, event| {
        if event != webkit6::LoadEvent::Finished {
            return;
        }
        if done_c.get() {
            return;
        }
        let article_web = article_web.clone();
        let stack = stack.clone();
        let star_id = star_id.clone();
        let url = url.clone();
        let base = base.clone();
        let weak = weak.clone();
        let done = done_c.clone();
        let hidden_keep = hidden_keep_c.clone();
        let view = view.clone();
        glib::spawn_future_local(async move {
            let result = view
                .evaluate_javascript_future(EXTRACT_JS, None, None)
                .await;
            if done.get() {
                return;
            }
            done.set(true);
            let _ = hidden_keep.borrow_mut().take();

            let html = match result {
                Ok(val) => val.to_str().to_string(),
                Err(e) => {
                    tracing::warn!(error = %e, "star lazy extract failed");
                    String::new()
                }
            };

            if html.trim().is_empty() {
                stack.set_visible_child_name("error");
                return;
            }
            if let Err(e) = write_sidecar(&url, &html) {
                tracing::warn!(error = %e, "star lazy sidecar write failed");
                stack.set_visible_child_name("error");
                return;
            }
            set_article_cached(&star_id, true);
            article_web.load_html(&wrap_article(&html), Some(&base));
            stack.set_visible_child_name("article");
            if let Some(s) = weak.upgrade() {
                refresh_panel_if_open(&s);
            }
        });
    });
    hidden.load_uri(&load_url);
}

fn export_txt(store: &Store) -> String {
    let mut out = String::new();
    out.push_str("# Star System — ASX Satellite\n");
    out.push_str(&format!("# {} stars\n\n", store.stars.len()));
    let mut stars = store.stars.clone();
    stars.sort_by(|a, b| {
        starred_unix(&b.starred_at)
            .partial_cmp(&starred_unix(&a.starred_at))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for s in stars {
        let title = if s.title.trim().is_empty() {
            s.url.as_str()
        } else {
            s.title.as_str()
        };
        out.push_str(title);
        out.push('\n');
        out.push_str(&ensure_http_url(&s.url));
        out.push('\n');
        out.push_str(&format!("Starred: {}\n", s.starred_at));
        if !s.note.trim().is_empty() {
            out.push_str(&format!("Note: {}\n", s.note));
        }
        out.push('\n');
    }
    out
}

fn export_txt_dialog(shell: &Shell) {
    let store = load_disk();
    if store.stars.is_empty() {
        shell.toast("Star System is empty — nothing to export");
        return;
    }
    let body = export_txt(&store);
    let stamp = glib::DateTime::now_local()
        .ok()
        .and_then(|d| d.format("%Y-%m-%d").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "export".into());
    let initial = format!("star-system-{stamp}.txt");
    let dialog = gtk::FileDialog::builder()
        .title("Export Star System as…")
        .initial_name(&initial)
        .build();
    let weak = shell.downgrade();
    dialog.save(
        Some(shell.window()),
        gio::Cancellable::NONE,
        move |res| {
            let Some(s) = weak.upgrade() else { return };
            let Ok(file) = res else { return };
            let Some(path) = file.path() else {
                s.toast("Export failed: no path");
                return;
            };
            match std::fs::write(&path, &body) {
                Ok(()) => s.toast(&format!("Exported {}", path.display())),
                Err(e) => s.toast(&format!("Export failed: {e}")),
            }
        },
    );
}

fn confirm_clear_all(shell: &Shell) {
    let dialog = adw::AlertDialog::new(
        Some("Clear all stars?"),
        Some(
            "Removes every starred URL from the Star System list on this computer. History, bookmarks, and open tabs stay. Cached article files for those stars are left on disk until you delete them separately. This can’t be undone.",
        ),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("clear", "Clear All");
    dialog.set_response_appearance("clear", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let weak = shell.downgrade();
    dialog.connect_response(None, move |_, r| {
        if r != "clear" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        match save_disk(&Store::default()) {
            Ok(()) => {
                s.toast("Star System cleared");
                refresh_panel_if_open(&s);
            }
            Err(e) => s.toast(&format!("Clear failed: {e}")),
        }
    });
    dialog.present(Some(shell.window()));
}

/// Tab-menu label for the active URL in this tab.
pub fn tab_menu_label(shell: &Shell, id: &TabId) -> &'static str {
    let url = shell
        .browser()
        .tab(id)
        .map(|t| t.url.clone())
        .unwrap_or_default();
    if url.is_empty() || url == "about:blank" {
        return "Star";
    }
    let store = load_disk();
    if is_starred(&store, &url) {
        "Unstar"
    } else {
        "Star"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("asx-star-system-{tag}-{nanos}"));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("star-system.json")
    }

    #[test]
    fn upsert_by_url_uniqueness() {
        let path = temp_path("uniq");
        let mut store = Store::default();
        upsert_star(&mut store, "https://Example.com/a/", "One", "", "").unwrap();
        upsert_star(&mut store, "http://www.example.com/a", "Two", "", "").unwrap();
        assert_eq!(store.stars.len(), 1);
        assert_eq!(store.stars[0].title, "Two");
        save(&path, &store).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.stars.len(), 1);
        assert!(is_starred(&loaded, "https://example.com/a"));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(path.parent().unwrap());
    }

    #[test]
    fn unstar_removal() {
        let mut store = Store::default();
        upsert_star(&mut store, "https://a.example/x", "A", "", "").unwrap();
        assert!(is_starred(&store, "https://a.example/x"));
        assert!(remove_star(&mut store, "https://a.example/x"));
        assert!(!is_starred(&store, "https://a.example/x"));
        assert!(!remove_star(&mut store, "https://a.example/x"));
    }

    #[test]
    fn soft_cap_rejects_501st() {
        let mut store = Store::default();
        for i in 0..SOFT_CAP {
            upsert_star(
                &mut store,
                &format!("https://cap.example/{i}"),
                &format!("T{i}"),
                "",
                "",
            )
            .unwrap();
        }
        assert_eq!(store.stars.len(), SOFT_CAP);
        let err = upsert_star(&mut store, "https://cap.example/new", "Nope", "", "").unwrap_err();
        assert!(err.contains("soft-cap"), "{err}");
        assert_eq!(store.stars.len(), SOFT_CAP);
        // Updating an existing entry still works at cap.
        upsert_star(
            &mut store,
            "https://cap.example/0",
            "Updated",
            "",
            "",
        )
        .unwrap();
        assert_eq!(store.stars.len(), SOFT_CAP);
    }

    #[test]
    fn domain_grouping_newest_first_within_domain() {
        let mut store = Store::default();
        // Stagger starred_at so sort is deterministic.
        let mut a1 = upsert_star(&mut store, "https://alpha.test/1", "A1", "", "").unwrap();
        let mut a2 = upsert_star(&mut store, "https://alpha.test/2", "A2", "", "").unwrap();
        let mut b1 = upsert_star(&mut store, "https://beta.test/1", "B1", "", "").unwrap();
        a1.starred_at = "2026-01-01T00:00:00Z".into();
        a2.starred_at = "2026-06-01T00:00:00Z".into();
        b1.starred_at = "2026-03-01T00:00:00Z".into();
        store.stars = vec![a1, a2, b1];

        let groups = group_by_domain(&store);
        assert_eq!(groups.len(), 2);
        // alpha has newest (Jun) → first domain group; within alpha, A2 then A1.
        assert_eq!(groups[0].0, "alpha.test");
        assert_eq!(groups[0].1[0].title, "A2");
        assert_eq!(groups[0].1[1].title, "A1");
        assert_eq!(groups[1].0, "beta.test");
        assert_eq!(groups[1].1[0].title, "B1");
    }

    #[test]
    fn domain_of_from_normalized_key() {
        assert_eq!(domain_of("example.com/path"), "example.com");
        assert_eq!(domain_of("https://WWW.Example.COM/x"), "www.example.com");
    }
}
