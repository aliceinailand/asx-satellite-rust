//! Incognito Container toggle on the column foot (and tab don't-record helpers).
//!
//! Container-level Incognito (every new tab Private) lives on the **foot**
//! with a Secret-Agent-style glyph. Tab-level don't-record remains on the
//! tab context menu (`win.tab-incognito`). The eye icons (`view-reveal` /
//! `view-conceal`) are reserved for tab chrome elsewhere — not this foot
//! control.
//!
//! Icon pick (Adwaita survey 2026-12-16): no dedicated "secret agent" glyph.
//! Closest available symbolic: **`face-cool-symbolic`** (sunglasses / agent
//! vibe). Alternatives considered: `user-invisible-symbolic` (stealth),
//! `channel-secure-symbolic` (lock), `system-users-symbolic` (multi-user).
//! Fallback if theme lacks `face-cool-symbolic`: `avatar-default-symbolic`.

use super::features;
use crate::actions::register_action;
use crate::shell::Shell;
use copper_core::settings::keys;
use copper_core::TabId;
use gtk4 as gtk;
use gtk4::prelude::*;
use std::cell::RefCell;

/// Container off — “secret agent” idle (sunglasses).
const ICON_OFF: &str = "face-cool-symbolic";
/// Container on — stealth / private browsing (must differ visibly from off).
const ICON_ON: &str = "user-invisible-symbolic";
/// Fallback when the theme omits face-cool.
const ICON_FALLBACK_OFF: &str = "avatar-default-symbolic";
const ICON_FALLBACK_ON: &str = "security-high-symbolic";

thread_local! {
    static BUTTONS: RefCell<Vec<glib::WeakRef<gtk::ToggleButton>>> =
        const { RefCell::new(Vec::new()) };
}

fn icon_for(on: bool) -> &'static str {
    let (preferred, fallback) = if on {
        (ICON_ON, ICON_FALLBACK_ON)
    } else {
        (ICON_OFF, ICON_FALLBACK_OFF)
    };
    let display = gtk::gdk::Display::default();
    display
        .as_ref()
        .map(|d| gtk::IconTheme::for_display(d))
        .filter(|t| t.has_icon(preferred))
        .map(|_| preferred)
        .unwrap_or(fallback)
}

pub fn register(shell: &Shell) {
    // Active-tab don't-record (tab menu uses win.tab-incognito::<id>).
    register_action(shell, "toggle-incognito", &[], |s| {
        if let Some(id) = s.active_id() {
            toggle_incognito(s, &id);
        }
    });
    // Container Incognito — foot Secret-Agent toggle.
    register_action(shell, "toggle-space-incognito", &[], |s| {
        toggle_space_incognito(s);
    });
}

pub fn toggle_incognito(shell: &Shell, id: &TabId) {
    if !features::feature_on(shell, keys::FEATURE_INCOGNITO) {
        shell.toast("Incognito is off in Settings → Features");
        return;
    }
    let Some(was) = shell.browser().tab(id).map(|t| t.incognito) else {
        return;
    };
    if shell.browser().tab(id).is_some_and(|t| t.private) {
        shell.toast("Private tabs already isolate cookies");
        return;
    }
    if shell.browser().space_incognito_of(id) {
        shell.toast("Incognito Container is on — every tab here is Private");
        return;
    }
    let now = !was;
    shell.browser_mut().update_tab(id, |t| t.incognito = now);
    shell.flush();
    if now {
        shell.toast("Incognito on");
    } else {
        shell.toast("Incognito off");
    }
    // Immediate crash-recovery rewrite so the tab drops out of / into the file.
    super::auto_save::snapshot_now(shell);
    refresh_foot(shell);
}

/// Toggle Incognito Container for the current space (foot control).
pub fn toggle_space_incognito(shell: &Shell) {
    if !features::feature_on(shell, keys::FEATURE_INCOGNITO) {
        shell.toast("Incognito is off in Settings → Features");
        return;
    }
    let id = shell.browser().current_space_id().to_string();
    let on = !shell.browser().space(&id).is_some_and(|sp| sp.incognito);
    shell.set_space_incognito(&id, on);
    if on {
        shell.toast("Incognito Container on — tabs here are Private");
    } else {
        shell.toast("Incognito Container off — tabs are normal again");
    }
    super::auto_save::snapshot_now(shell);
    refresh_foot(shell);
}

/// Whether the tab menu should show Incognito.
pub fn menu_enabled(shell: &Shell) -> bool {
    features::feature_on(shell, keys::FEATURE_INCOGNITO)
}

/// Incognito Container button for the column foot (Secret Agent glyph).
pub fn foot_button(shell: &Shell) -> gtk::Widget {
    let button = gtk::ToggleButton::new();
    button.set_icon_name(icon_for(false));
    button.add_css_class("foot-button");
    button.add_css_class("flat");
    button.add_css_class("asx-incognito-toggle");
    button.set_valign(gtk::Align::Center);
    button.set_action_name(Some("win.toggle-space-incognito"));
    button.set_tooltip_text(Some("Incognito Container — every new tab here is Private"));
    button.update_property(&[gtk::accessible::Property::Label(
        "Incognito Container",
    )]);
    BUTTONS.with(|b| {
        b.borrow_mut().retain(|w| w.upgrade().is_some());
        b.borrow_mut().push(button.downgrade());
    });
    refresh_foot(shell);
    button.upcast()
}

/// Sync foot icon / tooltip / pressed state with the current container.
pub fn refresh_foot(shell: &Shell) {
    let enabled = menu_enabled(shell);
    let space_on = shell.browser().current_space().incognito;
    let icon = icon_for(space_on);
    let tip = if !enabled {
        "Incognito is off in Settings → Features"
    } else if space_on {
        "Incognito Container on — every new tab is Private (click to turn off)"
    } else {
        "Incognito Container off — click to make every new tab Private"
    };
    let aria = if space_on {
        "Incognito Container on"
    } else {
        "Incognito Container off"
    };

    BUTTONS.with(|b| {
        b.borrow_mut().retain(|w| w.upgrade().is_some());
        for w in b.borrow().iter() {
            let Some(btn) = w.upgrade() else { continue };
            btn.set_icon_name(icon);
            btn.set_active(space_on && enabled);
            btn.set_tooltip_text(Some(tip));
            btn.update_property(&[gtk::accessible::Property::Label(aria)]);
            btn.set_sensitive(enabled);
            btn.set_visible(enabled);
            if space_on && enabled {
                btn.add_css_class("incognito-on");
            } else {
                btn.remove_css_class("incognito-on");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn secret_agent_icon_name_is_documented_pick() {
        // Receipt / face contract: preferred glyph is face-cool-symbolic.
        assert_eq!(super::ICON_OFF, "face-cool-symbolic");
        assert_eq!(super::ICON_ON, "user-invisible-symbolic");
    }
}
