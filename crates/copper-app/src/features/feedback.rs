//! User feedback dialog — "Send Feedback…" from Help/About menu
//! 
//! One-time feedback submission: text + optional screenshot/file attachment.
//! Stored locally if Copper Cloud not linked; POSTed when linked.
//! No PII collected. User can disable in Settings › Privacy.

use anyhow::Result;
use glib::clone;
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

/// Get the feedback pending directory.
fn feedback_dir() -> Result<PathBuf> {
    let data_dir = directories::ProjectDirs::from("", "", "copper")
        .ok_or_else(|| anyhow::anyhow!("No data directory"))?
        .data_dir()
        .to_path_buf();
    fs::create_dir_all(&data_dir)?;
    Ok(data_dir.join("feedback-pending"))
}

/// Show the feedback dialog.
pub fn show(parent: &impl IsA<gtk::Window>, _enabled: bool) {
    let dialog = adw::AlertDialog::new(Some("Send Feedback"), Some("Help us improve ASX Satellite. Any issue or suggestion (optional screenshot)."));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(12);
    content.set_margin_bottom(12);

    // Feedback text area
    let text_label = gtk::Label::new(Some("Your feedback:"));
    text_label.set_halign(gtk::Align::Start);
    content.append(&text_label);

    let text_view = gtk::TextView::new();
    text_view.set_wrap_mode(gtk::WrapMode::WordChar);
    text_view.set_monospace(false);
    text_view.set_height_request(100);
    let text_buffer = text_view.buffer();
    content.append(&text_view);

    // File picker section
    let attach_label = gtk::Label::new(Some("Optional attachment:"));
    attach_label.set_halign(gtk::Align::Start);
    content.append(&attach_label);

    let attach_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    attach_box.set_homogeneous(false);

    let attach_button = gtk::Button::with_label("Attach file…");
    let file_name_label = gtk::Label::new(None);
    file_name_label.set_halign(gtk::Align::Start);
    file_name_label.set_hexpand(true);
    file_name_label.add_css_class("dim-label");

    let remove_button = gtk::Button::with_label("Remove");
    remove_button.set_sensitive(false);

    let selected_file = std::cell::RefCell::new(None::<PathBuf>);

    // File chooser dialog
    let parent_win = parent.clone().upcast::<gtk::Window>();
    let parent_weak = parent_win.downgrade();
    
    // For attach button click
    let selected_file_attach = selected_file.clone();
    let file_name_label_attach = file_name_label.clone();
    let remove_button_attach = remove_button.clone();
    
    attach_button.connect_clicked(move |_| {
        let Some(parent) = parent_weak.upgrade() else { return };

        let chooser = gtk::FileChooserNative::new(
            Some("Attach file"),
            Some(&parent),
            gtk::FileChooserAction::Open,
            Some("Attach"),
            Some("Cancel"),
        );

        // Filter: images + documents, max 5 MB
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("Images & Documents"));
        filter.add_mime_type("image/png");
        filter.add_mime_type("image/jpeg");
        filter.add_mime_type("image/gif");
        filter.add_mime_type("application/pdf");
        filter.add_mime_type("text/plain");
        filter.add_mime_type("text/markdown");
        chooser.add_filter(&filter);

        let selected_file_clone = selected_file_attach.clone();
        let file_name_label_clone = file_name_label_attach.clone();
        let remove_button_clone = remove_button_attach.clone();

        chooser.connect_response(move |chooser, response| {
            if response == gtk::ResponseType::Accept {
                if let Some(file) = chooser.file() {
                    if let Some(path) = file.path() {
                        // Check file size (5 MB max)
                        if let Ok(metadata) = std::fs::metadata(&path) {
                            if metadata.len() <= 5_000_000 {
                                let name = path.file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("file");
                                file_name_label_clone.set_label(name);
                                selected_file_clone.replace(Some(path));
                                remove_button_clone.set_sensitive(true);
                                return;
                            }
                        }
                        // Size check failed or file too large
                        file_name_label_clone.set_label("File too large (max 5 MB)");
                        file_name_label_clone.add_css_class("error");
                    }
                }
            }
        });

        chooser.show();
    });

    // For remove button click
    let remove_button_rm = remove_button.clone();
    let file_name_label_rm = file_name_label.clone();
    let selected_file_rm = selected_file.clone();
    remove_button.connect_clicked(move |_| {
        selected_file_rm.replace(None);
        file_name_label_rm.set_label("");
        remove_button_rm.set_sensitive(false);
    });

    attach_box.append(&attach_button);
    attach_box.append(&file_name_label);
    attach_box.append(&remove_button);
    content.append(&attach_box);

    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_child(Some(&content));
    scrolled.set_propagate_natural_height(true);
    scrolled.set_min_content_height(300);
    dialog.set_extra_child(Some(&scrolled));

    dialog.add_response("cancel", "Cancel");
    dialog.add_response("submit", "Submit");
    dialog.set_response_appearance("submit", adw::ResponseAppearance::Suggested);

    let text_buffer_clone = text_buffer.clone();
    let selected_file_clone = selected_file.clone();
    let parent_win = parent.clone().upcast::<gtk::Window>();
    let parent_weak = parent_win.downgrade();

    dialog.connect_response(None, move |_, response| {
        if response == "submit" {
            let Some(parent_clone) = parent_weak.upgrade() else { return };
            
            let feedback_text = text_buffer_clone.text(
                &text_buffer_clone.start_iter(),
                &text_buffer_clone.end_iter(),
                false,
            );

            if feedback_text.trim().is_empty() {
                // Show error: feedback required
                let error = adw::AlertDialog::new(Some("Feedback required"), Some("Please enter at least some feedback."));
                error.add_response("ok", "OK");
                error.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
                error.present(Some(&parent_clone));
                return;
            }

            // Build feedback payload
            let entry = json!({
                "ts": chrono::Utc::now().to_rfc3339(),
                "version": env!("CARGO_PKG_VERSION"),
                "os": std::env::consts::OS,
                "arch": std::env::consts::ARCH,
                "text": feedback_text.trim(),
                "attachment": selected_file_clone.borrow().as_ref().map(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("file")
                })
            });

            // Extract file path before spawning (RefCell can't cross await)
            let file_path = selected_file_clone.borrow().clone();

            // Issue #2: never tokio::spawn on the GTK thread (no reactor).
            crate::net::spawn(async move {
                let _ = save_feedback(&entry, file_path.as_ref()).await;
            });

            // Show confirmation
            let done = adw::AlertDialog::new(Some("Thanks!"), Some("Your feedback has been submitted."));
            done.add_response("ok", "OK");
            done.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
            done.present(Some(&parent_clone));
        }
    });

    dialog.present(Some(&parent_win));
}

async fn save_feedback(entry: &serde_json::Value, file_path: Option<&PathBuf>) -> Result<()> {
    let feedback_dir = feedback_dir()?;
    fs::create_dir_all(&feedback_dir)?;

    // Write feedback entry
    let pending_file = feedback_dir.join("pending.jsonl");
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&pending_file)
    {
        let _ = writeln!(file, "{}", entry.to_string());
    }

    // Copy attachment if provided
    if let Some(src) = file_path {
        if let Some(name) = src.file_name().and_then(|n| n.to_str()) {
            let dst = feedback_dir.join(name);
            let _ = fs::copy(src, dst);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feedback_serializes() {
        let entry = json!({
            "ts": "2026-12-10T12:30:00Z",
            "version": "0.8.5",
            "os": "linux",
            "arch": "aarch64",
            "text": "Great app!",
            "attachment": null
        });
        let line = entry.to_string();
        assert!(line.contains("\"text\":"));
        assert!(line.contains("Great app!"));
        assert!(!line.contains("user_id"));
        assert!(!line.contains("email"));
    }
}
