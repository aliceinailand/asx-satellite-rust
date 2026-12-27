//! The features lane: the ad blocker, hide anything, reading mode, hard
//! reload and the inspector's element picker, the History / Bookmarks /
//! Downloads panels, the General / Tabs / Appearance / Privacy / Extensions /
//! Updates settings pages, and the update check.
//!
//! Everything hangs off two hooks: [`register`] (once, from
//! `actions::register_lanes`) and [`page_created`] (every tab's page, before
//! its first load — pages made later included).

pub mod asx_a11y;
pub mod asx_agent_registry;
pub mod asx_ai_routing;
pub mod asx_activity;
pub mod asx_chrome;
pub mod asx_constitution;
pub mod asx_disclaimer;
pub mod asx_fms;
pub mod asx_settings_chrome;
pub mod asx_flags;
pub mod asx_rtl_tabs;
pub mod asx_games;
pub mod asx_nav_policy;
pub mod asx_pdf_viewer;
pub mod asx_clear_urls;
pub mod asx_connectivity;
pub mod asx_container_activity;
pub mod asx_container_lock;
pub mod asx_construct;
pub mod asx_resources;
pub mod asx_content;
pub mod asx_crash_report;
pub mod asx_face_events;
pub mod asx_dark_reader;
pub mod asx_deep_thought;
pub mod asx_file_drop;
pub mod asx_single_instance;
pub mod asx_find;
pub mod asx_reason;
pub mod asx_restore_load;
pub mod asx_voice;
pub mod asx_newtab;
pub mod asx_notes;
pub mod asx_notify;
pub mod asx_notifications;
pub mod asx_reading_list;
pub mod asx_star_system;
pub mod asx_stars;
pub mod asx_safety;
pub mod asx_screenshot;
pub mod asx_page_actions;
pub mod asx_scorpion_review;
pub mod asx_scroll_arrows;
pub mod asx_tooltips;
pub mod asx_sessions;
pub mod asx_domain_info;
pub mod asx_links;
pub mod asx_privacy_net;
pub mod asx_session_stats;
pub mod asx_search_pack;
pub mod asx_selection_menu;
pub mod asx_tts;
pub mod asx_tts_invariants;  // State machine tests (no GTK/display needed)
pub mod fms;                 // File Memory System ingest layer
pub mod fms_ui;              // Container Files denotation section
pub mod tab_rename;          // Tab custom title + undo/restore
pub mod power_state;         // Tab lifecycle and power management (Wave 2)
pub mod dnd;                 // Drag-and-drop file handling (Wave 2)
pub mod memory_monitor;      // Real-time memory display + leak detection
pub mod auto_optimize;       // RAM-based auto-configuration heuristic
pub mod telemetry_compress;  // Telemetry compression (zstd) + encoding (base64)
pub mod clipboard;           // System clipboard integration (arboard)
pub mod alison_panel;
pub mod asx_summarize;
pub mod asx_speculative;
pub mod asx_splash;
pub mod asx_text_panel;
pub mod asx_vimium;
pub mod asx_waf;
pub mod asx_warp;
pub mod asx_workspace;
pub mod asx_youtube;
pub mod curtain;
pub mod feedback;
pub mod heartbeat;
pub mod palette_theme;

pub mod panels;
pub mod reader;
pub mod reading_level;
pub mod settings;
pub mod shield;
pub mod updates;
pub mod zoom;

pub(crate) use copper_shell_core::{format, util};
mod selftest;
mod ui;

use crate::actions::{Command, register_action, register_command};
use crate::platform::Gtk;
use crate::shell::{GtkShell, Shell};
use copper_core::TabId;
use copper_core::settings::keys;
use copper_engine::{LoadState, PageEvent, PageView};
use copper_engine_webkitgtk::WebKitPage;
use glib::object::ObjectExt;
use gtk4::gio;
use gtk4::prelude::*;
use webkit6::prelude::*;

/// Called once from `actions::register_lanes`.
pub fn register(shell: &Shell) {
    ui::install_css();
    shield::register(shell);
    curtain::register(shell);
    panels::register(shell);
    settings::register(shell);
    updates::register(shell);
    asx_workspace::register(shell);
    asx_agent_registry::register(shell);
    asx_safety::register(shell);
    asx_sessions::register(shell);
    asx_content::register(shell);
    asx_find::register(shell);
    asx_screenshot::register(shell);
    asx_page_actions::register(shell);
    asx_notes::register(shell);
    asx_notify::register(shell);
    asx_notifications::register(shell);
    asx_reading_list::register(shell);
    asx_star_system::register(shell);
    asx_activity::register(shell);
    asx_container_activity::register(shell);
    asx_session_stats::register(shell);
    asx_tts::register(shell);
    asx_a11y::register(shell);
    asx_tooltips::apply_preference(shell);
    asx_links::register(shell);
    asx_construct::register(shell);
    asx_summarize::register(shell);
    asx_deep_thought::register(shell);
    asx_reason::register(shell);
    asx_search_pack::register(shell);
    asx_connectivity::register(shell);
    asx_clear_urls::register(shell);
    asx_chrome::register(shell);
    asx_scorpion_review::startup_verify_chain();
    asx_resources::register(shell);
    asx_flags::register(shell);
    asx_games::register(shell);
    asx_nav_policy::register(shell);
    asx_speculative::register(shell);
    asx_dark_reader::register(shell);
    asx_newtab::register(shell);
    asx_vimium::register(shell);
    asx_warp::register(shell);
    asx_waf::register(shell);
    asx_youtube::register(shell);
    asx_file_drop::register(shell);
    asx_crash_report::register(shell);
    crate::window::tabs::watch_focus(shell);
    // Drive idle sleep from RAM heuristics when the user has not set sleep.after.
    if shell.settings().number(keys::SLEEP_AFTER).is_none() {
        let hibernate_ms = auto_optimize::auto_configure().hibernate_after_ms as f64 / 1000.0;
        shell.update_settings(|st| {
            st.set(keys::SLEEP_AFTER, hibernate_ms);
        });
    }
    asx_text_panel::register(shell);
    crate::window::tab_rendezvous::start(shell);
    page_actions(shell);
    // Every page made from now on; then the pages that exist already (none
    // in practice: the session's first page is made after the lanes
    // register).
    shell.on_page_created(page_created);
    let pages: Vec<(TabId, WebKitPage)> = shell
        .pages_map()
        .borrow()
        .iter()
        .map(|(id, slot)| (id.clone(), slot.page.clone()))
        .collect();
    for (id, page) in pages {
        page_created(shell, &id, &page);
    }
    selftest::maybe_start(shell);
}

/// The downloads door, for the column's foot and the end of the tab row
/// (Mac `DownloadsDoor`, `docs/downloads.md`): hidden until something
/// downloads, then a ring, a check, a dot. Click for the Downloads panel.
pub fn door(shell: &Shell) -> gtk4::Widget {
    panels::downloads::door(shell)
}

/// Active-container scorpion mark tinted by connectivity (green/red/orange).
pub fn connectivity_indicator(shell: &Shell) -> gtk4::Widget {
    asx_connectivity::active_mark(shell)
}

/// A tab's page was just made, before its first load: it gets the block
/// list (now, or when the list is ready), the hidden-element style sheets
/// and the picker, and its events are watched for the picker's messages and
/// for leaving reading mode.
pub fn page_created(shell: &Shell, id: &TabId, page: &WebKitPage) {
    // TODO(asx): lazy-load UserScript — inject DocumentStart script that sets
    // loading="lazy" on <img>/<iframe> and preload="none" on <video>/<audio>
    // when a Settings "Lazy Load Tab" toggle is on (next ship after hibernation).
    shield::protect(shell, page);
    curtain::dress(shell, id, page);
    asx_clear_urls::dress(shell, page);
    // After ClearURLs so dirty-URL rewrites win; sets YouTube autoplay policies.
    asx_youtube::dress(shell, page);
    // file:// allow-list + optional ASX_DEBUG_WEB (legacy COPPER_DEBUG_WEB) — after ClearURLs/YouTube
    // so those handlers still see navigations they rewrite first.
    asx_nav_policy::dress(shell, page);
    asx_pdf_viewer::dress(shell, page);
    asx_file_drop::dress(shell, page);
    asx_scroll_arrows::dress(shell, id, page);
    asx_dark_reader::dress(shell, id, page);
    asx_a11y::dress(shell, id, page);
    asx_speculative::on_page_created(shell, id, page);
    asx_session_stats::on_page_created(shell, id, page);
    asx_newtab::dress(shell, id, page);
    asx_chrome::dress(shell, id, page);
    asx_flags::dress(shell, id, page);
    asx_rtl_tabs::dress_page_force_rtl(shell, page);
    asx_games::dress(shell, id, page);
    asx_notify::dress(shell, id, page);
    asx_newtab::maybe_fill(shell, id);
    asx_warp::dress(shell, id, page);
    wire_page_context_menu(shell, page);
    reader::forget(id);
    let mut events = page.events();
    let weak = shell.downgrade();
    let tab = id.clone();
    // Weak: holding the view would keep a closed tab's page alive.
    let mine = page.widget().downgrade();
    let page_id = page.page_id();
    glib::spawn_future_local(async move {
        while let Some(ev) = events.next().await {
            let Some(shell) = weak.upgrade() else { break };
            // The tab may have a newer page (after a crash or a sleep);
            // this one's events no longer speak for it.
            let current = shell.slot(&tab).map(|s| s.page.widget());
            let Some(view) = mine.upgrade() else { break };
            if current.as_ref() != Some(&view) {
                break;
            }
            match ev {
                PageEvent::ScriptMessage { name, body } if name == curtain::HANDLER => {
                    curtain::message(&shell, &tab, &body);
                }
                PageEvent::ScriptMessage { name, body }
                    if name == asx_newtab::HANDLER =>
                {
                    asx_newtab::on_drag_message(&shell, &body);
                }
                PageEvent::ScriptMessage { name, body }
                    if name == asx_chrome::HANDLER =>
                {
                    asx_chrome::on_message(&shell, &body);
                }
                PageEvent::ScriptMessage { name, body }
                    if name == asx_games::HANDLER =>
                {
                    asx_games::on_message(&shell, &body);
                }
                PageEvent::ScriptMessage { name, body }
                    if name == asx_notify::HANDLER =>
                {
                    asx_notify::on_message(&shell, &body);
                }
                PageEvent::ScriptMessage { name, body }
                    if name == asx_flags::HANDLER =>
                {
                    asx_flags::on_message(&shell, &body);
                }
                PageEvent::ScriptMessage { name, body }
                    if name == asx_scroll_arrows::HANDLER =>
                {
                    asx_scroll_arrows::on_message(&shell, &tab, &body);
                }
                PageEvent::Title(_) => {
                    // Keep user custom titles sticky across page `<title>` updates.
                    tab_rename::reapply_if_custom(&shell, &tab);
                }
                PageEvent::Load(LoadState::Started { .. }) => reader::forget(&tab),
                PageEvent::Load(LoadState::Committed { url, .. }) => {
                    curtain::navigated(&shell, &tab);
                    panels::page_moved(&shell, &tab);
                    asx_dark_reader::on_navigated(&shell, &tab);
                    asx_a11y::on_navigated(&shell, &tab);
                    // Known WAF-blocked domains: offer system browser early.
                    asx_waf::on_navigated(&shell, &tab);
                    asx_games::on_navigated(&shell, &tab);
                    asx_container_activity::on_navigated(&shell, &tab, url.as_deref());
                    if url.as_deref().is_some_and(asx_youtube::is_youtube_url) {
                        asx_session_stats::refresh_memory_exemptions(&shell);
                    }
                    // Ordinary navigation success must NOT force CheckConnectivity.
                }
                PageEvent::Load(LoadState::Finished { .. }) => {
                    asx_speculative::record_visit(&shell, &tab);
                    crate::window::tabs::restore_scroll_if_waking(&shell, &tab);
                    asx_a11y::on_load_finished(&shell, &tab);
                    if let Some(page) = shell.ensure_page(&tab) {
                        asx_waf::on_load_finished(&shell, &tab, &page);
                        asx_session_stats::on_load_finished(&shell, &tab, &page);
                    }
                }
                PageEvent::Load(LoadState::Failed {
                    error,
                    cancelled,
                    ..
                }) => {
                    asx_connectivity::on_load_failed(cancelled, &error);
                }
                _ => {}
            }
        }
        // The page went (closed, slept, crashed and replaced).
        curtain::page_gone::<Gtk>(page_id);
        if let Some(shell) = weak.upgrade()
            && shell.slot(&tab).is_none()
        {
            reader::forget(&tab);
        }
    });
}

/// Hard reload (Ctrl+Shift+R), reading mode (Ctrl+Alt+R), the inspector's
/// element picker (Ctrl+Shift+I). The first and last replace the shell's
/// plain versions with the Mac's (a line saying what happened; the picker
/// armed rather than only the inspector shown).
fn page_actions(shell: &Shell) {
    register_action(shell, "hard-reload", &[], hard_reload);
    register_action(shell, "inspector", &[], inspect_element);
    register_action(shell, "reader", &["<Control><Alt>r"], reader::toggle);
    let has_page = |s: &Shell| s.active_id().is_some();
    register_command(
        shell,
        Command::new(
            "hard-reload",
            "Hard Reload",
            "view-refresh-symbolic",
            hard_reload,
        )
        .shortcut("Ctrl+Shift+R")
        .when(has_page),
    );
    register_command(
        shell,
        Command::new(
            "reader",
            "Reading Mode",
            "view-reader-symbolic",
            reader::toggle,
        )
        .shortcut("Ctrl+Alt+R")
        .when(has_page),
    );
    register_command(
        shell,
        Command::new(
            "inspect",
            "Inspect Element",
            "system-search-symbolic",
            inspect_element,
        )
        .shortcut("Ctrl+Shift+I")
        .when(has_page),
    );
    // Reading Mode: header strip next to Aa. View Source / Screenshot / Dark
    // Mode stay on the page context menu. Hamburger retired.
}

/// Page WebView right-click: stock edit actions + ASX page tools, then
/// **Inspect Element** and **View Source** pinned at the absolute bottom.
/// Stock "Download Linked File" → **Download Tab** (HTML/MHTML/PDF/MD/TXT).
/// Save Image As always forces the chooser (Feature 25).
fn wire_page_context_menu(shell: &Shell, page: &WebKitPage) {
    let widget = page.widget();
    let Some(view) = widget.downcast_ref::<webkit6::WebView>() else {
        return;
    };
    let weak = shell.downgrade();
    view.connect_context_menu(move |_v, menu, hit| {
        let Some(s) = weak.upgrade() else {
            return false;
        };
        ensure_download_tab_and_save_as(&s, menu, hit);
        asx_selection_menu::append_context_items(&s, menu, hit);
        ensure_page_context_items(&s, menu);
        false
    });
}

fn ensure_download_tab_and_save_as(
    shell: &Shell,
    menu: &webkit6::ContextMenu,
    hit: &webkit6::HitTestResult,
) {
    // Drop stock Download* — Download Linked File becomes Download Tab below.
    let snapshot: Vec<_> = (0..menu.n_items())
        .filter_map(|i| menu.item_at_position(i))
        .collect();
    for item in snapshot {
        match item.stock_action() {
            webkit6::ContextMenuAction::DownloadLinkToDisk
            | webkit6::ContextMenuAction::DownloadImageToDisk
            | webkit6::ContextMenuAction::DownloadVideoToDisk
            | webkit6::ContextMenuAction::DownloadAudioToDisk => {
                menu.remove(&item);
            }
            _ => {}
        }
    }

    // Always offer Download Tab (export the current page), not only on links.
    if asx_safety::feature_on(shell, keys::FEATURE_EXPORT_AS) {
        let sub = webkit6::ContextMenu::new();
        for (action, label) in [
            ("export-html", "HTML"),
            ("export-mhtml", "MHTML"),
            ("export-pdf", "PDF"),
            ("export-md", "MD"),
            ("export-txt", "TXT"),
        ] {
            if let Some(a) = shell.window().lookup_action(action) {
                sub.append(&webkit6::ContextMenuItem::from_gaction(&a, label, None));
            }
        }
        if sub.n_items() > 0 {
            menu.append(&webkit6::ContextMenuItem::with_submenu("Download Tab", &sub));
        }
    }

    let image = hit.image_uri().map(|u| u.to_string());
    if let Some(url) = image.filter(|u| !u.is_empty()) {
        let item = webkit6::ContextMenuItem::from_gaction(
            &ensure_save_as_action(shell, "save-image-as", url),
            "Save Image As",
            None,
        );
        menu.append(&item);
    }
}

fn ensure_save_as_action(shell: &Shell, name: &str, url: String) -> gio::SimpleAction {
    // Replace any prior action with this URL so the menu item hits the right target.
    let win = shell.window();
    win.remove_action(name);
    let action = gio::SimpleAction::new(name, None);
    let weak = shell.downgrade();
    action.connect_activate(move |_, _| {
        if let Some(s) = weak.upgrade() {
            s.downloads().start_save_as(&s, &url);
        }
    });
    win.add_action(&action);
    action
}

fn ensure_page_context_items(shell: &Shell, menu: &webkit6::ContextMenu) {
    let mut present = std::collections::HashSet::<String>::new();
    let mut inspect_item: Option<webkit6::ContextMenuItem> = None;

    // Snapshot first — remove() shifts indices.
    let snapshot: Vec<_> = (0..menu.n_items())
        .filter_map(|i| menu.item_at_position(i))
        .collect();
    for item in snapshot {
        if item.stock_action() == webkit6::ContextMenuAction::InspectElement {
            inspect_item = Some(item.clone());
            menu.remove(&item);
            continue;
        }
        if let Some(action) = item.gaction() {
            let name = action.name().as_str().to_string();
            // Drop any prior View Source so we can re-append at the bottom.
            if name == "view-source" {
                menu.remove(&item);
                continue;
            }
            present.insert(name);
        }
    }

    // ASX page tools (View Source is reserved for the bottom pair).
    let mut extras: Vec<(&str, String)> = Vec::new();
    if asx_safety::feature_on(shell, keys::FEATURE_DARK_READER) {
        extras.push((
            "dark-reader-toggle-site",
            asx_dark_reader::menu_label_for_active(shell).to_string(),
        ));
    }
    if asx_screenshot::screenshot_enabled(shell) {
        extras.push(("screenshot", "Screenshot".to_string()));
    }
    extras.push(("save-page", "Save Page".to_string()));
    extras.push(("reader", "Reading Mode".to_string()));
    extras.push(("extract-links", "Extract Links".to_string()));
    if asx_session_stats::active_has_sitemap(shell) {
        extras.push(("view-sitemap", "View Sitemap".to_string()));
    }
    if asx_safety::feature_on(shell, keys::FEATURE_SUMMARIZE) {
        extras.push(("summarize-page", "Summarize".to_string()));
    }

    let mut tools_sep = false;
    for (name, label) in extras {
        if present.contains(name) {
            continue;
        }
        let Some(action) = shell.window().lookup_action(name) else {
            continue;
        };
        if !tools_sep {
            menu.append(&webkit6::ContextMenuItem::new_separator());
            tools_sep = true;
        }
        menu.append(&webkit6::ContextMenuItem::from_gaction(
            &action, &label, None,
        ));
    }

    // Bottom: Inspect Element, then View Source underneath.
    menu.append(&webkit6::ContextMenuItem::new_separator());
    if let Some(item) = inspect_item {
        menu.append(&item);
    } else {
        menu.append(&webkit6::ContextMenuItem::from_stock_action(
            webkit6::ContextMenuAction::InspectElement,
        ));
    }
    if asx_safety::feature_on(shell, keys::FEATURE_VIEW_SOURCE) {
        if let Some(action) = shell.window().lookup_action("view-source") {
            menu.append(&webkit6::ContextMenuItem::from_gaction(
                &action,
                "View Source",
                None,
            ));
        }
    }
}

/// Ctrl+Shift+R: this site's caches go, then the page loads from the network.
fn hard_reload(shell: &Shell) {
    if shell.active_id().is_none() {
        return;
    }
    shell.toast("Cache cleared — reloading");
    shell.hard_reload_active();
}

/// Ctrl+Shift+I: the Web Inspector, ready to pick an element. A sleeping
/// tab is woken first (inspecting it would otherwise open the inspector on
/// an empty page).
///
/// The Mac arms the picker through WebKit's private `_inspector`; WebKitGTK
/// has no way in (its inspector front end is a bare `WebKitWebViewBase`,
/// with no script or input API), so the inspector opens and the line says
/// how to pick: its own Ctrl+Shift+C, or Inspect Element on the page's
/// right-click menu — the Mac's own fallback words.
fn inspect_element(shell: &Shell) {
    let Some(id) = shell.active_id() else { return };
    let Some(page) = shell.ensure_page(&id) else {
        return;
    };
    page.show_inspector();
    shell.toast("Pick with Ctrl+Shift+C, or Right-click › Inspect Element");
}
