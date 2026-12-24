//! Container Files UI — FMS seal denotations under the container home.
//!
//! Decision (Alice 2026-12-21 + CONTAINER_MODEL_LOCKED): seals are **members of
//! the Container**, shown as a Files section attached under the container
//! panel — not denotation badges on the container name chip itself.

use crate::features::fms;
use crate::shell::{GtkShell, Shell};
use gtk4 as gtk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use std::path::Path;

/// Files section under the container home (sidebar).
pub fn container_files_section(space_id: &str) -> gtk::Widget {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 2);
    box_.add_css_class("container-files");
    box_.set_margin_start(8);
    box_.set_margin_end(6);
    box_.set_margin_bottom(4);

    let head = gtk::Label::new(Some("Files"));
    head.add_css_class("dim-label");
    head.set_xalign(0.0);
    head.set_tooltip_text(Some(
        "FMS seals for this container — file denotations, not the container chip",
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
    box_.upcast()
}

/// New File: native picker → FMS seal on the current container.
pub fn prompt_new_file(shell: &Shell) {
    if crate::features::asx_container_lock::refuse_current(shell, "seal files into it") {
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
    dialog.open(Some(shell.window()), gio::Cancellable::NONE, move |r| {
        let (Some(s), Ok(f)) = (weak.upgrade(), r) else {
            return;
        };
        let Some(path) = f.path() else { return };
        ingest_path(&s, &path, "new_file");
    });
}

/// Seal `path` into the current container's FMS library.
pub fn ingest_path(shell: &Shell, path: &Path, context: &str) {
    if crate::features::asx_container_lock::refuse_current(shell, "seal files into it") {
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
    let space_id = shell.browser().current_space_id().to_string();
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
                    s.ui().refresh(&s, &crate::window::Refresh::spaces());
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
