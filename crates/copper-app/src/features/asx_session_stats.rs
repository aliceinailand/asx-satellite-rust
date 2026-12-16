//! Local session stats per container — **not telemetry**.
//!
//! Disk: `$XDG_DATA_HOME/asx-satellite/stats/{container_id}.json`
//! UI: Info dialog (Export Stats / Clear).
//!
//! Extended metrics (best-effort, never crash the UI):
//! - Per-tab VmRSS via WebKitWebProcess PID set-diff (`/proc`)
//! - Page metrics via one `evaluate_javascript` on load-finished
//! - Sitemap HEAD (DOM `<link rel=sitemap>` first; else `/sitemap.xml`)
//! - RDAP domain info (IANA bootstrap, 24h cache, stale-while-revalidate)

use crate::actions::{Command, register_action, register_command};
use crate::features::{asx_domain_info, asx_privacy_net, asx_safety, ui};
use crate::shell::{GtkShell, Shell};
use copper_core::TabId;
use copper_engine::{DownloadId, DownloadState, PageView, World};
use copper_engine_webkitgtk::WebKitPage;
use copper_shell_core::control::ShellEvent;
use gtk4 as gtk;
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const RECENT_CAP: usize = 20;
const SAVE_DEBOUNCE_SECS: u64 = 5;
const MEMORY_POLL_SECS: u64 = 5;

thread_local! {
    /// In-memory stats by container id (debounced to disk).
    static CACHE: RefCell<HashMap<String, ContainerStats>> = RefCell::new(HashMap::new());
    static DIRTY: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static FOCUS: RefCell<FocusState> = RefCell::new(FocusState::default());
    static SAVE_ARMED: Cell<bool> = const { Cell::new(false) };
    /// Engine DownloadId.0 → source URL (from Started / AwaitingDestination).
    static DL_URLS: RefCell<HashMap<u64, String>> = RefCell::new(HashMap::new());
    static RECORDED_DL: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// WebKitWebProcess PIDs already attributed to a tab.
    static ATTRIBUTED_PIDS: RefCell<HashSet<u32>> = RefCell::new(HashSet::new());
    /// Domains with an in-flight RDAP / sitemap probe (dedupe).
    static INFLIGHT_RDAP: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static INFLIGHT_SITEMAP: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// Memory monitor handle (set during shell startup).
    static MEMORY_MONITOR: RefCell<Option<crate::memory_monitor::MemoryMonitorHandle>> = RefCell::new(None);
}

#[derive(Default)]
struct FocusState {
    container_id: String,
    tab_id: Option<String>,
    since_unix: u64,
}

/// Tracks WebKitWebProcess crash budget for automatic recovery limiting
struct CrashBudget {
    last_termination: Option<std::time::Instant>,
    consecutive_crashes: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerStats {
    pub container_id: String,
    pub container_opened_at: String,
    #[serde(default)]
    pub total_page_loads: u32,
    #[serde(default)]
    pub total_downloads: u32,
    #[serde(default)]
    pub total_download_bytes: u64,
    #[serde(default)]
    pub offline_save_count: u32,
    #[serde(default)]
    pub reading_list_count: u32,
    #[serde(default)]
    pub tabs: Vec<TabStats>,
    #[serde(default)]
    pub domains: Vec<DomainStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PageMetrics {
    #[serde(default)]
    pub chars: u64,
    #[serde(default)]
    pub words: u64,
    #[serde(default)]
    pub paragraphs: u32,
    #[serde(default)]
    pub images: u32,
    #[serde(default)]
    pub scripts: u32,
    #[serde(default)]
    pub stylesheets: u32,
    #[serde(default)]
    pub total_assets: u32,
    #[serde(default)]
    pub est_pages: u32,
    #[serde(default)]
    pub sitemap: Option<String>,
    #[serde(default)]
    pub canonical: Option<String>,
    #[serde(default)]
    pub og_title: Option<String>,
    #[serde(default)]
    pub og_description: Option<String>,
    /// Bytes by type from `performance.getEntriesByType('resource')`.
    #[serde(default)]
    pub weight_images_bytes: u64,
    #[serde(default)]
    pub weight_scripts_bytes: u64,
    #[serde(default)]
    pub weight_styles_bytes: u64,
    #[serde(default)]
    pub weight_other_bytes: u64,
    #[serde(default)]
    pub wordpress: bool,
    /// Sitemap HEAD already attempted for this tab URL (don't re-probe).
    #[serde(default)]
    pub sitemap_probed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabStats {
    pub tab_id: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub domain: String,
    pub opened_at: String,
    #[serde(default)]
    pub total_dwell_secs: u64,
    #[serde(default)]
    pub focus_switch_count: u32,
    #[serde(default)]
    pub last_focus_at: String,
    #[serde(default)]
    pub visit_count: u32,
    #[serde(default)]
    pub recent_urls: Vec<String>,
    /// Runtime-only: WebKitWebProcess PID (meaningless across restarts).
    #[serde(skip)]
    pub web_process_pid: Option<u32>,
    /// Runtime-only: last VmRSS sample (kB).
    #[serde(skip)]
    pub memory_kb: Option<u64>,
    #[serde(default)]
    pub page_metrics: Option<PageMetrics>,
    #[serde(default)]
    pub http_status: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DomainStats {
    pub domain: String,
    #[serde(default)]
    pub visit_count: u32,
    #[serde(default)]
    pub download_count: u32,
    #[serde(default)]
    pub download_bytes: u64,
    #[serde(default)]
    pub download_extensions: Vec<String>,
    #[serde(default)]
    pub offline_save_count: u32,
    #[serde(default)]
    pub reading_list_count: u32,
    #[serde(default)]
    pub registrar: Option<String>,
    #[serde(default)]
    pub registered: Option<String>,
    #[serde(default)]
    pub expires: Option<String>,
    #[serde(default)]
    pub nameservers: Vec<String>,
    #[serde(default)]
    pub domain_age_years: Option<f64>,
    /// Unix secs of last successful (or attempted) RDAP check.
    #[serde(default)]
    pub last_rdap_at: Option<u64>,
    #[serde(default)]
    pub sitemap: Option<String>,
}

fn data_root() -> PathBuf {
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
        asx_safety::config_dir().join("data")
    }
}

fn stats_dir() -> PathBuf {
    data_root().join("stats")
}

fn stats_path(container_id: &str) -> PathBuf {
    let safe: String = container_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    stats_dir().join(format!("{safe}.json"))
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

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn parse_unix(iso: &str) -> u64 {
    let t = iso.trim();
    if let Ok(secs) = t.parse::<u64>() {
        return secs;
    }
    glib::DateTime::from_iso8601(t, None)
        .ok()
        .map(|d| d.to_unix() as u64)
        .unwrap_or(0)
}

/// Hostname only (keeps `www.`); empty for non-http(s).
pub fn domain_of(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    let h = u.host_str()?.trim();
    if h.is_empty() {
        None
    } else {
        Some(h.to_ascii_lowercase())
    }
}

fn ext_of(path_or_url: &str) -> Option<String> {
    let name = path_or_url
        .rsplit('/')
        .next()
        .unwrap_or(path_or_url)
        .split('?')
        .next()
        .unwrap_or("");
    let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    if ext.is_empty() || ext.len() > 8 {
        None
    } else {
        Some(ext)
    }
}

fn format_duration(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        let m = secs / 60;
        let s = secs % 60;
        if s == 0 {
            format!("{m}m")
        } else {
            format!("{m}m {s:02}s")
        }
    } else {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        format!("{h}h {m}m")
    }
}

fn format_bytes(n: u64) -> String {
    copper_shell_core::format::bytes(n)
}

fn pretty_opened(iso: &str) -> String {
    let unix = parse_unix(iso) as i64;
    if let Ok(d) = glib::DateTime::from_unix_local(unix)
        && let Ok(s) = d.format("%b %-d, %Y %-I:%M %p")
    {
        return s.to_string();
    }
    iso.to_string()
}

fn avg_dwell(t: &TabStats) -> u64 {
    if t.focus_switch_count == 0 {
        t.total_dwell_secs
    } else {
        t.total_dwell_secs / u64::from(t.focus_switch_count)
    }
}

fn load_from_disk(container_id: &str) -> ContainerStats {
    let path = stats_path(container_id);
    if let Ok(raw) = std::fs::read_to_string(&path)
        && let Ok(mut s) = serde_json::from_str::<ContainerStats>(&raw)
    {
        s.container_id = container_id.to_string();
        return s;
    }
    ContainerStats {
        container_id: container_id.to_string(),
        container_opened_at: now_iso(),
        total_page_loads: 0,
        total_downloads: 0,
        total_download_bytes: 0,
        offline_save_count: 0,
        reading_list_count: 0,
        tabs: Vec::new(),
        domains: Vec::new(),
    }
}

fn load_or_init(container_id: &str) -> ContainerStats {
    CACHE.with(|c| {
        if let Some(s) = c.borrow().get(container_id) {
            return s.clone();
        }
        let s = load_from_disk(container_id);
        c.borrow_mut()
            .insert(container_id.to_string(), s.clone());
        s
    })
}

fn save_now(stats: &ContainerStats) -> std::io::Result<()> {
    let dir = stats_dir();
    std::fs::create_dir_all(&dir)?;
    let path = stats_path(&stats.container_id);
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(stats)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

fn mark_dirty(container_id: &str) {
    DIRTY.with(|d| {
        d.borrow_mut().insert(container_id.to_string());
    });
    if SAVE_ARMED.get() {
        return;
    }
    SAVE_ARMED.set(true);
    glib::timeout_add_local_once(Duration::from_secs(SAVE_DEBOUNCE_SECS), || {
        SAVE_ARMED.set(false);
        flush_dirty();
    });
}

fn flush_dirty() {
    let ids: Vec<String> = DIRTY.with(|d| d.borrow_mut().drain().collect());
    if ids.is_empty() {
        return;
    }
    CACHE.with(|c| {
        let cache = c.borrow();
        for id in ids {
            if let Some(stats) = cache.get(&id)
                && let Err(e) = save_now(stats)
            {
                tracing::warn!(error = %e, container = %id, "session stats save failed");
            }
        }
    });
}

fn with_stats(container_id: &str, f: impl FnOnce(&mut ContainerStats)) {
    CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        let entry = cache
            .entry(container_id.to_string())
            .or_insert_with(|| load_from_disk(container_id));
        f(entry);
    });
    mark_dirty(container_id);
}

fn ensure_tab<'a>(stats: &'a mut ContainerStats, tab_id: &str, url: &str, title: &str) -> &'a mut TabStats {
    if let Some(i) = stats.tabs.iter().position(|t| t.tab_id == tab_id) {
        let t = &mut stats.tabs[i];
        if !url.is_empty() {
            t.url = url.to_string();
            t.domain = domain_of(url).unwrap_or_default();
        }
        if !title.is_empty() {
            t.title = title.to_string();
        }
        return &mut stats.tabs[i];
    }
    let domain = domain_of(url).unwrap_or_default();
    let now = now_iso();
    stats.tabs.push(TabStats {
        tab_id: tab_id.to_string(),
        url: url.to_string(),
        title: title.to_string(),
        domain,
        opened_at: now.clone(),
        total_dwell_secs: 0,
        focus_switch_count: 0,
        last_focus_at: now,
        visit_count: 0,
        recent_urls: Vec::new(),
        web_process_pid: None,
        memory_kb: None,
        page_metrics: None,
        http_status: None,
    });
    stats.tabs.last_mut().unwrap()
}

// ── /proc memory (best-effort) ──────────────────────────────────────────────

fn process_status(pid: u32) -> Option<procfs::process::Status> {
    procfs::process::Process::new(pid as i32)
        .ok()?
        .status()
        .ok()
}

/// VmRSS in kB (`Status.vmrss`). Not `/proc/pid/statm` (that is pages).
fn read_vm_rss_kb(pid: u32) -> Option<u64> {
    process_status(pid)?.vmrss
}

fn read_ppid(pid: u32) -> Option<u32> {
    let ppid = process_status(pid)?.ppid;
    u32::try_from(ppid).ok().filter(|p| *p > 0)
}

fn is_descendant_of(pid: u32, ancestor: u32) -> bool {
    let mut cur = pid;
    for _ in 0..64 {
        if cur == ancestor {
            return true;
        }
        if cur <= 1 {
            return false;
        }
        match read_ppid(cur) {
            Some(p) => cur = p,
            None => return false,
        }
    }
    false
}

/// All WebKitWebProcess PIDs that are descendants of this process.
fn webkit_web_pids() -> HashSet<u32> {
    let me = std::process::id();
    let mut out = HashSet::new();
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return out;
    };
    for ent in rd.flatten() {
        let name = ent.file_name();
        let Some(pid_s) = name.to_str() else { continue };
        let Ok(pid) = pid_s.parse::<u32>() else { continue };
        let Ok(comm) = std::fs::read_to_string(format!("/proc/{pid}/comm")) else {
            continue;
        };
        let comm = comm.trim();
        // /proc/*/comm is TASK_COMM_LEN (16) including NUL → truncated name.
        if comm != "WebKitWebProces" && comm != "WebKitWebProcess" {
            continue;
        }
        if is_descendant_of(pid, me) {
            out.insert(pid);
        }
    }
    out
}

fn refresh_tab_memory(stats: &mut ContainerStats) {
    for t in &mut stats.tabs {
        if let Some(pid) = t.web_process_pid {
            t.memory_kb = read_vm_rss_kb(pid);
            if t.memory_kb.is_none() {
                // Process died / pooled — drop attribution so we can re-bind.
                ATTRIBUTED_PIDS.with(|s| {
                    s.borrow_mut().remove(&pid);
                });
                t.web_process_pid = None;
            }
        }
    }
}

fn container_memory_kb(stats: &ContainerStats) -> (u64, u64) {
    let tabs: u64 = stats.tabs.iter().filter_map(|t| t.memory_kb).sum();
    let main = read_vm_rss_kb(std::process::id()).unwrap_or(0);
    (tabs.saturating_add(main), tabs)
}

fn format_mem_kb(kb: Option<u64>) -> String {
    match kb {
        None => "…".into(),
        Some(0) => "—".into(),
        Some(k) if k < 1024 => format!("{k} KB±"),
        Some(k) if k < 1024 * 1024 => format!("{:.0} MB±", k as f64 / 1024.0),
        Some(k) => format!("{:.1} GB±", k as f64 / (1024.0 * 1024.0)),
    }
}

fn format_words(n: u64) -> String {
    if n >= 1_000 {
        format!("{n}")
            .as_bytes()
            .rchunks(3)
            .rev()
            .map(|c| std::str::from_utf8(c).unwrap_or(""))
            .collect::<Vec<_>>()
            .join(",")
    } else {
        n.to_string()
    }
}

/// Attribute a newly appeared WebKitWebProcess to this tab (set-diff).
pub fn attribute_web_process(shell: &Shell, id: &TabId) {
    let space = shell.browser().current_space_id().to_string();
    let (url, title, skip) = tab_meta(shell, &id.0);
    if skip {
        return;
    }
    let current = webkit_web_pids();
    let attributed = ATTRIBUTED_PIDS.with(|s| s.borrow().clone());
    let mut newcomers: Vec<u32> = current.difference(&attributed).copied().collect();
    newcomers.sort_unstable();
    let Some(pid) = newcomers.last().copied() else {
        return;
    };
    ATTRIBUTED_PIDS.with(|s| {
        s.borrow_mut().insert(pid);
    });
    with_stats(&space, |st| {
        let t = ensure_tab(st, &id.0, &url, &title);
        if t.web_process_pid.is_none() {
            t.web_process_pid = Some(pid);
            t.memory_kb = read_vm_rss_kb(pid);
            // Register with memory monitor for tracking.
            track_web_process(pid, pid as i32);
        }
    });
}

/// Called from `page_created` — WebKit may spawn the process slightly later.
/// Also sets up crash budget handling and process termination.
pub fn on_page_created(shell: &Shell, id: &TabId, page: &WebKitPage) {
    let weak = shell.downgrade();
    let tid = id.clone();
    // Immediate attempt + delayed retry (process pool / first paint).
    attribute_web_process(shell, id);
    glib::timeout_add_local_once(Duration::from_millis(750), move || {
        if let Some(s) = weak.upgrade() {
            let already = {
                let space = s.browser().current_space_id().to_string();
                CACHE.with(|c| {
                    c.borrow()
                        .get(&space)
                        .and_then(|st| st.tabs.iter().find(|t| t.tab_id == tid.0))
                        .and_then(|t| t.web_process_pid)
                        .is_some()
                })
            };
            if !already {
                attribute_web_process(&s, &tid);
            }
        }
    });
}

const PAGE_METRICS_JS: &str = r#"(function(){
  try {
    var t = document.body ? (document.body.innerText || '') : '';
    var assets = 0;
    var wImg = 0, wJs = 0, wCss = 0, wOther = 0;
    try {
      var entries = performance.getEntriesByType('resource') || [];
      assets = entries.length;
      for (var i = 0; i < entries.length; i++) {
        var e = entries[i];
        var sz = (e.transferSize || e.encodedBodySize || 0);
        var n = (e.name || '').toLowerCase();
        var ini = (e.initiatorType || '').toLowerCase();
        if (ini === 'img' || /\.(png|jpe?g|gif|webp|svg|avif|ico)(\?|$)/.test(n)) wImg += sz;
        else if (ini === 'script' || /\.js(\?|$)/.test(n)) wJs += sz;
        else if (ini === 'link' || /\.css(\?|$)/.test(n)) wCss += sz;
        else wOther += sz;
      }
    } catch (e) {}
    var paras = document.querySelectorAll('p').length;
    var imgs = document.querySelectorAll('img').length;
    var scripts = document.querySelectorAll('script[src]').length;
    var styles = document.querySelectorAll('link[rel=stylesheet]').length;
    var sm = document.querySelector('link[rel=sitemap]');
    var can = document.querySelector('link[rel=canonical]');
    var ogt = document.querySelector('meta[property="og:title"]');
    var ogd = document.querySelector('meta[property="og:description"]');
    var h = document.body ? document.body.scrollHeight : 0;
    var v = window.innerHeight || 1;
    var wp = !!(document.querySelector('link[href*="wp-"],script[src*="wp-content"],link[href*="wp-content"]'));
    return {
      chars: t.length,
      words: t.split(/\s+/).filter(function(w){return w.length>0}).length,
      paragraphs: paras,
      images: imgs,
      scripts: scripts,
      stylesheets: styles,
      total_assets: assets,
      page_height: h,
      viewport: v,
      sitemap: sm ? sm.href : null,
      canonical: can ? can.href : null,
      og_title: ogt ? ogt.content : null,
      og_description: ogd ? ogd.content : null,
      weight_images_bytes: wImg,
      weight_scripts_bytes: wJs,
      weight_styles_bytes: wCss,
      weight_other_bytes: wOther,
      wordpress: wp
    };
  } catch (e) {
    return null;
  }
})()"#;

fn parse_page_metrics(v: &serde_json::Value) -> Option<PageMetrics> {
    if v.is_null() {
        return None;
    }
    let height = v.get("page_height").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let viewport = v
        .get("viewport")
        .and_then(|x| x.as_f64())
        .unwrap_or(1.0)
        .max(1.0);
    let est = ((height / viewport).ceil() as u32).max(if height > 0.0 { 1 } else { 0 });
    Some(PageMetrics {
        chars: v.get("chars").and_then(|x| x.as_u64()).unwrap_or(0),
        words: v.get("words").and_then(|x| x.as_u64()).unwrap_or(0),
        paragraphs: v.get("paragraphs").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        images: v.get("images").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        scripts: v.get("scripts").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        stylesheets: v.get("stylesheets").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        total_assets: v.get("total_assets").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        est_pages: est,
        sitemap: v
            .get("sitemap")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
        canonical: v
            .get("canonical")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
        og_title: v
            .get("og_title")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
        og_description: v
            .get("og_description")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
        weight_images_bytes: v
            .get("weight_images_bytes")
            .and_then(|x| x.as_u64())
            .unwrap_or(0),
        weight_scripts_bytes: v
            .get("weight_scripts_bytes")
            .and_then(|x| x.as_u64())
            .unwrap_or(0),
        weight_styles_bytes: v
            .get("weight_styles_bytes")
            .and_then(|x| x.as_u64())
            .unwrap_or(0),
        weight_other_bytes: v
            .get("weight_other_bytes")
            .and_then(|x| x.as_u64())
            .unwrap_or(0),
        wordpress: v.get("wordpress").and_then(|x| x.as_bool()).unwrap_or(false),
        sitemap_probed: false,
    })
}

/// Collect page metrics after load-finished (one JS eval). Also kicks RDAP/sitemap.
pub fn on_load_finished(shell: &Shell, id: &TabId, page: &WebKitPage) {
    let (url, title, skip) = tab_meta(shell, &id.0);
    if skip || url.is_empty() || url == "about:blank" {
        return;
    }
    let Some(domain) = domain_of(&url) else {
        return;
    };
    // Bind PID if still missing.
    attribute_web_process(shell, id);

    let weak = shell.downgrade();
    let tid = id.clone();
    let space = shell.browser().current_space_id().to_string();
    let page = page.clone();
    let url_c = url.clone();
    let title_c = title.clone();
    let domain_c = domain.clone();
    glib::spawn_future_local(async move {
        let v = match page.eval(PAGE_METRICS_JS, &World::Page).await {
            Ok(v) => v,
            Err(e) => {
                tracing::debug!(error = %e, "page metrics eval failed");
                return;
            }
        };
        let Some(mut metrics) = parse_page_metrics(&v) else {
            return;
        };
        let Some(s) = weak.upgrade() else { return };
        let need_sitemap = metrics.sitemap.is_none();
        let wp = metrics.wordpress;
        with_stats(&space, |st| {
            let t = ensure_tab(st, &tid.0, &url_c, &title_c);
            // Preserve probed flag if we already HEAD-checked this navigation.
            if let Some(prev) = t.page_metrics.as_ref() {
                metrics.sitemap_probed = prev.sitemap_probed;
                if metrics.sitemap.is_none() && prev.sitemap.is_some() {
                    metrics.sitemap = prev.sitemap.clone();
                }
            }
            t.page_metrics = Some(metrics.clone());
            if let Some(ref sm) = metrics.sitemap {
                let d = ensure_domain(st, &domain_c);
                if d.sitemap.is_none() {
                    d.sitemap = Some(sm.clone());
                }
            }
        });
        maybe_probe_sitemap(&s, &space, &tid.0, &domain_c, need_sitemap, wp);
        maybe_refresh_rdap(&s, &space, &domain_c);
    });
}

fn maybe_probe_sitemap(
    shell: &Shell,
    space: &str,
    tab_id: &str,
    domain: &str,
    need: bool,
    wordpress: bool,
) {
    if !need || !asx_privacy_net::sitemap_allowed(domain) {
        return;
    }
    // Skip if already probed for this tab's current metrics.
    let already = CACHE.with(|c| {
        c.borrow()
            .get(space)
            .and_then(|st| st.tabs.iter().find(|t| t.tab_id == tab_id))
            .and_then(|t| t.page_metrics.as_ref())
            .map(|m| m.sitemap_probed || m.sitemap.is_some())
            .unwrap_or(false)
    });
    if already {
        return;
    }
    let key = format!("{space}|{domain}");
    let busy = INFLIGHT_SITEMAP.with(|s| !s.borrow_mut().insert(key.clone()));
    if busy {
        return;
    }
    let space = space.to_string();
    let tab_id = tab_id.to_string();
    let domain = domain.to_string();
    let domain_async = domain.clone();
    let weak = shell.downgrade();
    crate::cloud::run_then(
        async move { asx_domain_info::probe_sitemap(&domain_async, wordpress).await },
        move |found| {
            INFLIGHT_SITEMAP.with(|s| {
                s.borrow_mut().remove(&key);
            });
            with_stats(&space, |st| {
                if let Some(t) = st.tabs.iter_mut().find(|t| t.tab_id == tab_id) {
                    let m = t.page_metrics.get_or_insert_with(PageMetrics::default);
                    m.sitemap_probed = true;
                    if m.sitemap.is_none() {
                        m.sitemap = found.clone();
                    }
                }
                if let Some(ref sm) = found {
                    let d = ensure_domain(st, &domain);
                    d.sitemap = Some(sm.clone());
                }
            });
            let _ = weak;
        },
    );
}

fn maybe_refresh_rdap(shell: &Shell, space: &str, domain: &str) {
    if !asx_privacy_net::rdap_allowed(domain) {
        return;
    }
    let now = now_unix();
    let (has_fresh, has_any) = CACHE.with(|c| {
        let st = c.borrow();
        let Some(stats) = st.get(space) else {
            return (false, false);
        };
        let Some(d) = stats.domains.iter().find(|d| d.domain == domain) else {
            return (false, false);
        };
        let fresh = asx_domain_info::is_fresh(d.last_rdap_at, now) && d.registrar.is_some();
        (fresh, d.registrar.is_some())
    });
    if has_fresh {
        return;
    }
    let key = format!("{space}|{domain}");
    let busy = INFLIGHT_RDAP.with(|s| !s.borrow_mut().insert(key.clone()));
    if busy {
        return;
    }
    // SWR: if we have any cache, keep showing it; refresh in background.
    let _ = has_any;
    let space = space.to_string();
    let domain = domain.to_string();
    let domain_async = domain.clone();
    let weak = shell.downgrade();
    crate::cloud::run_then(
        async move { asx_domain_info::lookup(&domain_async).await },
        move |info| {
            INFLIGHT_RDAP.with(|s| {
                s.borrow_mut().remove(&key);
            });
            with_stats(&space, |st| {
                let d = ensure_domain(st, &domain);
                d.last_rdap_at = Some(now_unix());
                if let Some(info) = info {
                    d.registrar = info.registrar;
                    d.registered = info.registered;
                    d.expires = info.expires;
                    d.nameservers = info.nameservers;
                    d.domain_age_years = info.domain_age_years;
                }
            });
            let _ = weak;
        },
    );
}

fn ensure_domain<'a>(stats: &'a mut ContainerStats, domain: &str) -> &'a mut DomainStats {
    if let Some(i) = stats.domains.iter().position(|d| d.domain == domain) {
        return &mut stats.domains[i];
    }
    stats.domains.push(DomainStats {
        domain: domain.to_string(),
        ..Default::default()
    });
    stats.domains.last_mut().unwrap()
}

fn push_recent(tab: &mut TabStats, url: &str) {
    if url.is_empty() || url == "about:blank" {
        return;
    }
    tab.recent_urls.retain(|u| u != url);
    tab.recent_urls.insert(0, url.to_string());
    if tab.recent_urls.len() > RECENT_CAP {
        tab.recent_urls.truncate(RECENT_CAP);
    }
}

/// Credit dwell on the previously focused tab, then switch focus.
fn on_focus(shell: &Shell, new_tab: Option<&TabId>) {
    let space = shell.browser().current_space_id().to_string();
    let now = now_unix();
    let (prev_id, prev_since, prev_space) = FOCUS.with(|f| {
        let st = f.borrow();
        (
            st.tab_id.clone(),
            st.since_unix,
            st.container_id.clone(),
        )
    });

    if !prev_space.is_empty()
        && let Some(pid) = prev_id.as_ref()
        && prev_since > 0
    {
        let elapsed = now.saturating_sub(prev_since);
        if elapsed > 0 && elapsed < 24 * 3600 {
            let (url, title, skip) = tab_meta(shell, pid);
            if !skip {
                with_stats(&prev_space, |s| {
                    let t = ensure_tab(s, pid, &url, &title);
                    t.total_dwell_secs = t.total_dwell_secs.saturating_add(elapsed);
                    t.focus_switch_count = t.focus_switch_count.saturating_add(1);
                    t.last_focus_at = now_iso();
                });
            }
        }
    }

    // New focus
    let new_id = new_tab.map(|t| t.0.clone());
    if let Some(ref nid) = new_id {
        let (url, title, skip) = tab_meta(shell, nid);
        if !skip {
            with_stats(&space, |s| {
                let t = ensure_tab(s, nid, &url, &title);
                t.last_focus_at = now_iso();
            });
        }
    }

    FOCUS.with(|f| {
        let mut st = f.borrow_mut();
        st.container_id = space;
        st.tab_id = new_id;
        st.since_unix = now;
    });
}

fn tab_meta(shell: &Shell, id: &str) -> (String, String, bool) {
    let b = shell.browser();
    let Some(tab) = b.tab(&TabId(id.to_string())) else {
        return (String::new(), String::new(), true);
    };
    (
        tab.url.clone(),
        tab.title.clone(),
        tab.private || tab.incognito,
    )
}

fn on_loaded(shell: &Shell, id: &TabId) {
    let space = shell.browser().current_space_id().to_string();
    let (url, title, skip) = tab_meta(shell, &id.0);
    if skip || url.is_empty() || url == "about:blank" {
        return;
    }
    let Some(domain) = domain_of(&url) else {
        return;
    };
    with_stats(&space, |s| {
        s.total_page_loads = s.total_page_loads.saturating_add(1);
        let t = ensure_tab(s, &id.0, &url, &title);
        // Avoid counting pure reload of the same top URL as a new visit when
        // it is already the most recent — still count domain visits on change.
        let is_reload = t.recent_urls.first().is_some_and(|u| u == &url);
        if !is_reload {
            t.visit_count = t.visit_count.saturating_add(1);
            push_recent(t, &url);
            let d = ensure_domain(s, &domain);
            d.visit_count = d.visit_count.saturating_add(1);
        }
    });
    // SWR: show cached RDAP immediately next Info open; refresh if stale.
    maybe_refresh_rdap(shell, &space, &domain);
}

fn on_space_switched(shell: &Shell) {
    // Close out dwell on previous, then re-bind focus to active in new space.
    on_focus(shell, shell.active_id().as_ref());
}

/// Sitemap URL for a tab if known (page metrics or domain cache).
pub fn sitemap_for_tab(container_id: &str, tab_id: &str) -> Option<String> {
    CACHE.with(|c| {
        let cache = c.borrow();
        let stats = cache.get(container_id)?;
        let tab = stats.tabs.iter().find(|t| t.tab_id == tab_id)?;
        if let Some(sm) = tab.page_metrics.as_ref().and_then(|m| m.sitemap.clone()) {
            return Some(sm);
        }
        if !tab.domain.is_empty() {
            return stats
                .domains
                .iter()
                .find(|d| d.domain == tab.domain)
                .and_then(|d| d.sitemap.clone());
        }
        None
    })
}

/// Whether the active tab currently has a known sitemap (for context menu).
pub fn active_has_sitemap(shell: &Shell) -> bool {
    let Some(id) = shell.active_id() else {
        return false;
    };
    let space = shell.browser().current_space_id().to_string();
    sitemap_for_tab(&space, &id.0).is_some()
}

/// Public: Save for Later success.
pub fn record_reading_list_add(shell: &Shell, url: &str) {
    let space = shell.browser().current_space_id().to_string();
    let Some(domain) = domain_of(url) else {
        return;
    };
    with_stats(&space, |s| {
        s.reading_list_count = s.reading_list_count.saturating_add(1);
        let d = ensure_domain(s, &domain);
        d.reading_list_count = d.reading_list_count.saturating_add(1);
    });
}

/// Public: Save for Offline success (when unparked).
pub fn record_offline_save(shell: &Shell, url: &str) {
    let space = shell.browser().current_space_id().to_string();
    let Some(domain) = domain_of(url) else {
        return;
    };
    with_stats(&space, |s| {
        s.offline_save_count = s.offline_save_count.saturating_add(1);
        let d = ensure_domain(s, &domain);
        d.offline_save_count = d.offline_save_count.saturating_add(1);
    });
}

fn record_download(shell: &Shell, url: &str, bytes: u64, path: &Path) {
    let space = shell.browser().current_space_id().to_string();
    let key = path.display().to_string();
    let already = RECORDED_DL.with(|s| !s.borrow_mut().insert(key));
    if already {
        return;
    }
    let domain = domain_of(url).unwrap_or_else(|| "unknown".into());
    let ext = ext_of(&path.display().to_string()).or_else(|| ext_of(url));
    with_stats(&space, |s| {
        s.total_downloads = s.total_downloads.saturating_add(1);
        s.total_download_bytes = s.total_download_bytes.saturating_add(bytes);
        let d = ensure_domain(s, &domain);
        d.download_count = d.download_count.saturating_add(1);
        d.download_bytes = d.download_bytes.saturating_add(bytes);
        if let Some(e) = ext
            && !d.download_extensions.iter().any(|x| x == &e)
        {
            d.download_extensions.push(e);
            d.download_extensions.sort();
        }
    });
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(rd) = std::fs::read_dir(path) else {
        return 0;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() {
            total = total.saturating_add(dir_size(&p));
        } else if let Ok(m) = ent.metadata() {
            total = total.saturating_add(m.len());
        }
    }
    total
}

fn container_data_bytes(container_id: &str) -> u64 {
    let mut n = 0u64;
    n = n.saturating_add(
        std::fs::metadata(stats_path(container_id))
            .map(|m| m.len())
            .unwrap_or(0),
    );
    // Rough: sessions autosave for this space + notes keyed elsewhere — show stats file + offline host dirs is enough.
    let _ = container_id;
    n.saturating_add(dir_size(&data_root().join("offline")))
        .saturating_add(dir_size(&data_root().join("reading-list")))
}

pub fn register(shell: &Shell) {
    // Seed focus for current container.
    let space = shell.browser().current_space_id().to_string();
    FOCUS.with(|f| {
        let mut st = f.borrow_mut();
        st.container_id = space.clone();
        st.tab_id = shell.active_id().map(|t| t.0);
        st.since_unix = now_unix();
    });
    let _ = load_or_init(&space);

    register_action(shell, "show-container-info", &[], |s| present_info(s));
    register_command(
        shell,
        Command::new(
            "show-container-info",
            "Container Info",
            "info-symbolic",
            |s| present_info(s),
        ),
    );

    let weak = shell.downgrade();
    let mut rx = shell.hub().subscribe();
    glib::spawn_future_local(async move {
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            let Some(s) = weak.upgrade() else { break };
            match ev {
                ShellEvent::Selected(id) => on_focus(&s, id.as_ref()),
                ShellEvent::Loaded(id) => on_loaded(&s, &id),
                ShellEvent::SpaceSwitched(_) | ShellEvent::SpacesChanged => on_space_switched(&s),
                ShellEvent::TabOpened(id) => {
                    let (url, title, skip) = tab_meta(&s, &id.0);
                    if !skip {
                        let space = s.browser().current_space_id().to_string();
                        with_stats(&space, |st| {
                            let _ = ensure_tab(st, &id.0, &url, &title);
                        });
                    }
                }
                ShellEvent::TabClosed(id) => {
                    let space = s.browser().current_space_id().to_string();
                    with_stats(&space, |st| {
                        if let Some(t) = st.tabs.iter_mut().find(|t| t.tab_id == id.0) {
                            if let Some(pid) = t.web_process_pid.take() {
                                ATTRIBUTED_PIDS.with(|p| {
                                    p.borrow_mut().remove(&pid);
                                });
                                // Unregister from memory monitor.
                                untrack_web_process(pid);
                            }
                            t.memory_kb = None;
                        }
                    });
                }
                _ => {}
            }
        }
    });

    // Downloads → domain counters.
    let weak = shell.downgrade();
    shell.downloads().subscribe(move |_profile, ev| {
        match &ev.state {
            DownloadState::Started { url }
            | DownloadState::AwaitingDestination { url, .. } => {
                if let Some(u) = url {
                    let key = download_key(&ev.id);
                    DL_URLS.with(|m| {
                        m.borrow_mut().insert(key, u.clone());
                    });
                }
            }
            DownloadState::Finished { path, bytes } => {
                let key = download_key(&ev.id);
                let url = DL_URLS.with(|m| m.borrow_mut().remove(&key)).unwrap_or_default();
                if let Some(s) = weak.upgrade() {
                    record_download(&s, &url, *bytes, path);
                }
            }
            _ => {}
        }
    });

    // Flush dwell + disk on window close.
    let weak = shell.downgrade();
    shell.window().connect_close_request(move |_| {
        if let Some(s) = weak.upgrade() {
            on_focus(&s, None);
            flush_dirty();
        }
        glib::Propagation::Proceed
    });
}

fn download_key(id: &DownloadId) -> u64 {
    id.0
}

/// Info button for the container header strip.
pub fn info_button(shell: &Shell) -> gtk::Button {
    let btn = gtk::Button::from_icon_name("info-symbolic");
    btn.add_css_class("flat");
    btn.add_css_class("foot-button");
    btn.set_tooltip_text(Some("Container Info — local session stats"));
    btn.update_property(&[gtk::accessible::Property::Label("Container Info")]);
    let weak = shell.downgrade();
    btn.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            present_info(&s);
        }
    });
    btn
}

fn tab_metrics_line(t: &TabStats) -> String {
    match t.page_metrics.as_ref() {
        Some(m) => {
            let sm = if m.sitemap.is_some() {
                "yes"
            } else if m.sitemap_probed {
                "no"
            } else {
                "…"
            };
            format!(
                "words {words} · paragraphs {paras} · images {imgs} · assets {assets} · pages ~{pages} · sitemap {sm}",
                words = format_words(m.words),
                paras = m.paragraphs,
                imgs = m.images,
                assets = m.total_assets,
                pages = m.est_pages,
            )
        }
        None => "page metrics …".into(),
    }
}

fn tab_assets_total(t: &TabStats) -> Option<u32> {
    t.page_metrics.as_ref().map(|m| m.total_assets)
}

fn tab_weight_line(t: &TabStats) -> Option<String> {
    let m = t.page_metrics.as_ref()?;
    let total = m
        .weight_images_bytes
        .saturating_add(m.weight_scripts_bytes)
        .saturating_add(m.weight_styles_bytes)
        .saturating_add(m.weight_other_bytes);
    if total == 0 && m.total_assets == 0 {
        return None;
    }
    Some(format!(
        "transfer ~{} (images {} · scripts {} · styles {} · other {})",
        format_bytes(total),
        format_bytes(m.weight_images_bytes),
        format_bytes(m.weight_scripts_bytes),
        format_bytes(m.weight_styles_bytes),
        format_bytes(m.weight_other_bytes),
    ))
}

fn domain_rdap_line(d: &DomainStats) -> String {
    let reg = d.registrar.as_deref().unwrap_or("—");
    let year = d
        .registered
        .as_deref()
        .and_then(|s| s.get(..4))
        .unwrap_or("—");
    let age = d
        .domain_age_years
        .map(|y| format!("{:.0} yrs", y.floor()))
        .unwrap_or_else(|| "—".into());
    let sm = match &d.sitemap {
        Some(_) => "yes",
        None => "—",
    };
    format!("registrar {reg} · registered {year} · age {age} · sitemap {sm}")
}

fn summary_text(
    stats: &ContainerStats,
    opened: &str,
    duration: &str,
    active_n: usize,
    inactive_n: usize,
    data_bytes: u64,
    active_tab_id: Option<&str>,
) -> String {
    let (total_kb, tabs_kb) = container_memory_kb(stats);
    let any_pid = stats.tabs.iter().any(|t| t.web_process_pid.is_some());
    let mem_line = if !any_pid && total_kb == 0 {
        "Memory — … (VmRSS samples when a WebKitWebProcess is attributed)".to_string()
    } else {
        format!(
            "Memory — {} total · tabs {}",
            format_mem_kb(Some(total_kb)),
            format_mem_kb(Some(tabs_kb))
        )
    };
    let active_line = active_tab_id
        .and_then(|id| stats.tabs.iter().find(|t| t.tab_id == id))
        .map(|t| {
            let assets = tab_assets_total(t)
                .map(|n| n.to_string())
                .unwrap_or_else(|| "…".into());
            let weight = tab_weight_line(t).unwrap_or_default();
            let title = if t.title.trim().is_empty() {
                t.url.as_str()
            } else {
                t.title.as_str()
            };
            let short = if title.chars().count() > 64 {
                format!("{}…", title.chars().take(63).collect::<String>())
            } else {
                title.to_string()
            };
            if weight.is_empty() {
                format!("Active — {short} · assets {assets}")
            } else {
                format!("Active — {short} · assets {assets} · {weight}")
            }
        })
        .unwrap_or_else(|| "Active — no focused tab".into());
    let domain_n = stats.domains.len();
    format!(
        "Opened {opened} · duration {duration}\n\
         Active — {active_n} focused / {inactive_n} background · loads {loads}\n\
         {mem_line}\n\
         {active_line}\n\
         Graph — {domain_n} domains · downloads {dl} ({bytes}) · offline {off} · reading list {rl}\n\
         Local data {data}",
        loads = stats.total_page_loads,
        dl = stats.total_downloads,
        bytes = format_bytes(stats.total_download_bytes),
        off = stats.offline_save_count,
        rl = stats.reading_list_count,
        data = format_bytes(data_bytes),
    )
}

fn present_info(shell: &Shell) {
    // Credit dwell up to now before snapshot, then flush so the panel matches disk.
    on_focus(shell, shell.active_id().as_ref());
    flush_dirty();

    let (space_id, space_name, active_id, tab_ids) = {
        let b = shell.browser();
        let sp = b.current_space();
        let tabs: Vec<String> = b.row(&sp.id).iter().map(|t| t.id.0.clone()).collect();
        (
            sp.id.clone(),
            sp.name.clone(),
            b.active_id().map(|t| t.0),
            tabs,
        )
    };

    // Refresh memory samples before first paint (SWR: show what we have).
    with_stats(&space_id, refresh_tab_memory);
    // Kick RDAP for domains that are stale / missing (background).
    {
        let domains: Vec<String> = CACHE.with(|c| {
            c.borrow()
                .get(&space_id)
                .map(|s| s.domains.iter().map(|d| d.domain.clone()).collect())
                .unwrap_or_default()
        });
        for d in domains {
            maybe_refresh_rdap(shell, &space_id, &d);
        }
    }

    let stats = load_or_init(&space_id);
    let opened = pretty_opened(&stats.container_opened_at);
    let duration = format_duration(now_unix().saturating_sub(parse_unix(&stats.container_opened_at)));
    let active_n = active_id.as_ref().map(|_| 1).unwrap_or(0);
    let inactive_n = tab_ids.len().saturating_sub(active_n);
    let data_bytes = container_data_bytes(&space_id);

    let dialog = adw::Dialog::new();
    dialog.set_title(&format!("Container Info — {space_name}"));
    dialog.set_content_width(980);
    dialog.set_content_height(640);

    let view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);
    let title = gtk::Label::new(Some(&format!("Container: {space_name}")));
    title.add_css_class("heading");
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    header.set_title_widget(Some(&title));
    view.add_top_bar(&header);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_top(12);
    body.set_margin_bottom(8);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let summary = gtk::Label::new(Some(&summary_text(
        &stats,
        &opened,
        &duration,
        active_n,
        inactive_n,
        data_bytes,
        active_id.as_deref(),
    )));
    summary.set_xalign(0.0);
    summary.add_css_class("body");
    summary.set_wrap(true);
    body.append(&summary);

    let note = gtk::Label::new(Some(
        "Local session stats only — never sent off-machine. Memory = VmRSS (± shared). Active = focused tab. Graph = domains by visits. RDAP/sitemap refresh in the background when online.",
    ));
    note.add_css_class("dim-label");
    note.set_xalign(0.0);
    note.set_wrap(true);
    body.append(&note);

    // Active tabs — SizeGroups keep Dwell / Memory / Assets / Visits lined up.
    body.append(&section_label("Active · tabs by dwell"));
    let tab_list = gtk::ListBox::new();
    tab_list.add_css_class("boxed-list");
    tab_list.set_selection_mode(gtk::SelectionMode::None);
    let tab_cols = column_groups(4); // dwell, memory, assets, visits
    let mut tabs = stats.tabs.clone();
    tabs.sort_by(|a, b| {
        a.domain
            .cmp(&b.domain)
            .then_with(|| b.total_dwell_secs.cmp(&a.total_dwell_secs))
    });
    if tabs.is_empty() {
        tab_list.append(&empty_row("No tab stats yet — browse a bit, then reopen Info."));
    } else {
        tab_list.append(&aligned_row(
            &[
                ("Title / URL + metrics", true, 0),
                ("Dwell", false, 10),
                ("Memory", false, 10),
                ("Assets", false, 8),
                ("Visits", false, 8),
            ],
            &tab_cols,
            true,
        ));
        let mut last_domain = String::new();
        for t in &tabs {
            if t.domain != last_domain && !t.domain.is_empty() {
                let cap = gtk::Label::new(Some(&t.domain));
                cap.add_css_class("dim-label");
                cap.set_xalign(0.0);
                cap.set_margin_start(8);
                cap.set_margin_top(6);
                let row = gtk::ListBoxRow::new();
                row.set_activatable(false);
                row.set_selectable(false);
                row.set_child(Some(&cap));
                tab_list.append(&row);
                last_domain = t.domain.clone();
            }
            let is_active = active_id.as_deref() == Some(t.tab_id.as_str());
            let title = if t.title.trim().is_empty() {
                t.url.as_str()
            } else {
                t.title.as_str()
            };
            let mark = if is_active { "● " } else { "" };
            let left = format!("{mark}{title}\n{}\n{}", t.url, tab_metrics_line(t));
            let assets = tab_assets_total(t)
                .map(|n| n.to_string())
                .unwrap_or_else(|| "…".into());
            let dwell = format_duration(t.total_dwell_secs);
            let mem = format_mem_kb(t.memory_kb);
            let visits = t.visit_count.to_string();
            tab_list.append(&aligned_row(
                &[
                    (left.as_str(), true, 0),
                    (dwell.as_str(), false, 10),
                    (mem.as_str(), false, 10),
                    (assets.as_str(), false, 8),
                    (visits.as_str(), false, 8),
                ],
                &tab_cols,
                false,
            ));
        }
    }
    let tab_scroller = ui::scroller(&tab_list);
    body.append(&tab_scroller);

    // Domain graph (visits) — not the parked Cross-tab pattern graph.
    body.append(&section_label("Graph · domains by visits"));
    let dom_list = gtk::ListBox::new();
    dom_list.add_css_class("boxed-list");
    dom_list.set_selection_mode(gtk::SelectionMode::None);
    let dom_cols = column_groups(2); // visits, downloads
    let mut domains = stats.domains.clone();
    domains.sort_by(|a, b| b.visit_count.cmp(&a.visit_count));
    if domains.is_empty() {
        dom_list.append(&empty_row("No domain stats yet."));
    } else {
        dom_list.append(&aligned_row(
            &[
                ("Domain", true, 0),
                ("Visits", false, 8),
                ("Downloads", false, 14),
                ("Registration", true, 0),
            ],
            &dom_cols,
            true,
        ));
        for d in &domains {
            let dl = if d.download_count == 0 {
                "—".into()
            } else {
                format!(
                    "{} ({}) {}",
                    d.download_count,
                    format_bytes(d.download_bytes),
                    format_exts(&d.download_extensions)
                )
            };
            let visits = d.visit_count.to_string();
            let reg = domain_rdap_line(d);
            dom_list.append(&aligned_row(
                &[
                    (d.domain.as_str(), true, 0),
                    (visits.as_str(), false, 8),
                    (dl.as_str(), false, 14),
                    (reg.as_str(), true, 0),
                ],
                &dom_cols,
                false,
            ));
        }
    }
    body.append(&ui::scroller(&dom_list));

    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    foot.set_halign(gtk::Align::End);
    foot.set_margin_top(4);

    let export = gtk::Button::with_label("Export Stats");
    export.add_css_class("pill");
    export.add_css_class("suggested-action");
    let weak = shell.downgrade();
    let cid = space_id.clone();
    export.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        export_stats(&s, &cid);
    });
    foot.append(&export);

    let clear = gtk::Button::with_label("Clear");
    clear.add_css_class("pill");
    clear.add_css_class("destructive-action");
    let weak = shell.downgrade();
    let cid = space_id.clone();
    let d_clear = dialog.clone();
    clear.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        confirm_clear(&s, &cid, &d_clear);
    });
    foot.append(&clear);

    let close = gtk::Button::with_label("Close");
    close.add_css_class("pill");
    let d = dialog.clone();
    close.connect_clicked(move |_| {
        d.close();
    });
    foot.append(&close);
    body.append(&foot);

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&body));
    view.set_content(Some(&scroll));
    dialog.set_child(Some(&view));

    // While Info is open: refresh memory every 5s and rewrite summary label.
    let alive = Rc::new(Cell::new(true));
    let alive_c = alive.clone();
    dialog.connect_closed(move |_| {
        alive_c.set(false);
    });
    let summary_w = summary.clone();
    let space_poll = space_id.clone();
    let opened_p = opened.clone();
    let active_id_poll = active_id.clone();
    let alive_p = alive.clone();
    glib::timeout_add_local(Duration::from_secs(MEMORY_POLL_SECS), move || {
        if !alive_p.get() {
            return glib::ControlFlow::Break;
        }
        with_stats(&space_poll, refresh_tab_memory);
        let stats = load_or_init(&space_poll);
        let duration = format_duration(
            now_unix().saturating_sub(parse_unix(&stats.container_opened_at)),
        );
        let data_bytes = container_data_bytes(&space_poll);
        summary_w.set_text(&summary_text(
            &stats,
            &opened_p,
            &duration,
            active_n,
            inactive_n,
            data_bytes,
            active_id_poll.as_deref(),
        ));
        glib::ControlFlow::Continue
    });

    dialog.present(Some(shell.window()));
}

fn section_label(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("heading");
    l.set_xalign(0.0);
    l.set_margin_top(8);
    l
}

fn format_exts(exts: &[String]) -> String {
    if exts.is_empty() {
        return "—".into();
    }
    let show: Vec<String> = exts.iter().take(4).map(|e| format!(".{e}")).collect();
    let mut s = show.join(" ");
    if exts.len() > 4 {
        s.push_str(&format!(" +{} more", exts.len() - 4));
    }
    s
}

fn empty_row(text: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_child(Some(&ui::empty(text)));
    row
}

/// One SizeGroup per fixed (non-expand) column so header + data cells share width.
fn column_groups(n: usize) -> Vec<gtk::SizeGroup> {
    (0..n)
        .map(|_| gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal))
        .collect()
}

/// Build a ListBox row. `cols` = (text, expand, width_chars). Fixed columns are
/// right-aligned and join `groups` in order (skip expand columns).
fn aligned_row(
    cols: &[(&str, bool, i32)],
    groups: &[gtk::SizeGroup],
    header: bool,
) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_selectable(false);
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    h.set_margin_start(8);
    h.set_margin_end(8);
    h.set_margin_top(4);
    h.set_margin_bottom(4);
    let mut group_i = 0usize;
    for (text, expand, width) in cols {
        let l = gtk::Label::new(Some(text));
        if header {
            l.add_css_class("dim-label");
        }
        if *expand {
            l.set_xalign(0.0);
            l.set_hexpand(true);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            if !header {
                l.set_wrap(true);
                l.set_max_width_chars(48);
            }
        } else {
            l.set_xalign(1.0);
            if *width > 0 {
                l.set_width_chars(*width);
            }
            if !header {
                l.add_css_class("dim-label");
            }
            if let Some(g) = groups.get(group_i) {
                g.add_widget(&l);
            }
            group_i += 1;
        }
        h.append(&l);
    }
    row.set_child(Some(&h));
    row
}

fn export_stats(shell: &Shell, container_id: &str) {
    flush_dirty();
    let stats = load_or_init(container_id);
    let stamp = now_iso().chars().take(10).collect::<String>();
    let initial = format!("session-stats-{stamp}.json");
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("JSON"));
    filter.add_suffix("json");
    filter.add_mime_type("application/json");
    let dialog = gtk::FileDialog::builder()
        .title("Export Stats")
        .initial_name(&initial)
        .default_filter(&filter)
        .build();
    let weak = shell.downgrade();
    let cid = container_id.to_string();
    let body = serde_json::to_vec_pretty(&stats).unwrap_or_default();
    let win = shell.window();
    dialog.save(Some(win), gio::Cancellable::NONE, move |result| {
        let Some(s) = weak.upgrade() else { return };
        let Ok(file) = result else { return };
        let Some(mut path) = file.path() else { return };
        if path.extension().is_none() {
            path.set_extension("json");
        }
        // Re-load so export matches disk / cache.
        let fresh = load_or_init(&cid);
        let bytes = serde_json::to_vec_pretty(&fresh).unwrap_or(body);
        match std::fs::write(&path, bytes) {
            Ok(()) => s.toast(&format!("Saved: {}", path.display())),
            Err(e) => s.toast(&format!("Export failed: {e}")),
        }
    });
}

fn confirm_clear(shell: &Shell, container_id: &str, info: &adw::Dialog) {
    let dialog = adw::AlertDialog::new(
        Some("Clear local session stats?"),
        Some("Deletes this container’s stats file on disk. Browsing data is unchanged."),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("clear", "Clear");
    dialog.set_response_appearance("clear", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let weak = shell.downgrade();
    let cid = container_id.to_string();
    let info = info.clone();
    dialog.connect_response(None, move |_, r| {
        if r != "clear" {
            return;
        }
        let path = stats_path(&cid);
        let _ = std::fs::remove_file(&path);
        let fresh = ContainerStats {
            container_id: cid.clone(),
            container_opened_at: now_iso(),
            total_page_loads: 0,
            total_downloads: 0,
            total_download_bytes: 0,
            offline_save_count: 0,
            reading_list_count: 0,
            tabs: Vec::new(),
            domains: Vec::new(),
        };
        CACHE.with(|c| {
            c.borrow_mut().insert(cid.clone(), fresh.clone());
        });
        DIRTY.with(|d| {
            d.borrow_mut().remove(&cid);
        });
        let _ = save_now(&fresh);
        if let Some(s) = weak.upgrade() {
            s.toast("Session stats cleared");
        }
        info.close();
    });
    dialog.present(Some(shell.window()));
}

/// Set the memory monitor handle (called during shell startup).
pub fn set_memory_monitor_handle(handle: crate::memory_monitor::MemoryMonitorHandle) {
    MEMORY_MONITOR.with(|m| {
        *m.borrow_mut() = Some(handle);
    });
}

/// Register a tab's web process PID with the memory monitor.
pub fn track_web_process(tab_id: u32, web_process_pid: i32) {
    MEMORY_MONITOR.with(|m| {
        if let Some(ref handle) = *m.borrow() {
            handle.track(tab_id, web_process_pid);
        }
    });
}

/// Unregister a tab from the memory monitor.
pub fn untrack_web_process(tab_id: u32) {
    MEMORY_MONITOR.with(|m| {
        if let Some(ref handle) = *m.borrow() {
            handle.untrack(tab_id);
        }
    });
}

/// Hosts that routinely sit above the soft memory limit after first paint,
/// plus SSO auth hosts (Google GIS popups). Soft-reloading them mid-login
/// looks like “cookies never stuck.”
pub fn is_memory_sensitive_host(url: &str) -> bool {
    copper_core::sso::is_memory_sensitive_host(url)
}

/// Refresh YouTube / audio / heavy-SPA exemptions so soft reload and hard kill
/// skip those tabs.
pub fn refresh_memory_exemptions(shell: &Shell) {
    let mut exempt = std::collections::HashSet::new();
    CACHE.with(|c| {
        for st in c.borrow().values() {
            for t in &st.tabs {
                let Some(pid) = t.web_process_pid else { continue };
                let yt = crate::features::asx_youtube::is_youtube_watch_or_shorts(&t.url);
                let spa = is_memory_sensitive_host(&t.url);
                let audio = shell
                    .tab_view(&TabId(t.tab_id.clone()))
                    .map(|v| v.audio)
                    .unwrap_or(false);
                if yt || audio || spa {
                    exempt.insert(pid);
                }
            }
        }
    });
    MEMORY_MONITOR.with(|m| {
        if let Some(ref handle) = *m.borrow() {
            handle.replace_exemptions(exempt);
        }
    });
}

/// Find the TabId that owns a tracked web-process id (monitor uses pid as key).
fn tab_id_for_monitor_key(key: u32) -> Option<TabId> {
    CACHE.with(|c| {
        for st in c.borrow().values() {
            for t in &st.tabs {
                if t.web_process_pid == Some(key) {
                    return Some(TabId(t.tab_id.clone()));
                }
            }
        }
        None
    })
}

/// RSS of the active tab in MiB, if a web process is attributed.
pub fn active_tab_rss_mib(shell: &Shell) -> Option<u64> {
    let id = shell.active_id()?;
    CACHE.with(|c| {
        for st in c.borrow().values() {
            if let Some(t) = st.tabs.iter().find(|t| t.tab_id == id.0) {
                if let Some(pid) = t.web_process_pid {
                    return Some(read_vm_rss_kb(pid)? / 1024);
                }
            }
        }
        None
    })
}

/// Toast for an exempt high-memory tab (never reload / kill).
pub fn handle_high_memory(shell: &Shell, tab_id: u32, rss_mib: u64) {
    let title = tab_id_for_monitor_key(tab_id)
        .and_then(|id| shell.browser().tab(&id).map(|t| t.title.clone()))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "tab".into());
    eprintln!(
        "[memory-monitor-ui] high memory {} MiB on exempt tab {} ({})",
        rss_mib, tab_id, title
    );
    shell.toast(&format!("High memory: {title}"));
}

/// Soft limit: toast only — never auto-reload (0.8.59+).
/// Skipped for YouTube / audio / heavy SPA via exemptions (those use HighMemory).
pub fn handle_soft_limit_exceeded(shell: &Shell, tab_id: u32, rss_mib: u64) {
    MEMORY_MONITOR.with(|m| {
        if let Some(ref handle) = *m.borrow() {
            if handle.is_exempt(tab_id) {
                return;
            }
        }
    });
    let title = tab_id_for_monitor_key(tab_id)
        .and_then(|id| shell.browser().tab(&id).map(|t| t.title.clone()))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "tab".into());
    eprintln!(
        "[memory-monitor-ui] soft limit {} MiB on key {} ({}) — notify only, no reload",
        rss_mib, tab_id, title
    );
    shell.toast(&format!(
        "High memory ({rss_mib} MiB): {title} — not auto-reloaded"
    ));
}

/// Hard limit: process was killed. Clear PID tracking.
pub fn handle_hard_limit_exceeded(tab_id: u32, rss_mib: u64) {
    eprintln!(
        "[memory-monitor-ui] hard limit {} MiB — web process for key {} killed",
        rss_mib, tab_id
    );
    clear_process_pid(tab_id);
    untrack_web_process(tab_id);
}

/// Called by memory monitor when process dies unexpectedly.
pub fn handle_process_died(tab_id: u32) {
    clear_process_pid(tab_id);
    untrack_web_process(tab_id);
}

/// Clear the process PID for a tab (called on process death).
/// `monitor_key` is the memory-monitor tab key (currently the web-process PID).
fn clear_process_pid(monitor_key: u32) {
    CACHE.with(|c| {
        for (_cid, stats) in c.borrow_mut().iter_mut() {
            if let Some(t) = stats
                .tabs
                .iter_mut()
                .find(|t| t.web_process_pid == Some(monitor_key))
            {
                t.web_process_pid = None;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_of_strips_path_keeps_host() {
        assert_eq!(
            domain_of("https://www.Example.com:8443/path?q=1").as_deref(),
            Some("www.example.com")
        );
        assert!(domain_of("about:blank").is_none());
    }

    fn sample_tab(dwell: u64) -> TabStats {
        TabStats {
            tab_id: "1".into(),
            url: String::new(),
            title: String::new(),
            domain: String::new(),
            opened_at: now_iso(),
            total_dwell_secs: dwell,
            focus_switch_count: 0,
            last_focus_at: now_iso(),
            visit_count: 0,
            recent_urls: Vec::new(),
            web_process_pid: None,
            memory_kb: None,
            page_metrics: None,
            http_status: None,
        }
    }

    #[test]
    fn avg_dwell_guards_zero_switches() {
        assert_eq!(avg_dwell(&sample_tab(42)), 42);
    }

    #[test]
    fn recent_urls_cap() {
        let mut t = sample_tab(0);
        for i in 0..30 {
            push_recent(&mut t, &format!("https://example.com/{i}"));
        }
        assert_eq!(t.recent_urls.len(), RECENT_CAP);
        assert_eq!(t.recent_urls[0], "https://example.com/29");
    }

    #[test]
    fn parse_page_metrics_est_pages() {
        let v = serde_json::json!({
            "chars": 100,
            "words": 20,
            "paragraphs": 2,
            "images": 1,
            "scripts": 0,
            "stylesheets": 1,
            "total_assets": 5,
            "page_height": 5000,
            "viewport": 1000,
            "sitemap": null,
            "canonical": null,
            "og_title": null,
            "og_description": null,
            "weight_images_bytes": 0,
            "weight_scripts_bytes": 0,
            "weight_styles_bytes": 0,
            "weight_other_bytes": 0,
            "wordpress": false
        });
        let m = parse_page_metrics(&v).expect("metrics");
        assert_eq!(m.est_pages, 5);
        assert_eq!(m.words, 20);
    }

    #[test]
    fn format_mem_shows_ellipsis_when_missing() {
        assert_eq!(format_mem_kb(None), "…");
        assert_eq!(format_mem_kb(Some(0)), "—");
    }

    #[test]
    fn read_vm_rss_kb_self_via_procfs() {
        let rss = read_vm_rss_kb(std::process::id()).expect("self rss");
        assert!(rss > 0);
    }

    #[test]
    fn read_ppid_self_is_nonzero() {
        let ppid = read_ppid(std::process::id()).expect("ppid");
        assert!(ppid > 0);
        assert_ne!(ppid, std::process::id());
    }

    #[test]
    fn memory_sensitive_hosts_match_chatgpt_textnow() {
        assert!(is_memory_sensitive_host("https://chatgpt.com/"));
        assert!(is_memory_sensitive_host("https://www.chatgpt.com/c/abc"));
        assert!(is_memory_sensitive_host("https://chat.openai.com/"));
        assert!(is_memory_sensitive_host("https://openai.com/chat"));
        assert!(is_memory_sensitive_host("https://www.textnow.com/login"));
        assert!(is_memory_sensitive_host("https://textnow.com/messaging"));
        assert!(is_memory_sensitive_host(
            "https://accounts.google.com/gsi/transform"
        ));
        assert!(!is_memory_sensitive_host("https://github.com/"));
        assert!(!is_memory_sensitive_host("https://www.perplexity.ai/"));
        assert!(!is_memory_sensitive_host("https://openai.com/research"));
    }
}
