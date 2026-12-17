//! The window: tabs in a column (default, like the Mac) or a row, the slim
//! header with the field, the stage, the card.
//!
//! ```text
//! ToastOverlay
//! └ Overlay ──────────────── card layer (Ctrl+T / Ctrl+K)
//!   └ Box ─ Left:  column (nav+tabs+foot) │ main
//!          Right:  outer paned ─ rail (nav+foot) │ inner paned ─ main │ tabs
//!          Top:    (column hidden)               │ main (topbar+header+stage)
//! ```

pub mod column;
pub mod header;
pub mod peek;
pub mod settings;
pub mod stage;
pub mod tab_rendezvous;
pub mod tab_transfer;
pub mod tabs;
pub mod topbar;
pub mod viewport_splitter;

use crate::palette::{Card, Mode};
use crate::shell::GtkShell;
use crate::shell::Shell;
use crate::spaces::colour::Tint;
use copper_core::settings::TabsPosition;
use glib::prelude::IsA;
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What needs redrawing (the shell says; [`Ui::refresh`] draws it).
pub use copper_shell_core::Refresh;
pub use stage::Stage;

/// Every widget the shell talks to.
pub struct Ui {
    pub toasts: adw::ToastOverlay,
    pub column: Rc<column::Column>,
    pub header: Rc<header::Header>,
    pub topbar: Rc<topbar::TopBar>,
    pub stage: Rc<Stage>,
    pub card: Rc<Card>,
    /// Horizontal root that holds either Left/Top (column|main) or the
    /// Right nested-paned tree.
    body: gtk::Box,
    /// Left/Top: [`column::Column`] | page (`main`). Draggable divider persists
    /// [`keys::SIDEBAR_WIDTH`].
    left_paned: gtk::Paned,
    /// Vertical page stack (topbar / header / stage).
    main: gtk::Box,
    /// Right-mode left rail (nav + foot). Empty / unused in Left/Top.
    right_rail: gtk::Box,
    /// Right-mode host for the tab list (gives the paned a real min width).
    right_tabs_host: gtk::Box,
    /// Outer paned for Right: rail | inner. Kept so we can reparent cleanly.
    right_outer: gtk::Paned,
    /// Inner paned for Right: main | tabs.
    right_inner: gtk::Paned,
    /// ViewportSplitter for outer pane (tracks position, orientation, visibility).
    outer_splitter: Rc<viewport_splitter::ViewportSplitter>,
    /// ViewportSplitter for inner pane (tracks position, orientation, visibility).
    inner_splitter: Rc<viewport_splitter::ViewportSplitter>,
    /// Manager for all ViewportSplitters.
    splitter_manager: Rc<viewport_splitter::ViewportSplitterManager>,
    shortcuts: gtk::ShortcutController,
    tint: gtk::CssProvider,
    tint_key: RefCell<String>,
    layout: Cell<TabsPosition>,
    /// Ctrl+S put the column away (this session only, like the Mac's fold).
    folded: Cell<bool>,
    /// Narrow strip vs full column ([`keys::SIDEBAR_COLLAPSED`], persisted).
    sidebar_collapsed: Cell<bool>,
}

impl Ui {
    pub fn build(shell: &Shell) -> Ui {
        install_base_css();
        let tint = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &gtk::gdk::Display::default().expect("a display"),
            &tint,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );

        let column = column::Column::new(shell);
        let header = header::Header::new(shell);
        let topbar = topbar::TopBar::new(shell);
        let stage = Stage::new(shell);
        let card = Card::new(shell);

        let main = gtk::Box::new(gtk::Orientation::Vertical, 0);
        main.set_hexpand(true);
        main.append(&topbar.widget);
        main.append(&header.widget);
        main.append(&stage.widget);

        let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        body.add_css_class("copper-root");

        let left_paned = gtk::Paned::new(gtk::Orientation::Horizontal);
        left_paned.add_css_class("asx-sidebar-paned");
        left_paned.set_wide_handle(true);
        left_paned.set_resize_start_child(false);
        left_paned.set_shrink_start_child(false);
        left_paned.set_resize_end_child(true);
        left_paned.set_shrink_end_child(true);
        left_paned.set_vexpand(true);
        left_paned.set_hexpand(true);
        left_paned.set_start_child(Some(&column.widget));
        left_paned.set_end_child(Some(&main));
        body.append(&left_paned);

        let collapsed = shell.settings().sidebar_collapsed();
        let start_w = if collapsed {
            column::COLLAPSED_WIDTH
        } else {
            column::sidebar_width_px(shell)
        };
        left_paned.set_position(start_w);
        column.apply_collapsed(collapsed);

        let weak_shell = shell.downgrade();
        let weak_col = Rc::downgrade(&column);
        left_paned.connect_notify_local(Some("position"), move |paned, _| {
            let pos = paned.position();
            let (Some(s), Some(col)) = (weak_shell.upgrade(), weak_col.upgrade()) else {
                return;
            };
            if col.is_collapsed() {
                if pos != column::COLLAPSED_WIDTH {
                    paned.set_position(column::COLLAPSED_WIDTH);
                }
                return;
            }
            if pos < column::WIDTH_MIN as i32 {
                return;
            }
            let w = (pos as f64).clamp(column::WIDTH_MIN, column::WIDTH_MAX);
            col.widget.set_size_request(w as i32, -1);
            s.update_settings(|st| st.set_sidebar_width(w));
        });

        // Right-mode tree (assembled in set_layout): outer = rail | inner,
        // inner = main | tabs. Built once; children are reparented.
        let right_rail = gtk::Box::new(gtk::Orientation::Vertical, 0);
        right_rail.add_css_class("copper-column");
        right_rail.add_css_class("asx-rail");
        right_rail.set_hexpand(false);
        let right_tabs_host = gtk::Box::new(gtk::Orientation::Vertical, 0);
        right_tabs_host.add_css_class("copper-column");
        right_tabs_host.add_css_class("asx-tabs-right");
        right_tabs_host.set_hexpand(false);
        right_tabs_host.set_vexpand(true);
        let right_inner = gtk::Paned::new(gtk::Orientation::Horizontal);
        right_inner.add_css_class("asx-tabs-right-inner");
        right_inner.set_wide_handle(true);
        right_inner.set_resize_start_child(true);
        right_inner.set_shrink_start_child(true);
        right_inner.set_resize_end_child(false);
        right_inner.set_shrink_end_child(false);
        let right_outer = gtk::Paned::new(gtk::Orientation::Horizontal);
        right_outer.add_css_class("asx-tabs-right-outer");
        right_outer.set_wide_handle(true);
        right_outer.set_resize_start_child(false);
        right_outer.set_shrink_start_child(false);
        right_outer.set_resize_end_child(true);
        right_outer.set_shrink_end_child(true);
        right_outer.set_start_child(Some(&right_rail));
        right_outer.set_end_child(Some(&right_inner));
        right_outer.set_hexpand(true);
        right_outer.set_vexpand(true);

        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&body));
        overlay.add_overlay(&header.dropdown);
        header.set_root(&overlay);
        overlay.add_overlay(&card.layer);

        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&overlay));
        shell.window().set_content(Some(&toasts));

        let shortcuts = gtk::ShortcutController::new();
        shortcuts.set_propagation_phase(gtk::PropagationPhase::Capture);
        shortcuts.set_scope(gtk::ShortcutScope::Global);
        shell.window().add_controller(shortcuts.clone());

        // Mouse back/forward (BTN_SIDE / BTN_EXTRA): history only — never let the
        // compositor treat an unhandled back as "close window".
        let weak_nav = shell.downgrade();
        let mouse = gtk::GestureClick::new();
        mouse.set_propagation_phase(gtk::PropagationPhase::Capture);
        mouse.set_button(0);
        mouse.connect_pressed(move |gesture, _, _, _| {
            let button = gesture.current_button();
            // Linux evdev / GDK: 8 = back, 9 = forward (also used as 4/5 on some mice).
            let (back, forward) = match button {
                8 | 4 => (true, false),
                9 | 5 => (false, true),
                _ => return,
            };
            let Some(s) = weak_nav.upgrade() else {
                return;
            };
            if back {
                s.back();
            } else if forward {
                s.forward();
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
        });
        shell.window().add_controller(mouse);

        // Ctrl let go, wherever the keyboard is (a page included): a
        // most-recent Ctrl+Tab walk lands where it stopped.
        let ctrl = gtk::EventControllerKey::new();
        ctrl.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = shell.downgrade();
        ctrl.connect_key_released(move |_, key, _, _| {
            use gtk::gdk::Key;
            if (key == Key::Control_L || key == Key::Control_R)
                && let Some(s) = weak.upgrade()
            {
                s.tab_cycle_ended();
            }
        });
        shell.window().add_controller(ctrl);

        // Escape belongs to whatever is on top (card, find, field); only
        // when nothing claims it does it stop a loading page.
        let esc = gtk::ShortcutController::new();
        esc.set_propagation_phase(gtk::PropagationPhase::Bubble);
        esc.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("Escape"),
            Some(window_action("win.escape")),
        ));
        shell.window().add_controller(esc);

        // Keep WebView fill colour in sync with canvas CSS (paper / night)
        // so blank tabs never flash the other look.
        shell.on_dark_changed(|s| {
            let dark = s.is_dark();
            for slot in s.pages_map().borrow().values() {
                slot.page.set_chrome_background(dark);
            }
        });

        // Initialize ViewportSplitter instances for tracking pane positions.
        let splitter_manager = viewport_splitter::ViewportSplitterManager::new();
        
        let outer_config = viewport_splitter::SplitConfig {
            id: "outer".to_string(),
            track_position: true,
            persist: true,
            default_state: viewport_splitter::SplitState::default(),
        };
        let outer_splitter = viewport_splitter::ViewportSplitter::new(outer_config);
        splitter_manager.register(outer_splitter.clone());
        
        let inner_config = viewport_splitter::SplitConfig {
            id: "inner".to_string(),
            track_position: true,
            persist: true,
            default_state: viewport_splitter::SplitState::default(),
        };
        let inner_splitter = viewport_splitter::ViewportSplitter::new(inner_config);
        splitter_manager.register(inner_splitter.clone());
        
        // Load saved positions from shell settings if available.
        let outer_saved = shell
            .settings()
            .get(viewport_splitter::settings_keys::SPLIT_OUTER_POSITION)
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let inner_saved = shell
            .settings()
            .get(viewport_splitter::settings_keys::SPLIT_INNER_POSITION)
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        
        // Wire up the paned widgets (positions are applied, but we need to wait
        // for the first allocation before they take full effect).
        let _ = outer_splitter.wire_paned(
            &right_outer,
            outer_saved.as_deref(),
        );
        let _ = inner_splitter.wire_paned(
            &right_inner,
            inner_saved.as_deref(),
        );

        Ui {
            toasts,
            column,
            header,
            topbar,
            stage,
            card,
            body,
            left_paned,
            main,
            right_rail,
            right_tabs_host,
            right_outer,
            right_inner,
            outer_splitter,
            inner_splitter,
            splitter_manager,
            shortcuts,
            tint,
            tint_key: RefCell::default(),
            layout: Cell::new(TabsPosition::Left),
            folded: Cell::new(false),
            sidebar_collapsed: Cell::new(collapsed),
        }
    }

    /// A capture-phase shortcut for `action` (`<Control>t`).
    pub fn add_shortcut(&self, accel: &str, action: &str) {
        let Some(trigger) = gtk::ShortcutTrigger::parse_string(accel) else {
            tracing::warn!(accel, "bad shortcut");
            return;
        };
        self.shortcuts.add_shortcut(gtk::Shortcut::new(
            Some(trigger),
            Some(window_action(action)),
        ));
    }

    /// Tabs down the left, across the top, or down the right.
    ///
    /// Right is a nested `GtkPaned` three-pane — not a child swap:
    /// ```text
    /// outer:  [rail: nav+foot] | inner: [main: topbar+webview] | [tabs]
    /// ```
    /// Sidebar chrome stays left; the tab list moves right. No CSS `rtl`.
    pub fn set_layout(&self, shell: &Shell, p: TabsPosition) {
        self.layout.set(p);
        let side = p.is_side();
        let show_side = side && !self.folded.get();
        self.header.widget.set_visible(side);
        self.topbar.widget.set_visible(p == TabsPosition::Top);

        // Detach everything we might reparent so no widget has two parents.
        detach_widget(&self.column.head_chrome);
        detach_widget(&self.column.tabs_pane);
        detach_widget(&self.column.foot_chrome);
        detach_widget(self.main.upcast_ref());
        detach_widget(self.column.widget.upcast_ref());
        detach_widget(self.right_tabs_host.upcast_ref());
        detach_widget(self.right_outer.upcast_ref());
        while let Some(child) = self.right_rail.first_child() {
            self.right_rail.remove(&child);
        }
        while let Some(child) = self.right_tabs_host.first_child() {
            self.right_tabs_host.remove(&child);
        }
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }

        match p {
            TabsPosition::Right if show_side => {
                // Three-pane layout: [left sidebar HIDDEN] | [webview] | [right tabs+nav]
                // Right tabs: nav on top, tabs in middle, footer at bottom
                // (same collapse mini-bar as Left).

                let rail_w = 0; // Hide the left rail — no width needed
                self.right_rail.set_size_request(rail_w, -1);
                self.right_rail.set_visible(false);

                let tabs_w = if self.sidebar_collapsed.get() {
                    column::COLLAPSED_WIDTH
                } else {
                    column::sidebar_width_px(shell)
                };
                while let Some(child) = self.right_tabs_host.first_child() {
                    self.right_tabs_host.remove(&child);
                }

                self.column.head_chrome.set_hexpand(false);
                self.column.head_chrome.set_vexpand(false);

                // Right panel: head (nav) → tabs → foot (collapse keeps all three).
                self.right_tabs_host.append(&self.column.head_chrome);
                self.column.tabs_pane.set_size_request(tabs_w, -1);
                self.column.tabs_pane.set_hexpand(true);
                self.column.tabs_pane.set_vexpand(true);
                self.right_tabs_host.set_size_request(tabs_w, -1);

                let tabs_foot_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
                tabs_foot_box.set_vexpand(true);
                tabs_foot_box.append(&self.column.tabs_pane);

                self.column.foot_chrome.set_vexpand(false);
                tabs_foot_box.append(&self.column.foot_chrome);

                self.right_tabs_host.append(&tabs_foot_box);
                self.column.apply_collapsed(self.sidebar_collapsed.get());
                self.column.set_collapse_visible(true);

                self.right_inner.set_start_child(Some(&self.main));
                self.right_inner.set_end_child(Some(&self.right_tabs_host));
                self.right_outer.set_start_child(Some(&self.right_rail));
                self.right_outer.set_end_child(Some(&self.right_inner));
                self.body.append(&self.right_outer);

                // Pin divider positions after allocate.
                let outer = self.right_outer.clone();
                let inner = self.right_inner.clone();
                let tabs = tabs_w;
                let place = Rc::new(move || {
                    let w = outer.width();
                    if w <= tabs + 40 {
                        return false;
                    }
                    outer.set_position(0);  // Left pane collapsed to 0
                    let iw = inner.width().max(w);
                    inner.set_position((iw - tabs).max(80));
                    tracing::debug!(w, iw, tabs, pos = iw - tabs, "asx right-tabs paned");
                    true
                });
                let p0 = Rc::clone(&place);
                glib::idle_add_local_once(move || {
                    let _ = p0();
                });
                for ms in [50_u64, 120, 250, 500] {
                    let p = Rc::clone(&place);
                    glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || {
                        let _ = p();
                    });
                }
                self.column.widget.set_visible(false);
                self.column.rebuild_tabs(shell);

                // Pin divider positions after allocate. Re-run a few times:
                // first map often reports width 0.
                let inner = self.right_inner.clone();
                let tabs = tabs_w;
                let place = Rc::new(move || {
                    let w = inner.width();
                    if w <= tabs + 40 {
                        return false;
                    }
                    // For two-pane layout, just position the tabs width from the right
                    inner.set_position((w - tabs).max(80));
                    tracing::debug!(w, tabs, pos = w - tabs, "asx right-tabs two-pane");
                    true
                });
                let p0 = Rc::clone(&place);
                glib::idle_add_local_once(move || {
                    let _ = p0();
                });
                for ms in [50_u64, 120, 250, 500] {
                    let p = Rc::clone(&place);
                    glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || {
                        let _ = p();
                    });
                }
                self.column.widget.set_visible(false);
                self.column.rebuild_tabs(shell);
            }
            TabsPosition::Right => {
                // Folded: page takes the room; rail + tabs stay detached.
                self.body.append(&self.main);
                self.column.widget.set_visible(false);
            }
            TabsPosition::Left | TabsPosition::Top => {
                // Restore the classic vertical column inside the sidebar paned.
                self.column.widget.append(&self.column.head_chrome);
                self.column.tabs_pane.set_vexpand(true); // Restore vertical expansion
                self.column.widget.append(&self.column.tabs_pane);
                self.column.widget.append(&self.column.foot_chrome);
                if self.column.widget.parent().is_none() {
                    self.left_paned.set_start_child(Some(&self.column.widget));
                }
                if self.main.parent().is_none() {
                    self.left_paned.set_end_child(Some(&self.main));
                }
                self.column.tabs_pane.set_size_request(-1, -1);
                // Collapse is Left-only here; Top keeps a full-width column chrome hidden.
                self.column.set_collapse_visible(p == TabsPosition::Left);
                if p == TabsPosition::Top && self.sidebar_collapsed.get() {
                    // Tabs on Top never uses the mini bar.
                    self.sidebar_collapsed.set(false);
                    shell.update_settings(|st| st.set_sidebar_collapsed(false));
                }
                self.column.apply_collapsed(
                    p == TabsPosition::Left && self.sidebar_collapsed.get(),
                );
                if show_side {
                    self.sync_sidebar_paned(shell);
                    self.left_paned.set_visible(true);
                    self.body.append(&self.left_paned);
                    self.column.widget.set_visible(true);
                } else {
                    // Ctrl+S fold: page only (paned would hide both children).
                    self.body.append(&self.main);
                    self.column.widget.set_visible(false);
                }
            }
        }
    }

    fn sync_sidebar_paned(&self, shell: &Shell) {
        let w = if self.sidebar_collapsed.get() {
            column::COLLAPSED_WIDTH
        } else {
            column::sidebar_width_px(shell)
        };
        if !self.sidebar_collapsed.get() {
            self.column
                .widget
                .set_size_request(column::sidebar_width_px(shell), -1);
        }
        self.left_paned.set_position(w);
    }

    /// Persisted icon-only mini bar vs full column (Tabs Left / Right only).
    pub fn toggle_sidebar_collapsed(&self, shell: &Shell) {
        if !self.layout.get().is_side() || self.folded.get() {
            return;
        }
        let next = !self.sidebar_collapsed.get();
        self.sidebar_collapsed.set(next);
        shell.update_settings(|st| st.set_sidebar_collapsed(next));
        if !next {
            let w = column::sidebar_width_px(shell);
            self.column.widget.set_size_request(w, -1);
        }
        self.column.apply_collapsed(next);
        match self.layout.get() {
            TabsPosition::Left => self.sync_sidebar_paned(shell),
            TabsPosition::Right => self.sync_right_tabs_width(shell),
            TabsPosition::Top => {}
        }
        self.column.rebuild_tabs(shell);
    }

    fn sync_right_tabs_width(&self, shell: &Shell) {
        let w = if self.sidebar_collapsed.get() {
            column::COLLAPSED_WIDTH
        } else {
            column::sidebar_width_px(shell)
        };
        self.column.tabs_pane.set_size_request(w, -1);
        self.right_tabs_host.set_size_request(w, -1);
        let inner = self.right_inner.clone();
        glib::idle_add_local_once(move || {
            let total = inner.width();
            if total > w + 40 {
                inner.set_position((total - w).max(80));
            }
        });
    }

    /// Ctrl+S (Mac ⌘S `toggleFold`): the column goes, the page takes its room;
    /// again, it comes back. The field stays over the page.
    pub fn toggle_fold(&self, shell: &Shell) {
        self.folded.set(!self.folded.get());
        self.set_layout(shell, self.layout.get());
        // A hidden column draws nothing: catch up now it shows.
        self.column.rebuild_tabs(shell);
    }

    pub fn layout(&self) -> TabsPosition {
        self.layout.get()
    }

    /// Bring every widget in line with the shell.
    pub fn refresh(&self, shell: &Shell, r: &Refresh) {
        if r.all || r.spaces {
            self.apply_tint(shell);
            self.column.rebuild_space(shell);
            self.topbar.rebuild_space(shell);
            // Reading List UI gone (merged into Star System); keep no-op hook.
            crate::features::asx_reading_list::on_space_changed(shell);
        }
        if r.all || r.tabs {
            self.column.rebuild_tabs(shell);
            self.topbar.rebuild_tabs(shell);
        } else {
            if r.selection {
                self.column.mark_live(shell);
                self.topbar.rebuild_tabs(shell);
            }
            for id in &r.changed {
                self.column.update_tab(shell, id);
                self.topbar.update_tab(shell, id);
            }
        }
        if r.all || r.chrome || r.selection || r.tabs {
            let private = shell.active_is_private();
            let widgets: [&gtk::Widget; 2] = [
                self.column.widget.upcast_ref(),
                self.topbar.widget.upcast_ref(),
            ];
            for w in widgets {
                if private {
                    w.add_css_class("private");
                } else {
                    w.remove_css_class("private");
                }
            }
            self.header.update(shell);
            self.column.update_nav(shell);
            self.topbar.update_nav(shell);
        }
        if r.all || r.selection || r.spaces {
            self.stage.update_empty(shell);
        }
    }

    /// Write the space's tint (and the private and neutral ones) as CSS.
    fn apply_tint(&self, shell: &Shell) {
        let dark = shell.is_dark();
        let space = shell.browser().current_space().clone();
        let column = Tint::of(&space, dark);
        let private = crate::private::tint(dark);
        let bar = crate::style::bar_tint(dark);
        let css =
            crate::style::tint_css(
                &column,
                &private,
                &bar,
                crate::style::brand_accent(dark),
                dark,
            );
        if *self.tint_key.borrow() != css {
            self.tint.load_from_string(&css);
            self.tint_key.replace(css);
        }
    }

    /// `Ctrl+L`: the header field (tabs in the column) or the card.
    pub fn edit_address(&self, shell: &Shell) {
        if self.layout.get().is_side() && shell.active_id().is_some() {
            self.card.close(shell);
            self.header.edit(shell);
        } else if shell.active_id().is_some() {
            self.card.open(shell, Mode::Edit);
        } else {
            self.card.open(shell, Mode::Launch);
        }
    }

    /// Escape: close what is on top.
    pub fn escape(&self, shell: &Shell) {
        if self.card.is_open() {
            self.card.close(shell);
        } else if self.stage.find.is_open() {
            self.stage.find.close(shell);
        } else if self.header.is_editing() {
            self.header.cancel(shell);
        } else if self.stage.panel_open() {
            self.stage.hide_panel();
            if let Some(p) = shell.active_page() {
                crate::palette::p_focus(&p);
            }
        } else {
            shell.stop_active();
        }
    }

    /// The header field's text (tests, automation).
    pub fn header_text(&self) -> gtk::Text {
        self.header.text()
    }

    /// The card's text.
    pub fn card_text(&self) -> gtk::Text {
        self.card.text()
    }

    /// The find bar's text.
    pub fn find_text(&self) -> gtk::Text {
        self.stage.find.text()
    }

    /// Get the outer pane's ViewportSplitter.
    pub fn outer_splitter(&self) -> Rc<viewport_splitter::ViewportSplitter> {
        self.outer_splitter.clone()
    }

    /// Get the inner pane's ViewportSplitter.
    pub fn inner_splitter(&self) -> Rc<viewport_splitter::ViewportSplitter> {
        self.inner_splitter.clone()
    }

    /// Get the splitter manager.
    pub fn splitter_manager(&self) -> Rc<viewport_splitter::ViewportSplitterManager> {
        self.splitter_manager.clone()
    }

    /// Save all split state to settings for persistence across sessions.
    /// Call this during shell shutdown or on demand.
    pub fn save_split_state(&self, shell: &Shell) -> Result<(), Box<dyn std::error::Error>> {
        // Save outer and inner pane states using update_settings.
        let outer_state = self.outer_splitter.save_state()?;
        let inner_state = self.inner_splitter.save_state()?;
        
        shell.update_settings(|settings| {
            settings.set(
                viewport_splitter::settings_keys::SPLIT_OUTER_POSITION,
                serde_json::json!(outer_state),
            );
            settings.set(
                viewport_splitter::settings_keys::SPLIT_INNER_POSITION,
                serde_json::json!(inner_state),
            );
        });
        
        Ok(())
    }

    /// Quiet status line → Notifications side panel (no AdwToast popup).
    /// Action toasts (Undo / Open file) still use [`Self::cleared_toast`] and
    /// platform download toasts on the overlay.
    pub fn toast(&self, text: &str) {
        crate::features::asx_notifications::push(text);
    }

    /// "Cleared N tabs · Undo", for as long as Undo is offered
    /// (`copper_shell_core::clear`).
    pub fn cleared_toast(&self, count: usize) {
        let t = adw::Toast::new(&copper_shell_core::clear::cleared_words(count));
        t.set_button_label(Some("Undo"));
        t.set_action_name(Some("win.undo-clear"));
        t.set_timeout(copper_shell_core::clear::UNDO_FOR.as_secs() as u32);
        self.toasts.add_toast(t);
    }
}

/// What a window shortcut does while a dialog is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnderDialog {
    /// Run the action anyway.
    Run,
    /// Close the dialog instead (`Ctrl+W`).
    CloseDialog,
    /// Leave the key to the dialog.
    Pass,
}

/// A dialog (Edit Container, Settings, a permission question…) has the keyboard:
/// the window's shortcuts must not reach the tabs, the card or the page
/// behind it. `Ctrl+W` closes the dialog; `Ctrl+Q` still quits; every other
/// key is the dialog's (typed into its fields, Escape closes it).
pub fn under_dialog(action: &str) -> UnderDialog {
    match action {
        "win.quit" | "win.restart" => UnderDialog::Run,
        "win.close-tab" => UnderDialog::CloseDialog,
        _ => UnderDialog::Pass,
    }
}

/// A shortcut's action: activate `win.<name>` on the window, unless a
/// dialog is up ([`under_dialog`]).
fn window_action(action: &str) -> gtk::CallbackAction {
    let action = action.to_string();
    gtk::CallbackAction::new(move |widget, _| {
        let dialog = widget
            .downcast_ref::<adw::ApplicationWindow>()
            .and_then(|w| w.visible_dialog());
        if let Some(dialog) = dialog {
            match under_dialog(&action) {
                UnderDialog::Run => {}
                UnderDialog::CloseDialog => {
                    dialog.close();
                    return glib::Propagation::Stop;
                }
                UnderDialog::Pass => return glib::Propagation::Proceed,
            }
        }
        if widget.activate_action(&action, None).is_ok() {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    })
}

/// Remove `child` from whatever `gtk::Box` or `gtk::Paned` currently owns it.
fn detach_widget(child: &gtk::Widget) {
    let Some(parent) = child.parent() else {
        return;
    };
    if let Ok(b) = parent.clone().downcast::<gtk::Box>() {
        b.remove(child);
        return;
    }
    if let Ok(p) = parent.downcast::<gtk::Paned>() {
        if p.start_child().as_ref() == Some(child) {
            p.set_start_child(gtk::Widget::NONE);
        } else if p.end_child().as_ref() == Some(child) {
            p.set_end_child(gtk::Widget::NONE);
        }
    }
}

fn install_base_css() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(crate::style::BASE);
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().expect("a display"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// A letter on a soft square (the mark of a tab without an icon).
pub fn letter_chip(text: &str, size: i32) -> gtk::Label {
    let letter: String = text
        .trim_start_matches("www.")
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "·".into());
    let l = gtk::Label::new(Some(&letter));
    l.add_css_class("chip");
    if size > 18 {
        l.add_css_class("big");
    }
    l.set_size_request(size, size);
    l.set_halign(gtk::Align::Center);
    l.set_valign(gtk::Align::Center);
    l
}

/// Legacy hamburger model — **retired**. Prefer `asx://settings` + chrome icons.
/// Kept for tests / rare callers; returns an empty model.
pub fn window_menu(_shell: &Shell) -> gio::Menu {
    gio::Menu::new()
}

/// Home | Back / Forward / Reload | Print | Tab Note | Pin | Star | Group.
///
/// One Group icon opens the group modal (establish / add / remove / disband /
/// make parent). Zoom / Aa / Audio / Stop live on the header strip (Zoom also
/// on Settings Construct). Session timer is two notches right of the scorpion.
/// Home is Settings → Features → Home Button (default on).
/// Incognito / password lock live in Edit Container (not Nav / foot).
pub struct Nav {
    pub widget: gtk::Box,
    home: gtk::Button,
    back: gtk::Button,
    forward: gtk::Button,
    reload: gtk::Button,
    print: gtk::Button,
    pub(crate) tab_tools: gtk::Box,
}

impl Nav {
    pub fn new(shell: &Shell) -> Nav {
        use copper_core::settings::keys;

        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        widget.add_css_class("nav");

        let home = gtk::Button::from_icon_name("go-home-symbolic");
        home.set_action_name(Some("win.home"));
        home.set_tooltip_text(Some("Home — asx://overview (Alt+Home)"));
        home.update_property(&[gtk::accessible::Property::Label(
            "Home, asx://overview",
        )]);

        let back = gtk::Button::from_icon_name("go-previous-symbolic");
        back.set_action_name(Some("win.back"));
        back.set_tooltip_text(Some("Back"));
        back.set_visible(false); // only when history can go back
        let forward = gtk::Button::from_icon_name("go-next-symbolic");
        forward.set_action_name(Some("win.forward"));
        forward.set_tooltip_text(Some("Forward"));
        forward.set_visible(false); // only when history can go forward
        let reload = gtk::Button::from_icon_name("view-refresh-symbolic");
        reload.set_action_name(Some("win.reload"));
        reload.set_tooltip_text(Some("Reload"));

        let print = gtk::Button::from_icon_name("printer-symbolic");
        print.set_action_name(Some("win.print"));
        print.set_tooltip_text(Some("Print (Ctrl+P)"));
        print.update_property(&[gtk::accessible::Property::Label("Print")]);

        // Zoom±: asx://settings (+ a11y strip). Not on Nav.

        for b in [&home, &back, &forward, &reload, &print] {
            b.set_valign(gtk::Align::Center);
            b.set_focus_on_click(false);
            widget.append(b);
        }

        // Note / Pin / Star / Group. Incognito Container → column foot.
        let tab_tools = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        tab_tools.add_css_class("nav-tab-tools");
        tab_tools.set_valign(gtk::Align::Center);
        if crate::features::asx_safety::feature_on(shell, keys::FEATURE_NOTES) {
            tab_tools.append(&crate::features::asx_workspace::action_icon(
                "accessories-text-editor-symbolic",
                "Tab Note",
                "win.notes-active",
            ));
        }
        tab_tools.append(&crate::window::tabs::active_pin_button(shell));
        if crate::features::asx_safety::feature_on(shell, keys::FEATURE_STAR_SYSTEM) {
            tab_tools.append(&crate::features::asx_workspace::action_icon(
                "non-starred-symbolic",
                "Star",
                "win.toggle-star",
            ));
        }
        tab_tools.append(&crate::features::asx_workspace::action_icon(
            "folder-new-symbolic",
            "Group — establish, add/remove children, disband, make parent",
            "win.group-modal-active",
        ));
        widget.append(&tab_tools);

        Nav {
            widget,
            home,
            back,
            forward,
            reload,
            print,
            tab_tools,
        }
    }

    pub fn update(&self, shell: &Shell) {
        use copper_core::settings::keys;
        use copper_engine::PageView;
        // Default: hide idle controls. Optional: show greyed
        // (`features.show_inactive_chrome`).
        let show_disabled = crate::features::asx_safety::feature_on(
            shell,
            keys::FEATURE_SHOW_INACTIVE_CHROME,
        );
        let show_home_feat =
            crate::features::asx_safety::feature_on(shell, keys::FEATURE_HOME_BUTTON);
        let page = shell.active_page();
        let (can_back, can_fwd, loading) = page
            .as_ref()
            .map(|p| (p.can_go_back(), p.can_go_forward(), p.is_loading()))
            .unwrap_or((false, false, false));
        let has_tab = shell.active_id().is_some();
        apply_actionable(&self.back, can_back, show_disabled);
        apply_actionable(&self.forward, can_fwd, show_disabled);
        apply_actionable(&self.reload, has_tab, show_disabled);
        apply_actionable(&self.print, has_tab, show_disabled);
        if show_home_feat {
            apply_actionable(&self.home, has_tab, show_disabled);
        } else {
            self.home.set_visible(false);
        }
        apply_actionable(&self.tab_tools, has_tab, show_disabled);
        use gtk4::gio::prelude::ActionMapExt;
        use gtk4::glib::object::Cast;
        if let Some(action) = shell.window().lookup_action("back") {
            if let Some(a) = action.downcast_ref::<gio::SimpleAction>() {
                a.set_enabled(can_back);
            }
        }
        if let Some(action) = shell.window().lookup_action("forward") {
            if let Some(a) = action.downcast_ref::<gio::SimpleAction>() {
                a.set_enabled(can_fwd);
            }
        }
        if loading {
            self.reload.set_icon_name("process-stop-symbolic");
            self.reload.set_action_name(Some("win.stop"));
            self.reload.set_tooltip_text(Some("Stop"));
        } else {
            self.reload.set_icon_name("view-refresh-symbolic");
            self.reload.set_action_name(Some("win.reload"));
            self.reload.set_tooltip_text(Some("Reload"));
        }
        crate::features::asx_safety::refresh_incognito_foot(shell);
    }
}

/// Hide when idle (default), or keep visible but greyed when
/// `features.show_inactive_chrome` is on.
pub(crate) fn apply_actionable(w: &impl IsA<gtk::Widget>, can: bool, show_disabled: bool) {
    if show_disabled {
        w.set_visible(true);
        w.set_sensitive(can);
    } else {
        w.set_visible(can);
        w.set_sensitive(can);
    }
}

/// Process-local session start (first uptime label = window chrome up).
static SESSION_STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn format_uptime(elapsed: std::time::Duration) -> String {
    let secs = elapsed.as_secs();
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

/// Foot session timer — place two notches right of the scorpion.
pub(crate) fn session_uptime_label() -> gtk::Label {
    let uptime = gtk::Label::new(Some("00:00:00"));
    uptime.add_css_class("nav-uptime");
    uptime.add_css_class("foot-uptime");
    uptime.set_valign(gtk::Align::Center);
    uptime.set_margin_start(4);
    uptime.set_margin_end(6);
    uptime.set_tooltip_text(Some("Time in ASX Satellite this session"));
    uptime.update_property(&[gtk::accessible::Property::Label(
        "Session time in ASX Satellite",
    )]);
    let started = SESSION_STARTED.get_or_init(std::time::Instant::now);
    let weak_label = uptime.downgrade();
    glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
        let Some(label) = weak_label.upgrade() else {
            return glib::ControlFlow::Break;
        };
        label.set_text(&format_uptime(started.elapsed()));
        glib::ControlFlow::Continue
    });
    uptime
}

#[cfg(test)]
mod tests {
    use super::{UnderDialog, format_uptime, under_dialog};

    #[test]
    fn session_uptime_formats_hh_mm_ss() {
        assert_eq!(format_uptime(std::time::Duration::from_secs(0)), "00:00:00");
        assert_eq!(format_uptime(std::time::Duration::from_secs(65)), "00:01:05");
        assert_eq!(
            format_uptime(std::time::Duration::from_secs(3661)),
            "01:01:01"
        );
    }

    #[test]
    fn a_dialog_keeps_the_window_shortcuts_to_itself() {
        for action in [
            "win.new-tab",
            "win.palette",
            "win.reopen-tab",
            "win.focus-field",
            "win.settings",
            "win.escape",
            "win.show-downloads",
        ] {
            assert_eq!(under_dialog(action), UnderDialog::Pass, "{action}");
        }
        assert_eq!(under_dialog("win.close-tab"), UnderDialog::CloseDialog);
        assert_eq!(under_dialog("win.quit"), UnderDialog::Run);
        assert_eq!(under_dialog("win.restart"), UnderDialog::Run);
    }
}
