//! Notifications — Construct-style side panel for quiet status lines.
//!
//! Plain `shell.toast(...)` / `Ui::toast` land here instead of AdwToast popups.
//! Action toasts (Undo clear, Open saved file) still use ToastOverlay.

use crate::actions::{
    Command, Panel, register_action, register_command, register_menu_item, register_panel,
};
use crate::features::{panels, ui};
use crate::shell::Shell;
use gtk4 as gtk;
use gtk4::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

pub const PANEL_ID: &str = "notifications";
const MAX_ENTRIES: usize = 100;

#[derive(Clone)]
struct Entry {
    text: String,
    /// Unix seconds for a short relative/absolute stamp.
    at: u64,
}

thread_local! {
    static ENTRIES: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    static UNREAD: Cell<usize> = const { Cell::new(0) };
    /// Live list widget for in-place prepend without remapping.
    static LIST: RefCell<Option<glib::WeakRef<gtk::ListBox>>> = const { RefCell::new(None) };
    static COUNT: RefCell<Option<glib::WeakRef<gtk::Label>>> = const { RefCell::new(None) };
    static EMPTY: RefCell<Option<glib::WeakRef<gtk::Label>>> = const { RefCell::new(None) };
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn stamp_label(at: u64) -> String {
    let now = now_secs();
    let ago = now.saturating_sub(at);
    if ago < 60 {
        "just now".into()
    } else if ago < 3600 {
        format!("{}m ago", ago / 60)
    } else if ago < 86400 {
        format!("{}h ago", ago / 3600)
    } else {
        format!("{}d ago", ago / 86400)
    }
}

/// Record a quiet notification (replaces AdwToast for `Ui::toast`).
pub fn push(text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    let entry = Entry {
        text: text.to_string(),
        at: now_secs(),
    };

    ENTRIES.with(|e| {
        let mut v = e.borrow_mut();
        v.insert(0, entry.clone());
        if v.len() > MAX_ENTRIES {
            v.truncate(MAX_ENTRIES);
        }
    });
    if !panels::showing(PANEL_ID) {
        UNREAD.with(|u| u.set(u.get().saturating_add(1)));
    }

    // Live update if the panel is built / open.
    LIST.with(|l| {
        if let Some(list) = l.borrow().as_ref().and_then(|w| w.upgrade()) {
            list.prepend(&row_for(&entry));
            // Drop excess rows from the bottom.
            loop {
                let n = list
                    .observe_children()
                    .n_items();
                if n <= MAX_ENTRIES as u32 {
                    break;
                }
                let Some(last) = list.row_at_index((n as i32) - 1) else {
                    break;
                };
                list.remove(&last);
            }
        }
    });
    EMPTY.with(|e| {
        if let Some(lab) = e.borrow().as_ref().and_then(|w| w.upgrade()) {
            lab.set_visible(false);
        }
    });
    refresh_count_label();

    // If the panel is already open, mark read.
    if panels::showing(PANEL_ID) {
        UNREAD.with(|u| u.set(0));
    }
}

fn refresh_count_label() {
    let n = ENTRIES.with(|e| e.borrow().len());
    let unread = UNREAD.with(|u| u.get());
    COUNT.with(|c| {
        if let Some(lab) = c.borrow().as_ref().and_then(|w| w.upgrade()) {
            if n == 0 {
                lab.set_text("No notifications");
            } else if unread > 0 {
                lab.set_text(&format!(
                    "{n} · {unread} new"
                ));
            } else {
                lab.set_text(&format!(
                    "{n} notification{}",
                    if n == 1 { "" } else { "s" }
                ));
            }
        }
    });
}

fn row_for(entry: &Entry) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.add_css_class("panel-row");
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 2);
    box_.set_margin_start(4);
    box_.set_margin_end(4);
    box_.set_margin_top(4);
    box_.set_margin_bottom(4);
    let title = gtk::Label::new(Some(&entry.text));
    title.add_css_class("row-title");
    title.set_halign(gtk::Align::Start);
    title.set_wrap(true);
    title.set_xalign(0.0);
    title.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    let detail = gtk::Label::new(Some(&stamp_label(entry.at)));
    detail.add_css_class("row-detail");
    detail.set_halign(gtk::Align::Start);
    box_.append(&title);
    box_.append(&detail);
    row.set_child(Some(&box_));
    row
}

fn clear_all() {
    ENTRIES.with(|e| e.borrow_mut().clear());
    UNREAD.with(|u| u.set(0));
    LIST.with(|l| {
        if let Some(list) = l.borrow().as_ref().and_then(|w| w.upgrade()) {
            while let Some(row) = list.row_at_index(0) {
                list.remove(&row);
            }
        }
    });
    EMPTY.with(|e| {
        if let Some(lab) = e.borrow().as_ref().and_then(|w| w.upgrade()) {
            lab.set_visible(true);
        }
    });
    refresh_count_label();
}

pub fn open(shell: &Shell) {
    if panels::showing(PANEL_ID) {
        panels::close(shell);
        refresh_count_label();
        return;
    }
    UNREAD.with(|u| u.set(0));
    panels::show(shell, PANEL_ID);
    refresh_count_label();
}

pub fn register(shell: &Shell) {
    register_panel(
        shell,
        Panel {
            id: PANEL_ID.into(),
            title: "Notifications".into(),
            icon: "preferences-system-notifications-symbolic".into(),
            build: Rc::new(|s| {
                let (w, refresh) = NotificationsPanel::build(s);
                let weak = s.downgrade();
                let r = refresh.clone();
                w.connect_map(move |_| {
                    if let Some(s) = weak.upgrade() {
                        UNREAD.with(|u| u.set(0));
                        r(&s);
                    }
                });
                w
            }),
        },
    );
    register_action(shell, "show-notifications", &["<Control><Shift>n"], open);
    register_command(
        shell,
        Command::new(
            "show-notifications",
            "Notifications",
            "preferences-system-notifications-symbolic",
            open,
        )
        .shortcut("Ctrl+Shift+N"),
    );
    register_menu_item(shell, "Notifications", "win.show-notifications");
}

struct NotificationsPanel;

impl NotificationsPanel {
    fn build(shell: &Shell) -> (gtk::Widget, Rc<dyn Fn(&Shell)>) {
        let weak = shell.downgrade();
        let frame = ui::frame("Notifications", move || {
            if let Some(s) = weak.upgrade() {
                panels::close(&s);
            }
        });
        frame.subtitle.set_visible(true);
        frame
            .subtitle
            .set_text("Quiet status lines (no popup toasts)");

        let empty = ui::empty("No notifications yet");
        frame.body.append(&empty);

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        list.set_vexpand(true);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_vexpand(true);
        scroll.set_child(Some(&list));
        frame.body.append(&scroll);

        let status = ui::count("");
        status.set_hexpand(true);
        frame.foot.append(&status);

        let clear = ui::pill_danger("Clear");
        clear.connect_clicked(move |_| {
            clear_all();
        });
        frame.foot.append(&clear);
        panels::escape_closes(shell, &frame.root);

        LIST.with(|l| *l.borrow_mut() = Some(list.downgrade()));
        COUNT.with(|c| *c.borrow_mut() = Some(status.downgrade()));
        EMPTY.with(|e| *e.borrow_mut() = Some(empty.downgrade()));

        let list_w = list.clone();
        let empty_w = empty.clone();
        let refresh: Rc<dyn Fn(&Shell)> = Rc::new(move |_s: &Shell| {
            while let Some(row) = list_w.row_at_index(0) {
                list_w.remove(&row);
            }
            let entries = ENTRIES.with(|e| e.borrow().clone());
            empty_w.set_visible(entries.is_empty());
            for entry in &entries {
                list_w.append(&row_for(entry));
            }
            refresh_count_label();
        });

        (frame.root.upcast(), refresh)
    }
}
