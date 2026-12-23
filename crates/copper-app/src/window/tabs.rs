//! What every drawn tab shares, in the column or the row: its mark, its
//! menu, clicking, the keyboard, and dragging.

use crate::shell::GtkShell;
use crate::shell::{Shell, TabView};
use crate::features::auto_optimize;
use crate::features::power_state;
use copper_core::TabId;
use copper_core::settings::Glyph;
use copper_core::settings::keys;
use copper_engine::{PageView, World};
use gio::prelude::*;
use gtk4 as gtk;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;
use webkit6::prelude::*;

/// Pin toggle icon. Adwaita has `view-pin-symbolic` only (no outline/filled
/// pair); pinned state is styled via CSS class `asx-pin-on`.
pub fn pin_icon_name(_pinned: bool) -> &'static str {
    "view-pin-symbolic"
}

thread_local! {
    static STRIP_PIN: RefCell<Vec<glib::WeakRef<gtk::Button>>> =
        const { RefCell::new(Vec::new()) };
    static THROTTLE: RefCell<HashMap<String, glib::SourceId>> = RefCell::new(HashMap::new());
    static HIBERNATE: RefCell<HashMap<String, glib::SourceId>> = RefCell::new(HashMap::new());
    static LAST_ACTIVE: RefCell<Option<TabId>> = const { RefCell::new(None) };
}

/// Top-strip / workspace-strip Pin for the **active** tab (Copper pin →
/// favourites up top). Left of Star. Right-click Pin/Unpin stays secondary.
pub fn active_pin_button(shell: &Shell) -> gtk::Button {
    let btn = gtk::Button::from_icon_name(pin_icon_name(false));
    btn.add_css_class("foot-button");
    btn.add_css_class("flat");
    btn.add_css_class("pin-btn");
    btn.set_valign(gtk::Align::Center);
    btn.set_action_name(Some("win.pin-tab"));
    btn.update_property(&[gtk::accessible::Property::Label("Pin")]);
    STRIP_PIN.with(|b| {
        b.borrow_mut().retain(|w| w.upgrade().is_some());
        b.borrow_mut().push(btn.downgrade());
    });
    refresh_active_pin(shell);
    btn
}

/// Sync strip Pin icon / tooltip with the active tab (pinned → Unpin).
pub fn refresh_active_pin(shell: &Shell) {
    let state = shell.active_id().and_then(|id| {
        shell.browser().tab(&id).map(|t| (t.is_pinned(), t.private))
    });
    let (pinned, private, has) = match state {
        Some((pinned, private)) => (pinned, private, true),
        None => (false, false, false),
    };
    let tip = if pinned { "Unpin" } else { "Pin" };
    STRIP_PIN.with(|b| {
        b.borrow_mut().retain(|w| w.upgrade().is_some());
        for w in b.borrow().iter() {
            let Some(btn) = w.upgrade() else { continue };
            btn.set_icon_name(pin_icon_name(pinned));
            btn.set_tooltip_text(Some(tip));
            btn.update_property(&[gtk::accessible::Property::Label(tip)]);
            let pin_ok = has && !private;
            let show_disabled = crate::features::asx_safety::feature_on(
                shell,
                copper_core::settings::keys::FEATURE_SHOW_INACTIVE_CHROME,
            );
            crate::window::apply_actionable(&btn, pin_ok, show_disabled);
            if pinned {
                btn.add_css_class("asx-pin-on");
            } else {
                btn.remove_css_class("asx-pin-on");
            }
        }
    });
}

/// Unpin control on a favourites square / top-pin (tab already pinned).
pub fn pin_toggle_button(id: &TabId, pinned: bool) -> gtk::Button {
    let btn = gtk::Button::from_icon_name(pin_icon_name(pinned));
    btn.add_css_class("flat");
    btn.add_css_class("pin-btn");
    if pinned {
        btn.add_css_class("asx-pin-on");
    }
    btn.set_valign(gtk::Align::Center);
    btn.set_focusable(false);
    let (tip, label) = if pinned {
        ("Unpin", "Unpin")
    } else {
        ("Pin", "Pin")
    };
    btn.set_tooltip_text(Some(tip));
    btn.update_property(&[gtk::accessible::Property::Label(label)]);
    btn.set_action_name(Some(&format!("win.tab-pin::{id}")));
    btn
}

/// Symbolic icon for the group-parent **Ungroup All** menu item.
pub fn ungroup_menu_icon_name() -> &'static str {
    "list-remove-all-symbolic"
}

/// Symbolic icon for the in-tab group-parent badge (not the collapse chevron).
pub fn group_parent_mark_icon_name() -> &'static str {
    "view-list-symbolic"
}

/// CSS class on the group-parent badge widget.
pub fn group_parent_mark_css_class() -> &'static str {
    "group-parent-mark"
}

/// CSS classes applied to a tab root when it is the group leader.
pub fn group_leader_root_classes() -> &'static [&'static str] {
    &["asx-group", "group-leader"]
}

/// Build the shipped **Ungroup All** menu item with its symbolic icon.
pub fn ungroup_all_menu_item(gid: &str) -> gio::MenuItem {
    let item = gio::MenuItem::new(
        Some("Ungroup All"),
        Some(&format!("win.tab-ungroup-all::{gid}")),
    );
    item.set_icon(&gio::ThemedIcon::new(ungroup_menu_icon_name()));
    item
}

/// Build **Establish Group Tab** menu item with icon.
pub fn establish_group_menu_item(id: &TabId) -> gio::MenuItem {
    let item = gio::MenuItem::new(
        Some("Establish Group"),
        Some(&format!("win.tab-establish-group::{id}")),
    );
    item.set_icon(&gio::ThemedIcon::new("view-list-symbolic"));
    item
}

/// Build **Remove from Group** menu item with icon.
pub fn remove_from_group_menu_item(id: &TabId) -> gio::MenuItem {
    let item = gio::MenuItem::new(
        Some("Remove from Group"),
        Some(&format!("win.tab-take-out::{id}")),
    );
    item.set_icon(&gio::ThemedIcon::new("remove-symbolic"));
    item
}

/// Build **Expand/Collapse Group** menu item with icon.
pub fn toggle_group_menu_item(gid: &str, collapsed: bool) -> gio::MenuItem {
    let label = if collapsed {
        "Expand Group"
    } else {
        "Collapse Group"
    };
    let icon = if collapsed {
        "pan-end-symbolic"
    } else {
        "pan-down-symbolic"
    };
    let item = gio::MenuItem::new(
        Some(label),
        Some(&format!("win.tab-toggle-group::{gid}")),
    );
    item.set_icon(&gio::ThemedIcon::new(icon));
    item
}

/// In-tab badge that marks a tab as the group parent (beyond the chevron).
pub fn group_parent_mark_widget() -> gtk::Image {
    let mark = gtk::Image::from_icon_name(group_parent_mark_icon_name());
    mark.add_css_class(group_parent_mark_css_class());
    mark.set_pixel_size(14);
    mark.set_tooltip_text(Some("Group parent"));
    mark.update_property(&[gtk::accessible::Property::Label("Group parent")]);
    mark
}

/// Classes a tab root should carry for group role.
pub fn group_role_classes(is_leader: bool, in_group: bool) -> Vec<&'static str> {
    if is_leader {
        group_leader_root_classes().to_vec()
    } else if in_group {
        vec!["group-child", "in-group"]
    } else {
        Vec::new()
    }
}

/// Site icons beside titles (Linux default) or letters (Settings › Tabs).
pub fn shows_icons(shell: &Shell) -> bool {
    let s = shell.settings();
    s.get(keys::GLYPH).is_none() || s.glyph() == Glyph::Icons
}

/// A tab's mark: its icon, or its letter on a chip.
pub fn mark(shell: &Shell, t: &TabView, size: i32) -> gtk::Widget {
    if shows_icons(shell)
        && let Some(tex) = &t.favicon
    {
        let p = icon_image(tex, size);
        if t.sleeping {
            p.set_opacity(0.7);
        }
        return p.upcast();
    }
    if t.private && t.url.is_empty() {
        let i = gtk::Image::from_icon_name("view-conceal-symbolic");
        i.set_pixel_size(size.min(16));
        return i.upcast();
    }
    if t.incognito {
        // Slashed-eye / don't-record glyph (distinct from private conceal).
        let i = gtk::Image::from_icon_name("action-unavailable-symbolic");
        i.set_pixel_size(size.min(16));
        i.set_tooltip_text(Some("Incognito — not recorded"));
        return i.upcast();
    }
    let letter = if t.pin.is_some() {
        t.letter.clone()
    } else {
        t.host.clone()
    };
    let source = if letter.is_empty() {
        t.label.clone()
    } else {
        letter
    };
    super::letter_chip(&source, size).upcast()
}

/// A site icon at exactly `size` pixels.
pub fn icon_image(tex: &gtk::gdk::Texture, size: i32) -> gtk::Image {
    let i = gtk::Image::from_paintable(Some(tex));
    i.set_pixel_size(size);
    i.set_halign(gtk::Align::Center);
    i.set_valign(gtk::Align::Center);
    i.add_css_class("favicon");
    i
}

/// The menu for one tab.
pub fn menu(shell: &Shell, id: &TabId) -> gio::Menu {
    let b = shell.browser();
    let Some(t) = b.tab(id) else {
        return gio::Menu::new();
    };
    let menu = gio::Menu::new();
    let page = gio::Menu::new();
    page.append(Some("Reload"), Some(&format!("win.tab-reload::{id}")));
    page.append(Some("Duplicate"), Some(&format!("win.tab-duplicate::{id}")));
    page.append(
        Some("Copy Address"),
        Some(&format!("win.tab-copy-address::{id}")),
    );
    page.append(Some("Edit Title"), Some(&format!("win.tab-rename::{id}")));
    // Inspect Tab / View Tab Source pinned at the absolute bottom (below Close).
    menu.append_section(None, &page);

    let place = gio::Menu::new();
    if !t.private {
        place.append(
            Some(if t.is_pinned() { "Unpin" } else { "Pin" }),
            Some(&format!("win.tab-pin::{id}")),
        );
    }
    if !t.is_pinned() && !t.private {
        // Explicit, like the cross: Unsave puts it at the top of Today.
        place.append(
            Some(if t.saved { "Unsave" } else { "Save" }),
            Some(&format!("win.tab-keep::{id}")),
        );
        let others: Vec<_> = b.spaces().filter(|s| s.id != t.space).collect();
        if !others.is_empty() {
            let to = gio::Menu::new();
            for s in others {
                to.append(
                    Some(&s.name),
                    Some(&format!("win.tab-to-space::{id}|{}", s.id)),
                );
            }
            place.append_submenu(Some("Move to Container"), &to);
        }
        let peers = super::tab_rendezvous::list_peers();
        if !peers.is_empty()
            && super::tab_transfer::movable_url(&t.url)
        {
            let windows = gio::Menu::new();
            for (bus, title) in peers {
                windows.append(
                    Some(&super::tab_rendezvous::menu_label(&title)),
                    Some(&format!("win.tab-to-window::{id}|{bus}")),
                );
            }
            place.append_submenu(Some("Move to window"), &windows);
        }
    }
    // One Group entry → Nav modal (establish / children / disband / make parent).
    // Collapse chevron stays for leaders; detailed ops live in the Group icon modal.
    let groups = copper_shell_core::agents::groups::all(shell);
    let is_leader = t.group.as_deref().is_some_and(|gid| {
        b.row(&t.space)
            .iter()
            .find(|x| x.group.as_deref().is_some_and(|g| g.eq_ignore_ascii_case(gid)))
            .is_some_and(|first| first.id == *id)
    });
    if crate::features::asx_safety::feature_on(shell, keys::FEATURE_TAB_GROUPS)
        && !t.is_pinned()
        && !t.private
    {
        let item = gio::MenuItem::new(Some("Group…"), Some("win.group-modal-active"));
        item.set_icon(&gio::ThemedIcon::new("folder-new-symbolic"));
        place.append_item(&item);
    }
    if let Some(gid) = t.group.as_deref() {
        if is_leader {
            let collapsed = groups
                .iter()
                .find(|g| g.id.eq_ignore_ascii_case(gid))
                .is_some_and(|g| g.collapsed);
            place.append_item(&toggle_group_menu_item(gid, collapsed));
        }
    }
    menu.append_section(None, &place);

    if crate::features::asx_safety::incognito_menu_enabled(shell) {
        let container_locked = shell.browser().space_incognito_of(&t.id);
        if container_locked || !t.private {
            let quiet = gio::Menu::new();
            let label = if container_locked {
                "Incognito Container ✓ (Private)"
            } else if t.incognito {
                "Incognito ✓"
            } else {
                "Incognito"
            };
            // Action refuses when container-locked / private.
            quiet.append(Some(label), Some(&format!("win.tab-incognito::{id}")));
            menu.append_section(None, &quiet);
        }
    }

    // Container save/open live on the workspace icon strip — not per-tab.
    // Tabs live inside a container; named saves are whole-container snapshots.
    let tools = gio::Menu::new();
    if crate::features::asx_safety::feature_on(shell, keys::FEATURE_DARK_READER) {
        let dark_label =
            crate::features::asx_dark_reader::menu_label_for_tab(shell, &t.id);
        tools.append(
            Some(dark_label),
            Some(&format!("win.tab-dark::{id}")),
        );
    }
    if crate::features::asx_screenshot::screenshot_enabled(shell) {
        tools.append(
            Some("Screenshot"),
            Some(&format!("win.tab-screenshot::{id}")),
        );
    }
    if crate::features::asx_safety::feature_on(shell, keys::FEATURE_EXPORT_AS) {
        let export = gio::Menu::new();
        export.append(Some("HTML"), Some("win.export-html"));
        export.append(Some("MHTML"), Some("win.export-mhtml"));
        export.append(Some("PDF"), Some("win.export-pdf"));
        export.append(Some("MD"), Some("win.export-md"));
        export.append(Some("TXT"), Some("win.export-txt"));
        tools.append_submenu(Some("Download Tab"), &export);
    }
    if crate::features::asx_safety::feature_on(shell, keys::FEATURE_NOTES) {
        tools.append(Some("Tab Note"), Some(&format!("win.tab-note::{id}")));
    }
    if crate::features::asx_safety::feature_on(shell, keys::FEATURE_STAR_SYSTEM) {
        let star_label = crate::features::asx_star_system::tab_menu_label(shell, &t.id);
        tools.append(
            Some(star_label),
            Some(&format!("win.tab-toggle-star::{id}")),
        );
        tools.append(
            Some("Read Starred Article"),
            Some(&format!("win.tab-star-read::{id}")),
        );
    }
    crate::features::asx_summarize::append_tab_menu(shell, &tools, &id.0);
    if crate::features::asx_safety::feature_on(shell, keys::FEATURE_PER_SITE_DATA) {
        tools.append(
            Some("Reset activity for this site"),
            Some(&format!("win.tab-reset-activity::{id}")),
        );
    }
    if tools.n_items() > 0 {
        menu.append_section(None, &tools);
    }

    let close = gio::Menu::new();
    close.append(
        Some("Close Other Tabs"),
        Some(&format!("win.tab-close-others::{id}")),
    );
    close.append(Some("Close Tab"), Some(&format!("win.tab-close::{id}")));
    menu.append_section(None, &close);

    // Bottom pair: Inspect Tab, then View Tab Source (matches page menu order).
    let inspect = gio::Menu::new();
    inspect.append(Some("Inspect Tab"), Some(&format!("win.tab-inspect::{id}")));
    if crate::features::asx_safety::feature_on(shell, keys::FEATURE_VIEW_SOURCE) {
        inspect.append(
            Some("View Tab Source"),
            Some(&format!("win.tab-view-source::{id}")),
        );
    }
    menu.append_section(None, &inspect);
    menu
}

/// Pop the tab's menu up on `widget` at (`x`, `y`).
pub fn popup_menu(shell: &Shell, id: &TabId, widget: &gtk::Widget, at: Option<(f64, f64)>) {
    let menu = menu(shell, id);
    if menu.n_items() == 0 {
        return; // Don't show empty menu
    }
    
    let pop = gtk::PopoverMenu::from_model(Some(&menu));
    pop.set_parent(widget);
    pop.set_has_arrow(false);
    pop.set_halign(gtk::Align::Start);
    
    if let Some((x, y)) = at {
        pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    }
    
    let pop_clone = pop.clone();
    pop.connect_closed(move |_| {
        let p = pop_clone.clone();
        glib::idle_add_local_once(move || {
            if p.parent().is_some() {
                p.unparent();
            }
        });
    });
    
    pop.popup();
}

/// Click to select, middle-click to close, right-click for the menu,
/// Return / Space / Delete / Menu from the keyboard.
pub fn wire_activation(shell: &Shell, widget: &gtk::Widget, id: &TabId) {
    let click = gtk::GestureClick::new();
    click.set_button(0); // Any button
    
    let weak = shell.downgrade();
    let tab = id.clone();
    click.connect_released(move |g, n, x, y| {
        let Some(s) = weak.upgrade() else { return };
        let button = g.current_button();
        
        // Only process single clicks
        if n != 1 {
            return;
        }
        
        match button {
            1 => {
                s.select(&tab);
                on_tab_focus_changed(&s, &tab);
                if let Some(p) = s.active_page() {
                    crate::palette::p_focus(&p);
                }
            }
            2 => {
                // Middle click: close tab
                s.close(&tab);
            }
            3 => {
                // Right click: show context menu
                if let Some(w) = g.widget() {
                    popup_menu(&s, &tab, &w, Some((x, y)));
                }
            }
            _ => {}
        }
    });
    widget.add_controller(click);

    let keys = gtk::EventControllerKey::new();
    let weak = shell.downgrade();
    let tab = id.clone();
    let w = widget.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        let Some(s) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        use gtk::gdk::Key;
        match key {
            Key::Return | Key::KP_Enter | Key::space => {
                s.select(&tab);
                on_tab_focus_changed(&s, &tab);
                glib::Propagation::Stop
            }
            Key::z if state.contains(gtk::gdk::ModifierType::CONTROL_MASK) => {
                crate::features::tab_rename::undo_title(&s, &tab);
                glib::Propagation::Stop
            }
            Key::Delete | Key::BackSpace => {
                s.close(&tab);
                glib::Propagation::Stop
            }
            Key::Menu => {
                if let Some(w) = w.upgrade() {
                    popup_menu(&s, &tab, &w, None);
                }
                glib::Propagation::Stop
            }
            Key::F10 if state.contains(gtk::gdk::ModifierType::SHIFT_MASK) => {
                if let Some(w) = w.upgrade() {
                    popup_menu(&s, &tab, &w, None);
                }
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    widget.add_controller(keys);
}

/// Where along an axis a drop lands: the far half means "after".
pub fn after_half(pos: f64, extent: i32) -> bool {
    pos > extent as f64 / 2.0
}

/// Hit test for tab pills / rows. When `allow_into` (group label), the
/// middle half snaps into the group — same idea as BrowserOS drop-on-title.
pub fn tab_drop_hit(
    pos: f64,
    extent: i32,
    allow_into: bool,
) -> copper_shell_core::agents::groups::TabDropHit {
    use copper_shell_core::agents::groups::TabDropHit;
    if extent <= 0 {
        return TabDropHit::After;
    }
    if !allow_into {
        return if after_half(pos, extent) {
            TabDropHit::After
        } else {
            TabDropHit::Before
        };
    }
    let t = pos / f64::from(extent);
    if t < 0.25 {
        TabDropHit::Before
    } else if t > 0.75 {
        TabDropHit::After
    } else {
        TabDropHit::IntoLabel
    }
}

/// Make `widget` a drag source for tab `id`. The column hears when a drag
/// starts and ends (to open the Saved slot while Saved is empty).
/// Payload is `asx-tab-v1:` JSON when the URL is movable (cross-window);
/// otherwise the bare TabId (same-window only).
pub fn wire_drag_source(shell: &Shell, widget: &gtk::Widget, id: &TabId) {
    let drag = gtk::DragSource::new();
    drag.set_actions(gtk::gdk::DragAction::MOVE);
    let tab = id.clone();
    let weak = shell.downgrade();
    let payload = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let payload_prep = payload.clone();
    drag.connect_prepare(move |_, _, _| {
        let Some(s) = weak.upgrade() else {
            return Some(gtk::gdk::ContentProvider::for_value(&tab.0.to_value()));
        };
        let (url, title) = s
            .browser()
            .tab(&tab)
            .map(|t| (t.url.clone(), t.title.clone()))
            .unwrap_or_default();
        let text = super::tab_transfer::encode(
            &tab,
            &url,
            &title,
            std::process::id(),
        )
        .unwrap_or_else(|| tab.0.clone());
        *payload_prep.borrow_mut() = text.clone();
        Some(gtk::gdk::ContentProvider::for_value(&text.to_value()))
    });
    let w = widget.downgrade();
    let weak = shell.downgrade();
    let tab = id.clone();
    drag.connect_drag_begin(move |src, _| {
        if let Some(w) = w.upgrade() {
            let icon = gtk::WidgetPaintable::new(Some(&w));
            src.set_icon(Some(&icon), 12, 12);
        }
        if let Some(s) = weak.upgrade() {
            s.ui().column.drag_began(&tab);
        }
    });
    let weak = shell.downgrade();
    let tab = id.clone();
    let payload_end = payload;
    drag.connect_drag_end(move |_, _, delete| {
        if let Some(s) = weak.upgrade() {
            s.ui().column.drag_ended();
            // Foreign window accepted MOVE — close locally. Same-window
            // reorder must not close: payload pid matches this process.
            if delete {
                let foreign = super::tab_transfer::decode(&payload_end.borrow())
                    .is_some_and(|t| t.pid != std::process::id());
                if foreign && s.browser().tab(&tab).is_some() {
                    s.close_force(&tab);
                }
            }
        }
    });
    widget.add_controller(drag);
}

/// Make `widget` a drag source for tab `id`, and a drop target that
/// reorders onto it (`vertical`: before/after by y, else by x) — the
/// favourites and the row of tabs on top. (The column's rows drop through
/// the column's own target, which shows where they will land.)
pub fn wire_drag(shell: &Shell, widget: &gtk::Widget, id: &TabId, vertical: bool) {
    wire_drag_ex(shell, widget, id, vertical, None);
}

/// `into_group`: this widget is a group label (leader / chip). The middle
/// of the drop snaps the tab into that group.
pub fn wire_drag_ex(
    shell: &Shell,
    widget: &gtk::Widget,
    id: &TabId,
    vertical: bool,
    into_group: Option<&str>,
) {
    wire_drag_source(shell, widget, id);
    wire_drop_target(shell, widget, id, vertical, into_group);
}

fn clear_drop_classes(w: &gtk::Widget) {
    w.remove_css_class("drop-before");
    w.remove_css_class("drop-after");
    w.remove_css_class("drop-into");
}

/// Drop target only (column leader rows already have a drag source).
pub fn wire_drop_target(
    shell: &Shell,
    widget: &gtk::Widget,
    id: &TabId,
    vertical: bool,
    into_group: Option<&str>,
) {
    use copper_shell_core::agents::groups::TabDropHit;
    let drop = gtk::DropTarget::new(glib::types::Type::STRING, gtk::gdk::DragAction::MOVE);
    let w = widget.downgrade();
    let allow_into = into_group.is_some();
    drop.connect_motion(move |_, x, y| {
        if let Some(w) = w.upgrade() {
            let pos = if vertical { y } else { x };
            let extent = if vertical { w.height() } else { w.width() };
            let hit = tab_drop_hit(pos, extent, allow_into);
            clear_drop_classes(&w);
            match hit {
                TabDropHit::Before => w.add_css_class("drop-before"),
                TabDropHit::After => w.add_css_class("drop-after"),
                TabDropHit::IntoLabel => w.add_css_class("drop-into"),
            }
        }
        gtk::gdk::DragAction::MOVE
    });
    let w = widget.downgrade();
    drop.connect_leave(move |_| {
        if let Some(w) = w.upgrade() {
            clear_drop_classes(&w);
        }
    });
    let weak = shell.downgrade();
    let target = id.clone();
    let w = widget.downgrade();
    let allow_into = into_group.is_some();
    drop.connect_drop(move |_, value, x, y| {
        let (Some(s), Ok(payload)) = (weak.upgrade(), value.get::<String>()) else {
            return false;
        };
        let Some(w) = w.upgrade() else { return false };
        clear_drop_classes(&w);
        let pos = if vertical { y } else { x };
        let extent = if vertical { w.height() } else { w.width() };
        let hit = tab_drop_hit(pos, extent, allow_into);
        let local = |id: &TabId| s.browser().tab(id).is_some();
        match super::tab_transfer::resolve_drop(&payload, local) {
            super::tab_transfer::DropKind::Ignore => false,
            super::tab_transfer::DropKind::Import { url, title } => {
                let target = target.clone();
                glib::idle_add_local_once(move || {
                    s.open(
                        &url,
                        crate::shell::OpenTab {
                            title,
                            foreground: true,
                            after: Some(target),
                            ..Default::default()
                        },
                    );
                });
                true
            }
            super::tab_transfer::DropKind::Reorder(dragged) => {
                let target = target.clone();
                glib::idle_add_local_once(move || s.drop_tab_at(&dragged, &target, hit));
                true
            }
        }
    });
    widget.add_controller(drop);
}

/// A widget as a focusable, named button for assistive technology.
fn cancel_idle_timers(tab_id: &str) {
    THROTTLE.with(|m| {
        if let Some(src) = m.borrow_mut().remove(tab_id) {
            src.remove();
        }
    });
    HIBERNATE.with(|m| {
        if let Some(src) = m.borrow_mut().remove(tab_id) {
            src.remove();
        }
    });
}

fn skip_power(shell: &Shell, id: &TabId) -> bool {
    let pinned = shell.browser().tab(id).is_some_and(|t| t.is_pinned());
    let slot = shell.slot(id);
    let audio = slot.as_ref().is_some_and(|s| s.audio.get());
    let loading = slot.as_ref().is_some_and(|s| s.loading.get());
    power_state::should_skip_hibernate(pinned, audio, loading)
}

fn start_idle_timers(shell: &Shell, id: &TabId) {
    if skip_power(shell, id) {
        return;
    }
    let (throttle_ms, hibernate_ms) = auto_optimize::auto_thresholds_ms();
    let _ = power_state::start_throttle_timer(&id.0, throttle_ms);
    let _ = power_state::start_hibernate_timer(&id.0, hibernate_ms);
    cancel_idle_timers(&id.0);

    let weak = shell.downgrade();
    let tid = id.clone();
    let src = glib::timeout_add_local_once(Duration::from_millis(throttle_ms), move || {
        THROTTLE.with(|m| {
            m.borrow_mut().remove(&tid.0);
        });
        if let Some(s) = weak.upgrade() {
            throttle_background(&s, &tid);
        }
    });
    THROTTLE.with(|m| {
        m.borrow_mut().insert(id.0.clone(), src);
    });

    let weak = shell.downgrade();
    let tid = id.clone();
    let src = glib::timeout_add_local_once(Duration::from_millis(hibernate_ms), move || {
        HIBERNATE.with(|m| {
            m.borrow_mut().remove(&tid.0);
        });
        if let Some(s) = weak.upgrade() {
            hibernate_background(&s, &tid);
        }
    });
    HIBERNATE.with(|m| {
        m.borrow_mut().insert(id.0.clone(), src);
    });
}

pub fn on_tab_focus_changed(shell: &Shell, new_id: &TabId) {
    cancel_idle_timers(&new_id.0);
    let prev = LAST_ACTIVE.with(|l| l.replace(Some(new_id.clone())));
    if let Some(old) = prev {
        if old != *new_id {
            start_idle_timers(shell, &old);
        }
    }
}

/// Watch active-tab changes from every select path (keyboard, palette, etc.).
pub fn watch_focus(shell: &Shell) {
    let weak = shell.downgrade();
    glib::timeout_add_local(Duration::from_millis(400), move || {
        let Some(s) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if let Some(id) = s.active_id() {
            let last = LAST_ACTIVE.with(|l| l.borrow().clone());
            if last.as_ref() != Some(&id) {
                on_tab_focus_changed(&s, &id);
            }
        }
        glib::ControlFlow::Continue
    });
}

fn throttle_background(shell: &Shell, id: &TabId) {
    if skip_power(shell, id) {
        return;
    }
    if shell.active_id().as_ref() == Some(id) {
        return;
    }
    let Some(page) = shell.page(id) else { return };
    let widget = page.widget();
    if let Ok(view) = widget.downcast::<webkit6::WebView>() {
        view.set_background_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 1.0));
    }
    copper_mcp::ops_ledger::record_power_state(
        "Active",
        "Throttled",
        Some(id.0.as_str()),
        None,
    );
    glib::spawn_future_local(async move {
        let _ = page.eval(power_state::throttle_js(), &World::Page).await;
    });
}

/// Hibernate a background tab: capture URI/title/scroll, drop the WebView.
///
/// Reap path: store session → `set_sleeping(true)` → shell flush →
/// `TabChanged` → `drop_page` (stops media + `terminate_web_process`).
/// Skips when the page still has unsaved typed form fields.
pub fn hibernate_background(shell: &Shell, id: &TabId) {
    if skip_power(shell, id) {
        return;
    }
    if shell.active_id().as_ref() == Some(id) {
        return;
    }
    let (url, title) = match shell.browser().tab(id) {
        Some(t) => (t.url.clone(), t.title.clone()),
        None => return,
    };
    let Some(page) = shell.page(id) else {
        shell.with_browser(|b| {
            let _ = b.set_sleeping(id, true);
        });
        copper_mcp::ops_ledger::record_power_state(
            "Throttled",
            "Hibernated",
            Some(id.0.as_str()),
            Some(serde_json::json!({ "url": url, "already_asleep": true })),
        );
        return;
    };
    let weak = shell.downgrade();
    let tid = id.clone();
    glib::spawn_future_local(async move {
        // Hold tabs with typed-but-unsubmitted form fields (parity with shell put_to_sleep).
        let unsaved = page
            .eval(
                "(function(){try{var els=document.querySelectorAll('input,textarea');for(var i=0;i<els.length;i++){var e=els[i];if(e&&e.value&&e.defaultValue!==undefined&&e.value!==e.defaultValue)return true;}return false;}catch(e){return false;}})()",
                &World::Page,
            )
            .await
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if unsaved {
            tracing::debug!(tab = %tid.0, "hibernate skipped: unsaved form fields");
            return;
        }
        let scroll_y = match page.eval("window.scrollY||0", &World::Page).await {
            Ok(v) => v
                .as_f64()
                .or_else(|| v.as_i64().map(|n| n as f64))
                .unwrap_or(0.0) as i32,
            Err(_) => 0,
        };
        let Ok(session) = power_state::hibernate_tab(&url, &title, scroll_y) else {
            return;
        };
        power_state::store_session(&tid.0, session);
        let Some(s) = weak.upgrade() else { return };
        if s.active_id().as_ref() == Some(&tid) || skip_power(&s, &tid) {
            return;
        }
        // with_browser → flush → TabChanged(sleeping) → drop_page (WebView reap).
        s.with_browser(|b| {
            let _ = b.set_sleeping(&tid, true);
        });
        copper_mcp::ops_ledger::record_power_state(
            "Throttled",
            "Hibernated",
            Some(tid.0.as_str()),
            Some(serde_json::json!({
                "url": url,
                "scroll_y": scroll_y,
                "reaped": true
            })),
        );
    });
}

/// After a hibernated tab is selected and finishes loading, restore scroll.
pub fn restore_scroll_if_waking(shell: &Shell, id: &TabId) {
    let Some(session) = power_state::take_session(&id.0) else {
        return;
    };
    copper_mcp::ops_ledger::record_power_state(
        "Hibernated",
        "Active",
        Some(id.0.as_str()),
        Some(serde_json::json!({
            "url": session.url,
            "scroll_y": session.scroll_position.1
        })),
    );
    let y = session.scroll_position.1;
    let Some(page) = shell.page(id) else { return };
    glib::spawn_future_local(async move {
        let js = format!("window.scrollTo(0, {y})");
        let _ = page.eval(&js, &World::Page).await;
    });
}

pub fn focusable_button(orientation: gtk::Orientation, spacing: i32) -> gtk::Box {
    let b: gtk::Box = glib::Object::builder()
        .property("orientation", orientation)
        .property("spacing", spacing)
        .property("accessible-role", gtk::AccessibleRole::Button)
        .build();
    b.set_focusable(true);
    b.set_cursor_from_name(Some("default"));
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves() {
        assert!(!super::after_half(10.0, 34));
        assert!(super::after_half(20.0, 34));
    }

    #[test]
    fn tab_drop_hit_label_uses_middle_for_into() {
        use copper_shell_core::agents::groups::TabDropHit;
        assert_eq!(tab_drop_hit(10.0, 100, false), TabDropHit::Before);
        assert_eq!(tab_drop_hit(80.0, 100, false), TabDropHit::After);
        assert_eq!(tab_drop_hit(50.0, 100, true), TabDropHit::IntoLabel);
        assert_eq!(tab_drop_hit(10.0, 100, true), TabDropHit::Before);
        assert_eq!(tab_drop_hit(90.0, 100, true), TabDropHit::After);
    }

    #[test]
    fn ungroup_menu_item_sets_symbolic_icon() {
        let item = ungroup_all_menu_item("GROUP-ID");
        let action = item
            .attribute_value("action", None)
            .and_then(|v| v.get::<String>())
            .expect("action");
        assert_eq!(action, "win.tab-ungroup-all");
        let target = item
            .attribute_value("target", None)
            .and_then(|v| v.get::<String>())
            .expect("target");
        assert_eq!(target, "GROUP-ID");
        let icon = item.attribute_value("icon", None).expect("icon attribute");
        let themed = gio::Icon::deserialize(&icon).expect("deserialize icon");
        let name = themed
            .downcast_ref::<gio::ThemedIcon>()
            .map(|t| t.names())
            .and_then(|n| n.into_iter().next())
            .expect("themed name");
        assert_eq!(name.as_str(), ungroup_menu_icon_name());
        assert_eq!(ungroup_menu_icon_name(), "list-remove-all-symbolic");
    }

    #[test]
    fn group_role_classes_leader_only_gets_parent_chrome() {
        let leader = group_role_classes(true, true);
        assert!(leader.contains(&"group-leader"));
        assert!(leader.contains(&"asx-group"));
        assert!(!leader.contains(&"group-child"));

        let child = group_role_classes(false, true);
        assert!(child.contains(&"group-child") || child.contains(&"in-group"));
        assert!(!child.contains(&"group-leader"));

        let plain = group_role_classes(false, false);
        assert!(plain.is_empty());
    }

    #[test]
    fn group_parent_mark_is_not_the_collapse_chevron() {
        assert_ne!(group_parent_mark_icon_name(), "pan-down-symbolic");
        assert_ne!(group_parent_mark_icon_name(), "pan-end-symbolic");
        assert_eq!(group_parent_mark_css_class(), "group-parent-mark");
        assert_eq!(group_parent_mark_icon_name(), "view-list-symbolic");
    }
}
