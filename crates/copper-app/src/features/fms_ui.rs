//! Container Files UI — FMS seal denotations under the container home,
//! plus navigation to the per-container FMS **page** (not a modal).
//!
//! Decision (Alice 2026-12-21 + CONTAINER_MODEL_LOCKED): seals are **members of
//! the Container**, shown as a Files section attached under the container
//! panel — not denotation badges on the container name chip itself.
//!
//! Decision (Alice 2026-12-25): FMS is `asx://fms/{container-id}`. Foot
//! **File Cabinet** (left of Quick Links) and sidebar **Files** open that
//! page (reuse the tab if open). **New File** is the OS chooser (ingest).
//! The page **New File** button uses the same picker for *that* container
//! id. Not Settings. Not a modal. Not a New* strip label.

use crate::features::asx_fms;
use crate::features::fms;
use crate::shell::{GtkShell, Shell};
use crate::window::Refresh;
use gtk4 as gtk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use std::path::Path;

/// Files section under the container home (sidebar). Click opens the FMS page.
pub fn container_files_section(shell: &Shell, space_id: &str) -> gtk::Widget {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 2);
    box_.add_css_class("container-files");
    box_.set_margin_start(8);
    box_.set_margin_end(6);
    box_.set_margin_bottom(4);

    let head = gtk::Label::new(Some("Files"));
    head.add_css_class("dim-label");
    head.set_xalign(0.0);
    head.set_tooltip_text(Some(
        "File Cabinet — File Memory System for this container",
    ));
    box_.append(&head);

    let seals = fms::list_seal_denotations_for_space(space_id, false);
    if seals.is_empty() {
        let empty = gtk::Label::new(Some("No sealed files yet"));
        empty.add_css_class("dim-label");
        empty.add_css_class("caption");
        empty.set_xalign(0.0);
        box_.append(&empty);
    } else {
        for d in seals.into_iter().take(12) {
            let row = gtk::Label::new(Some(&format!("{} · {}", d.display_name, d.short_hash)));
            row.add_css_class("caption");
            row.set_xalign(0.0);
            row.set_ellipsize(gtk::pango::EllipsizeMode::End);
            row.set_tooltip_text(Some(&format!("{} ({})", d.sha256, d.mime)));
            box_.append(&row);
        }
    }

    let weak = shell.downgrade();
    let sid = space_id.to_string();
    let click = gtk::GestureClick::new();
    click.connect_released(move |_, _, _, _| {
        if let Some(s) = weak.upgrade() {
            open_for_space(&s, &sid);
        }
    });
    box_.add_controller(click);
    box_.upcast()
}

/// Open the FMS page for the current container (foot File Cabinet / Files).
pub fn open_for_current(shell: &Shell) {
    let id = shell.browser().current_space_id().to_string();
    open_for_space(shell, &id);
}

/// Navigate to `asx://fms/{space_id}` — reuse that container’s tab if open.
pub fn open_for_space(shell: &Shell, space_id: &str) {
    let url = asx_fms::fms_url_for_space(space_id);
    crate::features::asx_chrome::show_asx_in_active(shell, &url);
}

/// Sidebar **New File**: native OS picker, then seal into the current container.
pub fn prompt_new_file_for_current(shell: &Shell) {
    let id = shell.browser().current_space_id().to_string();
    prompt_new_file_for_space(shell, &id);
}

/// New File on the FMS page: native OS picker, then seal into `space_id`.
pub fn prompt_new_file_for_space(shell: &Shell, space_id: &str) {
    if crate::features::asx_container_lock::refuse_if_locked(shell, space_id, "seal files into it") {
        return;
    }
    let dialog = gtk::FileDialog::new();
    dialog.set_title("New File — seal into this container");
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("FMS files (pdf, txt, json, csv, zip)"));
    filter.add_suffix("pdf");
    filter.add_suffix("txt");
    filter.add_suffix("json");
    filter.add_suffix("csv");
    filter.add_suffix("zip");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    dialog.set_default_filter(Some(&filter));
    let weak = shell.downgrade();
    let space_id = space_id.to_string();
    dialog.open(Some(shell.window()), gio::Cancellable::NONE, move |r| {
        let (Some(s), Ok(f)) = (weak.upgrade(), r) else {
            return;
        };
        let Some(path) = f.path() else { return };
        ingest_path_for_space(&s, &path, "new_file", &space_id);
    });
}

/// Seal `path` into a specific container's FMS library.
pub fn ingest_path_for_space(shell: &Shell, path: &Path, context: &str, space_id: &str) {
    if crate::features::asx_container_lock::refuse_if_locked(shell, space_id, "seal files into it") {
        return;
    }
    if !crate::features::dnd::is_fms_whitelisted(path) {
        shell.toast("FMS accepts .pdf, .txt, .json, .csv, .zip");
        return;
    }
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();
    let path = path.to_path_buf();
    let space_id = space_id.to_string();
    let context = context.to_string();
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let root = match crate::features::fms::default_fms_root() {
            Ok(root) => root,
            Err(e) => {
                tracing::warn!("FMS root unavailable: {e}");
                return;
            }
        };
        match crate::features::fms::fms_ingest_for_space(
            &root,
            &path.to_string_lossy(),
            None,
            &context,
            Some(&space_id),
        )
        .await
        {
            Ok(status) if status == "accepted" => {
                if let Some(s) = weak.upgrade() {
                    s.toast(&format!("Added to FMS: {filename}"));
                    s.ui().refresh(&s, &Refresh::spaces());
                    reload_fms_tab_if_open(&s, &space_id);
                }
            }
            Ok(status) if status == "rejected_duplicate" => {
                if let Some(s) = weak.upgrade() {
                    s.toast("Duplicate rejected: already in FMS");
                }
            }
            Ok(other) => {
                tracing::debug!("FMS ingest status={other}");
            }
            Err(e) => {
                if let Some(s) = weak.upgrade() {
                    s.toast(&format!("FMS ingest failed: {e}"));
                }
            }
        }
    });
}

/// Drag-drop / legacy: seal into the **current** container.
pub fn ingest_path(shell: &Shell, path: &Path, context: &str) {
    let space_id = shell.browser().current_space_id().to_string();
    ingest_path_for_space(shell, path, context, &space_id);
}

/// Chrome `asx('fmsOpenSeal', {sha256})` — same JSON the FMS page script sends.
pub fn open_sealed_payload_from_chrome(shell: &Shell, body: &serde_json::Value) {
    let sha256 = body.get("sha256").and_then(|v| v.as_str()).unwrap_or("");
    open_sealed_payload(shell, sha256);
}

/// Open reconstructed bytes from `{sha256}/payload.bin`. Not the original OS path.
/// Legacy seals without a copy toast UNVERIFIED (do not invent bytes).
pub fn open_sealed_payload(shell: &Shell, sha256: &str) {
    let chrome_body = serde_json::json!({ "op": "fmsOpenSeal", "sha256": sha256 });
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let root = match crate::features::fms::default_fms_root() {
            Ok(root) => root,
            Err(_) => {
                if let Some(s) = weak.upgrade() {
                    s.toast("UNVERIFIED: no sealed payload copy");
                }
                return;
            }
        };
        match crate::features::fms::execute_fms_open_seal(&root, &chrome_body).await {
            Ok(path) => {
                if let Some(s) = weak.upgrade() {
                    crate::features::asx_file_drop::open_local_file(&s, &path);
                }
            }
            Err(crate::features::fms::FmsError::MissingPayload(_)) => {
                if let Some(s) = weak.upgrade() {
                    s.toast("UNVERIFIED: no sealed payload copy");
                }
            }
            Err(e) => {
                if let Some(s) = weak.upgrade() {
                    s.toast(&format!("UNVERIFIED: {e}"));
                }
            }
        }
    });
}

fn reload_fms_tab_if_open(shell: &Shell, space_id: &str) {
    let needle = asx_fms::fms_url_for_space(space_id);
    let id = crate::features::asx_chrome::find_open_chrome_tab(&shell.browser(), &needle);
    if let Some(id) = id {
        shell.reload(&id);
    }
}
