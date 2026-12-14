//! Auto-save / crash recovery → working-session.json

use super::features;
use crate::shell::{GtkShell, Shell};
use copper_core::settings::keys;
use libadwaita as adw;
use libadwaita::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

thread_local! {
    /// Optional extra flush (e.g. per-container NamedSession autosave).
    static EXTRA_FLUSH: RefCell<Option<Rc<dyn Fn(&Shell)>>> = const { RefCell::new(None) };
}

/// Register a silent flush that runs with `write_default_now` / clean shutdown.
pub fn set_extra_flush(f: impl Fn(&Shell) + 'static) {
    EXTRA_FLUSH.with(|c| *c.borrow_mut() = Some(Rc::new(f)));
}

fn run_extra_flush(shell: &Shell) {
    EXTRA_FLUSH.with(|c| {
        if let Some(f) = c.borrow().clone() {
            f(shell);
        }
    });
}

const AUTOSAVE_DIR: &str = "autosave";
const FILE_NAME: &str = "working-session.json";
/// Debounced last-working-set snapshot (Open Container + launch restore).
const DEFAULT_FILE: &str = "default.json";
const RESTORE_MAX_AGE_SECS: u64 = 5 * 60;
/// Debounce for `default.json` writes after tab mutations.
const DEFAULT_DEBOUNCE_MS: u64 = 2000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkingSession {
    pub saved_at: String,
    pub clean_shutdown: bool,
    pub containers: Vec<WorkingContainer>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkingContainer {
    pub name: String,
    pub id: String,
    #[serde(default = "default_true")]
    pub auto_save_enabled: bool,
    pub tabs: Vec<WorkingTab>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkingTab {
    pub url: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub incognito: bool,
}

/// Cross-platform ASX Satellite config directory.
pub fn config_dir() -> PathBuf {
    #[cfg(windows)]
    {
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| {
                copper_core::platform::home_dir().map(|h| h.join("AppData").join("Local"))
            })
            .unwrap_or_else(std::env::temp_dir);
        return local.join("ASX Satellite").join("Data");
    }
    #[cfg(target_os = "macos")]
    {
        let home = copper_core::platform::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
        return home
            .join("Library")
            .join("Application Support")
            .join("ASX Satellite");
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| copper_core::platform::home_dir().map(|h| h.join(".config")))
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        return base.join("asx-satellite");
    }
    #[allow(unreachable_code)]
    {
        PathBuf::from("/tmp/asx-satellite")
    }
}

/// Autosave lives in its own folder so named `sessions/` stays for Save Container.
pub fn autosave_dir() -> PathBuf {
    config_dir().join(AUTOSAVE_DIR)
}

fn path() -> PathBuf {
    autosave_dir().join(FILE_NAME)
}

/// Path of the debounced last-session snapshot.
pub fn default_path() -> PathBuf {
    autosave_dir().join(DEFAULT_FILE)
}

/// Legacy location (pre-folder); still read on restore if the new path is absent.
fn legacy_path() -> PathBuf {
    config_dir().join(FILE_NAME)
}

fn now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Compact UTC-ish stamp; good enough for age checks.
    format!("{secs}")
}

fn age_secs(saved_at: &str) -> Option<u64> {
    let then: u64 = saved_at.parse().ok()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(now.saturating_sub(then))
}

fn space_auto_save_enabled(space: &copper_core::session::Space) -> bool {
    match space.extra.get("auto_save_enabled") {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s != "false",
        _ => true,
    }
}

/// Build a snapshot from the live browser (skips private + incognito tabs).
pub fn build_snapshot(shell: &Shell) -> WorkingSession {
    let b = shell.browser();
    let mut containers = Vec::new();
    for space in b.spaces() {
        let enabled = space_auto_save_enabled(space);
        if !enabled {
            continue;
        }
        let mut tabs = Vec::new();
        for t in b.row(&space.id) {
            if t.private || t.incognito {
                continue;
            }
            if t.url.is_empty() || t.url == "about:blank" {
                continue;
            }
            tabs.push(WorkingTab {
                url: t.url.clone(),
                title: t.title.clone(),
                group: t.group.clone(),
                pinned: t.is_pinned(),
                incognito: false,
            });
        }
        // Also pins that belong to this space visually (pins are global).
        for t in b.pins() {
            if t.private || t.incognito {
                continue;
            }
            if t.url.is_empty() || t.url == "about:blank" {
                continue;
            }
            if tabs.iter().any(|x| x.url == t.url) {
                continue;
            }
            tabs.push(WorkingTab {
                url: t.url.clone(),
                title: t.title.clone(),
                group: t.group.clone(),
                pinned: true,
                incognito: false,
            });
        }
        if tabs.is_empty() {
            continue;
        }
        containers.push(WorkingContainer {
            name: space.name.clone(),
            id: space.id.clone(),
            auto_save_enabled: enabled,
            tabs,
        });
    }
    WorkingSession {
        saved_at: now_iso(),
        clean_shutdown: false,
        containers,
    }
}

fn atomic_write(path: &Path, data: &WorkingSession) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(data).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, e)
    })?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn snapshot_now(shell: &Shell) {
    if !features::feature_on(shell, keys::FEATURE_AUTO_SAVE) {
        return;
    }
    let data = build_snapshot(shell);
    if let Err(e) = atomic_write(&path(), &data) {
        tracing::warn!(error = %e, "working-session write failed");
    }
}

/// Write `autosave/default.json` immediately (Open Here confirm, quit, tests).
pub fn write_default_now(shell: &Shell) {
    if !features::feature_on(shell, keys::FEATURE_AUTO_SAVE)
        && !features::feature_on(shell, keys::FEATURE_SESSIONS)
    {
        return;
    }
    // Per-container NamedSession files (empty Forms included).
    run_extra_flush(shell);
    let data = build_snapshot(shell);
    if data.containers.is_empty() {
        return;
    }
    if let Err(e) = atomic_write(&default_path(), &data) {
        tracing::warn!(error = %e, "default.json write failed");
    }
}

/// Schedule a debounced write of `autosave/default.json` (2s after last change).
pub fn schedule_default_write(shell: &Shell) {
    use std::cell::Cell;
    thread_local! {
        static TICKET: Cell<u64> = const { Cell::new(0) };
    }

    if !features::feature_on(shell, keys::FEATURE_AUTO_SAVE)
        && !features::feature_on(shell, keys::FEATURE_SESSIONS)
    {
        return;
    }
    let ticket = TICKET.with(|g| {
        let n = g.get().wrapping_add(1);
        g.set(n);
        n
    });
    let weak = shell.downgrade();
    glib::timeout_add_local_once(Duration::from_millis(DEFAULT_DEBOUNCE_MS), move || {
        let current = TICKET.with(|g| g.get());
        if current != ticket {
            return; // a newer change reset the debounce
        }
        if let Some(s) = weak.upgrade() {
            write_default_now(&s);
        }
    });
}

pub fn mark_clean_shutdown(shell: &Shell) {
    // Always persist every container + last working set on exit.
    write_default_now(shell);
    if !features::feature_on(shell, keys::FEATURE_AUTO_SAVE) {
        discard_file();
        return;
    }
    let mut data = build_snapshot(shell);
    data.clean_shutdown = true;
    let p = path();
    if let Err(e) = atomic_write(&p, &data) {
        tracing::warn!(error = %e, "working-session clean mark failed");
    }
    // Spec: on clean shutdown, delete the crash file (nothing to recover).
    let _ = std::fs::remove_file(&p);
}

fn load_pending() -> Option<WorkingSession> {
    let p = if path().is_file() {
        path()
    } else if legacy_path().is_file() {
        legacy_path()
    } else {
        return None;
    };
    let raw = std::fs::read_to_string(&p).ok()?;
    let data: WorkingSession = serde_json::from_str(&raw).ok()?;
    if data.clean_shutdown {
        let _ = std::fs::remove_file(&p);
        return None;
    }
    let age = age_secs(&data.saved_at).unwrap_or(u64::MAX);
    if age > RESTORE_MAX_AGE_SECS {
        let _ = std::fs::remove_file(&p);
        return None;
    }
    if data.containers.is_empty() {
        let _ = std::fs::remove_file(&p);
        return None;
    }
    Some(data)
}

fn discard_file() {
    let _ = std::fs::remove_file(path());
    let _ = std::fs::remove_file(legacy_path());
}

/// True when Copper `session.json` (or equivalent) already put the crash
/// snapshot's tabs on screen — so a Restore toast would be redundant.
fn live_covers_pending(shell: &Shell, data: &WorkingSession) -> bool {
    let b = shell.browser();
    let mut live = std::collections::HashSet::<String>::new();
    for space in b.spaces() {
        for t in b.row(&space.id) {
            if t.private || t.incognito {
                continue;
            }
            if t.url.is_empty() || t.url == "about:blank" {
                continue;
            }
            live.insert(t.url.clone());
        }
    }
    for t in b.pins() {
        if t.private || t.incognito {
            continue;
        }
        if t.url.is_empty() || t.url == "about:blank" {
            continue;
        }
        live.insert(t.url.clone());
    }
    // Nothing live → session.json empty/failed; toast (or restore) still useful.
    if live.is_empty() {
        return false;
    }
    let pending: Vec<&str> = data
        .containers
        .iter()
        .flat_map(|c| c.tabs.iter())
        .filter(|t| !t.url.is_empty() && t.url != "about:blank")
        .map(|t| t.url.as_str())
        .collect();
    if pending.is_empty() {
        return true;
    }
    pending.iter().all(|u| live.contains(*u))
}

fn restore(shell: &Shell, data: &WorkingSession) {
    use copper_core::OpenOptions;
    let restore_mode = crate::features::asx_restore_load::mode(shell);
    for c in &data.containers {
        // Prefer matching an existing container by name; else open into current.
        let space_id = shell
            .browser()
            .spaces()
            .find(|s| s.name.eq_ignore_ascii_case(&c.name))
            .map(|s| s.id.clone());
        let tabs: Vec<&WorkingTab> = c
            .tabs
            .iter()
            .filter(|t| !t.url.is_empty() && t.url != "about:blank")
            .collect();
        if tabs.is_empty() {
            continue;
        }
        shell.with_browser(|b| {
            let active_i = 0usize;
            for (i, tab) in tabs.iter().enumerate() {
                let id = b.open_tab(
                    &tab.url,
                    OpenOptions {
                        title: tab.title.clone(),
                        space: space_id.clone(),
                        foreground: i == 0,
                        at_end: true,
                        ..Default::default()
                    },
                );
                if let Some(g) = tab.group.as_deref() {
                    let _ = b.set_group(&id, Some(g));
                }
                if tab.pinned {
                    let _ = b.pin(&id, None);
                }
                if crate::features::asx_restore_load::should_hibernate(restore_mode, i, active_i) {
                    let _ = b.set_sleeping(&id, true);
                }
            }
        });
    }
    discard_file();
    shell.toast("Previous session restored");
}

/// Offer restore when a crash recovery file is fresh **and** those tabs are
/// not already on screen from Copper `session.json` / container autosave.
///
/// Always-on remember restores instantly at launch; the toast only matters
/// when the live session is empty or missing crash-file URLs.
pub fn maybe_show_restore_bar(shell: &Shell) {
    if !features::feature_on(shell, keys::FEATURE_AUTO_SAVE) {
        return;
    }
    let Some(data) = load_pending() else {
        return;
    };
    if live_covers_pending(shell, &data) {
        // Already remembered + restored — crash file is stale noise.
        discard_file();
        return;
    }
    let n_tabs: usize = data.containers.iter().map(|c| c.tabs.len()).sum();
    let n_containers = data.containers.len();
    let pending = std::rc::Rc::new(data);

    let t = adw::Toast::new(&format!(
        "Restore previous session ({n_tabs} tabs, {n_containers} containers)?"
    ));
    t.set_button_label(Some("Restore"));
    t.set_timeout(0); // stays until acted on or dismissed
    let weak = shell.downgrade();
    let pending_r = pending.clone();
    t.connect_button_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            restore(&s, &pending_r);
        }
    });
    t.connect_dismissed(move |_| {
        // Dismiss without Restore = discard.
        discard_file();
    });
    shell.ui().toasts.add_toast(t);
}

fn interval_secs(shell: &Shell) -> u64 {
    let n = shell
        .settings()
        .number(keys::AUTO_SAVE_INTERVAL)
        .unwrap_or(30.0) as u64;
    match n {
        15 | 30 | 60 | 300 => n,
        _ => 30,
    }
}

/// Start the periodic writer. Also hooks clean shutdown via a window close signal.
pub fn start(shell: &Shell) {
    // Periodic tick via glib timeout (main thread — no WebKit from here).
    let weak = shell.downgrade();
    glib::timeout_add_local(Duration::from_secs(5), move || {
        let Some(s) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if !features::feature_on(&s, keys::FEATURE_AUTO_SAVE) {
            return glib::ControlFlow::Continue;
        }
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let every = interval_secs(&s);
        let prev = LAST.load(std::sync::atomic::Ordering::Relaxed);
        if now.saturating_sub(prev) >= every {
            LAST.store(now, std::sync::atomic::Ordering::Relaxed);
            snapshot_now(&s);
        }
        glib::ControlFlow::Continue
    });

    // Immediate flush on tab open/close / space change.
    let weak = shell.downgrade();
    let mut rx = shell.hub().subscribe();
    glib::spawn_future_local(async move {
        use copper_shell_core::control::ShellEvent;
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            let flush = matches!(
                ev,
                ShellEvent::TabOpened(_)
                    | ShellEvent::TabClosed(_)
                    | ShellEvent::TabChanged(_)
                    | ShellEvent::SpacesChanged
            );
            if flush
                && let Some(s) = weak.upgrade()
            {
                // Crash file: immediate (cheap). Default.json: 2s debounce.
                snapshot_now(&s);
                schedule_default_write(&s);
            }
        }
    });

    // Clean shutdown: when the window is closed normally.
    let weak = shell.downgrade();
    shell.window().connect_close_request(move |_| {
        if let Some(s) = weak.upgrade() {
            mark_clean_shutdown(&s);
        }
        glib::Propagation::Proceed
    });

    // Restore offer after first idle (window + toasts exist).
    let weak = shell.downgrade();
    glib::idle_add_local_once(move || {
        if let Some(s) = weak.upgrade() {
            maybe_show_restore_bar(&s);
        }
    });
}
