//! Built-in Alison Scorpion agent for the sidebar (Ctrl+E).
//!
//! Copper Linux previously returned `agent.unavailable` from the addon bridge
//! and showed a “No agent here yet” placeholder. This module owns the native
//! [`Chat`] (Ollama / Intelligence + in-process MCP tools) and the GTK face
//! that fills the Alison Scorpion slot when no cloud addon is installed.

use crate::platform::Gtk;
use crate::shell::Shell;
use copper_core::addons::bridge::{AgentCall, BridgeError};
use copper_shell_core::chat::{Chat, SendError, ShellChat};
use gtk4 as gtk;
use gtk4::prelude::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    static CHAT: RefCell<Option<Chat<ShellChat<Gtk>>>> = const { RefCell::new(None) };
}

/// Create the window's Alison Scorpion chat (once per process).
pub fn start(shell: &Shell) {
    CHAT.with(|c| {
        if c.borrow().is_some() {
            return;
        }
        let chat = Chat::new(ShellChat::new(shell.downgrade()));
        if let Some(a) = super::agents()
            && !a.enabled()
        {
            a.set_enabled(true);
        }
        *c.borrow_mut() = Some(chat);
    });
}

/// The live chat, if [`start`] has run.
pub fn get() -> Option<Chat<ShellChat<Gtk>>> {
    CHAT.with(|c| c.borrow().clone())
}

/// Drop on shutdown.
pub fn shutdown() {
    CHAT.with(|c| *c.borrow_mut() = None);
}

/// `copper.agent.state()` for the addon bridge (main thread).
pub fn state() -> Value {
    match get() {
        Some(chat) => chat.state(),
        None => json!({
            "available": false,
            "busy": false,
            "models": [],
            "model": null,
            "items": [],
            "status": "Alison Scorpion is starting…"
        }),
    }
}

/// `copper.agent.setModel/send/stop/clear` (main thread).
pub fn call(call: AgentCall) -> Result<Value, BridgeError> {
    let Some(chat) = get() else {
        return Err(BridgeError::unavailable(
            "Alison Scorpion is not ready yet",
        ));
    };
    match call {
        AgentCall::SetModel(id) => {
            chat.set_model(&id).map_err(BridgeError::bad_request)?;
            Ok(chat.state())
        }
        AgentCall::Send(text) => {
            // Refresh intelligence.json from agents.json (fallback if default down).
            if let Some(a) = super::agents()
                && let Some(s) = a.shell()
            {
                crate::features::asx_agent_registry::sync_to_intelligence(&s);
            }
            match chat.send(&text) {
                Ok(()) => Ok(chat.state()),
                Err(SendError::Empty) => Err(BridgeError::bad_request("empty message")),
                Err(SendError::Busy) => Err(BridgeError::unavailable("Alison Scorpion is busy")),
            }
        }
        AgentCall::Stop => {
            chat.stop();
            Ok(chat.state())
        }
        AgentCall::Clear => {
            chat.clear();
            Ok(chat.state())
        }
    }
}

/// GTK face for the Alison Scorpion sidebar when no cloud addon fills it.
pub fn widget(shell: &Shell) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.add_css_class("asx-alison-chat");

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    head.add_css_class("panel-head");
    let title = gtk::Label::new(Some("Alison Scorpion"));
    title.add_css_class("panel-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    head.append(&title);

    let model_lbl = gtk::Label::new(None);
    model_lbl.add_css_class("dim-label");
    model_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
    model_lbl.set_max_width_chars(18);
    head.append(&model_lbl);

    let clear = gtk::Button::from_icon_name("edit-clear-all-symbolic");
    clear.add_css_class("flat-icon");
    clear.set_tooltip_text(Some("New chat"));
    clear.update_property(&[gtk::accessible::Property::Label("New chat")]);
    clear.connect_clicked(|_| {
        if let Some(c) = get() {
            c.clear();
        }
    });
    head.append(&clear);

    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("flat-icon");
    close.set_tooltip_text(Some("Close (Ctrl+E)"));
    close.update_property(&[gtk::accessible::Property::Label("Close")]);
    let weak = shell.downgrade();
    close.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            crate::addons::pane::hide(&s);
        }
    });
    head.append(&close);
    root.append(&head);

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    list.set_margin_start(12);
    list.set_margin_end(12);
    list.set_margin_top(8);
    list.set_margin_bottom(8);
    scroll.set_child(Some(&list));
    root.append(&scroll);

    let status = gtk::Label::new(None);
    status.add_css_class("dim-label");
    status.set_xalign(0.0);
    status.set_margin_start(12);
    status.set_margin_end(12);
    status.set_wrap(true);
    root.append(&status);

    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    foot.set_margin_start(10);
    foot.set_margin_end(10);
    foot.set_margin_bottom(10);
    foot.set_margin_top(4);
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Ask Alison Scorpion…"));
    entry.set_hexpand(true);
    let send = gtk::Button::with_label("Send");
    send.add_css_class("suggested-action");
    send.add_css_class("pill");
    let stop = gtk::Button::with_label("Stop");
    stop.add_css_class("pill");
    stop.set_visible(false);
    foot.append(&entry);
    foot.append(&send);
    foot.append(&stop);
    root.append(&foot);

    wire_ui(&list, &status, &model_lbl, &send, &stop, &entry, &scroll);
    root.upcast()
}

fn wire_ui(
    list: &gtk::Box,
    status: &gtk::Label,
    model_lbl: &gtk::Label,
    send: &gtk::Button,
    stop: &gtk::Button,
    entry: &gtk::Entry,
    scroll: &gtk::ScrolledWindow,
) {
    let list = list.clone();
    let status = status.clone();
    let model_lbl = model_lbl.clone();
    let send_b = send.clone();
    let stop_b = stop.clone();
    let entry_b = entry.clone();
    let scroll = scroll.clone();

    let paint: Rc<dyn Fn()> = Rc::new(move || {
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }
        let Some(chat) = get() else {
            status.set_text("Alison Scorpion is starting…");
            return;
        };
        let st = chat.state();
        let model = st.get("model").and_then(Value::as_str).unwrap_or("—");
        model_lbl.set_text(model);
        model_lbl.set_tooltip_text(Some(model));
        let busy = st.get("busy").and_then(Value::as_bool).unwrap_or(false);
        send_b.set_sensitive(!busy);
        entry_b.set_sensitive(!busy);
        stop_b.set_visible(busy);
        let status_txt = st.get("status").and_then(Value::as_str).unwrap_or("");
        if !chat.available() {
            status.set_text(
                "Add an enabled model in Settings › Agents (Ollama needs no API key).",
            );
        } else if busy && !status_txt.is_empty() {
            status.set_text(status_txt);
        } else {
            status.set_text("");
        }
        if let Some(items) = st.get("items").and_then(Value::as_array) {
            for item in items {
                let role = item.get("role").and_then(Value::as_str).unwrap_or("");
                let text = item
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if text.is_empty() && role != "activity" {
                    continue;
                }
                let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
                let who = match role {
                    "user" => "You",
                    "assistant" => "Alison",
                    "activity" => "Working",
                    "error" | "note" => "Note",
                    "drive" => "Drive",
                    _ => role,
                };
                let h = gtk::Label::new(Some(who));
                h.add_css_class("caption-heading");
                h.set_xalign(0.0);
                row.append(&h);
                let body = item
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or(if role == "activity" { "…" } else { "" });
                let b = gtk::Label::new(Some(body));
                b.set_wrap(true);
                b.set_xalign(0.0);
                b.set_selectable(true);
                row.append(&b);
                list.append(&row);
            }
        }
        let adj = scroll.vadjustment();
        glib::idle_add_local_once(move || {
            adj.set_value(adj.upper());
        });
    });

    if let Some(chat) = get() {
        let p = paint.clone();
        chat.on_change(move || p());
    }
    paint();

    let submit = {
        let entry = entry.clone();
        let paint = paint.clone();
        Rc::new(move || {
            let text = entry.text().to_string();
            if text.trim().is_empty() {
                return;
            }
            let Some(chat) = get() else { return };
            match chat.send(&text) {
                Ok(()) => {
                    entry.set_text("");
                    paint();
                }
                Err(SendError::Busy | SendError::Empty) => {}
            }
        })
    };
    {
        let submit = submit.clone();
        send.connect_clicked(move |_| submit());
    }
    {
        let submit = submit.clone();
        entry.connect_activate(move |_| submit());
    }
    stop.connect_clicked(move |_| {
        if let Some(c) = get() {
            c.stop();
        }
    });
}
