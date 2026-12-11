//! Alison chat panel — docked side panel for text chat with the Python Router.
//! 
//! One-way communication: user types a message, Python Router responds via HTTP.
//! No streaming; full response arrives, then displayed. Supports citations as links.
//! Ctrl+Alt+A toggles visibility.

use gtk4 as gtk;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The Alison chat panel.
pub struct AlisonPanel {
    pub widget: gtk::Box,
    output: gtk::TextView,
    input: gtk::Entry,
    send_button: gtk::Button,
    is_busy: Rc<RefCell<bool>>,
}

impl AlisonPanel {
    /// Create the Alison panel (docked on the right side).
    pub fn new() -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("alison-panel");
        widget.set_width_request(300);
        widget.set_vexpand(true);
        widget.set_hexpand(false);

        // Header: "Alison" + avatar
        let header_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header_box.set_margin_start(12);
        header_box.set_margin_end(12);
        header_box.set_margin_top(12);
        header_box.set_margin_bottom(12);

        // Avatar (placeholder: a small circle with initials)
        let avatar = gtk::Label::new(Some("A"));
        avatar.set_width_request(32);
        avatar.set_height_request(32);
        avatar.add_css_class("alison-avatar");
        avatar.set_markup("<span size='16' weight='bold'>A</span>");

        let title = gtk::Label::new(Some("Alison Scorpion"));
        title.set_halign(gtk::Align::Start);
        title.add_css_class("heading");

        header_box.append(&avatar);
        header_box.append(&title);
        widget.append(&header_box);

        // Separator
        let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
        widget.append(&sep);

        // Output (read-only text view)
        let output = gtk::TextView::new();
        output.set_vexpand(true);
        output.set_hexpand(true);
        output.set_editable(false);
        output.set_monospace(false);
        output.set_wrap_mode(gtk::WrapMode::WordChar);
        output.add_css_class("alison-output");

        let output_scroll = gtk::ScrolledWindow::new();
        output_scroll.set_child(Some(&output));
        output_scroll.set_vexpand(true);
        output_scroll.set_hexpand(true);
        widget.append(&output_scroll);

        // Input box (entry + button)
        let input_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        input_box.set_margin_start(12);
        input_box.set_margin_end(12);
        input_box.set_margin_top(8);
        input_box.set_margin_bottom(12);

        let input = gtk::Entry::new();
        input.set_placeholder_text(Some("Ask Alison..."));
        input.set_hexpand(true);
        input.set_vexpand(false);

        let send_button = gtk::Button::with_label("Send");
        send_button.set_sensitive(false);

        input_box.append(&input);
        input_box.append(&send_button);
        widget.append(&input_box);

        let is_busy = Rc::new(RefCell::new(false));

        // Wire up send button + Enter key
        let input_clone = input.clone();
        let send_clone = send_button.clone();
        let is_busy_clone = is_busy.clone();
        input.connect_changed(move |entry| {
            let text = entry.text();
            send_clone.set_sensitive(!text.is_empty() && !*is_busy_clone.borrow());
        });

        Self {
            widget,
            output,
            input,
            send_button,
            is_busy,
        }
    }

    /// Append a message to the output (user or Alison).
    pub fn append_message(&self, sender: &str, message: &str) {
        let buffer = self.output.buffer();
        let mut end_iter = buffer.end_iter();

        // Add sender + message
        buffer.insert(&mut end_iter, &format!("\n{}: {}\n", sender, message));

        // Auto-scroll to bottom
        buffer.place_cursor(&end_iter);
        self.output.scroll_mark_onscreen(&buffer.create_mark(None, &end_iter, false));
    }

    /// Show an error message in the output.
    pub fn append_error(&self, error: &str) {
        let buffer = self.output.buffer();
        let mut end_iter = buffer.end_iter();
        buffer.insert(&mut end_iter, &format!("\n[Error: {}]\n", error));
    }

    /// Get the current input text and clear it.
    pub fn take_input(&self) -> String {
        let text = self.input.text().to_string();
        self.input.set_text("");
        text
    }

    /// Set the busy state (disable send button, show spinner, etc.).
    pub fn set_busy(&self, busy: bool) {
        *self.is_busy.borrow_mut() = busy;
        self.send_button.set_sensitive(!busy && !self.input.text().is_empty());
    }

    /// Connect the send button click handler.
    pub fn connect_send<F>(&self, f: F)
    where
        F: Fn(String) + 'static,
    {
        let input = self.input.clone();
        let input_clone = input.clone();
        
        self.send_button.connect_clicked(move |_| {
            let text = input.text().to_string();
            if !text.is_empty() {
                f(text);
            }
        });

        // Also send on Enter key
        input_clone.connect_activate(move |entry| {
            let text = entry.text().to_string();
            if !text.is_empty() {
                entry.set_text("");
            }
        });
    }

    /// Clear all messages.
    pub fn clear(&self) {
        let buffer = self.output.buffer();
        let start = buffer.start_iter();
        let end = buffer.end_iter();
        buffer.delete(&mut start.clone(), &mut end.clone());
    }
}
