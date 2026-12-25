//! Tabs down the left: one surface washed in the space's colour, laid out
//! the Mac's way (`Side.swift`) — back / forward / reload, the favourites as
//! a grid of soft squares, the space's name, the rows you keep, a hairline,
//! "New Tab", then whatever was opened today; the spaces at the foot.
//!
//! Nothing here has a border. The live row is a paper pill a shade stronger
//! than the column; everything else is spacing.
//!
//! Saved and Today are drawn as folders and rows (`folders::plan`, Mac:
//! `Fork/GroupsUI.swift`): a folder's line, then its tabs stepped in under
//! it; a shut folder hides them. A dragged row lands where
//! [`sidedrop::target`] reads it off those lines, in or out of a folder.

use super::{Nav, tabs};
use crate::palette::Mode;
use crate::shell::GtkShell;
use crate::shell::{Shell, TabView};
use crate::spaces::colour::{Rgb, Tint};
use copper_core::TabId;
use copper_core::groups::TabGroup;
use copper_core::settings::keys;
use copper_shell_core::agents::groups;
use copper_shell_core::folders::{self, FolderRow};
use copper_shell_core::sidedrop::{self, Kind, Line, Target};
use gtk4 as gtk;
use gtk4::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Default column width (points, like the Mac's `sidebar.width`).
pub const WIDTH: f64 = 256.0;
/// Minimum expanded width (below this → drag auto-collapse).
pub const WIDTH_MIN: f64 = 80.0;
pub const WIDTH_MAX: f64 = 400.0;
/// Narrow strip when collapsed — paned position owns this width (Path B).
pub const COLLAPSED_WIDTH: i32 = 48;
/// Drag handle left of this → snap to collapsed icon strip.
pub const COLLAPSE_THRESHOLD: i32 = 60;
/// From collapsed, drag past this → auto-expand to saved width.
pub const EXPAND_THRESHOLD: i32 = 250;

pub fn sidebar_width_px(shell: &Shell) -> i32 {
    if !shell.settings().remembers_geometry() {
        return WIDTH as i32;
    }
    shell
        .settings()
        .get(keys::SIDEBAR_WIDTH)
        .and_then(|v| v.as_f64())
        .unwrap_or(WIDTH)
        .clamp(WIDTH_MIN, WIDTH_MAX) as i32
}

/// How far a folder's rows step in (Windows: `FOLDER_STEP`).
/// Child indent under a group head (Style Guide 8px rhythm → 16px).
const FOLDER_STEP: i32 = 16;
/// Group children must clear the leader's prepended parent-mark + chevron
/// (~14 + ~18) or they sit *left* of the leader title and never look nested.
const GROUP_CHILD_INSET: i32 = 40;
/// The room between two lines (the blocks' spacing).
const GAP: f32 = 2.0;

struct Row {
    root: gtk::Box,
    mark: gtk::Box,
    title: gtk::Label,
    badge: gtk::Image,
    pin: bool,
}

pub struct Column {
    /// Left-mode root: head + tabs + foot stacked vertically.
    /// Custom shell: measure override hardcodes 48px when collapsed.
    pub widget: super::sidebar_shell::SidebarShell,
    /// Nav / window-controls chrome (reparented into the left rail for Right).
    pub head_chrome: gtk::Widget,
    /// Scrollable tab list (reparented to the inner paned end for Right).
    pub tabs_pane: gtk::Widget,
    /// Foot: scorpion, timer, VPN, name, Incognito, chips, tools (stays left for Right).
    pub foot_chrome: gtk::Widget,
    nav: Nav,
    scroller: gtk::ScrolledWindow,
    /// Header, Saved, the seam, New Tab, Today: one drop target.
    body: gtk::Box,
    pins: gtk::FlowBox,
    head: gtk::Box,
    saved: gtk::Box,
    /// The hairline between Saved and Today, with "↓ Clear" over its end.
    seam: gtk::Overlay,
    clear: gtk::Button,
    /// While a tab is dragged and Saved is empty: where to drop it to save.
    slot: gtk::Revealer,
    new_tab: gtk::Box,
    today: gtk::Box,
    /// The drop marker: a line where the dragged tab will land.
    marker: gtk::Box,
    /// Foot: reopen last closed tab (`win.reopen-tab` / Ctrl+Shift+T).
    reopen: gtk::Button,
    chips: gtk::Box,
    /// Tiny VPN / VPS provider badge when routing is on (click → asx://settings/vps).
    vpn_badge: gtk::Button,
    /// Column top bar (window controls + nav + collapse).
    top_bar: gtk::Box,
    /// CSD window controls (hidden when collapsed).
    window_controls: gtk::WindowControls,
    window_controls_sep: gtk::Separator,
    /// Collapse / expand (side layouts only; hidden for Tabs on Top).
    collapse_btn: gtk::Button,
    /// Pushes collapse to the far right when expanded; hidden when collapsed.
    collapse_spacer: gtk::Box,
    /// Foot chrome box (orientation flips when collapsed).
    foot: gtk::Box,
    rows: RefCell<HashMap<TabId, Row>>,
    /// Saved's then Today's lines as drawn, in order: in Saved, the widget,
    /// and the line a drag reads (its place filled in when it asks).
    lines: RefCell<Vec<(bool, gtk::Widget, Line)>>,
    /// Each folder mark's colour (`.folder-mark.f-<n>`), rewritten with
    /// the rows.
    folder_css: gtk::CssProvider,
    /// The tab being dragged, from the moment its row is picked up.
    dragging: RefCell<Option<TabId>>,
    collapsed: Cell<bool>,
    /// Right tabs: expand chevron points left (`pan-start`), not right.
    expand_mirror: Cell<bool>,
    /// Side layouts may collapse; expand chevron stays visible while collapsed.
    collapse_allowed: Cell<bool>,
}

impl Column {
    pub fn new(shell: &Shell) -> Rc<Column> {
        let widget = super::sidebar_shell::SidebarShell::new();
        // Rows expand inside the column; the column itself never takes
        // the page's room. Measure override owns collapsed width (48).
        widget.set_size_request(-1, -1);
        widget.update_property(&[gtk::accessible::Property::Label("Tabs")]);

        // The top: window buttons (when the desktop puts them on the left),
        // back, forward, reload. Collapse hugs the far right.
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        top.add_css_class("column-top");
        let window_controls = gtk::WindowControls::new(gtk::PackType::Start);
        top.append(&window_controls);
        let window_controls_sep = gtk::Separator::new(gtk::Orientation::Vertical);
        window_controls_sep.set_margin_start(4);
        window_controls_sep.set_margin_end(2);
        window_controls_sep.set_valign(gtk::Align::Center);
        top.append(&window_controls_sep);
        // Empty Start controls still reserve space → left indent on Home. Hide when empty.
        {
            let show = !window_controls.is_empty();
            window_controls.set_visible(show);
            window_controls_sep.set_visible(show);
            let sep = window_controls_sep.clone();
            window_controls.connect_notify_local(Some("empty"), move |wc, _| {
                let show = !wc.is_empty();
                wc.set_visible(show);
                sep.set_visible(show);
            });
        }
        let nav = Nav::new(shell);
        nav.widget.set_valign(gtk::Align::Center);
        nav.widget.set_margin_start(0);
        nav.widget.set_halign(gtk::Align::Start);
        nav.widget.set_hexpand(true);
        top.append(&nav.widget);
        top.set_hexpand(true);
        // Collapse lives on the foot (right of Dashboard) when expanded.
        // Spacer kept for layout helpers; hidden in expanded chrome.
        let collapse_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        collapse_spacer.set_hexpand(false);
        collapse_spacer.set_visible(false);
        collapse_spacer.add_css_class("column-collapse-spacer");
        top.append(&collapse_spacer);
        let collapse = gtk::Button::from_icon_name("sidebar-show-symbolic");
        collapse.add_css_class("flat");
        collapse.add_css_class("column-collapse");
        collapse.add_css_class("foot-button");
        collapse.set_valign(gtk::Align::Center);
        collapse.set_halign(gtk::Align::End);
        collapse.set_tooltip_text(Some("Collapse sidebar (Ctrl+Shift+B)"));
        collapse.update_property(&[gtk::accessible::Property::Label("Collapse sidebar")]);
        collapse.set_action_name(Some("win.toggle-sidebar-collapse"));
        // Not appended to top — foot owns it when expanded; top when collapsed strip.
        let handle = gtk::WindowHandle::new();
        handle.set_child(Some(&top));
        let head_chrome: gtk::Widget = handle.clone().upcast();
        widget.append(&handle);

        // Wrap the tab list / foot chrome so empty gaps drag the window
        // (buttons and rows still claim their own clicks).
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.add_css_class("column-body");

        let pins = gtk::FlowBox::new();
        pins.add_css_class("pins");
        pins.set_selection_mode(gtk::SelectionMode::None);
        pins.set_homogeneous(true);
        pins.set_max_children_per_line(5);
        pins.set_min_children_per_line(1);
        pins.set_column_spacing(6);
        pins.set_row_spacing(6);
        pins.set_halign(gtk::Align::Fill);
        pins.set_visible(false);
        let weak = shell.downgrade();
        let drop = gtk::DropTarget::new(glib::types::Type::STRING, gtk::gdk::DragAction::MOVE);
        drop.connect_drop(move |_, value, _, _| {
            let (Some(s), Ok(payload)) = (weak.upgrade(), value.get::<String>()) else {
                return false;
            };
            let local = |id: &TabId| s.browser().tab(id).is_some();
            match super::tab_transfer::resolve_drop(&payload, local) {
                super::tab_transfer::DropKind::Ignore => false,
                super::tab_transfer::DropKind::Import { url, title } => {
                    glib::idle_add_local_once(move || {
                        let id = super::tab_transfer::import_into(&s, &url, &title);
                        s.drop_on_pins(&id);
                    });
                    true
                }
                super::tab_transfer::DropKind::Reorder(id) => {
                    glib::idle_add_local_once(move || s.drop_on_pins(&id));
                    true
                }
            }
        });
        pins.add_controller(drop);
        body.append(&pins);

        let head = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.append(&head);
        let saved = gtk::Box::new(gtk::Orientation::Vertical, 2);
        body.append(&saved);
        let rule = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        rule.add_css_class("hairline");
        // Mac `ClearTabsDivider`: at rest the plain hairline, same height;
        // hovering it shows a small round button over its end, so nothing
        // moves. Ctrl+Shift+K does the same from the keyboard.
        let clear = gtk::Button::new();
        let arrow = gtk::Image::from_icon_name("go-down-symbolic");
        arrow.set_pixel_size(8);
        clear.set_child(Some(&arrow));
        clear.add_css_class("clear-seam");
        clear.set_action_name(Some("win.clear-tabs"));
        clear.set_halign(gtk::Align::End);
        clear.set_valign(gtk::Align::Center);
        clear.set_margin_end(6);
        clear.set_focusable(false);
        clear.set_opacity(0.0);
        clear.set_can_target(false);
        let seam = gtk::Overlay::new();
        seam.set_child(Some(&rule));
        seam.add_overlay(&clear);
        let hover = gtk::EventControllerMotion::new();
        let c = clear.clone();
        hover.connect_enter(move |_, _, _| {
            c.set_opacity(1.0);
            c.set_can_target(true);
        });
        let c = clear.clone();
        hover.connect_leave(move |_| {
            c.set_opacity(0.0);
            c.set_can_target(false);
        });
        seam.add_controller(hover);
        body.append(&seam);
        // Saved is empty and a tab is being dragged: the seam opens into a
        // slot that says what dropping there does.
        let slot = gtk::Revealer::new();
        slot.set_transition_type(gtk::RevealerTransitionType::SlideDown);
        slot.set_transition_duration(120);
        slot.set_can_target(false);
        let slot_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        slot_box.add_css_class("save-slot");
        let slot_mark = gtk::Image::from_icon_name("folder-download-symbolic");
        slot_mark.set_pixel_size(14);
        slot_box.append(&slot_mark);
        let slot_label = gtk::Label::new(Some("Drop here to save"));
        slot_label.add_css_class("title");
        slot_label.set_xalign(0.0);
        slot_box.append(&slot_label);
        slot_box.update_property(&[gtk::accessible::Property::Label("Drop here to save")]);
        slot.set_child(Some(&slot_box));
        body.append(&slot);
        let new_tab = new_tab_row(shell);
        body.append(&new_tab);
        // Group icon lives on Nav only (not a second strip under New Tab).
        let today = gtk::Box::new(gtk::Orientation::Vertical, 2);
        today.set_margin_top(2);
        body.append(&today);

        // The body and the drop marker over it, scrolled together.
        let marker = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        marker.add_css_class("drop-marker");
        marker.set_valign(gtk::Align::Start);
        marker.set_halign(gtk::Align::Fill);
        marker.set_can_target(false);
        marker.set_visible(false);
        let stack = gtk::Overlay::new();
        stack.set_child(Some(&body));
        stack.add_overlay(&marker);
        stack.set_clip_overlay(&marker, true);

        let scroller = gtk::ScrolledWindow::new();
        scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroller.set_vexpand(true);
        scroller.set_child(Some(&stack));
        // Empty gaps between tab rows drag the window; rows still claim clicks.
        let body_handle = gtk::WindowHandle::new();
        body_handle.set_child(Some(&scroller));
        body_handle.set_vexpand(true);
        body_handle.set_hexpand(false);
        let tabs_pane: gtk::Widget = body_handle.clone().upcast();
        widget.append(&body_handle);

        // Foot: scorpion | VPN | chips | door | reopen | quick_links |
        // dashboard | restart | collapse. Search sits on the container header.
        // Save Page lives on Nav. Password / Incognito / Container Note →
        // Edit Container (not foot). Print / </> stay on the header Aa strip.
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        foot.add_css_class("column-foot");

        let active_ind = crate::features::asx_connectivity::active_mark(shell);
        let name = shell.browser().current_space().name.clone();
        crate::features::asx_connectivity::set_container_name(&name);
        foot.append(&active_ind);
        let vpn_badge = gtk::Button::new();
        vpn_badge.add_css_class("vpn-provider-badge");
        vpn_badge.add_css_class("foot-button");
        vpn_badge.add_css_class("flat");
        vpn_badge.add_css_class("dim-label");
        vpn_badge.set_valign(gtk::Align::Center);
        vpn_badge.set_visible(false);
        vpn_badge.set_tooltip_text(Some("VPS / VPN — asx://settings/vps"));
        let weak_vpn = shell.downgrade();
        vpn_badge.connect_clicked(move |_| {
            if let Some(s) = weak_vpn.upgrade() {
                crate::features::asx_chrome::show_asx_in_active(&s, "asx://settings/vps");
            }
        });
        foot.append(&vpn_badge);
        // Password lock + Incognito + Container Note → Edit Container only.
        let chips = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        chips.set_hexpand(true);
        chips.set_valign(gtk::Align::Center);
        foot.append(&chips);
        foot.append(&crate::features::door(shell));
        let reopen = gtk::Button::from_icon_name("edit-undo-symbolic");
        reopen.add_css_class("foot-button");
        reopen.add_css_class("flat");
        reopen.set_valign(gtk::Align::Center);
        reopen.set_tooltip_text(Some("Reopen"));
        reopen.set_action_name(Some("win.reopen-tab"));
        let space = shell.browser().current_space_id().to_string();
        let can_reopen = shell.browser().has_closed_in_space(&space);
        let show_disabled = crate::features::asx_safety::feature_on(
            shell,
            copper_core::settings::keys::FEATURE_SHOW_INACTIVE_CHROME,
        );
        crate::window::apply_actionable(&reopen, can_reopen, show_disabled);
        foot.append(&reopen);
        // Hamburger retired — Restart + Quick Links + Dashboard + Collapse.
        // Unique icons: Restart ≠ Reload (view-refresh); Dashboard ≠ Home (go-home).
        let restart = gtk::Button::from_icon_name("system-reboot-symbolic");
        restart.add_css_class("foot-button");
        restart.add_css_class("flat");
        restart.set_valign(gtk::Align::Center);
        restart.set_tooltip_text(Some("Restart ASX Satellite (keeps session)"));
        restart.update_property(&[gtk::accessible::Property::Label("Restart")]);
        restart.set_action_name(Some("win.restart"));
        // Quick Links — left of Dashboard (Construct directory of asx:// routes).
        // insert-link ≠ Dashboard grid, ≠ Star/favorite.
        let quick_links = gtk::Button::from_icon_name("insert-link-symbolic");
        quick_links.add_css_class("foot-button");
        quick_links.add_css_class("flat");
        quick_links.set_valign(gtk::Align::Center);
        quick_links.set_tooltip_text(Some("Quick Links — asx://quick-links"));
        quick_links.update_property(&[gtk::accessible::Property::Label("Quick Links")]);
        let weak_ql = shell.downgrade();
        quick_links.connect_clicked(move |_| {
            if let Some(s) = weak_ql.upgrade() {
                crate::features::asx_chrome::show_asx_in_active(&s, "asx://quick-links");
            }
        });
        let dashboard = gtk::Button::from_icon_name("view-grid-symbolic");
        dashboard.add_css_class("foot-button");
        dashboard.add_css_class("flat");
        dashboard.set_valign(gtk::Align::Center);
        dashboard.set_tooltip_text(Some("Dashboard — asx://dashboard"));
        dashboard.update_property(&[gtk::accessible::Property::Label("Dashboard")]);
        dashboard.set_action_name(Some("win.dashboard"));
        foot.append(&quick_links);
        foot.append(&dashboard);
        // Restart immediately left of Collapse sidebar.
        foot.append(&restart);
        foot.append(&collapse);
        let foot_handle = gtk::WindowHandle::new();
        foot_handle.set_child(Some(&foot));
        let foot_chrome: gtk::Widget = foot_handle.clone().upcast();
        widget.append(&foot_handle);

        let folder_css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &WidgetExt::display(&widget),
            &folder_css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
        );

        let me = Rc::new(Column {
            widget,
            head_chrome,
            tabs_pane,
            foot_chrome,
            nav,
            scroller,
            body,
            pins,
            head,
            saved,
            seam,
            clear,
            slot,
            new_tab,
            today,
            marker,
            reopen,
            chips,
            vpn_badge,
            top_bar: top,
            window_controls,
            window_controls_sep,
            collapse_btn: collapse,
            collapse_spacer,
            foot,
            rows: RefCell::default(),
            lines: RefCell::default(),
            folder_css,
            dragging: RefCell::default(),
            collapsed: Cell::new(false),
            expand_mirror: Cell::new(false),
            collapse_allowed: Cell::new(true),
        });
        me.apply_collapsed(false, me.widget.upcast_ref());
        me.wire_drop(shell);
        me
    }

    pub fn set_expand_mirror(&self, mirror: bool) {
        self.expand_mirror.set(mirror);
        if self.collapsed.get() {
            self.collapse_btn.set_icon_name(expand_chevron_icon(mirror));
        }
    }

    pub fn set_tab_strip_direction(&self, dir: gtk::TextDirection) {
        self.body.set_direction(dir);
        self.saved.set_direction(dir);
        self.today.set_direction(dir);
        self.pins.set_direction(dir);
    }

    pub fn is_collapsed(&self) -> bool {
        self.collapsed.get()
    }

    pub fn collapse_control_width(&self) -> i32 {
        self.collapse_btn.width()
    }

    /// Expanded Left/Right sidebar: classic horizontal nav/foot (pre-0.8.115 look).
    pub fn apply_expanded_chrome(&self) {
        self.top_bar.set_orientation(gtk::Orientation::Horizontal);
        self.nav.widget.set_orientation(gtk::Orientation::Horizontal);
        self.nav.tab_tools.set_orientation(gtk::Orientation::Horizontal);
        self.foot.set_orientation(gtk::Orientation::Horizontal);
        self.chips.set_orientation(gtk::Orientation::Horizontal);
        self.new_tab.set_orientation(gtk::Orientation::Horizontal);
        self.pins.set_max_children_per_line(5);
        self.pins.set_min_children_per_line(1);
        self.sync_space_chips_orientation(false);
        // Only show CSD controls when they actually have buttons (else left indent).
        let show_wc = !self.window_controls.is_empty();
        self.window_controls.set_visible(show_wc);
        self.window_controls_sep.set_visible(show_wc);
        self.collapse_spacer.set_visible(false);
        self.collapse_spacer.set_hexpand(false);
        self.nav.widget.set_margin_start(0);
        self.nav.widget.set_halign(gtk::Align::Start);
        self.nav.widget.set_hexpand(true);
        self.nav.tab_tools.set_halign(gtk::Align::Fill);
        self.top_bar.set_halign(gtk::Align::Fill);
        self.foot.set_halign(gtk::Align::Fill);
        self.chips.set_hexpand(true);
        // Collapse on foot, right of Dashboard (reparent off the top strip).
        if let Some(parent) = self.collapse_btn.parent() {
            if parent != self.foot {
                if let Some(boxp) = parent.downcast_ref::<gtk::Box>() {
                    boxp.remove(&self.collapse_btn);
                }
                self.foot.append(&self.collapse_btn);
            }
        } else {
            self.foot.append(&self.collapse_btn);
        }
        self.collapse_btn.set_halign(gtk::Align::End);
        self.collapse_btn
            .set_visible(self.collapse_allowed.get() || self.collapsed.get());
    }

    /// Collapsed icon strip: vertical stack inside the paned start child.
    pub fn apply_side_stack_chrome(&self) {
        self.top_bar.set_orientation(gtk::Orientation::Vertical);
        self.top_bar.set_halign(gtk::Align::Fill);
        self.nav.widget.set_orientation(gtk::Orientation::Vertical);
        self.nav.tab_tools.set_orientation(gtk::Orientation::Vertical);
        self.foot.set_orientation(gtk::Orientation::Vertical);
        self.chips.set_orientation(gtk::Orientation::Vertical);
        self.new_tab.set_orientation(gtk::Orientation::Vertical);
        self.pins.set_max_children_per_line(1);
        self.pins.set_min_children_per_line(1);
        self.sync_space_chips_orientation(true);
        self.window_controls.set_visible(false);
        self.window_controls_sep.set_visible(false);
        self.collapse_spacer.set_visible(false);
        self.collapse_spacer.set_hexpand(false);
        self.nav.widget.set_margin_start(0);
        // BrowserOS compact rail: one centered icon column in the 48px strip.
        self.nav.widget.set_halign(gtk::Align::Center);
        self.nav.widget.set_hexpand(false);
        self.foot.set_halign(gtk::Align::Center);
        self.chips.set_hexpand(false);
        self.nav.tab_tools.set_halign(gtk::Align::Center);
        // Expand control at top of the collapsed icon strip.
        if let Some(parent) = self.collapse_btn.parent() {
            if parent != self.top_bar {
                if let Some(boxp) = parent.downcast_ref::<gtk::Box>() {
                    boxp.remove(&self.collapse_btn);
                }
                self.top_bar.prepend(&self.collapse_btn);
            } else {
                self.top_bar
                    .reorder_child_after(&self.collapse_btn, Option::<&gtk::Widget>::None);
            }
        } else {
            self.top_bar.prepend(&self.collapse_btn);
        }
        self.collapse_btn.set_halign(gtk::Align::Center);
        self.collapse_btn.set_visible(self.collapse_allowed.get() || self.collapsed.get());
    }

    /// CSS class + chrome layout. Width = paned position (caller).
    /// `css_host` wears [`sidebar-collapsed`] (Left: column; Right: tabs host).
    pub fn apply_collapsed(&self, collapsed: bool, css_host: &gtk::Widget) {
        self.collapsed.set(collapsed);
        // Measure override first so the next allocate sees min=48.
        self.widget.set_collapsed(collapsed);
        self.widget.remove_css_class("sidebar-collapsed");
        if collapsed {
            css_host.add_css_class("sidebar-collapsed");
            self.apply_side_stack_chrome();
            self.collapse_btn
                .set_icon_name(expand_chevron_icon(self.expand_mirror.get()));
            self.collapse_btn
                .set_tooltip_text(Some("Expand sidebar (Ctrl+Shift+C)"));
            self.collapse_btn
                .update_property(&[gtk::accessible::Property::Label("Expand sidebar")]);
            self.collapse_btn.set_visible(true);
        } else {
            css_host.remove_css_class("sidebar-collapsed");
            self.apply_expanded_chrome();
            self.collapse_btn.set_icon_name("sidebar-show-symbolic");
            self.collapse_btn
                .set_tooltip_text(Some("Collapse sidebar (Ctrl+Shift+C)"));
            self.collapse_btn
                .update_property(&[gtk::accessible::Property::Label("Collapse sidebar")]);
            self.collapse_btn
                .set_visible(self.collapse_allowed.get());
        }
        self.collapse_btn
            .update_state(&[gtk::accessible::State::Expanded(Some(!collapsed))]);
        css_host.update_state(&[gtk::accessible::State::Expanded(Some(!collapsed))]);
        self.head_chrome.set_visible(true);
        self.tabs_pane.set_visible(true);
        self.foot_chrome.set_visible(true);
        self.sync_collapsed_chrome();
        self.widget.queue_resize();
    }

    /// Collapse control is for Tabs Left / Tabs Right only — not top/bottom bar.
    pub fn set_collapse_allowed(&self, allowed: bool) {
        self.collapse_allowed.set(allowed);
        self.collapse_btn
            .set_visible(allowed || self.collapsed.get());
    }

    /// Tab-chip class + kill label size requests (opacity alone still measures text).
    fn sync_collapsed_chrome(&self) {
        let compact = self.collapsed.get();
        for row in self.rows.borrow().values() {
            if compact {
                row.root.add_css_class("tab-chip");
                row.title.set_visible(false);
                row.title.set_max_width_chars(0);
                row.title.set_width_chars(0);
            } else {
                row.root.remove_css_class("tab-chip");
                if !row.pin {
                    row.title.set_visible(true);
                    row.title.set_max_width_chars(8);
                    row.title.set_width_chars(1);
                }
            }
            let tip = row.root.tooltip_text().unwrap_or_default();
            if !tip.is_empty() {
                row.root
                    .update_property(&[gtk::accessible::Property::Label(tip.as_str())]);
            }
        }
        let mut stack = vec![self.body.upcast_ref::<gtk::Widget>().clone()];
        while let Some(w) = stack.pop() {
            if w.has_css_class("folder-head") {
                if compact {
                    w.add_css_class("tab-chip");
                } else {
                    w.remove_css_class("tab-chip");
                }
            }
            // Labels/close still size-request when only opacity:0 — hide for measure.
            if w.has_css_class("title")
                || w.has_css_class("tab-label")
                || w.has_css_class("close")
                || w.has_css_class("count")
                || w.has_css_class("name")
                || w.has_css_class("foot-uptime")
                || w.has_css_class("container-uptime")
            {
                w.set_visible(!compact);
            }
            let mut child = w.first_child();
            while let Some(c) = child {
                stack.push(c.clone());
                child = c.next_sibling();
            }
        }
        // New Tab / New Container spelled-out labels.
        let mut child = self.new_tab.first_child();
        while let Some(w) = child {
            let mut inner = w.first_child();
            while let Some(c) = inner {
                if c.has_css_class("title") {
                    c.set_visible(!compact);
                }
                inner = c.next_sibling();
            }
            child = w.next_sibling();
        }
    }

    /// Inner `space-chips` strip is rebuilt as Horizontal — flip it when collapsed.
    fn sync_space_chips_orientation(&self, vertical: bool) {
        let orient = if vertical {
            gtk::Orientation::Vertical
        } else {
            gtk::Orientation::Horizontal
        };
        self.chips.set_orientation(orient);
        let mut child = self.chips.first_child();
        while let Some(w) = child {
            if let Ok(b) = w.clone().downcast::<gtk::Box>() {
                if b.has_css_class("space-chips") {
                    b.set_orientation(orient);
                }
            }
            child = w.next_sibling();
        }
    }

    /// One drop target for the whole body: the header, Saved, the seam,
    /// New Tab and Today. The marker shows where the tab will land, stepped
    /// in as a folder's rows are, and the drop puts it exactly there
    /// ([`sidedrop::target`], [`Shell::drop_at_spot`]).
    fn wire_drop(self: &Rc<Self>, shell: &Shell) {
        let drop = gtk::DropTarget::new(glib::types::Type::STRING, gtk::gdk::DragAction::MOVE);
        let weak = Rc::downgrade(self);
        let weak_shell = shell.downgrade();
        drop.connect_motion(move |_, _, y| {
            if let (Some(me), Some(s)) = (weak.upgrade(), weak_shell.upgrade()) {
                let target = me.target(&s, y);
                me.show_marker(target.as_ref());
            }
            gtk::gdk::DragAction::MOVE
        });
        let weak = Rc::downgrade(self);
        drop.connect_leave(move |_| {
            if let Some(me) = weak.upgrade() {
                me.hide_marker();
            }
        });
        let weak = Rc::downgrade(self);
        let weak_shell = shell.downgrade();
        drop.connect_drop(move |_, value, _, y| {
            let (Some(me), Some(s), Ok(payload)) =
                (weak.upgrade(), weak_shell.upgrade(), value.get::<String>())
            else {
                return false;
            };
            let local = |id: &TabId| s.browser().tab(id).is_some();
            let kind = super::tab_transfer::resolve_drop(&payload, local);
            let target = me.target(&s, y);
            me.drag_ended();
            match kind {
                super::tab_transfer::DropKind::Ignore => false,
                super::tab_transfer::DropKind::Import { url, title } => {
                    tracing::debug!(%url, ?target, "foreign tab dropped in the column");
                    glib::idle_add_local_once(move || {
                        let id = super::tab_transfer::import_into(&s, &url, &title);
                        match target {
                            Some(Target::Pins) => s.drop_on_pins(&id),
                            Some(Target::Spot(spot)) => s.drop_at_spot(&id, &spot),
                            None => {}
                        }
                    });
                    true
                }
                super::tab_transfer::DropKind::Reorder(id) => {
                    me.dragging.replace(Some(id.clone()));
                    tracing::debug!(tab = %id, ?target, "tab dropped in the column");
                    glib::idle_add_local_once(move || match target {
                        Some(Target::Pins) => s.drop_on_pins(&id),
                        Some(Target::Spot(spot)) => s.drop_at_spot(&id, &spot),
                        None => {}
                    });
                    true
                }
            }
        });
        self.body.add_controller(drop);
        // Over the favourites the drop is theirs (they take it to pin): no
        // marker in the rows meanwhile.
        let over_pins = gtk::DropControllerMotion::new();
        let weak = Rc::downgrade(self);
        over_pins.connect_enter(move |_, _, _| {
            if let Some(me) = weak.upgrade() {
                me.hide_marker();
            }
        });
        self.pins.add_controller(over_pins);
    }

    /// The column as a drop sees it, in the body's coordinates.
    fn layout(&self) -> sidedrop::Layout {
        let bounds = |w: &gtk::Widget| {
            w.compute_bounds(&self.body)
                .map(|b| (b.y(), b.y() + b.height()))
        };
        let (head_top, head_bottom) = bounds(self.head.upcast_ref()).unwrap_or_default();
        let mut layout = sidedrop::Layout {
            pins: head_top,
            saved_top: head_bottom,
            new_tab: bounds(self.new_tab.upcast_ref()).unwrap_or_default(),
            gap: GAP,
            ..Default::default()
        };
        for (saved, widget, line) in self.lines.borrow().iter() {
            let Some((top, bottom)) = bounds(widget) else {
                continue;
            };
            let line = Line {
                top,
                bottom,
                ..line.clone()
            };
            if *saved {
                layout.saved.push(line);
            } else {
                layout.today.push(line);
            }
        }
        layout
    }

    /// Where the dragged tab would land with the pointer at `y`; `None`
    /// over its own place, where nothing opens (Mac: `SavedDrop`).
    fn target(&self, shell: &Shell, y: f64) -> Option<Target> {
        let dragged = self
            .dragging
            .borrow()
            .clone()
            .unwrap_or_else(|| TabId(String::new()));
        let Target::Spot(spot) = sidedrop::target(&self.layout(), y as f32) else {
            return Some(Target::Pins);
        };
        let all = groups::all(shell);
        let b = shell.browser();
        let row: Vec<(TabId, bool)> = b
            .row(b.current_space_id())
            .iter()
            .map(|t| (t.id.clone(), t.saved))
            .collect();
        let group = b.tab(&dragged).and_then(|t| t.group.clone());
        let in_folder = |t: &TabId, folder: &str| {
            groups::in_folder(&all, b.tab(t).and_then(|t| t.group.as_deref()), folder)
        };
        let stays = sidedrop::stays(&spot, &dragged, group.as_deref(), &row, in_folder);
        (!stays).then_some(Target::Spot(spot))
    }

    fn show_marker(&self, target: Option<&Target>) {
        self.clear_drop_into();
        // Over the favourites they show the drop themselves.
        let Some(Target::Spot(spot)) = target else {
            self.hide_marker();
            return;
        };
        if spot.saved && self.slot.reveals_child() {
            // The slot itself lights up; no line over it.
            self.slot.add_css_class("armed");
            self.marker.set_visible(false);
            return;
        }
        self.slot.remove_css_class("armed");
        if let sidedrop::Anchor::Into(gid) = &spot.anchor {
            for (_, w, line) in self.lines.borrow().iter() {
                if matches!(&line.kind, Kind::Folder { id, .. } if id.eq_ignore_ascii_case(gid)) {
                    w.add_css_class("drop-into");
                }
            }
        }
        self.marker
            .set_margin_top((spot.y - 1.5).max(0.0).round() as i32);
        self.marker
            .set_margin_start(spot.depth as i32 * FOLDER_STEP);
        self.marker.set_visible(true);
    }

    fn clear_drop_into(&self) {
        for (_, w, _) in self.lines.borrow().iter() {
            w.remove_css_class("drop-into");
        }
    }

    fn hide_marker(&self) {
        self.clear_drop_into();
        self.marker.set_visible(false);
        self.slot.remove_css_class("armed");
    }

    /// A tab's row (or square, or pill) was picked up: open the Saved slot
    /// if Saved is empty, and the favourites' if there are none, so there is
    /// somewhere visible to drop it.
    pub fn drag_began(&self, id: &TabId) {
        self.dragging.replace(Some(id.clone()));
        // Nothing in Saved but this row (a folder's line counts).
        let empty = self
            .lines
            .borrow()
            .iter()
            .filter(|(saved, _, _)| *saved)
            .all(|(_, _, l)| matches!(&l.kind, Kind::Tab(t) if t == id));
        let shown = self.widget.get_visible();
        self.slot.set_reveal_child(empty && shown);
        let pinned = self.rows.borrow().get(id).is_some_and(|r| r.pin);
        if shown && !pinned && self.pins.first_child().is_none() {
            self.pins.insert(&pin_slot(), -1);
            self.pins.set_visible(true);
        }
    }

    /// The drag is over (dropped or not).
    pub fn drag_ended(&self) {
        self.dragging.replace(None);
        self.hide_marker();
        self.slot.set_reveal_child(false);
        // Only while there are no favourites (a rebuild meanwhile took it).
        if let Some(c) = self.pins.first_child()
            && c.first_child().is_some_and(|w| w.has_css_class("pin-slot"))
        {
            self.pins.remove(&c);
            self.pins.set_visible(false);
        }
    }

    pub fn update_nav(&self, shell: &Shell) {
        self.nav.update(shell);
        let space = shell.browser().current_space_id().to_string();
        let can_reopen = shell.browser().has_closed_in_space(&space);
        let show_disabled = crate::features::asx_safety::feature_on(
            shell,
            copper_core::settings::keys::FEATURE_SHOW_INACTIVE_CHROME,
        );
        crate::window::apply_actionable(&self.reopen, can_reopen, show_disabled);
        crate::features::asx_safety::refresh_incognito_foot(shell);
        crate::window::tabs::refresh_active_pin(shell);
    }

    /// The space header and the chips.
    pub fn rebuild_space(&self, shell: &Shell) {
        clear(&self.head);
        let space = shell.browser().current_space().clone();
        let head_row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        let header = crate::spaces::ui::header(shell);
        header.set_hexpand(true);
        head_row.append(&header);
        // Search — right of Container (Edit Container) label, left of Open stats.
        if crate::features::asx_safety::feature_on(
            shell,
            copper_core::settings::keys::FEATURE_SEARCH_ALL_TABS,
        ) {
            let search = crate::features::asx_workspace::action_icon(
                "system-search-symbolic",
                "Search",
                "win.search-all-tabs",
            );
            search.set_valign(gtk::Align::Center);
            head_row.append(&search);
        }
        let info = crate::features::asx_session_stats::info_button(shell);
        info.set_valign(gtk::Align::Center);
        head_row.append(&info);
        self.head.append(&head_row);
        // FMS denotations: Files section under the container home — not a badge
        // on the container name (CONTAINER_MODEL + AREAD/FMS seal members).
        self.head
            .append(&crate::features::fms_ui::container_files_section(shell, &space.id));
        clear(&self.chips);
        self.chips.append(&crate::spaces::ui::chips(shell));
        self.sync_space_chips_orientation(self.collapsed.get());
        let name = space.name.clone();
        crate::features::asx_connectivity::set_container_name(&name);
        crate::features::asx_connectivity::refresh_vpn_badge(shell);
        crate::features::asx_warp::sync_menu_actions(shell);
        let vpn_name = if space.vpn_enabled {
            Some(crate::features::asx_warp::provider(shell).badge())
        } else {
            None
        };
        if let Some(badge) = vpn_name {
            self.vpn_badge.set_label(badge);
            self.vpn_badge.set_visible(true);
            self.vpn_badge.set_tooltip_text(Some(&format!(
                "VPS · {} — open asx://settings/vps",
                crate::features::asx_warp::provider(shell).label()
            )));
            self.vpn_badge
                .update_property(&[gtk::accessible::Property::Label(&format!(
                    "VPS {badge}, open settings"
                ))]);
        } else {
            self.vpn_badge.set_label("");
            self.vpn_badge.set_visible(false);
        }
        let space_id = shell.browser().current_space_id().to_string();
        let can_reopen = shell.browser().has_closed_in_space(&space_id);
        let show_disabled = crate::features::asx_safety::feature_on(
            shell,
            copper_core::settings::keys::FEATURE_SHOW_INACTIVE_CHROME,
        );
        crate::window::apply_actionable(&self.reopen, can_reopen, show_disabled);
        crate::features::asx_safety::refresh_incognito_foot(shell);
        crate::window::tabs::refresh_active_pin(shell);
    }

    /// Every row and pin, from scratch.
    pub fn rebuild_tabs(&self, shell: &Shell) {
        if !self.widget.get_visible() {
            self.rows.borrow_mut().clear();
            self.lines.borrow_mut().clear();
            return;
        }
        let v = shell.visible();
        while let Some(c) = self.pins.first_child() {
            self.pins.remove(&c);
        }
        clear(&self.saved);
        clear(&self.today);
        let mut rows = self.rows.borrow_mut();
        rows.clear();
        self.pins.set_visible(!v.pins.is_empty());
        self.pins
            .set_min_children_per_line(v.pins.len().clamp(1, 5) as u32);
        for t in &v.pins {
            let row = pin_square(shell, t);
            self.pins.insert(&row.root, -1);
            if let Some(child) = row.root.parent() {
                child.set_focusable(false);
            }
            rows.insert(t.id.clone(), row);
        }
        let all = groups::all(shell);
        let tint = Tint::of(shell.browser().current_space(), shell.is_dark());
        let mut css = String::new();
        let mut lines = Vec::new();
        for (saved, block, views) in [
            (true, &self.saved, &v.saved),
            (false, &self.today, &v.today),
        ] {
            let filed: Vec<(&TabId, Option<&str>)> =
                views.iter().map(|t| (&t.id, t.group.as_deref())).collect();
            for (drawn, line) in plan_lines(&filed, &all) {
                let widget: Option<gtk::Widget> = match &drawn {
                    // Group leader = first tab in the group (parent-child UX on
                    // Copper's existing `Tab.group` field). Folder head becomes
                    // that tab's row with a collapse chevron; empty folders keep
                    // the classic head.
                    FolderRow::Head {
                        id,
                        collapsed,
                        count,
                        hue,
                        ..
                    } => {
                        if let Some(i) = first_in_group(views, id) {
                            let t = &views[i];
                            let row = leader_row(
                                shell,
                                t,
                                id,
                                *collapsed,
                                if *collapsed { *count } else { 0 },
                                self.collapsed.get(),
                            );
                            let w = row.root.clone().upcast();
                            rows.insert(t.id.clone(), row);
                            Some(w)
                        } else {
                            let class = format!("f-{}", lines.len());
                            if let Some(c) = folder_colour(hue.or(tint.hue), tint.dark) {
                                css.push_str(&format!(
                                    ".folder-mark.{class} {{ color: {}; }}\n",
                                    c.hex()
                                ));
                            }
                            Some(folder_head(shell, &drawn, &class).upcast())
                        }
                    }
                    FolderRow::Tab { index, depth } => {
                        let t = &views[*index];
                        // Leader already drawn from the Head line.
                        if t.group.as_deref().is_some_and(|g| {
                            first_in_group(views, g) == Some(*index)
                        }) {
                            None
                        } else {
                            let row = tab_row(shell, t, self.collapsed.get());
                            // Only *group members* get nest chrome. Ungrouped
                            // tabs also arrive as FolderRow::Tab — do not paint
                            // them as children (purple rail / Cosmic fill).
                            if t.group.is_some() {
                                row.root.add_css_class("group-child");
                                row.root.add_css_class("in-group");
                                // Nest under the leader title (not flush with
                                // the leader chrome). Extra steps for folders.
                                let nest = GROUP_CHILD_INSET
                                    + (*depth).saturating_sub(1) as i32 * FOLDER_STEP;
                                row.root.set_margin_start(nest);
                            } else {
                                row.root.set_margin_start(*depth as i32 * FOLDER_STEP);
                            }
                            let w = row.root.clone().upcast();
                            rows.insert(t.id.clone(), row);
                            Some(w)
                        }
                    }
                };
                if let Some(widget) = widget {
                    block.append(&widget);
                    lines.push((saved, widget, line));
                }
            }
        }
        self.folder_css.load_from_string(&css);
        drop(rows);
        self.lines.replace(lines);
        self.update_seam(shell);
        self.reveal_live(shell);
        self.sync_collapsed_chrome();
    }

    /// The seam shows under Saved rows, or while there is something to
    /// clear; its button only then.
    fn update_seam(&self, shell: &Shell) {
        let clearable = shell.clearable_tabs().len();
        let saved = self.lines.borrow().iter().any(|(saved, ..)| *saved);
        self.seam.set_visible(saved || clearable > 0);
        self.clear.set_visible(clearable > 0);
        let words = format!(
            "Clear {clearable} tab{}",
            if clearable == 1 { "" } else { "s" }
        );
        self.clear.set_tooltip_text(Some(&words));
        self.clear
            .update_property(&[gtk::accessible::Property::Label(&words)]);
    }

    /// Move the live pill without rebuilding.
    pub fn mark_live(&self, shell: &Shell) {
        let active = shell.active_id();
        for (id, row) in self.rows.borrow().iter() {
            if Some(id) == active.as_ref() {
                row.root.add_css_class("live");
            } else {
                row.root.remove_css_class("live");
            }
        }
        self.reveal_live(shell);
    }

    /// One tab's title, mark and state.
    pub fn update_tab(&self, shell: &Shell, id: &TabId) {
        let rows = self.rows.borrow();
        let Some(row) = rows.get(id) else { return };
        let Some(t) = shell.tab_view(id) else { return };
        fill(shell, row, &t, self.collapsed.get());
        drop(rows);
        // A blank tab that loaded a page can now be cleared.
        self.update_seam(shell);
    }

    /// Pin `id`'s square, while it is drawn.
    pub fn pin(&self, id: &TabId) -> Option<gtk::Widget> {
        let rows = self.rows.borrow();
        let row = rows.get(id).filter(|r| r.pin)?;
        Some(row.root.clone().upcast())
    }

    /// Keep the live row in sight.
    fn reveal_live(&self, shell: &Shell) {
        let Some(id) = shell.active_id() else { return };
        let rows = self.rows.borrow();
        let Some(row) = rows.get(&id) else { return };
        let root = row.root.clone();
        let scroller = self.scroller.clone();
        glib::idle_add_local_once(move || {
            let Some(child) = scroller.child() else {
                return;
            };
            let Some(b) = root.compute_bounds(&child) else {
                return;
            };
            let adj = scroller.vadjustment();
            let (top, bottom) = (b.y() as f64, (b.y() + b.height()) as f64);
            if top < adj.value() {
                adj.set_value(top - 8.0);
            } else if bottom > adj.value() + adj.page_size() {
                adj.set_value(bottom - adj.page_size() + 8.0);
            }
        });
    }
}

fn expand_chevron_icon(mirror: bool) -> &'static str {
    if mirror {
        "sidebar-show-rtl-symbolic"
    } else {
        "sidebar-show-symbolic"
    }
}

fn clear(b: &gtk::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}

#[allow(dead_code)] // CSS opacity preferred; keep for rare show/hide chrome
fn hide_descendants_with_class(root: &gtk::Widget, class: &str, visible: bool) {
    let mut stack = vec![root.clone()];
    while let Some(w) = stack.pop() {
        if w.has_css_class(class) {
            w.set_visible(visible);
        }
        let mut child = w.first_child();
        while let Some(c) = child {
            stack.push(c.clone());
            child = c.next_sibling();
        }
    }
}

/// A block's lines: what to draw (`folders::plan`) and what a drag reads
/// off it (`sidedrop::Line`; its place is filled in when the drag asks).
/// `rows` are the block's tabs, in order, each with its folder's id.
fn plan_lines(rows: &[(&TabId, Option<&str>)], groups: &[TabGroup]) -> Vec<(FolderRow, Line)> {
    let filed: Vec<Option<&str>> = rows.iter().map(|r| r.1).collect();
    // The folders open above the line, outermost first.
    let mut open: Vec<String> = Vec::new();
    folders::plan(&filed, groups)
        .into_iter()
        .map(|drawn| {
            let (kind, depth, group) = match &drawn {
                FolderRow::Head {
                    id,
                    depth,
                    collapsed,
                    ..
                } => {
                    open.truncate(*depth);
                    let parent = open.last().cloned();
                    open.push(id.clone());
                    let kind = Kind::Folder {
                        id: id.clone(),
                        collapsed: *collapsed,
                    };
                    (kind, *depth, parent)
                }
                FolderRow::Tab { index, depth } => {
                    let group = depth.checked_sub(1).and_then(|d| open.get(d)).cloned();
                    (Kind::Tab(rows[*index].0.clone()), *depth, group)
                }
            };
            let line = Line {
                kind,
                top: 0.0,
                bottom: 0.0,
                depth,
                group,
            };
            (drawn, line)
        })
        .collect()
}

/// A folder's colour, or the space's when it has none (`GroupHead.colour`):
/// deeper than the column either way round. `None`: grey, the muted ink.
fn folder_colour(hue: Option<f64>, dark: bool) -> Option<Rgb> {
    hue.map(|h| {
        if dark {
            Rgb::hsv(h, 0.52, 0.82)
        } else {
            Rgb::hsv(h, 0.82, 0.66)
        }
    })
}

/// First tab in `views` that belongs to group `gid` (the Group Leader).
fn first_in_group(views: &[TabView], gid: &str) -> Option<usize> {
    views
        .iter()
        .position(|t| t.group.as_deref().is_some_and(|g| g.eq_ignore_ascii_case(gid)))
}

/// Group Leader row: the tab itself, flush left, with ▾/▸ to collapse children
/// plus a persistent group-parent badge (distinct from the chevron).
/// Closing this tab leaves children filed; the next member becomes leader by order.
fn leader_row(
    shell: &Shell,
    t: &TabView,
    group_id: &str,
    collapsed: bool,
    count: usize,
    sidebar_collapsed: bool,
) -> Row {
    let row = tab_row(shell, t, sidebar_collapsed);
    for class in tabs::group_leader_root_classes() {
        row.root.add_css_class(class);
    }
    row.root.set_margin_start(0);
    let chevron = gtk::Button::from_icon_name(if collapsed {
        "pan-end-symbolic"
    } else {
        "pan-down-symbolic"
    });
    chevron.add_css_class("flat");
    chevron.add_css_class("group-chevron");
    chevron.set_focusable(false);
    chevron.set_tooltip_text(Some(if collapsed {
        "Expand group"
    } else {
        "Collapse group"
    }));
    // Parent badge then chevron before the favicon — badge is not the chevron.
    let parent_mark = tabs::group_parent_mark_widget();
    row.root.prepend(&chevron);
    row.root.prepend(&parent_mark);
    if collapsed && count > 0 {
        let n = gtk::Label::new(Some(&count.to_string()));
        n.add_css_class("count");
        n.add_css_class("group-count");
        if let Some(close) = row.root.last_child() {
            row.root.insert_child_after(&n, close.prev_sibling().as_ref());
        } else {
            row.root.append(&n);
        }
    }
    let weak = shell.downgrade();
    let gid = group_id.to_string();
    chevron.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            let gid = gid.clone();
            glib::idle_add_local_once(move || {
                groups::toggle(&s, &gid);
            });
        }
    });
    row
}

/// A folder's line (`GroupHead`): a row like the tabs', the folder in the
/// mark's place — shut or open, in its colour (`class`) — its name, and,
/// under the pointer, how many tabs a shut one holds. A click (or Return,
/// Space) opens or shuts it.
fn folder_head(shell: &Shell, line: &FolderRow, class: &str) -> gtk::Box {
    let root = tabs::focusable_button(gtk::Orientation::Horizontal, 9);
    root.add_css_class("copper-row");
    root.add_css_class("folder-head");
    root.add_css_class("asx-group");
    let FolderRow::Head {
        id,
        label,
        depth,
        count,
        collapsed,
        ..
    } = line
    else {
        return root;
    };
    root.set_margin_start(*depth as i32 * FOLDER_STEP);
    let mark = gtk::Image::from_icon_name(if *collapsed {
        "folder-symbolic"
    } else {
        "folder-open-symbolic"
    });
    mark.set_pixel_size(16);
    mark.add_css_class("folder-mark");
    mark.add_css_class("muted");
    mark.add_css_class(class);
    root.append(&mark);
    let title = gtk::Label::new(Some(label));
    title.add_css_class("title");
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_width_chars(1);
    title.set_max_width_chars(8);
    root.append(&title);
    if *collapsed && *count > 0 {
        let n = gtk::Label::new(Some(&count.to_string()));
        n.add_css_class("count");
        n.add_css_class("faint");
        root.append(&n);
    }
    let tabs = if *count == 1 { "tab" } else { "tabs" };
    root.update_property(&[gtk::accessible::Property::Label(&format!(
        "{label}, folder, {count} {tabs}"
    ))]);
    root.update_state(&[gtk::accessible::State::Expanded(Some(!*collapsed))]);
    let toggle = {
        let weak = shell.downgrade();
        let id = id.clone();
        move || {
            let Some(s) = weak.upgrade() else { return };
            let id = id.clone();
            // Not now: this line is about to be rebuilt.
            glib::idle_add_local_once(move || groups::toggle(&s, &id));
        }
    };
    let click = gtk::GestureClick::new();
    let t = toggle.clone();
    click.connect_released(move |_, n, _, _| {
        if n == 1 {
            t();
        }
    });
    root.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        use gtk::gdk::Key;
        if matches!(key, Key::Return | Key::KP_Enter | Key::space) {
            toggle();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    root.add_controller(keys);
    root
}

/// A row: mark, title, a quiet badge, the cross under the pointer.
fn tab_row(shell: &Shell, t: &TabView, sidebar_collapsed: bool) -> Row {
    let root = tabs::focusable_button(gtk::Orientation::Horizontal, 9);
    root.add_css_class("copper-row");
    let mark = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    mark.set_size_request(16, 16);
    mark.set_valign(gtk::Align::Center);
    root.append(&mark);
    let title = gtk::Label::new(None);
    title.add_css_class("title");
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_width_chars(1);
    // The column's width is its own; a long title never widens it.
    title.set_max_width_chars(8);
    root.append(&title);
    let badge = gtk::Image::new();
    badge.add_css_class("badge");
    badge.set_pixel_size(12);
    root.append(&badge);
    // The cross: on a Saved row the one way to take it out of Saved (it
    // closes too; Reopen Closed Tab puts it back); on a Today row, close.
    // ⌘W, middle-click and Delete only unload a Saved row (Arc).
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("close");
    close.set_valign(gtk::Align::Center);
    close.set_focusable(false);
    let (tip, name) = if t.saved {
        ("Remove from Saved", "Remove from Saved")
    } else {
        ("Close Tab", "Close tab")
    };
    close.set_tooltip_text(Some(tip));
    close.update_property(&[gtk::accessible::Property::Label(name)]);
    let weak = shell.downgrade();
    let id = t.id.clone();
    close.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            s.cross(&id);
        }
    });
    root.append(&close);
    tabs::wire_activation(shell, root.upcast_ref(), &t.id);
    tabs::wire_drag_source(shell, root.upcast_ref(), &t.id);
    let row = Row {
        root,
        mark,
        title,
        badge,
        pin: false,
    };
    fill(shell, &row, t, sidebar_collapsed);
    row
}

/// While a tab is dragged and there are no favourites: where to drop it to
/// pin (the favourites' own drop target takes it).
fn pin_slot() -> gtk::Box {
    let slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    slot.add_css_class("pin");
    slot.add_css_class("pin-slot");
    slot.set_size_request(42, 42);
    slot.set_tooltip_text(Some("Drop here to pin"));
    slot.update_property(&[gtk::accessible::Property::Label("Drop here to pin")]);
    let mark = gtk::Image::from_icon_name("view-pin-symbolic");
    mark.set_pixel_size(14);
    mark.set_hexpand(true);
    slot.append(&mark);
    slot
}

/// A favourite: a soft square with the site's mark + unpin affordance.
fn pin_square(shell: &Shell, t: &TabView) -> Row {
    let root = tabs::focusable_button(gtk::Orientation::Horizontal, 0);
    root.add_css_class("pin");
    root.set_size_request(42, 42);
    root.set_hexpand(true);
    let mark = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    mark.set_halign(gtk::Align::Center);
    mark.set_valign(gtk::Align::Center);
    mark.set_hexpand(true);
    let overlay = gtk::Overlay::new();
    overlay.set_hexpand(true);
    overlay.set_child(Some(&mark));
    let unpin = tabs::pin_toggle_button(&t.id, true);
    unpin.add_css_class("pin-square-btn");
    unpin.set_halign(gtk::Align::End);
    unpin.set_valign(gtk::Align::Start);
    overlay.add_overlay(&unpin);
    root.append(&overlay);
    let title = gtk::Label::new(None);
    let badge = gtk::Image::new();
    tabs::wire_activation(shell, root.upcast_ref(), &t.id);
    tabs::wire_drag(shell, root.upcast_ref(), &t.id, false);
    super::peek::watch(shell, root.upcast_ref(), &t.id);
    let row = Row {
        root,
        mark,
        title,
        badge,
        pin: true,
    };
    fill(shell, &row, t, false);
    row
}

fn fill(shell: &Shell, row: &Row, t: &TabView, sidebar_collapsed: bool) {
    let set = |on: bool, class: &str| {
        if on {
            row.root.add_css_class(class);
        } else {
            row.root.remove_css_class(class);
        }
    };
    set(t.live, "live");
    set(t.sleeping, "sleeping");
    set(t.crashed, "crashed");
    set(t.private, "private-tab");
    while let Some(c) = row.mark.first_child() {
        row.mark.remove(&c);
    }
    if row.pin {
        let m = if tabs::shows_icons(shell) && t.favicon.is_some() {
            tabs::mark(shell, t, 18)
        } else {
            let l = gtk::Label::new(Some(&pin_letter(t)));
            l.add_css_class("letter");
            l.add_css_class("muted");
            l.upcast()
        };
        row.mark.append(&m);
        // A Calendar pin's card says more than its name would.
        let tip = (!copper_shell_core::calendar::peeks(&t.url)).then_some(t.label.as_str());
        row.root.set_tooltip_text(tip);
        row.root
            .update_property(&[gtk::accessible::Property::Label(&format!(
                "{}, pinned",
                t.label
            ))]);
        return;
    }
    // Both glyphs always present — CSS picks which shows (no rebuild on collapse).
    let generic = gtk::Image::from_icon_name("view-paged-symbolic");
    generic.add_css_class("tab-icon-generic");
    generic.set_pixel_size(16);
    generic.set_halign(gtk::Align::Center);
    if t.sleeping {
        generic.set_opacity(0.7);
    }
    row.mark.append(&generic);
    let site = tabs::mark(shell, t, 16);
    site.add_css_class("tab-icon-site");
    row.mark.append(&site);
    let _ = sidebar_collapsed; // CSS class on column drives visibility
    row.title.set_text(&t.label);
    row.title.add_css_class("tab-label");
    let (badge, tip) = if t.audio {
        (Some("audio-volume-high-symbolic"), "Playing sound")
    } else if t.private {
        (Some("view-conceal-symbolic"), "Private")
    } else {
        (None, "")
    };
    row.badge.set_icon_name(badge);
    row.badge.set_visible(badge.is_some());
    row.badge
        .set_tooltip_text(Some(tip).filter(|t| !t.is_empty()));
    crate::agents::paint_badge(&t.id, &row.badge);
    let mut name = t.label.clone();
    let tip = if t.sleeping {
        name.push_str(", hibernated");
        "Hibernated — click to wake".to_string()
    } else {
        t.label.clone()
    };
    if t.private {
        name.push_str(", private");
    }
    // Hover tooltip always carries the title (critical when sidebar is collapsed).
    row.root.set_tooltip_text(Some(&tip));
    row.root
        .update_property(&[gtk::accessible::Property::Label(&name)]);
}

/// A pin's letter: its own, else the site's first letter.
fn pin_letter(t: &TabView) -> String {
    match &t.pin {
        Some(p) if !p.trim().is_empty() => p.chars().take(2).collect(),
        _ => t
            .host
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_else(|| "·".into()),
    }
}

/// Split row: **New Container** | **New Tab** | **New File** | **File Cabinet**.
/// Between Saved and Today. New File is ingest (OS chooser). File Cabinet
/// opens this container's File Memory System page (`asx://fms/{id}`).
fn new_tab_row(shell: &Shell) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    root.add_css_class("new-tab-row");
    root.set_hexpand(true);

    // Left half: + New Container
    let container = tabs::focusable_button(gtk::Orientation::Horizontal, 6);
    container.add_css_class("copper-row");
    container.add_css_class("new-container-cell");
    container.set_hexpand(true);
    let plus = gtk::Image::from_icon_name("list-add-symbolic");
    plus.set_pixel_size(14);
    plus.set_size_request(16, 16);
    container.append(&plus);
    let c_label = gtk::Label::new(Some("New Container"));
    c_label.add_css_class("title");
    c_label.set_hexpand(true);
    c_label.set_xalign(0.0);
    c_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    container.append(&c_label);
    container.set_tooltip_text(Some("New Container"));
    container.update_property(&[gtk::accessible::Property::Label("New Container")]);
    let weak = shell.downgrade();
    let c_click = gtk::GestureClick::new();
    c_click.connect_released(move |_, _, _, _| {
        if let Some(s) = weak.upgrade() {
            crate::spaces::ui::new_space(&s);
        }
    });
    container.add_controller(c_click);
    let weak = shell.downgrade();
    let c_keys = gtk::EventControllerKey::new();
    c_keys.connect_key_pressed(move |_, key, _, _| {
        use gtk::gdk::Key;
        if matches!(key, Key::Return | Key::KP_Enter | Key::space) {
            if let Some(s) = weak.upgrade() {
                crate::spaces::ui::new_space(&s);
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    container.add_controller(c_keys);

    // Right half: New Tab
    let tab = tabs::focusable_button(gtk::Orientation::Horizontal, 6);
    tab.add_css_class("copper-row");
    tab.add_css_class("new-tab-cell");
    tab.set_hexpand(true);
    let tab_icon = gtk::Image::from_icon_name("tab-new-symbolic");
    tab_icon.set_pixel_size(14);
    tab_icon.set_size_request(16, 16);
    tab.append(&tab_icon);
    let t_label = gtk::Label::new(Some("New Tab"));
    t_label.add_css_class("title");
    t_label.set_hexpand(true);
    t_label.set_xalign(0.0);
    t_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    tab.append(&t_label);
    tab.set_tooltip_text(Some("New Tab"));
    tab.update_property(&[gtk::accessible::Property::Label("New Tab")]);
    let weak = shell.downgrade();
    let t_click = gtk::GestureClick::new();
    t_click.connect_released(move |_, _, _, _| {
        if let Some(s) = weak.upgrade() {
            if crate::features::asx_container_lock::refuse_current(&s, "create a tab") {
                return;
            }
            s.ui().card.open(&s, Mode::Launch);
        }
    });
    tab.add_controller(t_click);
    let weak = shell.downgrade();
    let t_keys = gtk::EventControllerKey::new();
    t_keys.connect_key_pressed(move |_, key, _, _| {
        use gtk::gdk::Key;
        if matches!(key, Key::Return | Key::KP_Enter | Key::space) {
            if let Some(s) = weak.upgrade() {
                if crate::features::asx_container_lock::refuse_current(&s, "create a tab") {
                    return glib::Propagation::Stop;
                }
                s.ui().card.open(&s, Mode::Launch);
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    tab.add_controller(t_keys);

    // New File — right of New Tab. OS chooser seals into this container.
    let file = tabs::focusable_button(gtk::Orientation::Horizontal, 6);
    file.add_css_class("copper-row");
    file.add_css_class("new-file-cell");
    file.set_hexpand(true);
    let file_icon = gtk::Image::from_icon_name("mail-attachment-symbolic");
    file_icon.set_pixel_size(14);
    file_icon.set_size_request(16, 16);
    file.append(&file_icon);
    let f_label = gtk::Label::new(Some("New File"));
    f_label.add_css_class("title");
    f_label.set_hexpand(true);
    f_label.set_xalign(0.0);
    f_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    file.append(&f_label);
    file.set_tooltip_text(Some(
        "New File — add a file to this container (OS chooser)",
    ));
    file.update_property(&[gtk::accessible::Property::Label("New File")]);
    let weak = shell.downgrade();
    let f_click = gtk::GestureClick::new();
    f_click.connect_released(move |_, _, _, _| {
        if let Some(s) = weak.upgrade() {
            crate::features::fms_ui::prompt_new_file_for_current(&s);
        }
    });
    file.add_controller(f_click);
    let weak = shell.downgrade();
    let f_keys = gtk::EventControllerKey::new();
    f_keys.connect_key_pressed(move |_, key, _, _| {
        use gtk::gdk::Key;
        if matches!(key, Key::Return | Key::KP_Enter | Key::space) {
            if let Some(s) = weak.upgrade() {
                crate::features::fms_ui::prompt_new_file_for_current(&s);
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    file.add_controller(f_keys);

    // File Cabinet — File Memory System page for this container (not Settings).
    let cabinet = tabs::focusable_button(gtk::Orientation::Horizontal, 6);
    cabinet.add_css_class("copper-row");
    cabinet.add_css_class("file-cabinet-cell");
    cabinet.set_hexpand(true);
    let cab_icon = gtk::Image::from_icon_name("system-file-manager-symbolic");
    cab_icon.set_pixel_size(14);
    cab_icon.set_size_request(16, 16);
    cabinet.append(&cab_icon);
    let cab_label = gtk::Label::new(Some("File Cabinet"));
    cab_label.add_css_class("title");
    cab_label.set_hexpand(true);
    cab_label.set_xalign(0.0);
    cab_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    cabinet.append(&cab_label);
    cabinet.set_tooltip_text(Some(
        "File Cabinet — File Memory System for this container (asx://fms/{id})",
    ));
    cabinet.update_property(&[gtk::accessible::Property::Label(
        "File Cabinet / File Memory System",
    )]);
    let weak = shell.downgrade();
    let cab_click = gtk::GestureClick::new();
    cab_click.connect_released(move |_, _, _, _| {
        if let Some(s) = weak.upgrade() {
            crate::features::fms_ui::open_for_current(&s);
        }
    });
    cabinet.add_controller(cab_click);
    let weak = shell.downgrade();
    let cab_keys = gtk::EventControllerKey::new();
    cab_keys.connect_key_pressed(move |_, key, _, _| {
        use gtk::gdk::Key;
        if matches!(key, Key::Return | Key::KP_Enter | Key::space) {
            if let Some(s) = weak.upgrade() {
                crate::features::fms_ui::open_for_current(&s);
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    cabinet.add_controller(cab_keys);

    root.append(&container);
    root.append(&tab);
    root.append(&file);
    root.append(&cabinet);
    // A tab dropped on this strip lands through the column's own target:
    // upper half ends Saved, lower half starts Today.
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(id: &str, name: &str, collapsed: bool) -> TabGroup {
        TabGroup {
            id: id.into(),
            name: name.into(),
            collapsed,
            ..Default::default()
        }
    }

    fn drawn(lines: &[(FolderRow, Line)]) -> Vec<String> {
        lines
            .iter()
            .map(|(_, l)| {
                let what = match &l.kind {
                    Kind::Tab(t) => t.0.clone(),
                    Kind::Folder { id, collapsed } => {
                        format!("[{id}{}]", if *collapsed { " shut" } else { "" })
                    }
                };
                format!("{}:{what} in {:?}", l.depth, l.group.as_deref())
            })
            .collect()
    }

    #[test]
    fn a_blocks_plan_becomes_lines_a_drag_reads() {
        // Mac-synced: Work holds Work › Docs; Misc is shut.
        let groups = [
            g("W", "Work", false),
            g("D", "Work › Docs", false),
            g("M", "Misc", true),
        ];
        let (a, b, c, d, e) = (
            TabId("a".into()),
            TabId("b".into()),
            TabId("c".into()),
            TabId("d".into()),
            TabId("e".into()),
        );
        let rows = [
            (&a, None),
            (&b, Some("d")),
            (&c, Some("W")),
            (&d, Some("M")),
            (&e, None),
        ];
        let lines = plan_lines(&rows, &groups);
        assert_eq!(
            drawn(&lines),
            [
                "0:a in None",
                "0:[W] in None",
                "1:[D] in Some(\"W\")",
                "2:b in Some(\"D\")",
                "1:c in Some(\"W\")",
                // Shut: its line, not its tab.
                "0:[M shut] in None",
                "0:e in None",
            ]
        );
        // Each line keeps what the column draws for it.
        assert!(matches!(
            &lines[2].0,
            FolderRow::Head { label, count: 1, .. } if label == "Docs"
        ));
        assert!(matches!(lines[3].0, FolderRow::Tab { index: 1, depth: 2 }));
    }
}
