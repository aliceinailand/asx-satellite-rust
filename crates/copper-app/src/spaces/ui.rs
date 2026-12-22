//! Space widgets: the header in the column, the chips at its foot,
//! the editor and the delete question (Mac: `Fork/SpacesUI.swift`).
//!
//! - Header: the space's mark and name; click opens the editor dialog.
//! - Chips: every space at the column's foot, the current one on a soft
//!   square; click to switch, drag to reorder, drop a tab on one to move
//!   it there. New Container lives on the split New Tab row (`+`); trash
//!   confirms then removes the current one.
//! - Editor (`adw::Dialog`): name, icon, color, activity (created), notes,
//!   own cookies, Incognito, VPN (`asx://settings/vps`).
//! - Delete: confirms; remove cannot be undone (tabs and reopen stack go).
//!
//! The old container overflow menu (New Container / VPN / Incognito /
//! Edit / Move / Remove) was retired in 0.8.89. Foot Incognito + Container
//! Note moved into this editor in 0.8.97.

use super::colour::{self, Rgb, Tint};
use crate::shell::GtkShell;
use crate::shell::Shell;
use copper_core::TabId;
use copper_core::session::Space;
use copper_core::settings::keys;
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

/// The space's mark: its emoji, else a dot in its colour (`alpha` 0…1).
pub fn mark_widget(space: &Space, colour: Rgb, alpha: f64, size: i32) -> gtk::Label {
    let l = gtk::Label::new(None);
    l.set_size_request(size, size);
    l.set_halign(gtk::Align::Center);
    l.set_valign(gtk::Align::Center);
    match super::emoji(space) {
        Some(e) => {
            l.set_text(&e);
            l.set_opacity(alpha.max(0.45));
        }
        None => l.set_markup(&dot_markup(colour, alpha)),
    }
    l
}

/// "●" in a colour, for a label.
pub fn dot_markup(colour: Rgb, alpha: f64) -> String {
    format!(
        "<span foreground=\"{}\" fgalpha=\"{}%\" size=\"8pt\">●</span>",
        colour.hex(),
        (alpha.clamp(0.0, 1.0) * 100.0).round() as u32
    )
}

/// The header row in the column: mark, name, how many tabs on hover.
pub fn header(shell: &Shell) -> gtk::Button {
    let (space, tint, count) = {
        let b = shell.browser();
        let sp = b.current_space().clone();
        let count = b.row(&sp.id).len();
        (sp.clone(), Tint::of(&sp, shell.is_dark()), count)
    };
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let mark = mark_widget(&space, tint.swatch(), 1.0, 18);
    mark.add_css_class("space-mark");
    row.append(&mark);
    let name = gtk::Label::new(Some(&space.name));
    name.add_css_class("name");
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    name.set_xalign(0.0);
    row.append(&name);
    crate::window::note_container_loaded(&space.id);
    row.append(&crate::window::container_uptime_label(shell));
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    row.append(&spacer);
    if space.profile.is_some() {
        let lock = gtk::Image::from_icon_name("changes-prevent-symbolic");
        lock.add_css_class("muted");
        lock.set_tooltip_text(Some("Own cookies and sign-ins"));
        lock.set_pixel_size(12);
        row.append(&lock);
    }
    if space.has_password_lock() {
        let pw = gtk::Image::from_icon_name(crate::features::asx_container_lock::ICON_LOCKED);
        pw.add_css_class("muted");
        let tip = if crate::features::asx_container_lock::is_write_locked(shell, &space.id) {
            "Password locked — click Edit to unlock"
        } else {
            "Password set — unlocked this session"
        };
        pw.set_tooltip_text(Some(tip));
        pw.set_pixel_size(12);
        row.append(&pw);
    }
    if space.incognito {
        let mark = gtk::Image::from_icon_name("user-invisible-symbolic");
        mark.add_css_class("asx-incognito-mark");
        mark.set_tooltip_text(Some("Incognito Container — tabs are Private"));
        mark.set_pixel_size(12);
        row.append(&mark);
    }

    let button = gtk::Button::new();
    button.add_css_class("space-head");
    if space.incognito {
        button.add_css_class("incognito-container");
    }
    button.set_child(Some(&row));
    let tip = match (space.incognito, count) {
        (true, 0) => "Edit container — Incognito, no tabs".to_string(),
        (true, 1) => "Edit container — Incognito, 1 Private tab".to_string(),
        (true, n) => format!("Edit container — Incognito, {n} Private tabs"),
        (false, 0) => "Edit container — no tabs".to_string(),
        (false, 1) => "Edit container — 1 tab".to_string(),
        (false, n) => format!("Edit container — {n} tabs"),
    };
    button.set_tooltip_text(Some(&tip));
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "Edit container {}{}",
        space.name,
        if space.incognito {
            ", Incognito"
        } else {
            ""
        }
    ))]);
    let weak = shell.downgrade();
    let id = space.id.clone();
    button.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            edit_space(&s, &id);
        }
    });
    // A tab dropped on the header lands at the top of Saved, through the
    // column's own drop target (which shows the marker there).
    button
}

fn gdk_move() -> gtk::gdk::DragAction {
    gtk::gdk::DragAction::MOVE
}

/// The chips at the column's foot (and in the tab row's space menu).
pub fn chips(shell: &Shell) -> gtk::Box {
    let strip = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    strip.add_css_class("space-chips");
    let (spaces, current) = {
        let b = shell.browser();
        (
            b.spaces().cloned().collect::<Vec<_>>(),
            b.current_space_id().to_string(),
        )
    };
    let dark = shell.is_dark();
    let ink = {
        let b = shell.browser();
        Tint::of(b.current_space(), dark).ink()
    };
    // One space: nothing to switch between; only trash (may be disabled).
    // New Container is on the split New Tab row (not foot — File Manager later).
    if spaces.len() > 1 {
        for sp in &spaces {
            strip.append(&chip(shell, sp, sp.id == current, dark, ink));
        }
    }
    let trash = gtk::Button::from_icon_name("user-trash-symbolic");
    trash.add_css_class("foot-button");
    trash.add_css_class("asx-remove-container");
    let locked = crate::features::asx_container_lock::is_write_locked(shell, &current);
    let can_remove = spaces.len() > 1 && !locked;
    let show_disabled = crate::features::asx_safety::feature_on(
        shell,
        copper_core::settings::keys::FEATURE_SHOW_INACTIVE_CHROME,
    );
    if can_remove {
        trash.set_action_name(Some("win.delete-space"));
    } else {
        trash.set_action_name(None::<&str>);
    }
    crate::window::apply_actionable(&trash, can_remove, show_disabled);
    trash.set_tooltip_text(Some(if locked {
        "Unlock password to remove this Container"
    } else if spaces.len() > 1 {
        "Remove this Container"
    } else {
        "Cannot remove the only Container"
    }));
    trash.update_property(&[gtk::accessible::Property::Label(if can_remove {
        "Remove this Container"
    } else if locked {
        "Unlock password to remove this Container"
    } else {
        "Cannot remove the only Container"
    })]);
    sync_delete_space_action(shell, can_remove);
    strip.append(&trash);
    strip
}

/// Keep `win.delete-space` (palette / shortcuts) in sync with the foot trash.
fn sync_delete_space_action(shell: &Shell, can_remove: bool) {
    if let Some(action) = shell.window().lookup_action("delete-space")
        && let Ok(sa) = action.downcast::<gio::SimpleAction>()
    {
        sa.set_enabled(can_remove);
    }
}

fn chip(shell: &Shell, sp: &Space, current: bool, dark: bool, column_ink: Rgb) -> gtk::Button {
    let tint = Tint::of(sp, dark).off_column();
    let button = gtk::Button::new();
    button.add_css_class("space-chip");
    if current {
        button.add_css_class("current");
    }
    // The current space in colour; the others quiet until you look.
    let label = if current {
        mark_widget(sp, tint.swatch(), 1.0, 16)
    } else {
        mark_widget(sp, column_ink, 0.38, 16)
    };
    button.set_child(Some(&label));
    if sp.incognito {
        button.add_css_class("incognito-container");
    }
    let tip = if sp.incognito {
        format!("{} — Incognito Container", sp.name)
    } else {
        sp.name.clone()
    };
    button.set_tooltip_text(Some(&tip));
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}{}{}",
        sp.name,
        if sp.incognito { ", Incognito" } else { "" },
        if current { ", current container" } else { "" }
    ))]);
    let weak = shell.downgrade();
    let id = sp.id.clone();
    button.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        if s.browser().current_space_id() != id {
            s.switch_space(&id);
        }
    });
    // Right-click opens the editor (container overflow menu retired).
    let right = gtk::GestureClick::new();
    right.set_button(3);
    let weak = shell.downgrade();
    let id = sp.id.clone();
    right.connect_pressed(move |_, _, _, _| {
        let Some(s) = weak.upgrade() else { return };
        edit_space(&s, &id);
    });
    button.add_controller(right);

    // Drag a chip to reorder; drop a tab on it to move the tab there.
    let drag = gtk::DragSource::new();
    drag.set_actions(gdk_move());
    let id = sp.id.clone();
    drag.connect_prepare(move |_, _, _| {
        Some(gtk::gdk::ContentProvider::for_value(
            &format!("space:{id}").to_value(),
        ))
    });
    button.add_controller(drag);
    let drop = gtk::DropTarget::new(glib::types::Type::STRING, gdk_move());
    let weak = shell.downgrade();
    let target = sp.id.clone();
    drop.connect_drop(move |_, value, _, _| {
        let (Some(s), Ok(v)) = (weak.upgrade(), value.get::<String>()) else {
            return false;
        };
        if let Some(space) = v.strip_prefix("space:") {
            let to = s.browser().spaces().position(|x| x.id == target);
            if let Some(to) = to {
                s.move_space(space, to);
            }
        } else {
            // Moving a tab into a locked container is blocked.
            if crate::features::asx_container_lock::refuse_if_locked(
                &s,
                &target,
                "move tabs into it",
            ) {
                return true;
            }
            // Moving a tab out of a locked container (current) is blocked.
            let from = s
                .browser()
                .tab(&TabId(v.clone()))
                .map(|t| t.space.clone())
                .unwrap_or_default();
            if crate::features::asx_container_lock::refuse_if_locked(
                &s,
                &from,
                "move tabs out of it",
            ) {
                return true;
            }
            s.move_to_space(&TabId(v), &target);
        }
        true
    });
    button.add_controller(drop);
    button
}

/// Confirm, then make a new space and open its editor.
pub fn new_space(shell: &Shell) {
    ask_create(shell);
}

/// Create without the confirm (tests / callers that already asked).
pub fn create_space_now(shell: &Shell) {
    let name = super::fresh_name(shell.browser().spaces());
    let id = shell.add_space(&name);
    crate::features::asx_container_activity::on_container_created(shell, &id);
    edit_space(shell, &id);
}

/// "Are you sure you want to create a new container?"
pub fn ask_create(shell: &Shell) {
    let dialog = adw::AlertDialog::new(
        Some("Are you sure you want to create a new container?"),
        None,
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("create", "Create");
    dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("create"));
    dialog.set_close_response("cancel");
    let weak = shell.downgrade();
    dialog.connect_response(None, move |_, r| {
        if r != "create" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        create_space_now(&s);
    });
    dialog.present(Some(shell.window()));
}

/// The editor: name, icon, color, own cookies.
pub fn edit_space(shell: &Shell, id: &str) {
    editor(shell, id);
}

/// [`edit_space`], returning the dialog (tests close it).
pub fn editor(shell: &Shell, id: &str) -> Option<adw::Dialog> {
    let space = shell.browser().space(id).cloned()?;
    let dialog = adw::Dialog::new();
    dialog.set_title("Edit Container");
    dialog.set_content_width(420);

    let header = adw::HeaderBar::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);

    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    let write_locked = crate::features::asx_container_lock::is_write_locked(shell, id);
    let name = adw::EntryRow::new();
    name.set_title("Name");
    name.set_text(&space.name);
    name.set_sensitive(!write_locked);
    group.add(&name);
    let icon = adw::EntryRow::new();
    icon.set_title("Emoji (optional)");
    if let Some(i) = space.icon.as_deref().filter(|i| !i.starts_with("sf:")) {
        icon.set_text(i);
    }
    icon.set_sensitive(!write_locked);
    group.add(&icon);

    let created_row = adw::ActionRow::new();
    created_row.set_title(&format_created_line(space.created_at));
    created_row.set_activatable(false);
    group.add(&created_row);
    if let Some(last) = space.last_active_at {
        let active_row = adw::ActionRow::new();
        active_row.set_title(&format!(
            "Last active: {}",
            format_activity_instant(last)
        ));
        active_row.set_activatable(false);
        group.add(&active_row);
    }
    page.add(&group);

    let colors = adw::PreferencesGroup::new();
    colors.set_title("Color");
    let accent = colour::accent_rgb(&space);
    let color_row = adw::ActionRow::new();
    color_row.set_title("Color");
    color_row.set_subtitle(&accent.hex());
    let color_dialog = gtk::ColorDialog::builder()
        .title("Container color")
        .with_alpha(false)
        .build();
    let color_btn = gtk::ColorDialogButton::new(Some(color_dialog));
    color_btn.set_valign(gtk::Align::Center);
    color_btn.set_sensitive(!write_locked);
    if write_locked {
        color_btn.set_tooltip_text(Some("Unlock password to change color"));
    } else {
        color_btn.set_tooltip_text(Some("Pick any color"));
    }
    color_row.add_suffix(&color_btn);
    color_row.set_activatable_widget(Some(&color_btn));
    {
        let weak = shell.downgrade();
        let sid = id.to_string();
        let row = color_row.clone();
        // Ignore the bootstrap set_rgba notify so opening Edit does not rewrite.
        let armed = std::rc::Rc::new(std::cell::Cell::new(false));
        let arm = armed.clone();
        color_btn.connect_rgba_notify(move |btn| {
            if !arm.get() {
                return;
            }
            let Some(s) = weak.upgrade() else { return };
            if crate::features::asx_container_lock::refuse_if_locked(&s, &sid, "change its color") {
                return;
            }
            let rgba = btn.rgba();
            let rgb = Rgb::new(rgba.red() as f64, rgba.green() as f64, rgba.blue() as f64);
            row.set_subtitle(&rgb.hex());
            s.set_space_rgb(&sid, rgb);
        });
        color_btn.set_rgba(&gtk::gdk::RGBA::new(
            accent.r as f32,
            accent.g as f32,
            accent.b as f32,
            1.0,
        ));
        armed.set(true);
    }
    colors.add(&color_row);
    page.add(&colors);

    let cookies = adw::PreferencesGroup::new();
    cookies.set_title("Sign-ins");
    let own = adw::SwitchRow::new();
    own.set_title("Own cookies and sign-ins");
    own.set_subtitle("Sites signed in here stay signed out in other containers.");
    own.set_active(space.profile.is_some());
    cookies.add(&own);
    page.add(&cookies);

    let lock_group = adw::PreferencesGroup::new();
    lock_group.set_title("Password lock");
    let lock_row = adw::ActionRow::new();
    lock_row.set_title(if space.has_password_lock() {
        "Unlock or remove password"
    } else {
        "Set password"
    });
    lock_row.set_subtitle(
        "Write guardrail: blocks new tabs, rename, move, and remove. Viewing tabs stays allowed.",
    );
    let lock_btn = gtk::Button::from_icon_name(crate::features::asx_container_lock::ICON_LOCKED);
    lock_btn.add_css_class("flat");
    lock_btn.set_valign(gtk::Align::Center);
    lock_btn.set_tooltip_text(Some(if space.has_password_lock() {
        "Password…"
    } else {
        "Set password…"
    }));
    let weak_lock = shell.downgrade();
    let sid_lock = id.to_string();
    let dlg_lock = dialog.downgrade();
    lock_btn.connect_clicked(move |_| {
        if let Some(d) = dlg_lock.upgrade() {
            d.close();
        }
        if let Some(s) = weak_lock.upgrade() {
            crate::features::asx_container_lock::open_password_dialog(&s, &sid_lock);
        }
    });
    lock_row.add_suffix(&lock_btn);
    lock_row.set_activatable_widget(Some(&lock_btn));
    lock_group.add(&lock_row);
    page.add(&lock_group);

    let notes_on = crate::features::asx_safety::feature_on(shell, keys::FEATURE_NOTES);
    let notes_view = gtk::TextView::new();
    notes_view.set_wrap_mode(gtk::WrapMode::WordChar);
    notes_view.set_left_margin(8);
    notes_view.set_right_margin(8);
    notes_view.set_top_margin(6);
    notes_view.set_bottom_margin(6);
    notes_view.set_editable(notes_on && !write_locked);
    notes_view.set_accepts_tab(false);
    if notes_on {
        notes_view
            .buffer()
            .set_text(&crate::features::asx_notes::container_note_text(id));
    } else {
        notes_view
            .buffer()
            .set_text("Notes is off in Settings → Features");
    }
    let notes_scroll = gtk::ScrolledWindow::new();
    notes_scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    notes_scroll.set_min_content_height(120);
    notes_scroll.set_child(Some(&notes_view));
    let notes_group = adw::PreferencesGroup::new();
    notes_group.set_title("Notes");
    notes_group.set_description(Some(
        "Whole-container note — saved when you close this dialog.",
    ));
    let notes_holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    notes_holder.set_margin_top(4);
    notes_holder.append(&notes_scroll);
    notes_group.add(&notes_holder);
    page.add(&notes_group);

    let privacy = adw::PreferencesGroup::new();
    privacy.set_title("Privacy");
    let incognito = adw::SwitchRow::new();
    incognito.set_title("Incognito Container");
    incognito.set_subtitle(
        "Every tab here is Private: isolated cookies, nothing saved to history or sessions. New and existing tabs are converted when you turn this on.",
    );
    let incognito_on = crate::features::asx_safety::feature_on(shell, keys::FEATURE_INCOGNITO);
    incognito.set_active(space.incognito && incognito_on);
    incognito.set_sensitive(incognito_on);
    if !incognito_on {
        incognito.set_subtitle("Incognito is off in Settings → Features");
    }
    privacy.add(&incognito);

    // Single selector: None = VPN off; a provider = VPN on with that backend.
    let prov = crate::features::asx_warp::provider(shell);
    let warp_on = crate::features::asx_safety::feature_on(shell, keys::FEATURE_WARP);
    let vpn = adw::ComboRow::new();
    vpn.set_title("VPN");
    vpn.set_subtitle(
        "None, or route this container (Ctrl+Alt+V). GuardWire SOCKS: Settings → Privacy / VPS.",
    );
    let mut vpn_labels: Vec<&str> = vec!["None"];
    vpn_labels.extend(
        crate::features::asx_warp::Provider::ALL
            .iter()
            .map(|p| p.label()),
    );
    let vpn_model = gtk::StringList::new(&vpn_labels);
    vpn.set_model(Some(&vpn_model));
    let vpn_idx = if space.vpn_enabled && warp_on {
        (1 + crate::features::asx_warp::Provider::ALL
            .iter()
            .position(|p| *p == prov)
            .unwrap_or(0)) as u32
    } else {
        0
    };
    vpn.set_selected(vpn_idx);
    vpn.set_sensitive(warp_on);
    if !warp_on {
        vpn.set_subtitle("VPN is off in Settings → Features");
    }
    privacy.add(&vpn);
    page.add(&privacy);

    if shell.browser().spaces().count() > 1 {
        let danger = adw::PreferencesGroup::new();
        let delete = gtk::Button::with_label("Remove Container…");
        delete.add_css_class("flat");
        delete.add_css_class("error");
        delete.set_halign(gtk::Align::Center);
        delete.set_sensitive(!write_locked);
        if write_locked {
            delete.set_tooltip_text(Some("Unlock password to remove this container"));
        }
        let weak = shell.downgrade();
        let sid = id.to_string();
        let dlg = dialog.downgrade();
        delete.connect_clicked(move |_| {
            if let Some(d) = dlg.upgrade() {
                d.close();
            }
            if let Some(s) = weak.upgrade() {
                ask_delete(&s, &sid);
            }
        });
        danger.add(&delete);
        page.add(&danger);
    }

    content.append(&page);
    view.set_content(Some(&content));
    dialog.set_child(Some(&view));

    // Return in the name or the emoji is done: close, which saves.
    for row in [&name, &icon] {
        let dlg = dialog.downgrade();
        row.connect_entry_activated(move |_| {
            if let Some(d) = dlg.upgrade() {
                d.close();
            }
        });
    }

    // Apply on the way out: name, icon, notes, profile, Incognito Container.
    let weak = shell.downgrade();
    let sid = id.to_string();
    let original_profile = space.profile.clone();
    let was_incognito = space.incognito;
    let was_vpn = space.vpn_enabled;
    let was_provider = prov;
    let was_name = space.name.clone();
    let was_icon = space.icon.clone();
    let notes_view_save = notes_view.clone();
    dialog.connect_closed(move |_| {
        let Some(s) = weak.upgrade() else { return };
        let locked = crate::features::asx_container_lock::is_write_locked(&s, &sid);
        let new_name = name.text().to_string();
        let icon_text = icon.text().to_string();
        let icon_wanted = Some(icon_text.as_str())
            .filter(|t| !t.trim().is_empty())
            .map(|t| t.to_string());
        if locked {
            let renamed = new_name.trim() != was_name.trim();
            let icon_changed = icon_wanted != was_icon;
            if renamed || icon_changed {
                crate::features::asx_container_lock::refuse_if_locked(&s, &sid, "rename it");
            }
        } else {
            s.rename_space(&sid, &new_name);
            s.set_space_icon(&sid, icon_wanted.as_deref());
        }
        if notes_on && !locked {
            let buf = notes_view_save.buffer();
            let text = buf
                .text(&buf.start_iter(), &buf.end_iter(), false)
                .to_string();
            if let Err(e) = crate::features::asx_notes::set_container_note_text(&sid, &text) {
                s.toast(&format!("Container note save failed: {e}"));
            }
        }
        let wanted = if own.is_active() {
            Some(original_profile.clone().unwrap_or_else(|| {
                let n = name.text().trim().to_string();
                if n.is_empty() { sid.clone() } else { n }
            }))
        } else {
            None
        };
        s.set_space_profile(&sid, wanted.as_deref());
        let want_incognito = incognito.is_sensitive() && incognito.is_active();
        if want_incognito != was_incognito {
            s.set_space_incognito(&sid, want_incognito);
            if want_incognito {
                s.toast("Incognito Container on — tabs here are Private");
            } else {
                s.toast("Incognito Container off — tabs are normal again");
            }
            // Private tabs drop out of crash recovery / session.
            crate::features::asx_safety::snapshot_now(&s);
        }
        if vpn.is_sensitive() {
            let sel = vpn.selected() as usize;
            if sel == 0 {
                if was_vpn {
                    crate::features::asx_warp::set_vpn(&s, &sid, false);
                }
            } else {
                let picked = crate::features::asx_warp::Provider::ALL
                    .get(sel.saturating_sub(1))
                    .copied()
                    .unwrap_or(was_provider);
                if picked != was_provider {
                    crate::features::asx_warp::set_provider(&s, picked);
                }
                if !was_vpn {
                    crate::features::asx_warp::set_vpn(&s, &sid, true);
                }
            }
        }
    });
    dialog.set_can_close(true);
    dialog.present(Some(shell.window()));
    // Desktop floating AdwDialog does not dismiss on dimming click (only bottom
    // sheet does). Wire the scrim so side/backdrop clicks close like Escape/X.
    wire_dialog_scrim_dismiss(&dialog);
    Some(dialog)
}

/// Close `dialog` when the libadwaita floating-sheet `dimming` scrim is clicked.
fn wire_dialog_scrim_dismiss(dialog: &adw::Dialog) {
    if attach_scrim_dismiss(dialog) {
        return;
    }
    // Host/sheet may attach one frame later; retry once.
    let d = dialog.clone();
    glib::idle_add_local_once(move || {
        let _ = attach_scrim_dismiss(&d);
    });
}

fn attach_scrim_dismiss(dialog: &adw::Dialog) -> bool {
    let Some(dimming) = find_dialog_dimming(dialog.upcast_ref()) else {
        return false;
    };
    let click = gtk::GestureClick::new();
    click.set_button(1);
    let dlg = dialog.downgrade();
    click.connect_released(move |gesture, _n, _x, _y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        if let Some(d) = dlg.upgrade() {
            let _ = d.close();
        }
    });
    dimming.add_controller(click);
    true
}

/// Walk parents of the presented dialog for the `dimming` CSS node sibling.
fn find_dialog_dimming(from: &gtk::Widget) -> Option<gtk::Widget> {
    let mut cur = from.clone();
    for _ in 0..10 {
        let Some(parent) = cur.parent() else {
            return None;
        };
        let mut child = parent.first_child();
        while let Some(c) = child {
            if c.css_name().as_str() == "dimming" {
                return Some(c);
            }
            child = c.next_sibling();
        }
        cur = parent;
    }
    None
}

/// `Created: December 1, 2026 4:05 PM (15 days ago)` — or unknown if unset.
fn format_created_line(created_at: Option<u64>) -> String {
    match created_at {
        Some(secs) => format!("Created: {}", format_activity_instant(secs)),
        None => "Created: unknown".into(),
    }
}

/// `December 1, 2026 4:05 PM (15 days ago)`.
fn format_activity_instant(unix_secs: u64) -> String {
    let Some(utc) = chrono::DateTime::from_timestamp(unix_secs as i64, 0) else {
        return "unknown".into();
    };
    let local = utc.with_timezone(&chrono::Local);
    let pretty = local.format("%B %-d, %Y %-I:%M %p").to_string();
    let ago = relative_ago(&local);
    format!("{pretty} ({ago})")
}

fn relative_ago(when: &chrono::DateTime<chrono::Local>) -> String {
    let now = chrono::Local::now();
    let dur = now.signed_duration_since(*when);
    let secs = dur.num_seconds().abs();
    if secs < 60 {
        return "just now".into();
    }
    let mins = dur.num_minutes().abs();
    if mins < 60 {
        return format!(
            "{mins} minute{} ago",
            if mins == 1 { "" } else { "s" }
        );
    }
    let hours = dur.num_hours().abs();
    if hours < 24 {
        return format!(
            "{hours} hour{} ago",
            if hours == 1 { "" } else { "s" }
        );
    }
    let days = dur.num_days().abs();
    if days < 45 {
        return format!("{days} day{} ago", if days == 1 { "" } else { "s" });
    }
    let months = (days as f64 / 30.44).round() as i64;
    if months < 18 {
        return format!(
            "{months} month{} ago",
            if months == 1 { "" } else { "s" }
        );
    }
    let years = (days as f64 / 365.25).round() as i64;
    format!(
        "{years} year{} ago",
        if years == 1 { "" } else { "s" }
    )
}

/// Confirm before removing a container. Tabs and that container's reopen
/// stack are discarded — cannot be undone.
pub fn ask_delete(shell: &Shell, id: &str) {
    if crate::features::asx_container_lock::refuse_if_locked(shell, id, "remove it") {
        return;
    }
    let name = {
        let b = shell.browser();
        let Some(sp) = b.space(id) else { return };
        if b.spaces().count() < 2 {
            return;
        }
        sp.name.clone()
    };
    let dialog = adw::AlertDialog::new(
        Some("Are you sure you want to remove this container? This action cannot be undone."),
        Some(&format!("“{name}” and its tabs will be removed.")),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("remove", "Remove");
    dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let weak = shell.downgrade();
    let id = id.to_string();
    dialog.connect_response(None, move |_, r| {
        if r != "remove" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        copper_shell_core::cloud::confirmed();
        crate::features::asx_sessions::delete_autosaved(&id);
        s.remove_space(&id, false);
    });
    dialog.present(Some(shell.window()));
}
