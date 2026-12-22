//! Container Files UI — FMS seal denotations under the container home.
//!
//! Decision (Alice 2026-12-21 + CONTAINER_MODEL_LOCKED): seals are **members of
//! the Container**, shown as a Files section attached under the container
//! panel — not denotation badges on the container name chip itself.

use crate::features::fms;
use gtk4 as gtk;
use gtk4::prelude::*;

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
