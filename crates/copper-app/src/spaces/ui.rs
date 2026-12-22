//! Space widgets: the header in the column, the chips at its foot, the menu,
//! the editor and the delete question (Mac: `Fork/SpacesUI.swift`).
//!
//! - Header: the space's mark and name; click for the space menu.
//! - Chips: every space at the column's foot, the current one on a soft
//!   square; click to switch, right-click for its menu, drag to reorder,
//!   drop a tab on one to move it there. `+` confirms then makes a new
//!   container; trash confirms then removes the current one.
//! - Editor (`adw::Dialog`): name, icon, colour, own cookies, Incognito Container.
//! - Delete: confirms; remove cannot be undone (tabs and reopen stack go).

use super::colour::{Rgb, SpaceColour, Tint};
use crate::shell::GtkShell;
use crate::shell::Shell;
use copper_core::TabId;
use copper_core::session::Space;
use copper_core::settings::keys;
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

/// The space menu for `space` (a `gio::MenuModel` over `win.*` actions).
pub fn menu(shell: &Shell, space: &str) -> gio::Menu {
    let b = shell.browser();
    let menu = gio::Menu::new();
    let many = b.spaces().count() > 1;
    if many {
        let switch = gio::Menu::new();
        for sp in b.spaces() {
            let label = if sp.id == b.current_space_id() {
                format!("{}  ✓", sp.name)
            } else {
                sp.name.clone()
            };
            switch.append(Some(&label), Some(&format!("win.space-switch::{}", sp.id)));
        }
        menu.append_section(None, &switch);
    }
    let edit = gio::Menu::new();
    edit.append(
        Some("Edit Container"),
        Some(&format!("win.space-edit::{space}")),
    );
    edit.append(Some("New Container"), Some("win.new-space"));
    menu.append_section(None, &edit);

    // Privacy / VPN provider pick (WARP · Proton · GuardWire) for this container.
    let privacy = gio::Menu::new();
    if let Some(sp) = b.space(space) {
        if crate::features::asx_safety::feature_on(shell, keys::FEATURE_WARP) {
            let current = crate::features::asx_warp::provider(shell);
            let vpn_sub = gio::Menu::new();
            let off_mark = if !sp.vpn_enabled { " ✓" } else { "" };
            vpn_sub.append(
                Some(&format!("Off{off_mark}")),
                Some(&format!("win.space-vpn-pick::{space}|off")),
            );
            for p in crate::features::asx_warp::Provider::ALL {
                let mark = if sp.vpn_enabled && current == p {
                    " ✓"
                } else {
                    ""
                };
                vpn_sub.append(
                    Some(&format!("{}{mark}", p.menu_label())),
                    Some(&format!("win.space-vpn-pick::{space}|{}", p.as_str())),
                );
            }
            let vpn_title = if sp.vpn_enabled {
                format!("VPN · {}", current.badge())
            } else {
                "VPN · Off".into()
            };
            privacy.append_submenu(Some(&vpn_title), &vpn_sub);
        }
        if crate::features::asx_safety::feature_on(shell, keys::FEATURE_INCOGNITO) {
            let label = if sp.incognito {
                "Incognito Container ✓"
            } else {
                "Incognito Container"
            };
            privacy.append(Some(label), Some(&format!("win.space-incognito::{space}")));
        }
    }
    if privacy.n_items() > 0 {
        menu.append_section(Some("Privacy"), &privacy);
    }

    if many {
        let order = gio::Menu::new();
        let at = b.spaces().position(|s| s.id == space).unwrap_or(0);
        if at > 0 {
            order.append(Some("Move Left"), Some(&format!("win.space-left::{space}")));
        }
        if at + 1 < b.spaces().count() {
            order.append(
                Some("Move Right"),
                Some(&format!("win.space-right::{space}")),
            );
        }
        order.append(
            Some("Remove Container"),
            Some(&format!("win.space-delete::{space}")),
        );
        menu.append_section(None, &order);
    }
    menu
}

/// A popover menu for `space`, anchored on `parent`.
pub fn popover(shell: &Shell, space: &str, parent: &impl IsA<gtk::Widget>) -> gtk::PopoverMenu {
    let pop = gtk::PopoverMenu::from_model(Some(&menu(shell, space)));
    pop.set_parent(parent);
    pop.set_has_arrow(false);
    pop.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    pop
}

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
    let chevron = gtk::Image::from_icon_name("pan-down-symbolic");
    chevron.add_css_class("faint");
    chevron.set_pixel_size(12);
    row.append(&chevron);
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
    if space.incognito {
        let eye = gtk::Image::from_icon_name("view-conceal-symbolic");
        eye.add_css_class("muted");
        eye.set_tooltip_text(Some("Incognito Container — tabs are Private"));
        eye.set_pixel_size(12);
        row.append(&eye);
    }

    let button = gtk::Button::new();
    button.add_css_class("space-head");
    if space.incognito {
        button.add_css_class("incognito-container");
    }
    button.set_child(Some(&row));
    let tip = match (space.incognito, count) {
        (true, 0) => "Incognito Container — no tabs".to_string(),
        (true, 1) => "Incognito Container — 1 Private tab".to_string(),
        (true, n) => format!("Incognito Container — {n} Private tabs"),
        (false, 0) => "No tabs".to_string(),
        (false, 1) => "1 tab".to_string(),
        (false, n) => format!("{n} tabs"),
    };
    button.set_tooltip_text(Some(&tip));
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "Container {}{}, menu",
        space.name,
        if space.incognito { ", Incognito" } else { "" }
    ))]);
    let weak = shell.downgrade();
    let id = space.id.clone();
    button.connect_clicked(move |b| {
        if let Some(s) = weak.upgrade() {
            popover(&s, &id, b).popup();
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
    // One space: nothing to switch between; only "+" and (disabled) trash.
    if spaces.len() > 1 {
        for sp in &spaces {
            strip.append(&chip(shell, sp, sp.id == current, dark, ink));
        }
    }
    // Aa immediately left of New Container + (front-face discoverability).
    strip.append(&crate::features::asx_a11y::a11y_button(shell));
    let add = gtk::Button::from_icon_name("list-add-symbolic");
    add.add_css_class("foot-button");
    add.add_css_class("asx-new-container");
    add.set_tooltip_text(Some("New Container"));
    add.update_property(&[gtk::accessible::Property::Label("New Container")]);
    add.set_action_name(Some("win.new-space"));
    // Drop a file on + : create a Container, then seal the file into it.
    let drop = gtk::DropTarget::new(
        gtk::gdk::FileList::static_type(),
        gtk::gdk::DragAction::COPY | gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::LINK,
    );
    let weak = shell.downgrade();
    drop.connect_drop(move |_, value, _, _| {
        let Ok(list) = value.get::<gtk::gdk::FileList>() else {
            return false;
        };
        let Some(s) = weak.upgrade() else {
            return false;
        };
        let files: Vec<_> = list.files().into_iter().filter_map(|f| f.path()).collect();
        if files.is_empty() {
            return false;
        }
        create_space_now(&s);
        let space_id = s.browser().current_space_id().to_string();
        for path in files {
            crate::features::fms::ingest_and_surface(&s, &space_id, &path);
        }
        true
    });
    add.add_controller(drop);
    strip.append(&add);
    let trash = gtk::Button::from_icon_name("user-trash-symbolic");
    trash.add_css_class("foot-button");
    trash.add_css_class("asx-remove-container");
    let can_remove = spaces.len() > 1;
    // Actionable buttons follow the action's enabled flag — `set_sensitive`
    // alone is overridden while `win.delete-space` stays enabled. Unbind the
    // action when this is the only container so the trash greys out.
    if can_remove {
        trash.set_action_name(Some("win.delete-space"));
    } else {
        trash.set_action_name(None::<&str>);
    }
    trash.set_sensitive(can_remove);
    trash.set_tooltip_text(Some(if can_remove {
        "Remove this Container"
    } else {
        "Cannot remove the only Container"
    }));
    trash.update_property(&[gtk::accessible::Property::Label(if can_remove {
        "Remove this Container"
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
    button.connect_clicked(move |b| {
        let Some(s) = weak.upgrade() else { return };
        if s.browser().current_space_id() == id {
            popover(&s, &id, b).popup();
        } else {
            s.switch_space(&id);
        }
    });
    let right = gtk::GestureClick::new();
    right.set_button(3);
    let weak = shell.downgrade();
    let id = sp.id.clone();
    right.connect_pressed(move |g, _, _, _| {
        let (Some(s), Some(w)) = (weak.upgrade(), g.widget()) else {
            return;
        };
        popover(&s, &id, &w).popup();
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
/// New Container = new Form: `container_id`, `ledger_root`, `ops_ceiling`
/// are assigned together, then the FMS ingest surface opens for that Container.
pub fn create_space_now(shell: &Shell) {
    let name = super::fresh_name(shell.browser().spaces());
    let id = shell.add_space(&name);
    edit_space(shell, &id);
    crate::features::fms::on_container_created(shell, &id);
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

/// The editor: name, icon, colour, own cookies.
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
    let name = adw::EntryRow::new();
    name.set_title("Name");
    name.set_text(&space.name);
    group.add(&name);
    let icon = adw::EntryRow::new();
    icon.set_title("Emoji (optional)");
    if let Some(i) = space.icon.as_deref().filter(|i| !i.starts_with("sf:")) {
        icon.set_text(i);
    }
    group.add(&icon);
    page.add(&group);

    let colours = adw::PreferencesGroup::new();
    colours.set_title("Colour");
    let swatches = gtk::FlowBox::new();
    swatches.set_selection_mode(gtk::SelectionMode::None);
    swatches.set_max_children_per_line(10);
    swatches.set_min_children_per_line(5);
    swatches.set_column_spacing(6);
    swatches.set_row_spacing(6);
    swatches.set_homogeneous(true);
    let chosen = SpaceColour::of(&space);
    let dark = shell.is_dark();
    let mut buttons = Vec::new();
    let mut swatch_css = String::new();
    for c in SpaceColour::ALL {
        let mut probe = Space::new("x");
        c.apply(&mut probe);
        let tint = Tint::of(&probe, dark).off_column();
        let b = gtk::Button::new();
        b.add_css_class("swatch");
        b.set_tooltip_text(Some(c.name()));
        b.update_property(&[gtk::accessible::Property::Label(c.name())]);
        swatch_css.push_str(&format!(
            ".swatch.c-{} {{ background-color: {}; }}\n",
            c.name().to_lowercase(),
            tint.swatch().hex()
        ));
        b.add_css_class(&format!("c-{}", c.name().to_lowercase()));
        if c == chosen {
            b.add_css_class("chosen");
        }
        swatches.insert(&b, -1);
        buttons.push((c, b));
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&swatch_css);
    let display = WidgetExt::display(shell.window());
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
    );
    let all: Vec<gtk::Button> = buttons.iter().map(|(_, b)| b.clone()).collect();
    for (c, b) in &buttons {
        let weak = shell.downgrade();
        let id = id.to_string();
        let all = all.clone();
        let c = *c;
        b.connect_clicked(move |me| {
            for x in &all {
                x.remove_css_class("chosen");
            }
            me.add_css_class("chosen");
            if let Some(s) = weak.upgrade() {
                s.set_space_colour(&id, c);
            }
        });
    }
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.set_margin_top(4);
    holder.append(&swatches);
    colours.add(&holder);
    page.add(&colours);

    let cookies = adw::PreferencesGroup::new();
    cookies.set_title("Sign-ins");
    let own = adw::SwitchRow::new();
    own.set_title("Own cookies and sign-ins");
    own.set_subtitle("Sites signed in here stay signed out in other containers.");
    own.set_active(space.profile.is_some());
    cookies.add(&own);
    page.add(&cookies);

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

    let vpn = adw::SwitchRow::new();
    vpn.set_title("VPN");
    let prov = crate::features::asx_warp::provider(shell);
    vpn.set_subtitle("Route this container through the provider below (Ctrl+Alt+V).");
    let warp_on = crate::features::asx_safety::feature_on(shell, keys::FEATURE_WARP);
    vpn.set_active(space.vpn_enabled && warp_on);
    vpn.set_sensitive(warp_on);
    if !warp_on {
        vpn.set_subtitle("VPN is off in Settings → Features");
    }
    privacy.add(&vpn);

    let vpn_provider = adw::ComboRow::new();
    vpn_provider.set_title("VPN provider");
    vpn_provider.set_subtitle(
        "Cloudflare WARP · Proton VPN · GuardWire (custom SOCKS — Settings → Privacy)",
    );
    let labels: Vec<&str> = crate::features::asx_warp::Provider::ALL
        .iter()
        .map(|p| p.label())
        .collect();
    let model = gtk::StringList::new(&labels);
    vpn_provider.set_model(Some(&model));
    let prov_idx = crate::features::asx_warp::Provider::ALL
        .iter()
        .position(|p| *p == prov)
        .unwrap_or(0) as u32;
    vpn_provider.set_selected(prov_idx);
    vpn_provider.set_sensitive(warp_on);
    privacy.add(&vpn_provider);
    page.add(&privacy);

    if shell.browser().spaces().count() > 1 {
        let danger = adw::PreferencesGroup::new();
        let delete = gtk::Button::with_label("Remove Container…");
        delete.add_css_class("flat");
        delete.add_css_class("error");
        delete.set_halign(gtk::Align::Center);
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

    // Apply on the way out: name, icon, profile, Incognito Container.
    let weak = shell.downgrade();
    let sid = id.to_string();
    let original_profile = space.profile.clone();
    let was_incognito = space.incognito;
    let was_vpn = space.vpn_enabled;
    let was_provider = prov;
    dialog.connect_closed(move |_| {
        gtk::style_context_remove_provider_for_display(&display, &provider);
        let Some(s) = weak.upgrade() else { return };
        s.rename_space(&sid, &name.text());
        let icon_text = icon.text().to_string();
        s.set_space_icon(
            &sid,
            Some(&icon_text)
                .filter(|t| !t.trim().is_empty())
                .map(|t| t.as_str()),
        );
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
            crate::features::asx_safety::refresh_incognito_foot(&s);
            // Private tabs drop out of crash recovery / session.
            crate::features::asx_safety::snapshot_now(&s);
        }
        let picked = crate::features::asx_warp::Provider::ALL
            .get(vpn_provider.selected() as usize)
            .copied()
            .unwrap_or(was_provider);
        if picked != was_provider {
            crate::features::asx_warp::set_provider(&s, picked);
        }
        let want_vpn = vpn.is_sensitive() && vpn.is_active();
        if want_vpn != was_vpn {
            crate::features::asx_warp::set_vpn(&s, &sid, want_vpn);
        }
    });
    dialog.present(Some(shell.window()));
    Some(dialog)
}

/// Confirm before removing a container. Tabs and that container's reopen
/// stack are discarded — cannot be undone.
pub fn ask_delete(shell: &Shell, id: &str) {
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
