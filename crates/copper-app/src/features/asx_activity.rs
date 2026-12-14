//! Phase 4: Activity Log — local time-per-domain for the active tab.
//!
//! Path: `{asx-satellite config}/activity.json`
//! Skips Incognito / private tabs. Alerts toast on threshold; Blocks are
//! stubbed only (no hard navigation block yet).

use crate::actions::{
    Command, Panel, register_action, register_action_with_id, register_command, register_panel,
};
use crate::features::asx_safety;
use crate::features::panels;
use crate::features::settings;
use crate::features::ui;
use crate::shell::Shell;
use copper_core::settings::keys;
use copper_core::TabId;
use gtk4 as gtk;
use gtk4::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PANEL_ID: &str = "activity";
const TICK_SECS: u64 = 5;
const DEFAULT_ALERT_SECS: u64 = 3600;
const FILE_NAME: &str = "activity.json";

type Refresh = Rc<dyn Fn(&Shell)>;

thread_local! {
    /// Live redraw while the Activity panel is open (not in panels::BUILT).
    static PANEL: RefCell<Option<(glib::WeakRef<gtk::Widget>, Refresh)>> = RefCell::new(None);
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct DomainEntry {
    seconds: u64,
    /// ISO-ish local stamp of last credit.
    #[serde(default)]
    last: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ActivityStore {
    /// Local calendar day `YYYY-MM-DD`.
    day: String,
    #[serde(default)]
    domains: HashMap<String, DomainEntry>,
    /// Optional per-domain daily thresholds (seconds). Missing → default 1h.
    #[serde(default)]
    alerts: HashMap<String, u64>,
    /// Domains already toasted today (alerts).
    #[serde(default)]
    alerted_today: HashSet<String>,
    /// Domains that already got the Blocks stub toast today.
    #[serde(default)]
    blocked_stub_today: HashSet<String>,
}

fn path() -> PathBuf {
    asx_safety::config_dir().join(FILE_NAME)
}

fn today() -> String {
    glib::DateTime::now_local()
        .ok()
        .map(|d| format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day_of_month()))
        .unwrap_or_else(|| "1970-01-01".into())
}

fn now_stamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".into())
}

fn load() -> ActivityStore {
    let Ok(raw) = std::fs::read_to_string(path()) else {
        return ActivityStore {
            day: today(),
            ..Default::default()
        };
    };
    let mut store: ActivityStore = serde_json::from_str(&raw).unwrap_or_default();
    let day = today();
    if store.day != day {
        store.day = day;
        store.domains.clear();
        store.alerted_today.clear();
        store.blocked_stub_today.clear();
        // Keep configured alert thresholds across days.
    }
    store
}

fn save(store: &ActivityStore) -> std::io::Result<()> {
    let dir = asx_safety::config_dir();
    std::fs::create_dir_all(&dir)?;
    let p = path();
    let tmp = p.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(store)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, &p)?;
    Ok(())
}

/// Host for http(s) URLs only; strips `www.`.
fn domain_of(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    let h = u.host_str()?.trim();
    if h.is_empty() {
        return None;
    }
    Some(h.strip_prefix("www.").unwrap_or(h).to_ascii_lowercase())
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
            format!("{m}m {s}s")
        }
    } else {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        if m == 0 {
            format!("{h}h")
        } else {
            format!("{h}h {m}m")
        }
    }
}

/// Sorted domains for the panel (seconds descending).
pub fn ranked() -> Vec<(String, u64)> {
    let store = load();
    let mut rows: Vec<(String, u64)> = store
        .domains
        .iter()
        .map(|(d, e)| (d.clone(), e.seconds))
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    rows
}

pub fn reset_domain(domain: &str) -> std::io::Result<()> {
    let mut store = load();
    store.domains.remove(domain);
    store.alerted_today.remove(domain);
    store.blocked_stub_today.remove(domain);
    save(&store)
}

pub fn clear_today() -> std::io::Result<()> {
    let mut store = load();
    store.domains.clear();
    store.alerted_today.clear();
    store.blocked_stub_today.clear();
    store.day = today();
    save(&store)
}

pub fn register(shell: &Shell) {
    if asx_safety::feature_on(shell, keys::FEATURE_ACTIVITY_LOG) {
        start_ticker(shell);
        register_panel_ui(shell);
        register_action(shell, "show-activity", &[], |s| {
            panels::toggle(s, PANEL_ID);
        });
        register_command(
            shell,
            Command::new(
                "show-activity",
                "Activity",
                "appointment-soon-symbolic",
                |s| panels::toggle(s, PANEL_ID),
            ),
        );
    }

    if asx_safety::feature_on(shell, keys::FEATURE_PER_SITE_DATA) {
        register_action_with_id(shell, "tab-reset-activity", |s, id| {
            reset_activity_for_tab(s, &TabId(id.to_string()));
        });
        register_command(
            shell,
            Command::new(
                "reset-activity-active",
                "Reset activity for this site",
                "edit-clear-all-symbolic",
                |s| {
                    if let Some(id) = s.active_id() {
                        reset_activity_for_tab(s, &id);
                    } else {
                        s.toast("No active tab");
                    }
                },
            ),
        );
    }
}

fn reset_activity_for_tab(shell: &Shell, id: &TabId) {
    let url = {
        let b = shell.browser();
        let Some(tab) = b.tab(id) else {
            shell.toast("Tab gone");
            return;
        };
        if tab.private || tab.incognito {
            shell.toast("Incognito / private tabs are not tracked");
            return;
        }
        tab.url.clone()
    };
    let Some(domain) = domain_of(&url) else {
        shell.toast("No site to reset");
        return;
    };
    ask_reset_domain(shell, &domain);
}

fn ask_reset_domain(shell: &Shell, domain: &str) {
    let d = domain.to_string();
    settings::confirm(
        shell,
        &format!("Reset activity for {domain}?"),
        &format!(
            "Deletes today’s local time counter for {domain} (and any alert/block stub for that site today). History, cookies, and bookmarks stay. This can’t be undone."
        ),
        "Reset Activity",
        move |s| match reset_domain(&d) {
            Ok(()) => {
                s.toast(&format!("Activity cleared for {d}"));
                refresh_panel_if_open(s);
            }
            Err(e) => s.toast(&format!("Reset failed: {e}")),
        },
    );
}

fn ask_clear_today(shell: &Shell, after: impl Fn(&Shell) + 'static) {
    settings::confirm(
        shell,
        "Clear today’s activity?",
        "Deletes every site’s local time counter for today (and today’s alert/block stubs). History, cookies, bookmarks, and passwords stay. This can’t be undone.",
        "Clear Today",
        move |s| match clear_today() {
            Ok(()) => {
                s.toast("Today's activity cleared");
                after(s);
            }
            Err(e) => s.toast(&format!("Clear failed: {e}")),
        },
    );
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

fn start_ticker(shell: &Shell) {
    let last_tick = Rc::new(Cell::new(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    ));
    let weak = shell.downgrade();
    let last = last_tick.clone();
    glib::timeout_add_local(Duration::from_secs(TICK_SECS), move || {
        let Some(s) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if !asx_safety::feature_on(&s, keys::FEATURE_ACTIVITY_LOG) {
            return glib::ControlFlow::Continue;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let prev = last.get();
        let elapsed = now.saturating_sub(prev).clamp(1, TICK_SECS * 3);
        last.set(now);
        tick(&s, elapsed);
        glib::ControlFlow::Continue
    });
}

fn tick(shell: &Shell, elapsed: u64) {
    let Some(id) = shell.active_id() else {
        return;
    };
    let (url, skip) = {
        let b = shell.browser();
        let Some(tab) = b.tab(&id) else {
            return;
        };
        (tab.url.clone(), tab.private || tab.incognito)
    };
    if skip {
        return;
    }
    let Some(domain) = domain_of(&url) else {
        return;
    };

    let mut store = load();
    let entry = store.domains.entry(domain.clone()).or_default();
    let before = entry.seconds;
    entry.seconds = entry.seconds.saturating_add(elapsed);
    entry.last = now_stamp();
    let after = entry.seconds;

    let threshold = store
        .alerts
        .get(&domain)
        .copied()
        .unwrap_or(DEFAULT_ALERT_SECS);

    let crossed = before < threshold && after >= threshold;

    if crossed && asx_safety::feature_on(shell, keys::FEATURE_ALERTS) {
        if store.alerted_today.insert(domain.clone()) {
            let label = format_duration(threshold);
            shell.toast(&format!("You've spent {label} on {domain}"));
        }
    }

    if crossed && asx_safety::feature_on(shell, keys::FEATURE_BLOCKS) {
        if store.blocked_stub_today.insert(domain.clone()) {
            shell.toast("Blocks coming — hard blocking not enabled yet");
        }
    }

    if let Err(e) = save(&store) {
        tracing::warn!(error = %e, "activity.json write failed");
    }

    refresh_panel_if_open(shell);
}

fn register_panel_ui(shell: &Shell) {
    register_panel(
        shell,
        Panel {
            id: PANEL_ID.into(),
            title: "Activity".into(),
            icon: "appointment-soon-symbolic".into(),
            build: Rc::new(|s| {
                let (w, refresh) = ActivityPanel::build(s);
                let weak = s.downgrade();
                let r = refresh.clone();
                w.connect_map(move |_| {
                    if let Some(s) = weak.upgrade() {
                        r(&s);
                    }
                });
                PANEL.with(|p| {
                    *p.borrow_mut() = Some((w.downgrade(), refresh));
                });
                w
            }),
        },
    );
}

struct ActivityPanel {
    frame: ui::Frame,
    content: gtk::Box,
    count: gtk::Label,
}

impl ActivityPanel {
    fn build(shell: &Shell) -> (gtk::Widget, Rc<dyn Fn(&Shell)>) {
        let weak = shell.downgrade();
        let frame = ui::frame("Activity", move || {
            if let Some(s) = weak.upgrade() {
                panels::close(&s);
            }
        });
        frame.subtitle.set_text("Today · local only");
        frame.subtitle.set_visible(true);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.body.append(&ui::scroller(&content));
        let count = ui::count("");
        count.set_hexpand(true);
        frame.foot.append(&count);
        let clear = ui::pill_danger("Clear today");
        clear.add_css_class("danger");
        frame.foot.append(&clear);
        panels::escape_closes(shell, &frame.root);

        let panel = Rc::new(ActivityPanel {
            frame,
            content,
            count,
        });

        let weak = shell.downgrade();
        let p = panel.clone();
        clear.connect_clicked(move |_| {
            let Some(s) = weak.upgrade() else { return };
            let p = p.clone();
            ask_clear_today(&s, move |shell| p.draw(shell));
        });

        let root = panel.frame.root.clone().upcast();
        let p = panel.clone();
        let refresh: Rc<dyn Fn(&Shell)> = Rc::new(move |s: &Shell| {
            p.draw(s);
        });
        (root, refresh)
    }

    fn draw(self: &Rc<Self>, shell: &Shell) {
        ui::clear(&self.content);
        let rows = ranked();
        let total: u64 = rows.iter().map(|(_, s)| *s).sum();
        self.frame
            .subtitle
            .set_text(&format!("{} · local only", today()));
        self.count.set_text(&match rows.len() {
            0 => "No activity yet".into(),
            1 => format!("1 site · {}", format_duration(total)),
            n => format!("{n} sites · {}", format_duration(total)),
        });

        if rows.is_empty() {
            self.content.append(&ui::empty(
                "Time on the active tab is tracked here.\nIncognito and private tabs are skipped.",
            ));
            return;
        }

        self.content
            .append(&ui::caption("Time today (most first)"));
        let list = ui::list();
        for (domain, secs) in rows {
            let mark = panels::site_mark(shell, &format!("https://{domain}/"), &domain);
            let r = ui::row(&mark, &domain, &format_duration(secs));
            let reset = ui::icon_button("edit-clear-symbolic", "Reset this site");
            let weak = shell.downgrade();
            let p = self.clone();
            let d = domain.clone();
            reset.connect_clicked(move |_| {
                let Some(s) = weak.upgrade() else { return };
                let p = p.clone();
                let domain = d.clone();
                settings::confirm(
                    &s,
                    &format!("Reset activity for {domain}?"),
                    &format!(
                        "Deletes today’s local time counter for {domain}. History, cookies, and bookmarks stay. This can’t be undone."
                    ),
                    "Reset Activity",
                    move |shell| match reset_domain(&domain) {
                        Ok(()) => {
                            shell.toast(&format!("Cleared {domain}"));
                            p.draw(shell);
                        }
                        Err(e) => shell.toast(&format!("Reset failed: {e}")),
                    },
                );
            });
            r.end.append(&reset);
            list.append(&r.row);
        }
        self.content.append(&list);
    }
}
