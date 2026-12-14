//! Reading List — **deprecated / merged into Star System (0.8.0)**.
//!
//! UI registration is a no-op. One-time data migration lives in
//! [`crate::features::asx_star_system::migrate_reading_list_into`]. Helpers
//! below remain only so old call sites compile until fully removed.
#![allow(dead_code)]

#[allow(unused_imports)]
use crate::actions::{
    Command, Panel, register_action, register_action_with_id, register_command, register_panel,
};
use crate::features::asx_safety;
use crate::features::asx_sessions;
use crate::features::format;
use crate::features::panels;
use crate::features::ui;
use crate::platform::Glib;
use crate::shell::{GtkShell, Shell};
use copper_core::addons::bundle::sha256_hex;
use copper_core::settings::keys;
use copper_core::TabId;
use copper_engine::{PageView, World};
use copper_shell_core::format::Calendar;
use gtk4 as gtk;
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use webkit6::prelude::*;

const PANEL_ID: &str = "reading-list";
const SOFT_CAP: usize = 10_000;
/// Max sidecar fragment size (truncate, still mark cached).
const ARTICLE_MAX: usize = 500 * 1024;
const LAZY_TIMEOUT_SECS: u64 = 10;

/// Lightweight article extract — clones before strip so the live page stays intact.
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
  html, body {
    margin: 0; padding: 0;
    background: #F5EDD8;
    color: #0A0809;
  }
  body {
    font-family: "Noto Serif", "Source Serif 4", Georgia, serif;
    max-width: 65ch;
    margin: 2rem auto;
    line-height: 1.6;
    padding: 0 1rem 3rem;
    font-size: 18px;
  }
  img, video { max-width: 100%; height: auto; }
  a { color: #7C3AED; }
  h1, h2, h3 {
    font-family: Inter, Cantarell, system-ui, sans-serif;
    line-height: 1.25;
  }
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub favicon: String,
    #[serde(default)]
    pub note: String,
    pub saved_at: String,
    #[serde(default)]
    pub offline_saved: bool,
    /// True when a sidecar `.article.html` exists for this URL.
    #[serde(default)]
    pub article_cached: bool,
    /// Legacy inline HTML (migrated to sidecar on load; never written again).
    #[serde(default, skip_serializing)]
    pub article_html: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Store {
    entries: Vec<Entry>,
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

/// Pre-0.7.8 global list (migrated once into the first container that loads it).
fn legacy_store_path() -> PathBuf {
    data_dir().join("reading-list.json")
}

fn stores_dir() -> PathBuf {
    data_dir().join("reading-list")
}

fn safe_container_id(container_id: &str) -> String {
    container_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn store_path(container_id: &str) -> PathBuf {
    stores_dir().join(format!("{}.json", safe_container_id(container_id)))
}

fn articles_dir() -> PathBuf {
    stores_dir()
}

fn offline_root() -> PathBuf {
    data_dir().join("offline")
}

fn active_container_id(shell: &Shell) -> String {
    shell.browser().current_space_id().to_string()
}

/// No-op: Reading List UI is gone (merged into Star System).
pub fn on_space_changed(_shell: &Shell) {}

fn url_key(url: &str) -> String {
    asx_sessions::normalize_url(url)
}

fn sidecar_stem(url: &str) -> String {
    let hex = sha256_hex(url_key(url).as_bytes());
    hex.chars().take(16).collect()
}

fn sidecar_path(url: &str) -> PathBuf {
    articles_dir().join(format!("{}.article.html", sidecar_stem(url)))
}

/// ISO-8601 UTC (`2026-11-30T04:12:33Z`). Legacy unix-seconds strings still parse.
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

/// Unix seconds from `saved_at` (ISO-8601 or legacy bare seconds).
fn saved_unix(saved_at: &str) -> f64 {
    let t = saved_at.trim();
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

/// Treeview "Saved" cell: `Today 15:41`, `Yesterday 09:02`, `28 Oct 15:41`.
fn format_saved(saved_at: &str) -> String {
    let unix = saved_unix(saved_at);
    if unix <= 0.0 {
        return "—".into();
    }
    let day = format::day::<Glib>(unix);
    let clock = format::clock::<Glib>(unix);
    if day == "Today" || day == "Yesterday" {
        format!("{day} {clock}")
    } else if let Some(c) = Glib::civil(unix) {
        // Compact column: `28 Oct 15:41` (year only when not this year).
        let now = copper_core::date::now_unix();
        let this_year = Glib::civil(now).map(|n| n.year).unwrap_or(c.year);
        let mon = Glib::month_name(c.month)
            .chars()
            .take(3)
            .collect::<String>();
        if c.year == this_year {
            format!("{day_n} {mon} {clock}", day_n = c.day)
        } else {
            format!("{day_n} {mon} {year} {clock}", day_n = c.day, year = c.year)
        }
    } else {
        format!("{day} {clock}")
    }
}

/// Rewrite legacy bare-unix `saved_at` values to ISO-8601 UTC.
fn migrate_saved_at(store: &mut Store) -> bool {
    let mut dirty = false;
    for e in &mut store.entries {
        let t = e.saved_at.trim();
        if t.is_empty() {
            continue;
        }
        if t.parse::<u64>().is_ok() {
            let unix = saved_unix(t) as i64;
            if let Ok(d) = glib::DateTime::from_unix_utc(unix)
                && let Ok(s) = d.format("%Y-%m-%dT%H:%M:%SZ")
            {
                e.saved_at = s.to_string();
                dirty = true;
            }
        }
    }
    dirty
}

fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("rl-{nanos}")
}

fn load(container_id: &str) -> Store {
    let path = store_path(container_id);
    let mut store = if path.is_file() {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Store::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    } else {
        // One-shot: attach the old global list to the first container that needs it.
        migrate_legacy_into(container_id).unwrap_or_default()
    };
    migrate_inline_html(container_id, &mut store);
    if migrate_saved_at(&mut store) {
        let _ = save(container_id, &store);
    }
    store
}

fn save(container_id: &str, store: &Store) -> std::io::Result<()> {
    let dir = stores_dir();
    std::fs::create_dir_all(&dir)?;
    let path = store_path(container_id);
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(store)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Move pre-0.7.8 `reading-list.json` into this container's store once.
fn migrate_legacy_into(container_id: &str) -> Option<Store> {
    let legacy = legacy_store_path();
    if !legacy.is_file() {
        return None;
    }
    let raw = std::fs::read_to_string(&legacy).ok()?;
    let store: Store = serde_json::from_str(&raw).unwrap_or_default();
    if save(container_id, &store).is_ok() {
        let bak = legacy.with_extension("json.migrated");
        let _ = std::fs::rename(&legacy, &bak);
        Some(store)
    } else {
        Some(store)
    }
}

/// True when any container's list still references this URL (shared sidecar).
fn sidecar_referenced(url: &str) -> bool {
    let key = url_key(url);
    let Ok(rd) = std::fs::read_dir(stores_dir()) else {
        return false;
    };
    for ent in rd.flatten() {
        let path = ent.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(store) = serde_json::from_str::<Store>(&raw) else {
            continue;
        };
        if store
            .entries
            .iter()
            .any(|e| asx_sessions::normalize_url(&e.url) == key)
        {
            return true;
        }
    }
    false
}

/// Move legacy inline `article_html` into sidecars once.
fn migrate_inline_html(container_id: &str, store: &mut Store) {
    let mut dirty = false;
    for e in &mut store.entries {
        if e.article_html.is_empty() {
            // Heal flag from disk.
            if e.article_cached && !sidecar_path(&e.url).is_file() {
                e.article_cached = false;
                dirty = true;
            } else if !e.article_cached && sidecar_path(&e.url).is_file() {
                e.article_cached = true;
                dirty = true;
            }
            continue;
        }
        if write_sidecar(&e.url, &e.article_html).is_ok() {
            e.article_cached = true;
            e.article_html.clear();
            dirty = true;
        }
    }
    if dirty {
        let _ = save(container_id, store);
    }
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
        // Avoid cutting mid-tag awkwardly — trim to last `>`.
        if let Some(i) = body.rfind('>') {
            body.truncate(i + 1);
        }
    }
    let dir = articles_dir();
    std::fs::create_dir_all(&dir)?;
    let path = sidecar_path(url);
    let tmp = path.with_extension("html.tmp");
    std::fs::write(&tmp, &body)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

fn read_sidecar(url: &str) -> Option<String> {
    let path = sidecar_path(url);
    let raw = std::fs::read_to_string(&path).ok()?;
    if raw.trim().is_empty() {
        None
    } else {
        Some(raw)
    }
}

fn delete_sidecar(url: &str) {
    let _ = std::fs::remove_file(sidecar_path(url));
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

/// True when an offline snapshot folder for this URL exists (Offline feature park).
pub fn offline_exists_for_url(url: &str) -> bool {
    let full = ensure_http_url(url);
    let Ok(parsed) = url::Url::parse(&full) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or("");
    if host.is_empty() {
        return false;
    }
    offline_root().join(host).is_dir()
}

/// No UI. Reading List merged into Star System — do not register panel/actions/commands.
pub fn register(_shell: &Shell) {}

/// Whether this URL is already on *this container's* reading list.
fn already_saved(container_id: &str, url: &str) -> bool {
    let key = url_key(url);
    load(container_id)
        .entries
        .iter()
        .any(|e| asx_sessions::normalize_url(&e.url) == key)
}

pub fn save_tab(shell: &Shell, id: &TabId) {
    if !asx_safety::feature_on(shell, keys::FEATURE_READING_LIST) {
        shell.toast("Reading List is off in Settings → Features");
        return;
    }
    let container_id = active_container_id(shell);
    let (url, title, favicon) = {
        let b = shell.browser();
        let Some(tab) = b.tab(id) else {
            shell.toast("Tab gone");
            return;
        };
        if tab.private || tab.incognito {
            shell.toast("Incognito / private tabs stay out of the reading list");
            return;
        }
        (tab.url.clone(), tab.title.clone(), String::new())
    };
    if url.is_empty() || url == "about:blank" {
        shell.toast("Open a page before saving for later");
        return;
    }

    // Already saved in this container → toggle the list (no duplicate).
    if already_saved(&container_id, &url) {
        panels::toggle(shell, PANEL_ID);
        return;
    }

    let entry = match upsert(&container_id, &url, &title, &favicon, "") {
        Ok(entry) => entry,
        Err(e) => {
            shell.toast(&format!("Reading list save failed: {e}"));
            return;
        }
    };
    crate::features::asx_session_stats::record_reading_list_add(shell, &url);
    shell.toast("Saved to this container's reading list.");
    panels::show(shell, PANEL_ID);

    // Extract from the already-loaded page (non-destructive clone in JS).
    let Some(page) = shell.ensure_page(id) else {
        return;
    };
    let entry_id = entry.id.clone();
    let url_c = entry.url.clone();
    let cid = container_id.clone();
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let html = match page.eval(EXTRACT_JS, &World::Page).await {
            Ok(v) => v.as_str().unwrap_or("").to_string(),
            Err(e) => {
                tracing::warn!(error = %e, "reading-list extract failed");
                String::new()
            }
        };
        let Some(shell) = weak.upgrade() else { return };
        if html.trim().is_empty() {
            set_cached_flag(&cid, &entry_id, false);
            return;
        }
        match write_sidecar(&url_c, &html) {
            Ok(_) => {
                set_cached_flag(&cid, &entry_id, true);
                refresh_panel_if_open(&shell);
            }
            Err(e) => {
                tracing::warn!(error = %e, "reading-list sidecar write failed");
                set_cached_flag(&cid, &entry_id, false);
            }
        }
    });
}

/// Read the active tab's URL from this container's reading list (or save+read).
fn read_tab(shell: &Shell, id: &TabId) {
    let container_id = active_container_id(shell);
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
    let store = load(&container_id);
    if let Some(entry) = store
        .entries
        .iter()
        .find(|e| asx_sessions::normalize_url(&e.url) == key)
        .cloned()
    {
        open_read_modal(shell, &entry);
        return;
    }
    // Not on this container's list yet — save (extract may still be in flight), then read.
    save_tab(shell, id);
    let entry = load(&container_id)
        .entries
        .into_iter()
        .find(|e| asx_sessions::normalize_url(&e.url) == key)
        .unwrap_or(Entry {
            id: new_id(),
            url: key,
            title,
            favicon: String::new(),
            note: String::new(),
            saved_at: now_iso(),
            offline_saved: false,
            article_cached: false,
            article_html: String::new(),
        });
    open_read_modal(shell, &entry);
}

fn upsert(
    container_id: &str,
    url: &str,
    title: &str,
    favicon: &str,
    note: &str,
) -> std::io::Result<Entry> {
    let key = url_key(url);
    let mut store = load(container_id);
    let offline = offline_exists_for_url(&key);
    let cached = sidecar_path(&key).is_file();
    if let Some(existing) = store
        .entries
        .iter_mut()
        .find(|e| asx_sessions::normalize_url(&e.url) == key)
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
        existing.offline_saved = offline;
        existing.article_cached = cached || existing.article_cached;
        // Keep original save time — reading list is "when I saved this", not last touch.
        if existing.saved_at.trim().is_empty() {
            existing.saved_at = now_iso();
        }
        let out = existing.clone();
        save(container_id, &store)?;
        return Ok(out);
    }
    if store.entries.len() >= SOFT_CAP {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("Reading list soft-cap ({SOFT_CAP}) reached"),
        ));
    }
    let entry = Entry {
        id: new_id(),
        url: key,
        title: if title.is_empty() {
            url.to_string()
        } else {
            title.to_string()
        },
        favicon: favicon.to_string(),
        note: note.to_string(),
        saved_at: now_iso(),
        offline_saved: offline,
        article_cached: cached,
        article_html: String::new(),
    };
    store.entries.insert(0, entry.clone());
    save(container_id, &store)?;
    Ok(entry)
}

fn set_cached_flag(container_id: &str, id: &str, cached: bool) {
    let mut store = load(container_id);
    if let Some(e) = store.entries.iter_mut().find(|e| e.id == id) {
        e.article_cached = cached;
        let _ = save(container_id, &store);
    }
}

fn remove_id(container_id: &str, id: &str) -> std::io::Result<()> {
    let mut store = load(container_id);
    let url = store
        .entries
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.url.clone());
    store.entries.retain(|e| e.id != id);
    save(container_id, &store)?;
    // Shared sidecars: only delete when no other container still lists the URL.
    if let Some(url) = url
        && !sidecar_referenced(&url)
    {
        delete_sidecar(&url);
    }
    Ok(())
}

fn remove_all(container_id: &str) -> std::io::Result<()> {
    let store = load(container_id);
    let urls: Vec<String> = store.entries.iter().map(|e| e.url.clone()).collect();
    save(container_id, &Store::default())?;
    for url in urls {
        if !sidecar_referenced(&url) {
            delete_sidecar(&url);
        }
    }
    Ok(())
}

fn refresh_offline_flags(store: &mut Store) {
    for e in &mut store.entries {
        e.offline_saved = offline_exists_for_url(&e.url);
        e.article_cached = sidecar_path(&e.url).is_file();
    }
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
            title: "Reading List".into(),
            icon: "bookmark-symbolic".into(),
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
    let frame = ui::frame("Reading List", move || {
        if let Some(s) = weak.upgrade() {
            panels::close(&s);
        }
    });
    frame.subtitle.set_text(
        "This container only · Title · Saved · double-click opens · Read uses cache",
    );
    frame.subtitle.set_visible(true);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // Column header — treeview-style Title | Saved
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    header.add_css_class("reading-list-header");
    header.set_margin_start(16);
    header.set_margin_end(12);
    header.set_margin_top(6);
    header.set_margin_bottom(2);
    let h_title = gtk::Label::new(Some("Title"));
    h_title.add_css_class("panel-caption");
    h_title.set_xalign(0.0);
    h_title.set_hexpand(true);
    header.append(&h_title);
    let h_saved = gtk::Label::new(Some("Saved"));
    h_saved.add_css_class("panel-caption");
    h_saved.set_xalign(1.0);
    h_saved.set_width_chars(14);
    header.append(&h_saved);
    // Spacer matching action buttons width so Saved lines up with the column.
    let h_actions = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    h_actions.set_size_request(84, -1);
    header.append(&h_actions);
    content.append(&header);

    let list = ui::list();
    content.append(&list);
    frame.body.append(&ui::scroller(&content));

    let count = ui::count("0 saved");
    count.set_hexpand(true);
    frame.foot.append(&count);

    let export = ui::pill("Save as…", false);
    export.set_tooltip_text(Some("Export reading list as a .txt file"));
    let weak = shell.downgrade();
    export.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        export_txt_dialog(&s);
    });
    frame.foot.append(&export);

    let clear = ui::pill_danger("Remove All");
    clear.add_css_class("danger");
    let weak = shell.downgrade();
    clear.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        confirm_remove_all(&s);
    });
    frame.foot.append(&clear);
    panels::escape_closes(shell, &frame.root);

    let list_w = list.clone();
    let count_w = count.clone();
    let header_w = header.clone();
    let refresh: Rc<dyn Fn(&Shell)> = Rc::new(move |s: &Shell| {
        rebuild_list(s, &list_w, &count_w, &header_w);
    });
    (frame.root.upcast(), refresh)
}

fn rebuild_list(
    shell: &Shell,
    list: &gtk::ListBox,
    count: &gtk::Label,
    header: &gtk::Box,
) {
    ui::clear_list(list);
    let container_id = active_container_id(shell);
    let space_name = shell.browser().current_space().name.clone();
    let mut store = load(&container_id);
    refresh_offline_flags(&mut store);
    // Newest first.
    store.entries.sort_by(|a, b| {
        saved_unix(&b.saved_at)
            .partial_cmp(&saved_unix(&a.saved_at))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let _ = save(&container_id, &store);
    let n = store.entries.len();
    count.set_text(&if n == 1 {
        format!("1 saved · {space_name}")
    } else {
        format!("{n} saved · {space_name}")
    });
    header.set_visible(n > 0);
    if store.entries.is_empty() {
        // Empty state sits in the list so the scroller still works.
        let empty_row = gtk::ListBoxRow::new();
        empty_row.set_activatable(false);
        empty_row.set_selectable(false);
        empty_row.set_child(Some(&ui::empty(
            &format!(
                "No reading-list items in {space_name} yet.\nUse Save for Later on a tab (bookmark icon).\nEach container keeps its own list."
            ),
        )));
        list.append(&empty_row);
        return;
    }
    for entry in store.entries {
        list.append(&row_for(shell, &container_id, &entry));
    }
}

fn row_for(shell: &Shell, container_id: &str, entry: &Entry) -> gtk::ListBoxRow {
    let title = if entry.title.trim().is_empty() {
        entry.url.as_str()
    } else {
        entry.title.as_str()
    };
    let mark = gtk::Image::from_icon_name("bookmark-symbolic");
    mark.add_css_class("file-mark");
    let r = ui::row(&mark, title, "");
    r.row.set_tooltip_text(Some(&entry.url));
    r.row.set_activatable(true);

    let saved = gtk::Label::new(Some(&format_saved(&entry.saved_at)));
    saved.add_css_class("row-side");
    saved.set_xalign(1.0);
    saved.set_width_chars(14);
    saved.set_tooltip_text(Some(&entry.saved_at));
    r.end.append(&saved);

    let open_btn = ui::icon_button("document-open-symbolic", "Open in a new tab");
    let open_url = entry.url.clone();
    let weak = shell.downgrade();
    open_btn.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        open_entry(&s, &open_url, false);
    });
    r.end.append(&open_btn);

    let read_tip = if entry.article_cached {
        "Read — cached article (no network)"
    } else {
        "Read — extract article (may need network once)"
    };
    let read_btn = ui::icon_button("view-reader-symbolic", read_tip);
    let entry_c = entry.clone();
    let weak = shell.downgrade();
    read_btn.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        open_read_modal(&s, &entry_c);
    });
    r.end.append(&read_btn);

    let remove = ui::icon_button("user-trash-symbolic", "Delete");
    let id = entry.id.clone();
    let cid = container_id.to_string();
    let weak = shell.downgrade();
    remove.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        if let Err(e) = remove_id(&cid, &id) {
            s.toast(&format!("Remove failed: {e}"));
        } else {
            s.toast("Removed from this container's reading list");
            refresh_panel_if_open(&s);
        }
    });
    r.end.append(&remove);

    // Double-click / activate → open in a new tab.
    let open_url = entry.url.clone();
    let weak = shell.downgrade();
    r.row.connect_activate(move |_| {
        let Some(s) = weak.upgrade() else { return };
        open_entry(&s, &open_url, false);
    });

    r.row
}

fn open_entry(shell: &Shell, url: &str, prefer_offline: bool) {
    let full = ensure_http_url(url);
    if prefer_offline {
        if let Ok(u) = url::Url::parse(&full) {
            let host = u.host_str().unwrap_or("");
            let path = u.path();
            let offline_url = format!("asx-offline://{host}{path}");
            shell.open(
                &offline_url,
                crate::shell::OpenTab {
                    foreground: true,
                    ..Default::default()
                },
            );
            return;
        }
    }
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

fn open_read_modal(shell: &Shell, entry: &Entry) {
    close_read_dialog();

    let dialog = adw::Dialog::new();
    dialog.set_title(&entry.title);
    dialog.set_content_width(720);
    dialog.set_content_height(820);

    let view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);
    let title_lab = gtk::Label::new(Some(&entry.title));
    title_lab.add_css_class("heading");
    title_lab.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title_lab.set_max_width_chars(48);
    header.set_title_widget(Some(&title_lab));
    view.add_top_bar(&header);

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);

    // Loading page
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

    // Error page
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

    // Article WebView (JS off — pure renderer)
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
    let url = entry.url.clone();
    let offline_saved = entry.offline_saved;
    let d_close = dialog.clone();
    open_full.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        let net = gio::NetworkMonitor::default().is_network_available();
        if !net && offline_saved {
            open_entry(&s, &url, true);
        } else if !net {
            s.toast("Not available offline.");
        } else {
            open_entry(&s, &url, false);
        }
        d_close.close();
    });
    foot.append(&open_full);

    let save_off = gtk::Button::with_label("Save for Offline");
    save_off.add_css_class("pill");
    let weak = shell.downgrade();
    save_off.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        // Offline pipeline is design-parked.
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

    // Populate: cache hit → instant; miss → lazy extract.
    let cached = entry.article_cached;
    let url = entry.url.clone();
    let entry_id = entry.id.clone();
    let container_id = active_container_id(shell);
    let base = ensure_http_url(&entry.url);

    if cached {
        if let Some(frag) = read_sidecar(&url) {
            web.load_html(&wrap_article(&frag), Some(&base));
            stack.set_visible_child_name("article");
            return;
        }
        set_cached_flag(&container_id, &entry_id, false);
    }

    stack.set_visible_child_name("loading");
    lazy_extract_into(shell, &container_id, &entry_id, &url, &base, &web, &stack);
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
    container_id: &str,
    entry_id: &str,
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
    let container_id = container_id.to_string();
    let entry_id = entry_id.to_string();
    let url = url.to_string();
    let base = base.to_string();
    let weak = shell.downgrade();
    let hidden_keep = Rc::new(RefCell::new(Some(hidden.clone())));
    let done = Rc::new(Cell::new(false));

    // Timeout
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
    let base_for_load = base.clone();
    hidden.connect_load_changed(move |view, event| {
        if event != webkit6::LoadEvent::Finished {
            return;
        }
        if done_c.get() {
            return;
        }
        let article_web = article_web.clone();
        let stack = stack.clone();
        let container_id = container_id.clone();
        let entry_id = entry_id.clone();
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
            let _ = hidden_keep.borrow_mut().take(); // destroy hidden view

            let html = match result {
                Ok(val) => val.to_str().to_string(),
                Err(e) => {
                    tracing::warn!(error = %e, "lazy extract failed");
                    String::new()
                }
            };

            if html.trim().is_empty() {
                stack.set_visible_child_name("error");
                return;
            }
            if let Err(e) = write_sidecar(&url, &html) {
                tracing::warn!(error = %e, "lazy sidecar write failed");
                stack.set_visible_child_name("error");
                return;
            }
            set_cached_flag(&container_id, &entry_id, true);
            article_web.load_html(&wrap_article(&html), Some(&base));
            stack.set_visible_child_name("article");
            if let Some(s) = weak.upgrade() {
                refresh_panel_if_open(&s);
            }
        });
    });

    hidden.load_uri(&base_for_load);
    // Keep `hidden` alive via hidden_keep until done.
    let _ = shell;
}

/// Plain-text body for Save as… (newest first).
fn format_txt_export(entries: &[Entry]) -> String {
    let mut out = String::new();
    out.push_str("# Reading List — ASX Satellite\n");
    out.push_str(&format!("# Exported: {}\n", now_iso()));
    out.push_str(&format!("# Entries: {}\n\n", entries.len()));
    for (i, e) in entries.iter().enumerate() {
        let title = if e.title.trim().is_empty() {
            e.url.as_str()
        } else {
            e.title.as_str()
        };
        out.push_str(&format!("{}. {}\n", i + 1, title));
        out.push_str(&format!("   URL: {}\n", e.url));
        out.push_str(&format!("   Saved: {}\n", e.saved_at));
        if !e.note.trim().is_empty() {
            out.push_str(&format!("   Note: {}\n", e.note.trim()));
        }
        out.push('\n');
    }
    out
}

fn entries_newest_first(container_id: &str) -> Vec<Entry> {
    let mut store = load(container_id);
    store.entries.sort_by(|a, b| {
        saved_unix(&b.saved_at)
            .partial_cmp(&saved_unix(&a.saved_at))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    store.entries
}

fn export_txt_dialog(shell: &Shell) {
    let container_id = active_container_id(shell);
    let space_name = shell.browser().current_space().name.clone();
    let entries = entries_newest_first(&container_id);
    if entries.is_empty() {
        shell.toast("This container's reading list is empty — nothing to export");
        return;
    }
    let stamp = now_iso().chars().take(10).collect::<String>(); // YYYY-MM-DD
    let safe_name: String = space_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let initial = format!("reading-list-{safe_name}-{stamp}.txt");
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Text"));
    filter.add_suffix("txt");
    filter.add_mime_type("text/plain");
    let dialog = gtk::FileDialog::builder()
        .title(&format!("Save Reading List ({space_name}) as…"))
        .initial_name(&initial)
        .default_filter(&filter)
        .build();
    let weak = shell.downgrade();
    let win = shell.window().clone();
    let cid = container_id.clone();
    dialog.save(Some(&win), gio::Cancellable::NONE, move |result| {
        let Some(s) = weak.upgrade() else { return };
        let Ok(file) = result else { return };
        let path = match file.path() {
            Some(p) => {
                if p.extension().is_none() {
                    p.with_extension("txt")
                } else {
                    p
                }
            }
            None => return,
        };
        // Re-load at write time so the file matches disk.
        let body = format_txt_export(&entries_newest_first(&cid));
        match std::fs::write(&path, body) {
            Ok(()) => s.toast(&format!("Saved: {}", path.display())),
            Err(e) => s.toast(&format!("Export failed: {e}")),
        }
    });
}

fn confirm_remove_all(shell: &Shell) {
    let space_name = shell.browser().current_space().name.clone();
    let dialog = adw::AlertDialog::new(
        Some(&format!("Remove all reading-list items in {space_name}?")),
        Some(
            "Clears this container's bookmarks. Cached article HTML is removed only when no other container still lists that URL. Offline page copies (if any) stay on disk.",
        ),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("remove", "Remove All");
    dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let weak = shell.downgrade();
    dialog.connect_response(None, move |_, r| {
        if r != "remove" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        let cid = active_container_id(&s);
        match remove_all(&cid) {
            Ok(()) => {
                s.toast("This container's reading list cleared");
                refresh_panel_if_open(&s);
            }
            Err(e) => s.toast(&format!("Clear failed: {e}")),
        }
    });
    dialog.present(Some(shell.window()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_stem_is_16_hex() {
        let s = sidecar_stem("https://example.com/a");
        assert_eq!(s.len(), 16);
        assert!(s.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn wrap_article_injects_styles() {
        let doc = wrap_article("<p>Hi</p>");
        assert!(doc.contains("max-width: 65ch"));
        assert!(doc.contains("<p>Hi</p>"));
    }

    #[test]
    fn saved_unix_parses_legacy_and_iso() {
        assert_eq!(saved_unix("1700000000") as u64, 1700000000);
        let iso = "2026-11-30T12:00:00Z";
        let u = saved_unix(iso);
        assert!(u > 1.0e9, "iso parsed to {u}");
        assert_eq!(saved_unix(""), 0.0);
    }

    #[test]
    fn now_iso_looks_like_utc() {
        let s = now_iso();
        assert!(
            s.contains('T') && s.ends_with('Z'),
            "expected ISO-8601 UTC, got {s}"
        );
    }

    #[test]
    fn store_paths_are_per_container() {
        let a = store_path("space-aaa");
        let b = store_path("space-bbb");
        assert_ne!(a, b);
        assert!(a.to_string_lossy().ends_with("space-aaa.json"));
        assert!(b.to_string_lossy().ends_with("space-bbb.json"));
        assert_eq!(safe_container_id("a/b:c"), "a_b_c");
    }

    #[test]
    fn format_txt_export_lists_title_url_saved() {
        let entries = vec![Entry {
            id: "rl-1".into(),
            url: "https://example.com/a".into(),
            title: "Example A".into(),
            favicon: String::new(),
            note: "later".into(),
            saved_at: "2026-11-30T12:00:00Z".into(),
            offline_saved: false,
            article_cached: true,
            article_html: String::new(),
        }];
        let txt = format_txt_export(&entries);
        assert!(txt.contains("# Reading List"));
        assert!(txt.contains("1. Example A"));
        assert!(txt.contains("URL: https://example.com/a"));
        assert!(txt.contains("Saved: 2026-11-30T12:00:00Z"));
        assert!(txt.contains("Note: later"));
    }
}
