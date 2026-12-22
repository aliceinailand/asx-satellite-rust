//! Construct `notify` script-message handler.
//!
//! Pages post `{ title, body }` via `window.webkit.messageHandlers.notify.postMessage(...)`.
//! Delivered with `gio::Notification` + `Application::send_notification`.
//! Silent drop if no application is available.

use crate::shell::{GtkShell, Shell};
use copper_core::TabId;
use copper_engine::{PageView, World};
use copper_engine_webkitgtk::WebKitPage;
use gio::prelude::*;
use serde_json::Value as JsonValue;

pub const HANDLER: &str = "notify";

pub fn register(_shell: &Shell) {}

pub fn dress(_shell: &Shell, _id: &TabId, page: &WebKitPage) {
    page.add_message_handler(HANDLER, &World::Page);
}

pub fn on_message(shell: &Shell, body: &JsonValue) {
    let title = body
        .get("title")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("ASX Satellite");
    let text = body
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let notification = gio::Notification::new(title);
    if !text.is_empty() {
        notification.set_body(Some(text));
    }

    // Prefer default GApplication; fall back to shell adw::Application.
    // Silent drop if neither is usable (headless / early teardown).
    if let Some(app) = gio::Application::default() {
        app.send_notification(Some("asx-notify"), &notification);
        return;
    }
    let app = shell.app();
    app.send_notification(Some("asx-notify"), &notification);
}
