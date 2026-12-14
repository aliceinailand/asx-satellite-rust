//! Save dialog + load into a new container / current / new window.

use super::store::{self, NamedSession};
use crate::features::asx_safety;
use crate::shell::{GtkShell, Shell};
use copper_core::OpenOptions;
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// How Open Container places tabs into the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadTarget {
    /// New container named after the session (same-process).
    NewContainer,
    /// Replace current container tabs (after confirm + autosave).
    ReplaceCurrent,
    /// Append into the current container (skip URL duplicates).
    AppendCurrent,
}



/// Ask for a container name, then save the current Form (properties + tabs).
pub fn prompt_save(shell: &Shell, close_after: bool) {
    let dialog = adw::AlertDialog::new(
        Some("Save Container"),
        Some("Save this container’s properties and tabs so you can reopen the whole Form later."),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("save", "Save");
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");

    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("e.g. ChatGPT Research"));
    entry.set_activates_default(true);
    // Prefill from current container name.
    let prefill = shell.browser().current_space().name.clone();
    entry.set_text(&prefill);
    entry.select_region(0, -1);

    let close_check = gtk::CheckButton::with_label("Close tabs after saving (keeps container)");
    close_check.set_active(close_after);

    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 8);
    box_.set_margin_top(8);
    box_.append(&entry);
    box_.append(&close_check);
    dialog.set_extra_child(Some(&box_));

    let weak = shell.downgrade();
    dialog.connect_response(None, move |d, response| {
        if response != "save" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        let name = entry.text().trim().to_string();
        if name.is_empty() {
            s.toast("Give the container a name");
            return;
        }
        let close = close_check.is_active();
        let session = store::from_shell(&s, &name);
        // Full Form snapshot — tabs optional (empty Form still saves properties).
        match store::save(&session) {
            Ok(_) => {
                s.toast(&format!(
                    "Saved container “{}” ({} tabs + properties)",
                    session.name,
                    session.tabs.len()
                ));
                if close {
                    close_current_container_tabs(&s);
                }
            }
            Err(e) => s.toast(&format!("Save failed: {e}")),
        }
        let _ = d;
    });
    dialog.present(Some(shell.window()));
}

fn close_current_container_tabs(shell: &Shell) {
    let ids: Vec<_> = {
        let b = shell.browser();
        let space = b.current_space_id().to_string();
        b.row(&space)
            .into_iter()
            .filter(|t| !t.is_pinned() && !t.private)
            .map(|t| t.id.clone())
            .collect()
    };
    for id in ids {
        shell.close_force(&id);
    }
}

/// Open a named session. Background tabs sleep when Startup Hibernation is on
/// (set `sleeping` before flush so WebViews are never created).
pub fn load_session(shell: &Shell, session: &NamedSession, into_current: bool) {
    let target = if into_current {
        LoadTarget::AppendCurrent
    } else {
        LoadTarget::NewContainer
    };
    load_session_at(shell, session, target);
}

/// Apply saved Form properties onto a live container (New / Replace only).
fn apply_form(shell: &Shell, space_id: &str, session: &NamedSession) {
    let form = &session.form;
    shell.rename_space(space_id, &session.name);
    shell.with_browser(|b| {
        b.update_space(space_id, |s| {
            s.hue = form.hue;
            s.icon = form.icon.clone();
            s.theme = form.theme.clone();
            if let Some(lr) = &form.ledger_root {
                s.ledger_root = lr.clone();
            }
            if let Some(oc) = form.ops_ceiling {
                s.ops_ceiling = oc;
            }
            if !form.extra.is_empty() {
                s.extra = form.extra.clone();
            }
        });
    });
    // Profile / Incognito / VPN go through shell helpers (page recycle / proxy).
    shell.set_space_profile(space_id, form.profile.as_deref());
    shell.set_space_incognito(space_id, form.incognito);
    shell.set_space_vpn(space_id, form.vpn_enabled);
}

/// Load with an explicit placement target.
/// New Container / Replace Current restore the **full Form** (properties + tabs).
/// Append only merges tabs into the current Form (does not overwrite properties).
pub fn load_session_at(shell: &Shell, session: &NamedSession, target: LoadTarget) {
    if target == LoadTarget::ReplaceCurrent {
        // Close non-pinned tabs in the current container only.
        let ids: Vec<_> = {
            let b = shell.browser();
            let space = b.current_space_id().to_string();
            b.row(&space)
                .into_iter()
                .filter(|t| !t.is_pinned() && !t.private)
                .map(|t| t.id.clone())
                .collect()
        };
        for id in ids {
            shell.close_force(&id);
        }
    }

    let space_id = match target {
        LoadTarget::NewContainer => {
            let id = shell.add_space(&session.name);
            shell.switch_space(&id);
            apply_form(shell, &id, session);
            Some(id)
        }
        LoadTarget::ReplaceCurrent => {
            let id = shell.browser().current_space_id().to_string();
            apply_form(shell, &id, session);
            Some(id)
        }
        LoadTarget::AppendCurrent => None,
    };

    let skip_dupes = matches!(target, LoadTarget::AppendCurrent);
    let open_urls: std::collections::HashSet<String> = if skip_dupes {
        shell
            .browser()
            .all_tabs()
            .filter(|t| !t.private && !t.incognito)
            .map(|t| store::normalize_url(&t.url))
            .collect()
    } else {
        std::collections::HashSet::new()
    };

    let restore_mode = crate::features::asx_restore_load::mode(shell);
    let mut to_open: Vec<&store::SessionTab> = Vec::new();
    let mut skipped = 0usize;
    for tab in &session.tabs {
        let key = store::normalize_url(&tab.url);
        if skip_dupes && open_urls.contains(&key) {
            skipped += 1;
            continue;
        }
        if tab.url.is_empty() || tab.url == "about:blank" {
            continue;
        }
        to_open.push(tab);
    }

    // Speculative warm-up: DIY DNS for session hosts + top visit_stats.
    {
        let urls: Vec<String> = to_open.iter().map(|t| t.url.clone()).collect();
        crate::features::asx_speculative::warm_dns_for_urls(shell, &urls);
    }

    if to_open.is_empty() {
        let msg = if skipped > 0 {
            format!("“{}”: all {skipped} tabs already open", session.name)
        } else if matches!(target, LoadTarget::NewContainer | LoadTarget::ReplaceCurrent) {
            format!("Loaded container “{}” (properties only)", session.name)
        } else {
            format!("“{}”: nothing to open", session.name)
        };
        shell.toast(&msg);
        return;
    }

    // Open inside one with_browser so set_sleeping runs before flush/ensure_page.
    let (added, first_id, hibernated) = shell.with_browser(|b| {
        let space = space_id.clone().or_else(|| Some(b.current_space_id().to_string()));
        let mut first: Option<copper_core::TabId> = None;
        let mut n = 0usize;
        let mut hib_n = 0usize;
        let active_i = 0usize; // first opened is selected
        for (i, tab) in to_open.iter().enumerate() {
            let id = b.open_tab(
                &tab.url,
                OpenOptions {
                    title: tab.title.clone(),
                    space: space.clone(),
                    // First tab is selected so it wakes; rest stay background.
                    foreground: i == 0,
                    at_end: true,
                    ..Default::default()
                },
            );
            if let Some(g) = tab.group.as_deref() {
                let _ = b.set_group(&id, Some(g));
            }
            if tab.pinned {
                let _ = b.pin(&id, None);
            }
            if crate::features::asx_restore_load::should_hibernate(restore_mode, i, active_i) {
                let _ = b.set_sleeping(&id, true);
                hib_n += 1;
            }
            if i == 0 {
                first = Some(id);
            }
            n += 1;
        }
        (n, first, hib_n)
    });

    // Ensure the first tab is on stage (with_browser already flushed).
    if let Some(id) = first_id {
        let _ = shell.select(&id);
    }

    let hib = if hibernated > 0 {
        format!(", {hibernated} hibernated")
    } else {
        String::new()
    };
    let msg = if skipped > 0 {
        format!(
            "Loaded container “{}”: {added} tabs{hib}, {skipped} already open",
            session.name
        )
    } else {
        format!("Loaded container “{}”: {added} tabs + properties{hib}", session.name)
    };
    shell.toast(&msg);
}

/// Load a session JSON path (named session or WorkingSession-shaped file).
pub fn load_session_path(shell: &Shell, path: &Path, target: LoadTarget) {
    match store::load_any(path) {
        Ok(session) => load_session_at(shell, &session, target),
        Err(e) => shell.toast(&format!("Could not open container: {e}")),
    }
}

/// Spawn a new Satellite process that opens this session (`--asx-session`).
pub fn open_session_new_window(shell: &Shell, path: &Path) {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            shell.toast(&format!("Could not find asx-satellite: {e}"));
            return;
        }
    };
    let arg = format!("--asx-session={}", path.display());
    let mut cmd = std::process::Command::new(&exe);
    cmd.arg(&arg);
    // Keep the ASX world so chrome/profile stay Satellite.
    if std::env::var_os("COPPER_WORLD").is_none() {
        cmd.env("COPPER_WORLD", "asx");
    }
    match cmd.spawn() {
        Ok(_) => shell.toast("Opening container in a new window…"),
        Err(e) => shell.toast(&format!("Spawn failed: {e}")),
    }
}

/// Confirm replace, then load into the current container.
pub fn confirm_replace_then_load(shell: &Shell, session: &NamedSession) {
    let n_open = {
        let b = shell.browser();
        let space = b.current_space_id().to_string();
        b.row(&space)
            .into_iter()
            .filter(|t| !t.is_pinned() && !t.private)
            .count()
    };
    let dialog = adw::AlertDialog::new(
        Some("Replace open tabs?"),
        Some(&format!(
            "Replace {n_open} open tab(s) with “{}” ({} tabs)? Current tabs are autosaved first.",
            session.name,
            session.tabs.len()
        )),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("replace", "Replace");
    dialog.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let weak = shell.downgrade();
    let session = session.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "replace" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        asx_safety::snapshot_now(&s);
        asx_safety::write_default_now(&s);
        load_session_at(&s, &session, LoadTarget::ReplaceCurrent);
    });
    dialog.present(Some(shell.window()));
}

/// Path on disk for a named session slug (for `--asx-session` / new window).
pub fn session_file_path(slug: &str) -> PathBuf {
    store::sessions_dir().join(format!("{slug}.json"))
}

/// Merge session B into A (A primary). B is not deleted.
pub fn merge_sessions(shell: &Shell, a_slug: &str, b_slug: &str) {
    let Ok(mut a) = store::load(a_slug) else {
        shell.toast("Could not read primary container");
        return;
    };
    let Ok(b) = store::load(b_slug) else {
        shell.toast("Could not read container to merge");
        return;
    };
    let mut seen: std::collections::HashSet<String> = a
        .tabs
        .iter()
        .map(|t| store::normalize_url(&t.url))
        .collect();
    let mut added = 0usize;
    let mut skipped = 0usize;
    for t in b.tabs {
        let key = store::normalize_url(&t.url);
        if seen.contains(&key) {
            skipped += 1;
            continue;
        }
        seen.insert(key);
        a.tabs.push(t);
        added += 1;
    }
    a.revision = a.revision.saturating_add(1);
    a.modified = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".into());
    match store::save(&a) {
        Ok(_) => shell.toast(&format!("Merged: {added} added, {skipped} skipped.")),
        Err(e) => shell.toast(&format!("Merge failed: {e}")),
    }
}

/// Sidebar sessions section — rebuilds into a holder box when asked.
pub fn register_sidebar_hook(shell: &Shell) {
    // Expose list via a command for now; full sidebar chrome lands with
    // column integration. Palette/command is enough for Phase 2 ship.
    crate::actions::register_command(
        shell,
        crate::actions::Command::new(
            "list-sessions",
            "Containers",
            "view-list-symbolic",
            |s| show_sessions_popover(s),
        ),
    );
    crate::actions::register_command(
        shell,
        crate::actions::Command::new(
            "open-session",
            "Open Container",
            "document-open-symbolic",
            |s| show_open_session_dialog(s),
        ),
    );
    crate::actions::register_command(
        shell,
        crate::actions::Command::new(
            "merge-sessions",
            "Merge Two Most Recent Containers",
            "object-select-symbolic",
            |s| {
                let list = store::list();
                if list.len() < 2 {
                    s.toast("Need at least two saved containers to merge");
                    return;
                }
                merge_sessions(s, &list[0].slug, &list[1].slug);
            },
        ),
    );
}

/// Entries shown in the Open Container picker (named + autosave default).
#[derive(Clone)]
struct PickerEntry {
    label: String,
    subtitle: String,
    path: PathBuf,
    session: NamedSession,
}

fn picker_entries() -> Vec<PickerEntry> {
    let mut out = Vec::new();
    // Autosave default first when present.
    let default = asx_safety::default_path();
    if default.is_file()
        && let Ok(session) = store::load_any(&default)
    {
        out.push(PickerEntry {
            label: format!("Last container ({})", session.name),
            subtitle: format!("{} tabs · autosave/default.json", session.tabs.len()),
            path: default,
            session,
        });
    }
    for s in store::list() {
        let path = session_file_path(&s.slug);
        out.push(PickerEntry {
            label: s.name.clone(),
            subtitle: format!("{} tabs", s.tabs.len()),
            path,
            session: s,
        });
    }
    out
}

/// Open Container picker (dialog with New Window / Open Here / Append per row).
pub fn show_open_session_dialog(shell: &Shell) {
    let entries = picker_entries();
    let dialog = adw::AlertDialog::new(
        Some("Open Container"),
        if entries.is_empty() {
            Some("No saved containers yet. Each open container autosaves automatically.")
        } else {
            Some("New Window opens another Satellite. Open Here replaces this container. Append keeps current tabs.")
        },
    );
    dialog.add_response("close", "Close");
    dialog.set_close_response("close");

    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 8);
    box_.set_margin_top(4);

    let browse = gtk::Button::with_label("Open file");
    browse.add_css_class("pill");
    browse.set_halign(gtk::Align::Start);
    let weak = shell.downgrade();
    let dialog_w = dialog.downgrade();
    browse.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            open_session_file_dialog(&s);
        }
        if let Some(d) = dialog_w.upgrade() {
            d.close();
        }
    });
    box_.append(&browse);

    if !entries.is_empty() {
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        for entry in entries {
            let row = adw::ActionRow::new();
            row.set_title(&entry.label);
            row.set_subtitle(&entry.subtitle);

            let new_win = gtk::Button::from_icon_name("window-new-symbolic");
            new_win.add_css_class("flat");
            new_win.set_tooltip_text(Some("Open in new window (default)"));
            let here = gtk::Button::from_icon_name("document-open-symbolic");
            here.add_css_class("flat");
            here.set_tooltip_text(Some("Open here (replace)…"));
            let append = gtk::Button::from_icon_name("list-add-symbolic");
            append.add_css_class("flat");
            append.set_tooltip_text(Some("Append into this container"));

            let weak = shell.downgrade();
            let path = entry.path.clone();
            let dialog_w = dialog.downgrade();
            new_win.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    open_session_new_window(&s, &path);
                }
                if let Some(d) = dialog_w.upgrade() {
                    d.close();
                }
            });

            let weak = shell.downgrade();
            let session = entry.session.clone();
            let dialog_w = dialog.downgrade();
            here.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    confirm_replace_then_load(&s, &session);
                }
                if let Some(d) = dialog_w.upgrade() {
                    d.close();
                }
            });

            let weak = shell.downgrade();
            let session = entry.session.clone();
            let dialog_w = dialog.downgrade();
            append.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    load_session_at(&s, &session, LoadTarget::AppendCurrent);
                }
                if let Some(d) = dialog_w.upgrade() {
                    d.close();
                }
            });

            // Double-activate row → new window.
            let weak = shell.downgrade();
            let path = entry.path.clone();
            let dialog_w = dialog.downgrade();
            row.connect_activated(move |_| {
                if let Some(s) = weak.upgrade() {
                    open_session_new_window(&s, &path);
                }
                if let Some(d) = dialog_w.upgrade() {
                    d.close();
                }
            });

            row.add_suffix(&new_win);
            row.add_suffix(&here);
            row.add_suffix(&append);
            row.set_activatable(true);
            list.append(&row);
        }
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_min_content_height(200);
        scroll.set_max_content_height(360);
        scroll.set_child(Some(&list));
        box_.append(&scroll);
    }

    dialog.set_extra_child(Some(&box_));
    dialog.present(Some(shell.window()));
}

/// FileDialog to open any `.json` session snapshot.
fn open_session_file_dialog(shell: &Shell) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Open Container File");
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Container JSON"));
    filter.add_suffix("json");
    filter.add_mime_type("application/json");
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
        // Default: new window for arbitrary files (keeps this window intact).
        open_session_new_window(&s, &path);
    });
}

/// Compact Open Container control for the workspace strip / top bar (popover).
pub fn open_session_button(shell: &Shell) -> gtk::MenuButton {
    let btn = gtk::MenuButton::new();
    btn.set_icon_name("document-open-symbolic");
    btn.add_css_class("foot-button");
    btn.add_css_class("flat");
    btn.set_valign(gtk::Align::Center);
    btn.set_tooltip_text(Some(
        "Open Container — new window (default), open here, or append",
    ));
    btn.update_property(&[gtk::accessible::Property::Label("Open Container")]);

    let weak = shell.downgrade();
    btn.set_create_popup_func(move |m| {
        let Some(s) = weak.upgrade() else { return };
        let pop = gtk::Popover::new();
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 4);
        box_.set_margin_top(8);
        box_.set_margin_bottom(8);
        box_.set_margin_start(10);
        box_.set_margin_end(10);

        let title = gtk::Label::new(Some("Open Container"));
        title.add_css_class("heading");
        title.set_xalign(0.0);
        box_.append(&title);
        let hint = gtk::Label::new(Some(
            "New Window · Open Here · Append. Double-click a row for New Window.",
        ));
        hint.add_css_class("caption");
        hint.add_css_class("dim-label");
        hint.set_wrap(true);
        hint.set_max_width_chars(36);
        hint.set_xalign(0.0);
        box_.append(&hint);

        let entries = picker_entries();
        if entries.is_empty() {
            let empty = gtk::Label::new(Some("No saved containers yet."));
            empty.add_css_class("dim-label");
            empty.set_xalign(0.0);
            box_.append(&empty);
        } else {
            let list = gtk::ListBox::new();
            list.add_css_class("boxed-list");
            list.set_selection_mode(gtk::SelectionMode::None);
            for entry in entries.into_iter().take(12) {
                let row = adw::ActionRow::new();
                row.set_title(&entry.label);
                row.set_subtitle(&entry.subtitle);

                let new_win = gtk::Button::from_icon_name("window-new-symbolic");
                new_win.add_css_class("flat");
                new_win.set_tooltip_text(Some("New window"));
                let here = gtk::Button::from_icon_name("document-open-symbolic");
                here.add_css_class("flat");
                here.set_tooltip_text(Some("Open here…"));
                let append = gtk::Button::from_icon_name("list-add-symbolic");
                append.add_css_class("flat");
                append.set_tooltip_text(Some("Append"));

                let weak = s.downgrade();
                let path = entry.path.clone();
                let pop_w = pop.downgrade();
                new_win.connect_clicked(move |_| {
                    if let Some(sh) = weak.upgrade() {
                        open_session_new_window(&sh, &path);
                    }
                    if let Some(p) = pop_w.upgrade() {
                        p.popdown();
                    }
                });
                let weak = s.downgrade();
                let session = entry.session.clone();
                let pop_w = pop.downgrade();
                here.connect_clicked(move |_| {
                    if let Some(sh) = weak.upgrade() {
                        confirm_replace_then_load(&sh, &session);
                    }
                    if let Some(p) = pop_w.upgrade() {
                        p.popdown();
                    }
                });
                let weak = s.downgrade();
                let session = entry.session.clone();
                let pop_w = pop.downgrade();
                append.connect_clicked(move |_| {
                    if let Some(sh) = weak.upgrade() {
                        load_session_at(&sh, &session, LoadTarget::AppendCurrent);
                    }
                    if let Some(p) = pop_w.upgrade() {
                        p.popdown();
                    }
                });
                let weak = s.downgrade();
                let path = entry.path.clone();
                let pop_w = pop.downgrade();
                row.connect_activated(move |_| {
                    if let Some(sh) = weak.upgrade() {
                        open_session_new_window(&sh, &path);
                    }
                    if let Some(p) = pop_w.upgrade() {
                        p.popdown();
                    }
                });
                row.add_suffix(&new_win);
                row.add_suffix(&here);
                row.add_suffix(&append);
                row.set_activatable(true);
                list.append(&row);
            }
            let scroll = gtk::ScrolledWindow::new();
            scroll.set_min_content_height(120);
            scroll.set_max_content_height(280);
            scroll.set_min_content_width(320);
            scroll.set_child(Some(&list));
            box_.append(&scroll);
        }

        let more = gtk::Button::with_label("Open file");
        more.add_css_class("flat");
        more.set_halign(gtk::Align::Start);
        let weak = s.downgrade();
        let pop_w = pop.downgrade();
        more.connect_clicked(move |_| {
            if let Some(sh) = weak.upgrade() {
                open_session_file_dialog(&sh);
            }
            if let Some(p) = pop_w.upgrade() {
                p.popdown();
            }
        });
        box_.append(&more);

        let all = gtk::Button::with_label("All containers");
        all.add_css_class("flat");
        all.set_halign(gtk::Align::Start);
        let weak = s.downgrade();
        let pop_w = pop.downgrade();
        all.connect_clicked(move |_| {
            if let Some(sh) = weak.upgrade() {
                show_open_session_dialog(&sh);
            }
            if let Some(p) = pop_w.upgrade() {
                p.popdown();
            }
        });
        box_.append(&all);

        pop.set_child(Some(&box_));
        m.set_popover(Some(&pop));
    });
    btn
}

fn show_sessions_popover(shell: &Shell) {
    let sessions = store::list();
    let dialog = adw::AlertDialog::new(
        Some("Containers"),
        if sessions.is_empty() {
            Some("No saved containers yet. Open containers autosave on their own.")
        } else {
            Some("Load into a new container, export, or delete.")
        },
    );
    dialog.add_response("close", "Close");
    dialog.set_close_response("close");

    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 8);
    box_.set_margin_top(4);

    let import = gtk::Button::with_label("Import");
    import.add_css_class("pill");
    import.set_halign(gtk::Align::Start);
    let weak = shell.downgrade();
    import.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            import_session_dialog(&s);
        }
    });
    box_.append(&import);

    if !sessions.is_empty() {
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        for s in sessions {
            let row = adw::ActionRow::new();
            row.set_title(&s.name);
            row.set_subtitle(&format!("{} tabs", s.tabs.len()));
            let load = gtk::Button::from_icon_name("document-open-symbolic");
            load.add_css_class("flat");
            load.set_tooltip_text(Some("Load into new container"));
            let export = gtk::Button::from_icon_name("document-save-symbolic");
            export.add_css_class("flat");
            export.set_tooltip_text(Some("Export…"));
            let del = gtk::Button::from_icon_name("user-trash-symbolic");
            del.add_css_class("flat");
            del.set_tooltip_text(Some("Delete"));
            let weak = shell.downgrade();
            let slug = s.slug.clone();
            let session = Rc::new(s);
            let session_l = session.clone();
            load.connect_clicked(move |_| {
                if let Some(sh) = weak.upgrade() {
                    load_session(&sh, &session_l, false);
                }
            });
            let weak = shell.downgrade();
            let session_e = session.clone();
            export.connect_clicked(move |_| {
                if let Some(sh) = weak.upgrade() {
                    export_session_dialog(&sh, &session_e);
                }
            });
            let weak = shell.downgrade();
            let slug_d = slug.clone();
            del.connect_clicked(move |btn| {
                let _ = store::delete(&slug_d);
                if let Some(sh) = weak.upgrade() {
                    sh.toast("Container deleted");
                }
                // Hide the row.
                if let Some(parent) = btn.parent().and_then(|p| p.parent()) {
                    parent.set_visible(false);
                }
            });
            row.add_suffix(&load);
            row.add_suffix(&export);
            row.add_suffix(&del);
            list.append(&row);
        }
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_min_content_height(200);
        scroll.set_max_content_height(360);
        scroll.set_child(Some(&list));
        box_.append(&scroll);
    }

    dialog.set_extra_child(Some(&box_));
    dialog.present(Some(shell.window()));
}

fn export_session_dialog(shell: &Shell, session: &NamedSession) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Export Container");
    dialog.set_initial_name(Some(&format!("{}.json", session.slug)));
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Container JSON"));
    filter.add_suffix("json");
    filter.add_mime_type("application/json");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    dialog.set_default_filter(Some(&filter));
    let weak = shell.downgrade();
    let session = session.clone();
    dialog.save(Some(shell.window()), gio::Cancellable::NONE, move |r| {
        let (Some(s), Ok(f)) = (weak.upgrade(), r) else {
            return;
        };
        let Some(path) = f.path() else { return };
        match store::export_to(&session, &path) {
            Ok(()) => s.toast(&format!("Exported to {}", path.display())),
            Err(e) => s.toast(&format!("Export failed: {e}")),
        }
    });
}

fn import_session_dialog(shell: &Shell) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Import Container");
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Container JSON"));
    filter.add_suffix("json");
    filter.add_mime_type("application/json");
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
        match store::import_from(&path) {
            Ok(session) => s.toast(&format!(
                "Imported “{}” ({} tabs)",
                session.name,
                session.tabs.len()
            )),
            Err(e) => s.toast(&format!("Import failed: {e}")),
        }
    });
}
