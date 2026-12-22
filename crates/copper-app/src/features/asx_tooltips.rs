//! Tooltips vs aria-labels: labels stay on; tooltips follow `ui.tooltips` (default on).

use crate::shell::{GtkShell, Shell};
use copper_core::settings::keys;
use gtk4::prelude::*;
use gtk4::{self as gtk};

/// User preference: show GTK tooltips (default true). aria-labels are unaffected.
pub fn tooltips_enabled(shell: &Shell) -> bool {
    shell.settings().bool_or(keys::UI_TOOLTIPS, true)
}

/// Apply product-wide tooltip visibility (per-control labels).
///
/// GTK4 has no `gtk-enable-tooltips` (GTK3-only); setting it panics. Visibility is
/// enforced via [`wire_control`] / refresh helpers that call `set_tooltip_text`.
pub fn apply_preference(shell: &Shell) {
    let _on = tooltips_enabled(shell);
    crate::features::asx_a11y::refresh_strip_chrome(shell);
    crate::features::asx_scroll_arrows::refresh_tooltips(shell);
    shell
        .ui()
        .refresh(shell, &crate::window::Refresh::chrome());
}

/// Set accessibility name + tooltip text on a control (tooltip respects preference).
pub fn wire_control<W>(shell: &Shell, widget: &W, aria_label: &str, tooltip: &str)
where
    W: IsA<gtk::Widget> + IsA<gtk::Accessible>,
{
    widget.update_property(&[gtk::accessible::Property::Label(aria_label)]);
    if tooltips_enabled(shell) {
        widget.set_tooltip_text(Some(tooltip));
    } else {
        widget.set_tooltip_text(None);
    }
}