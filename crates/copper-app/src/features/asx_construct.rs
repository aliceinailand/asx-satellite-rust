//! Construct — side panel for read-only artifacts (sitemap, search packs, …).
//!
//! Full Construct schema / FactSheet canvas stays parked until a later greenlight.

use crate::actions::{Command, Panel, register_action, register_command, register_panel};
use crate::features::{asx_domain_info, asx_privacy_net, asx_session_stats, panels, ui};
use crate::shell::{GtkShell, Shell};
use gtk4 as gtk;
use gtk4::gio;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

fn chrono_lite_date() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

pub const PANEL_ID: &str = "construct";
const MAX_BODY: usize = 512 * 1024;

#[derive(Clone, Default)]
struct Payload {
    title: String,
    subtitle: String,
    body: String,
    status: String,
    url: Option<String>,
}

thread_local! {
    static PAYLOAD: RefCell<Payload> = RefCell::new(Payload::default());
}

/// Show an arbitrary read-only artifact in Construct (search pack, notes, …).
/// Same title+subtitle again while Construct is open closes it.
pub fn show_artifact(
    shell: &Shell,
    title: &str,
    subtitle: &str,
    body: &str,
    open_url: Option<&str>,
    status: &str,
) {
    let key = format!("{title}\n{subtitle}");
    PAYLOAD.with(|p| {
        *p.borrow_mut() = Payload {
            title: title.to_string(),
            subtitle: subtitle.to_string(),
            body: body.to_string(),
            status: if status.is_empty() {
                "Read-only".into()
            } else {
                status.to_string()
            },
            url: open_url.map(|u| u.to_string()),
        };
    });
    let _ = panels::present_keyed(shell, PANEL_ID, &key);
}

/// Open Construct with the active tab's sitemap (read-only). Toast if none.
/// Same View Sitemap action again closes Construct.
pub fn open_sitemap(shell: &Shell) {
    let Some(id) = shell.active_id() else {
        shell.toast("No active tab");
        return;
    };
    let space = shell.browser().current_space_id().to_string();
    let Some(url) = asx_session_stats::sitemap_for_tab(&space, &id.0) else {
        shell.toast("No sitemap found");
        return;
    };

    // Privacy gate: same rule as the HEAD probe.
    if let Some(host) = url::Url::parse(&url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_string()))
    {
        if !asx_privacy_net::sitemap_allowed(&host) {
            shell.toast("Sitemap fetch blocked by Privacy › Automated website data");
            return;
        }
    }

    let key = format!("sitemap\n{url}");
    PAYLOAD.with(|p| {
        *p.borrow_mut() = Payload {
            title: "Construct — Sitemap".into(),
            subtitle: url.clone(),
            body: "Loading sitemap…".into(),
            status: "Fetching…".into(),
            url: Some(url.clone()),
        };
    });
    if !panels::present_keyed(shell, PANEL_ID, &key) {
        return;
    }

    let weak = shell.downgrade();
    let url_fetch = url.clone();
    let url_show = url.clone();
    glib::spawn_future_local(async move {
        let result = crate::net::on_runtime(async move {
            asx_domain_info::fetch_text(&url_fetch, MAX_BODY).await
        })
        .await
        .unwrap_or_else(Err);
        let Some(s) = weak.upgrade() else { return };
        PAYLOAD.with(|p| {
            let mut pay = p.borrow_mut();
            match result {
                Ok(text) => {
                    let n = text.chars().count();
                    pay.body = text;
                    pay.status = format!("{n} characters · read-only");
                }
                Err(e) => {
                    pay.body = format!("Could not load sitemap.\n\n{e}\n\nURL: {url_show}");
                    pay.status = "Fetch failed".into();
                }
            }
        });
        // Remap refreshes the panel if it is still open.
        if panels::showing(PANEL_ID) {
            panels::show(&s, PANEL_ID);
        }
    });
}

pub fn register(shell: &Shell) {
    register_panel(
        shell,
        Panel {
            id: PANEL_ID.into(),
            title: "Construct".into(),
            icon: "applications-engineering-symbolic".into(),
            build: Rc::new(|s| {
                let (w, refresh) = ConstructPanel::build(s);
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
    register_action(shell, "construct-sitemap", &[], open_sitemap);
    register_command(
        shell,
        Command::new(
            "construct-sitemap",
            "Construct — View Sitemap",
            "view-list-symbolic",
            open_sitemap,
        ),
    );
}

struct ConstructPanel {
    frame: ui::Frame,
    view: gtk::TextView,
    status: gtk::Label,
    body: RefCell<String>,
    url: RefCell<Option<String>>,
}

impl ConstructPanel {
    fn build(shell: &Shell) -> (gtk::Widget, Rc<dyn Fn(&Shell)>) {
        let weak = shell.downgrade();
        let frame = ui::frame("Construct", move || {
            if let Some(s) = weak.upgrade() {
                panels::close(&s);
            }
        });
        frame.subtitle.set_visible(true);

        let view = gtk::TextView::new();
        view.set_editable(false);
        view.set_cursor_visible(false);
        view.set_monospace(true);
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        view.set_left_margin(12);
        view.set_right_margin(12);
        view.set_top_margin(10);
        view.set_bottom_margin(10);
        view.set_vexpand(true);
        view.set_hexpand(true);

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        scroll.set_vexpand(true);
        scroll.set_child(Some(&view));
        frame.body.append(&scroll);

        let status = ui::count("");
        status.set_hexpand(true);
        frame.foot.append(&status);

        // Construct is a main Satellite tool: Open | Copy | Download.
        let open_btn = ui::pill("Open", true);
        open_btn.set_tooltip_text(Some("Open this artifact in its own tab"));
        frame.foot.append(&open_btn);
        let copy = ui::pill("Copy", false);
        frame.foot.append(&copy);
        let download = ui::pill("Download", false);
        download.set_tooltip_text(Some("Save Construct body to a file"));
        frame.foot.append(&download);
        panels::escape_closes(shell, &frame.root);

        let panel = Rc::new(ConstructPanel {
            frame,
            view,
            status,
            body: RefCell::new(String::new()),
            url: RefCell::new(None),
        });

        let weak = shell.downgrade();
        let p = panel.clone();
        copy.connect_clicked(move |_| {
            let text = p.body.borrow().clone();
            if let Some(s) = weak.upgrade() {
                s.window().clipboard().set_text(&text);
                s.toast("Copied");
            }
        });

        let weak = shell.downgrade();
        let p = panel.clone();
        open_btn.connect_clicked(move |_| {
            let Some(url) = p.url.borrow().clone() else {
                if let Some(s) = weak.upgrade() {
                    s.toast("Nothing to open yet");
                }
                return;
            };
            if let Some(s) = weak.upgrade() {
                s.open(&url, copper_shell_core::OpenTab::default());
                s.toast("Opened in a new tab");
            }
        });

        let weak = shell.downgrade();
        let p = panel.clone();
        download.connect_clicked(move |_| {
            let Some(s) = weak.upgrade() else { return };
            let body = p.body.borrow().clone();
            if body.is_empty() || body.starts_with("Loading") {
                s.toast("Nothing to download yet");
                return;
            }
            let url = p.url.borrow().clone().unwrap_or_default();
            let stamp = chrono_lite_date();
            let initial = if url.contains("sitemap") {
                format!("sitemap-{stamp}.xml")
            } else {
                format!("construct-{stamp}.txt")
            };
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("Text / XML"));
            filter.add_mime_type("text/plain");
            filter.add_mime_type("application/xml");
            filter.add_mime_type("text/xml");
            filter.add_suffix("xml");
            filter.add_suffix("txt");
            let dialog = gtk::FileDialog::builder()
                .title("Download Construct")
                .initial_name(&initial)
                .default_filter(&filter)
                .build();
            let win = s.window();
            let weak = s.downgrade();
            dialog.save(Some(win), gio::Cancellable::NONE, move |result| {
                let Some(s) = weak.upgrade() else { return };
                let Ok(file) = result else { return };
                let Some(path) = file.path() else { return };
                match std::fs::write(&path, body.as_bytes()) {
                    Ok(()) => s.toast(&format!("Saved: {}", path.display())),
                    Err(e) => s.toast(&format!("Save failed: {e}")),
                }
            });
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
            "Construct"
        } else {
            &payload.title
        });
        if payload.subtitle.is_empty() {
            self.frame.subtitle.set_visible(false);
        } else {
            self.frame.subtitle.set_visible(true);
            self.frame.subtitle.set_text(&payload.subtitle);
        }
        self.view.buffer().set_text(&payload.body);
        *self.body.borrow_mut() = payload.body.clone();
        *self.url.borrow_mut() = payload.url.clone();
        self.status.set_text(if payload.status.is_empty() {
            "Read-only"
        } else {
            &payload.status
        });
    }
}
