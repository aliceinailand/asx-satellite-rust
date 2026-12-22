//! Face-local symbolic icons (unique names — never reuse an icon already on chrome).
//!
//! Shipped under `icons/hicolor/…` and registered on the display’s
//! [`gtk::IconTheme`] at startup. Runtime install also mirrors into
//! `~/.local/share/asx-satellite/icons/` so a packaged ELF still resolves them.

use gtk4 as gtk;
use gtk4::gdk;
use gtk4::prelude::*;
use std::path::PathBuf;

/// Extract Links — broken chain. Do not assign to any other control.
pub const LINK_BROKEN: &str = "asx-link-broken-symbolic";

const BROKEN_SVG: &str = include_str!(
    "../icons/hicolor/scalable/actions/asx-link-broken-symbolic.svg"
);

/// Register face icons with GTK (call once after GTK init).
pub fn install() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let theme = gtk::IconTheme::for_display(&display);

    // Dev / checkout path (cargo run from tree).
    let checkout = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("icons");
    if checkout.is_dir() {
        theme.add_search_path(&checkout);
    }

    // Runtime mirror so installed `~/.local/bin/asx-satellite` still finds them.
    if let Some(home) = std::env::var_os("HOME") {
        let root = PathBuf::from(home).join(".local/share/asx-satellite/icons");
        let dest = root
            .join("hicolor")
            .join("scalable")
            .join("actions")
            .join(format!("{LINK_BROKEN}.svg"));
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let need = match std::fs::read(&dest) {
            Ok(bytes) => bytes != BROKEN_SVG.as_bytes(),
            Err(_) => true,
        };
        if need {
            let _ = std::fs::write(&dest, BROKEN_SVG.as_bytes());
        }
        theme.add_search_path(&root);
    }
}
