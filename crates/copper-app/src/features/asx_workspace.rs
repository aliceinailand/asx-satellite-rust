//! ASX Satellite workspace chrome: container Clear/Open/Save, Group, Notes icons,
//! and top-bar Complexity (auto default).
//!
//! Icon strip (unique glyphs + hover tooltips):
//! - Open container — popover: new window / open here / append
//! - Save container — named save of current container into `sessions/`
//! - Group modal — single icon with context-aware actions:
//!   * Ungrouped, no groups: Establish Group
//!   * Ungrouped, groups exist: Establish + Join Group [name]
//!   * Grouped, 1 tab: Ungroup This Tab
//!   * Grouped, 2+ tabs: Ungroup This Tab, Ungroup One, Ungroup All (this group)
//!   Ungroup All is never its own strip icon and is never offered when there
//!   are zero groups / a 1-tab group.
//! - Notes — edit icon (active tab URL)
//! - Search All Tabs
//! - Container Note — whole-container metadata (right of Search)
//! - Star — Star System (Ctrl+D); Reading List merged away
//! - Star System — global starred URL references
//! - Incognito eye — far right of the tool icons
//! Clear Container (`win.new-session`) stays in the palette; strip icon removed.

use crate::actions::{Command, register_action, register_command};
use crate::features::asx_notes;
use crate::features::asx_safety;
use crate::features::panels::downloads;
use crate::shell::{GtkShell, Shell};
use copper_core::settings::keys;
use copper_core::TabId;
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::path::{Path, PathBuf};

const COMPLEXITY_KEY: &str = "asx.complexity";

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/home/alice"))
}

/// Tool folders the Files control surfaces (external ASX paths; browser stays thin).
fn tools_roots() -> Vec<PathBuf> {
    let base = home_dir().join("alisonscorpion/external-tools");
    [
        "ftools", "findex", "fpatterns", "fcomp", "fmerge", "fweb", "asx-browser",
    ]
    .into_iter()
    .map(|n| base.join(n))
    .filter(|p| p.is_dir())
    .collect()
}

fn notes_dir() -> PathBuf {
    home_dir().join(".local/share/alison-scorpion-satellite/notes")
}

fn complexity(shell: &Shell) -> String {
    shell
        .settings()
        .string(COMPLEXITY_KEY)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "auto".into())
}

fn set_complexity(shell: &Shell, value: &str) {
    shell.update_settings(|s| {
        s.set(COMPLEXITY_KEY, value);
    });
}

pub fn register(shell: &Shell) {
    // Legacy palette entry points (open folders on disk).
    register_action(shell, "new-files", &[], open_files);
    register_action(shell, "new-notes", &[], open_notes);
    register_action(shell, "complexity", &[], |s| {
        s.toast(&format!(
            "Complexity: {} — open Complexity in the top bar to change",
            complexity(s)
        ));
    });
    // Chrome strip: session + group modal + notes.
    register_action(shell, "new-session", &[], new_session);
    register_action(shell, "group-modal-active", &[], show_group_modal);
    register_action(shell, "notes-active", &[], notes_active);

    register_command(
        shell,
        Command::new(
            "new-session",
            "Clear Container",
            "document-new-symbolic",
            new_session,
        ),
    );
    register_command(
        shell,
        Command::new(
            "group-modal-active",
            "Group Tabs",
            "folder-new-symbolic",
            show_group_modal,
        ),
    );
    register_command(
        shell,
        Command::new(
            "notes-active",
            "Tab Note",
            "accessories-text-editor-symbolic",
            notes_active,
        ),
    );
    register_command(
        shell,
        Command::new("open-asx-tools", "Open ASX Tools", "folder-symbolic", open_files),
    );
    register_command(
        shell,
        Command::new(
            "open-container-notes",
            "Open Container Notes Folder",
            "folder-documents-symbolic",
            open_notes,
        ),
    );
}

/// Autosave, clear current-container tabs, open one blank tab.
fn new_session(shell: &Shell) {
    let n = shell.clearable_tabs().len();
    let body = if n == 0 {
        "Saves a crash-recovery snapshot of this container, then opens one blank tab. No loose tabs to close right now. Pins and Saved rows stay."
            .to_string()
    } else {
        format!(
            "Saves a crash-recovery snapshot, then closes {n} loose tab{} in this container (not pinned, Saved, grouped, blank, canvases, or agent tabs). Opens one blank tab. You can Undo the closed tabs for about 6 seconds.",
            if n == 1 { "" } else { "s" }
        )
    };
    crate::features::settings::confirm(
        shell,
        "Start a fresh container view?",
        &body,
        "Clear & New Tab",
        |s| {
            asx_safety::snapshot_now(s);
            let closed = s.clear_tabs();
            // Always land on a blank tab so the container has a place to start.
            s.open(
                "about:blank",
                crate::shell::OpenTab {
                    foreground: true,
                    ..Default::default()
                },
            );
            if closed > 0 {
                s.ui().cleared_toast(closed);
            } else {
                s.toast("Container ready");
            }
        },
    );
}

/// Modal rows when the active tab is already grouped.
/// Ungroup One / Ungroup All only when the group has more than one tab.
fn grouped_modal_labels(group_size: usize, has_other_members: bool) -> Vec<(String, String)> {
    let mut labels = vec![("ungroup-this".into(), "Ungroup This Tab".into())];
    if has_other_members && group_size > 1 {
        labels.push(("ungroup-one".into(), "Ungroup One".into()));
        labels.push(("ungroup-all".into(), "Ungroup All".into()));
    }
    labels
}

fn show_group_modal(shell: &Shell) {
    let Some(id) = shell.active_id() else {
        shell.toast("No active tab");
        return;
    };

    let browser = shell.browser();
    let Some(active_tab) = browser.tab(&id) else {
        return;
    };

    let groups = copper_shell_core::agents::groups::all(shell);
    let active_group = active_tab.group.clone();
    let is_pinned_or_private = active_tab.private || active_tab.is_pinned();
    let space = active_tab.space.clone();
    let group_size = active_group.as_deref().map(|gid| {
        browser
            .row(&space)
            .iter()
            .filter(|t| t.group.as_deref().is_some_and(|g| g.eq_ignore_ascii_case(gid)))
            .count()
    }).unwrap_or(0);
    let other_members: Vec<(String, String)> = if let Some(gid) = active_group.as_deref() {
        browser
            .row(&space)
            .iter()
            .filter(|t| t.id != id && t.group.as_deref().is_some_and(|g| g.eq_ignore_ascii_case(gid)))
            .map(|t| (t.id.0.clone(), t.title.clone()))
            .collect()
    } else {
        Vec::new()
    };
    drop(browser);

    if is_pinned_or_private {
        shell.toast("Pinned and private tabs cannot be grouped");
        return;
    }

    // Labels must outlive add_responses (&str). Build owned strings first.
    let mut labels: Vec<(String, String)> = Vec::new();
    let heading: &str;
    let body: &str;

    if let Some(_gid) = &active_group {
        heading = "Tab Groups";
        body = "This tab is in a group.";
        labels.extend(grouped_modal_labels(group_size, !other_members.is_empty()));
    } else if groups.is_empty() {
        heading = "Tab Groups";
        body = "No groups exist yet.";
        labels.push(("establish".into(), "Establish Group".into()));
    } else {
        heading = "Tab Groups";
        body = "This tab is not in a group.";
        labels.push(("establish".into(), "Establish Group".into()));
        for (i, g) in groups.iter().enumerate() {
            labels.push((format!("join-{i}"), format!("Join Group {}", g.name)));
        }
    }
    labels.push(("close".into(), "Close".into()));

    let dialog = adw::AlertDialog::new(Some(heading), Some(body));
    let response_refs: Vec<(&str, &str)> = labels
        .iter()
        .map(|(id, label)| (id.as_str(), label.as_str()))
        .collect();
    dialog.add_responses(&response_refs);
    dialog.set_default_response(Some("close"));
    dialog.set_close_response("close");

    let shell_clone = shell.clone();
    let id_clone = id.clone();
    let active_group_clone = active_group.clone();
    let groups_snapshot = groups.clone();
    let other_members = other_members;

    dialog.connect_response(None, move |_, response| {
        match response {
            "establish" => {
                copper_shell_core::agents::groups::establish(&shell_clone, &id_clone);
                shell_clone.toast("New group established");
            }
            "ungroup-this" => {
                copper_shell_core::agents::groups::remove(&shell_clone, &id_clone);
                shell_clone.toast("Ungrouped this tab");
            }
            "ungroup-one" => {
                if let Some((tid, title)) = other_members.first() {
                    copper_shell_core::agents::groups::remove(
                        &shell_clone,
                        &TabId(tid.clone()),
                    );
                    shell_clone.toast(&format!("Ungrouped {title}"));
                } else {
                    shell_clone.toast("No other tab in this group");
                }
            }
            "ungroup-all" => {
                if let Some(gid) = &active_group_clone {
                    copper_shell_core::agents::groups::dissolve(&shell_clone, gid);
                    shell_clone.toast("Ungrouped all tabs in this group");
                }
            }
            other if other.starts_with("join-") => {
                if let Ok(idx) = other.trim_start_matches("join-").parse::<usize>() {
                    if let Some(g) = groups_snapshot.get(idx) {
                        copper_shell_core::agents::groups::assign_id(
                            &shell_clone,
                            &id_clone,
                            &g.id,
                        );
                        shell_clone.toast(&format!("Joined group '{}'", g.name));
                    }
                }
            }
            _ => {}
        }
    });

    let parent = shell
        .window()
        .visible_dialog()
        .map(|d| d.upcast::<gtk::Widget>())
        .unwrap_or_else(|| shell.window().clone().upcast());
    dialog.present(Some(&parent));
}

/// Show dialog to add ungrouped tab to an existing group
#[allow(dead_code)]
fn show_add_to_group_dialog(shell: &Shell, id: &TabId) {
    let groups = copper_shell_core::agents::groups::all(shell);
    if groups.is_empty() {
        shell.toast("No groups available");
        return;
    }

    let mut responses = Vec::new();
    for (idx, g) in groups.iter().enumerate() {
        responses.push((idx.to_string(), g.name.clone()));
    }

    let dialog = adw::AlertDialog::new(Some("Add to Group"), Some("Select a group:"));

    // Convert responses to a format suitable for add_responses
    let response_refs: Vec<(&str, &str)> = responses.iter().map(|(id, label)| (id.as_str(), label.as_str())).collect();
    dialog.add_responses(&response_refs);
    dialog.add_response("cancel", "Cancel");
    
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let shell_clone = shell.clone();
    let id_clone = id.clone();
    let groups_snapshot = groups.clone();

    dialog.connect_response(None, move |_, response| {
        if response != "cancel" {
            if let Ok(idx) = response.parse::<usize>() {
                if let Some(g) = groups_snapshot.get(idx) {
                    copper_shell_core::agents::groups::assign_id(&shell_clone, &id_clone, &g.id);
                    shell_clone.toast(&format!("Added to group '{}'", g.name));
                }
            }
        }
    });

    let parent = shell
        .window()
        .visible_dialog()
        .map(|d| d.upcast::<gtk::Widget>())
        .unwrap_or_else(|| shell.window().clone().upcast());
    dialog.present(Some(&parent));
}

/// Show dialog to move grouped tab to a different group
#[allow(dead_code)]
fn show_move_to_group_dialog(shell: &Shell, id: &TabId, current_group: Option<&str>) {
    let groups = copper_shell_core::agents::groups::all(shell);
    let current_group_clone = current_group.map(|s| s.to_string());
    let available: Vec<_> = groups
        .iter()
        .filter(|g| !current_group_clone.as_deref().is_some_and(|cg| g.id.eq_ignore_ascii_case(cg)))
        .cloned()
        .collect();

    if available.is_empty() {
        shell.toast("No other groups available");
        return;
    }

    let mut responses = Vec::new();
    for (idx, g) in available.iter().enumerate() {
        responses.push((idx.to_string(), g.name.clone()));
    }

    let dialog = adw::AlertDialog::new(Some("Move to Group"), Some("Select destination group:"));

    let response_refs: Vec<(&str, &str)> = responses.iter().map(|(idx, label)| (idx.as_str(), label.as_str())).collect();
    dialog.add_responses(&response_refs);
    dialog.add_response("cancel", "Cancel");
    
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let shell_clone = shell.clone();
    let id_clone = id.clone();
    let available_snapshot = available.clone();
    let current_group_snapshot = current_group_clone.clone();

    dialog.connect_response(None, move |_, response| {
        if response != "cancel" {
            if let Ok(idx) = response.parse::<usize>() {
                if let Some(g) = available_snapshot.get(idx) {
                    if current_group_snapshot.is_some() {
                        copper_shell_core::agents::groups::remove(&shell_clone, &id_clone);
                    }
                    copper_shell_core::agents::groups::assign_id(&shell_clone, &id_clone, &g.id);
                    shell_clone.toast(&format!("Moved to group '{}'", g.name));
                }
            }
        }
    });

    let parent = shell
        .window()
        .visible_dialog()
        .map(|d| d.upcast::<gtk::Widget>())
        .unwrap_or_else(|| shell.window().clone().upcast());
    dialog.present(Some(&parent));
}

/// Dissolve every group that currently has member tabs.
#[allow(dead_code)]
fn ungroup_all_groups(shell: &Shell) {
    let gids: Vec<String> = {
        let browser = shell.browser();
        let mut set = std::collections::BTreeSet::new();
        for t in browser.all_tabs() {
            if let Some(g) = &t.group {
                set.insert(g.clone());
            }
        }
        set.into_iter().collect()
    };

    if gids.is_empty() {
        shell.toast("No groups to ungroup");
        return;
    }

    let n = gids.len();
    for gid in &gids {
        copper_shell_core::agents::groups::dissolve(shell, gid);
    }

    shell.toast(&if n == 1 {
        "Ungrouped 1 group".into()
    } else {
        format!("Ungrouped {n} groups")
    });
}

fn notes_active(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_NOTES) {
        shell.toast("Notes is off in Settings → Features");
        return;
    }
    let Some(id) = shell.active_id() else {
        shell.toast("No active tab");
        return;
    };
    asx_notes::prompt_note_for(shell, &id);
}

fn open_files(shell: &Shell) {
    let roots = tools_roots();
    let fallback = home_dir().join("alisonscorpion/external-tools");
    let target = roots
        .first()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .filter(|p| p.is_dir())
        .or_else(|| fallback.is_dir().then_some(fallback));
    match target {
        Some(dir) => {
            downloads::open_path(shell, &dir);
            shell.toast("Opened ASX tools (findex · fpatterns · ftools …)");
        }
        None => shell.toast("No ASX tool folders found yet"),
    }
}

fn open_notes(shell: &Shell) {
    let dir = notes_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        shell.toast(&format!("Could not create notes folder: {e}"));
        return;
    }
    let starter = dir.join("README.md");
    if !starter.exists() {
        let _ = std::fs::write(
            &starter,
            "# Container notes\n\nNotes for this Alison Scorpion Satellite profile.\n",
        );
    }
    downloads::open_path(shell, &dir);
    shell.toast("Opened Container notes");
}

/// Foot / strip icon button bound to a `win.*` action.
pub fn action_icon(icon: &str, tooltip: &str, action: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.add_css_class("foot-button");
    b.add_css_class("flat");
    b.set_valign(gtk::Align::Center);
    b.set_tooltip_text(Some(tooltip));
    b.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    b.set_action_name(Some(action));
    b
}

/// Complexity control for the top bar (auto default; manual lanes stub).
pub fn complexity_button(shell: &Shell) -> gtk::MenuButton {
    let btn = gtk::MenuButton::new();
    btn.add_css_class("foot-button");
    btn.add_css_class("flat");
    btn.add_css_class("asx-complexity");
    btn.set_valign(gtk::Align::Center);
    btn.set_tooltip_text(Some("Complexity — auto (default) or pick a model lane"));
    btn.update_property(&[gtk::accessible::Property::Label("Complexity")]);
    refresh_complexity_label(&btn, &complexity(shell));

    let weak = shell.downgrade();
    let btn_weak = btn.downgrade();
    btn.set_create_popup_func(move |m| {
        let Some(s) = weak.upgrade() else { return };
        let pop = gtk::Popover::new();
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 4);
        box_.set_margin_top(8);
        box_.set_margin_bottom(8);
        box_.set_margin_start(10);
        box_.set_margin_end(10);
        let title = gtk::Label::new(Some("Complexity"));
        title.add_css_class("title");
        title.set_xalign(0.0);
        box_.append(&title);
        let hint = gtk::Label::new(Some(
            "Auto detects query difficulty. Manual lanes are stubs until ASX wires models.",
        ));
        hint.add_css_class("caption");
        hint.add_css_class("dim-label");
        hint.set_wrap(true);
        hint.set_max_width_chars(36);
        hint.set_xalign(0.0);
        box_.append(&hint);

        let current = complexity(&s);
        for (id, label) in [
            ("auto", "Auto (recommended)"),
            ("grok-low", "Grok Low"),
            ("grok-medium", "Grok Medium"),
            ("grok-high", "Grok High"),
            ("luna", "Luna"),
            ("sol", "Sol"),
            ("terra", "Terra"),
            ("astra", "Astra"),
        ] {
            let row = gtk::Button::new();
            row.add_css_class("flat");
            row.set_halign(gtk::Align::Fill);
            let text = if current == id {
                format!("✓  {label}")
            } else {
                format!("    {label}")
            };
            row.set_label(&text);
            let weak = s.downgrade();
            let bid = id.to_string();
            let pop_w = pop.downgrade();
            let btn_w = btn_weak.clone();
            row.connect_clicked(move |_| {
                if let Some(shell) = weak.upgrade() {
                    set_complexity(&shell, &bid);
                    if let Some(b) = btn_w.upgrade() {
                        refresh_complexity_label(&b, &bid);
                    }
                    shell.toast(&format!("Complexity: {bid}"));
                }
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
            box_.append(&row);
        }
        pop.set_child(Some(&box_));
        m.set_popover(Some(&pop));
    });
    btn
}

fn refresh_complexity_label(btn: &gtk::MenuButton, value: &str) {
    let label = if value == "auto" || value.is_empty() {
        "Complexity · Auto".to_string()
    } else {
        format!("Complexity · {value}")
    };
    btn.set_label(&label);
}

/// Compact strip under New Tab: tab tools (Group / Tab Note / Star / Zoom / Read).
/// Container Note + Search live on the column foot.
pub fn workspace_strip(shell: &Shell) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    row.add_css_class("asx-workspace-strip");
    row.set_margin_start(8);
    row.set_margin_end(8);
    row.set_margin_bottom(4);
    row.append(&action_icon(
        "folder-new-symbolic",
        "Group Tabs",
        "win.group-modal-active",
    ));
    // Tab Note (per-URL) — distinct icon from foot Container Note.
    if asx_safety::feature_on(shell, keys::FEATURE_NOTES) {
        row.append(&action_icon(
            "accessories-text-editor-symbolic",
            "Tab Note",
            "win.notes-active",
        ));
    }
    // Pin = Copper favourites strip (active tab). Left of Star.
    row.append(&crate::window::tabs::active_pin_button(shell));
    if asx_safety::feature_on(shell, keys::FEATURE_STAR_SYSTEM) {
        row.append(&action_icon(
            "non-starred-symbolic",
            "Star",
            "win.toggle-star",
        ));
    }
    row.append(&action_icon(
        "zoom-out-symbolic",
        "Zoom Out",
        "win.zoom-out",
    ));
    row.append(&action_icon(
        "zoom-in-symbolic",
        "Zoom In",
        "win.zoom-in",
    ));
    // TTS + YouTube transport: foot speaker only. Never pack media_strip.
    if asx_safety::feature_on(shell, keys::FEATURE_INCOGNITO) {
        row.append(&crate::features::asx_safety::incognito_foot_button(shell));
    }
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    row.append(&spacer);
    row
}

#[cfg(test)]
mod tests {
    use super::grouped_modal_labels;

    #[test]
    fn one_tab_group_only_ungroups_this_tab() {
        let labels = grouped_modal_labels(1, false);
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].0, "ungroup-this");
        assert!(!labels.iter().any(|(id, _)| id == "ungroup-all"));
        assert!(!labels.iter().any(|(id, _)| id == "ungroup-one"));
    }

    #[test]
    fn multi_tab_group_offers_ungroup_one_and_all() {
        let labels = grouped_modal_labels(3, true);
        let ids: Vec<&str> = labels.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["ungroup-this", "ungroup-one", "ungroup-all"]);
    }
}
