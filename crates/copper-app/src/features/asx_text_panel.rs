//! Shared side panel for large read-only text (exports, briefs, crash JSON).
//! Prefer this over AdwDialog for anything that is not a confirm/toast.

use crate::actions::{Panel, register_panel};
use crate::features::panels;
use crate::features::ui;
use crate::shell::{GtkShell, Shell};
use gtk4 as gtk;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub const PANEL_ID: &str = "text-viewer";

#[derive(Clone, Default)]
struct Payload {
    title: String,
    subtitle: String,
    body: String,
    monospace: bool,
    /// When false, hide the foot Copy pill (crash Submit must not offer copy).
    show_copy: bool,
    action_label: Option<String>,
}

type ActionFn = Rc<dyn Fn(&Shell)>;

thread_local! {
    static PAYLOAD: RefCell<Payload> = RefCell::new(Payload::default());
    static ACTION: RefCell<Option<ActionFn>> = const { RefCell::new(None) };
}

/// Show a large read-only text side panel (replaces modal text dialogs).
/// Same title+subtitle again while Viewer is open closes it.
pub fn show(shell: &Shell, title: &str, subtitle: &str, body: &str) {
    show_with(shell, title, subtitle, body, true, true, None);
}

pub fn show_with(
    shell: &Shell,
    title: &str,
    subtitle: &str,
    body: &str,
    monospace: bool,
    show_copy: bool,
    action: Option<(&str, ActionFn)>,
) {
    let key = format!("{title}\n{subtitle}");
    let action_label = action.as_ref().map(|(l, _)| (*l).to_string());
    ACTION.with(|a| {
        *a.borrow_mut() = action.map(|(_, f)| f);
    });
    PAYLOAD.with(|p| {
        *p.borrow_mut() = Payload {
            title: title.to_string(),
            subtitle: subtitle.to_string(),
            body: body.to_string(),
            monospace,
            show_copy,
            action_label,
        };
    });
    let _ = panels::present_keyed(shell, PANEL_ID, &key);
}

pub fn register(shell: &Shell) {
    register_panel(
        shell,
        Panel {
            id: PANEL_ID.into(),
            title: "Viewer".into(),
            icon: "text-x-generic-symbolic".into(),
            build: Rc::new(|s| {
                let (w, refresh) = TextPanel::build(s);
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

struct TextPanel {
    frame: ui::Frame,
    view: gtk::TextView,
    status: gtk::Label,
    action_btn: gtk::Button,
    copy_btn: gtk::Button,
    body: RefCell<String>,
}

impl TextPanel {
    fn build(shell: &Shell) -> (gtk::Widget, Rc<dyn Fn(&Shell)>) {
        let weak = shell.downgrade();
        let frame = ui::frame("Viewer", move || {
            if let Some(s) = weak.upgrade() {
                panels::close(&s);
            }
        });
        frame.subtitle.set_visible(true);

        let view = gtk::TextView::new();
        view.set_editable(false);
        view.set_cursor_visible(false);
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        view.set_left_margin(12);
        view.set_right_margin(12);
        view.set_top_margin(10);
        view.set_bottom_margin(10);
        view.set_vexpand(true);
        view.set_hexpand(true);
        // Click anywhere in the report → select all (easy Copy / Ctrl+C).
        let select_all = gtk::GestureClick::new();
        select_all.set_button(1);
        let view_sel = view.clone();
        select_all.connect_released(move |_, _, _, _| {
            let buf = view_sel.buffer();
            buf.select_range(&buf.start_iter(), &buf.end_iter());
        });
        view.add_controller(select_all);

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        scroll.set_vexpand(true);
        scroll.set_child(Some(&view));
        frame.body.append(&scroll);

        let status = ui::count("");
        status.set_hexpand(true);
        frame.foot.append(&status);

        let action_btn = ui::pill("Action", true);
        action_btn.set_visible(false);
        frame.foot.append(&action_btn);

        let copy_btn = ui::pill("Copy", false);
        frame.foot.append(&copy_btn);
        panels::escape_closes(shell, &frame.root);

        let panel = Rc::new(TextPanel {
            frame,
            view,
            status,
            action_btn,
            copy_btn,
            body: RefCell::new(String::new()),
        });

        let weak = shell.downgrade();
        let p = panel.clone();
        panel.copy_btn.connect_clicked(move |_| {
            let text = p.body.borrow().clone();
            if let Some(s) = weak.upgrade() {
                s.window().clipboard().set_text(&text);
                s.toast("Copied");
            }
        });

        let weak = shell.downgrade();
        panel.action_btn.connect_clicked(move |_| {
            let Some(s) = weak.upgrade() else { return };
            let action = ACTION.with(|a| a.borrow().clone());
            if let Some(f) = action {
                f(&s);
            }
        });

        let root = panel.frame.root.clone().upcast();
        let p = panel.clone();
        let refresh: Rc<dyn Fn(&Shell)> = Rc::new(move |_s: &Shell| {
            p.reload();
        });
        (root, refresh)
    }

    fn reload(self: &Rc<Self>) {
        let payload = PAYLOAD.with(|p| p.borrow().clone());
        self.frame.title.set_text(if payload.title.is_empty() {
            "Viewer"
        } else {
            &payload.title
        });
        if payload.subtitle.is_empty() {
            self.frame.subtitle.set_visible(false);
        } else {
            self.frame.subtitle.set_visible(true);
            self.frame.subtitle.set_text(&payload.subtitle);
        }
        self.view.set_monospace(payload.monospace);
        self.view.buffer().set_text(&payload.body);
        *self.body.borrow_mut() = payload.body.clone();
        let n = payload.body.chars().count();
        self.status.set_text(&format!(
            "{n} character{}",
            if n == 1 { "" } else { "s" }
        ));
        match payload.action_label {
            Some(label) => {
                self.action_btn.set_label(&label);
                self.action_btn.set_visible(true);
            }
            None => self.action_btn.set_visible(false),
        }
        self.copy_btn.set_visible(payload.show_copy);
    }
}
