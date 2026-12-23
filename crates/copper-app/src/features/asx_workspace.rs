//! ASX Satellite workspace chrome: container Clear/Open/Save, Group, Notes icons,
//! and top-bar Complexity (auto default).
//!
//! Nav (after Print): Note / Pin / Star / **one Group icon**.
//! Incognito Container: column foot (Secret Agent glyph).
//! Group modal (context-aware — no duplicate strip icons):
//!   * Ungrouped: Establish Group (name modal) — all groupable tabs in the
//!     container sit under that label; Join existing (add as child)
//!   * Group parent: Add children…, Remove this tab, Remove a child…,
//!     Disband Group
//!   * Group child: Remove this tab, Make Group Parent, Move to Group…,
//!     Disband Group (when 2+)
//! Clear Container (`win.new-session`) stays in the palette.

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
    register_action(shell, "ungroup-all-active", &[], ungroup_all_groups);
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
            "ungroup-all-active",
            "Ungroup All",
            "list-remove-all-symbolic",
            ungroup_all_groups,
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

/// Modal rows when the active tab is **already in a group**.
/// Ungrouped tabs never call this (no Remove / Make Parent / Move).
///
/// Rules (omit unavailable — never show disabled):
/// - Parent: Add children (if peers), Remove self, Remove a child (if others),
///   Disband (if 2+), Move (if other groups). Never Make Parent.
/// - Child: Make Parent, Remove self, Disband (if 2+), Move (if other groups).
///   Never Add children / Remove a child (parent-only).
/// - Make Parent demotes prior parent in-place (still in group).
fn grouped_modal_labels(
    group_size: usize,
    has_other_members: bool,
    has_other_groups: bool,
    is_leader: bool,
    has_ungrouped_peers: bool,
) -> Vec<(String, String)> {
    let mut labels = Vec::new();
    if is_leader && has_ungrouped_peers {
        labels.push(("add-child".into(), "Add Group Children…".into()));
    }
    // Only a non-parent member may become parent (prior parent stays in group).
    if !is_leader {
        labels.push(("make-parent".into(), "Make Group Parent".into()));
    }
    // In a group ⇒ may leave. Never offered when ungrouped.
    labels.push(("ungroup-this".into(), "Remove from Group".into()));
    // Parent-only: pick another member to eject.
    if is_leader && has_other_members && group_size > 1 {
        labels.push(("ungroup-one".into(), "Remove a Group Child…".into()));
    }
    if group_size > 1 {
        labels.push(("ungroup-all".into(), "Disband Entire Group".into()));
    }
    if has_other_groups {
        labels.push(("move".into(), "Move to Group…".into()));
    }
    labels
}

/// Actions when the active tab is **not** in any group.
fn ungrouped_modal_labels(groups: &[(usize, String)]) -> Vec<(String, String)> {
    let mut labels = vec![("establish".into(), "Establish Group…".into())];
    for (i, name) in groups {
        labels.push((format!("join-{i}"), format!("Add as Child of “{name}”")));
    }
    labels
}

fn show_group_modal(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_TAB_GROUPS) {
        shell.toast("Tab groups are off — enable them in Settings › Features");
        return;
    }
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
            .map(|t| {
                let title = if t.title.trim().is_empty() {
                    t.url.clone()
                } else {
                    t.title.clone()
                };
                (t.id.0.clone(), title)
            })
            .collect()
    } else {
        Vec::new()
    };
    let is_leader = active_group.as_deref().is_some_and(|gid| {
        browser
            .row(&space)
            .iter()
            .find(|x| x.group.as_deref().is_some_and(|g| g.eq_ignore_ascii_case(gid)))
            .is_some_and(|first| first.id == id)
    });
    let ungrouped_peers: Vec<(String, String)> = browser
        .row(&space)
        .iter()
        .filter(|t| {
            t.id != id
                && t.group.is_none()
                && !t.is_pinned()
                && !t.private
        })
        .map(|t| {
            let title = if t.title.trim().is_empty() {
                t.url.clone()
            } else {
                t.title.clone()
            };
            (t.id.0.clone(), title)
        })
        .collect();
    drop(browser);

    if is_pinned_or_private {
        shell.toast("Pinned and private tabs cannot be grouped");
        return;
    }

    // Labels must outlive add_responses (&str). Build owned strings first.
    let mut labels: Vec<(String, String)> = Vec::new();
    let heading: &str;
    let body: &str;
    let other_groups = active_group.as_ref().map(|gid| {
        groups
            .iter()
            .filter(|g| !g.id.eq_ignore_ascii_case(gid))
            .count()
    }).unwrap_or(0);

    if let Some(_gid) = &active_group {
        heading = "Tab Groups";
        body = if is_leader {
            "This tab is the Group Parent. Choose an action."
        } else {
            "This tab is a Group Child. Choose an action."
        };
        labels.extend(grouped_modal_labels(
            group_size,
            !other_members.is_empty(),
            other_groups > 0,
            is_leader,
            !ungrouped_peers.is_empty(),
        ));
    } else if groups.is_empty() {
        heading = "Tab Groups";
        body = "No groups exist yet. Establish Group names a label; groupable tabs in this container sit under it.";
        labels.extend(ungrouped_modal_labels(&[]));
    } else {
        heading = "Tab Groups";
        body = "This tab is not in a group — join as a child, or Establish Group with a name for this container's tabs.";
        let named: Vec<(usize, String)> = groups
            .iter()
            .enumerate()
            .map(|(i, g)| (i, g.name.clone()))
            .collect();
        labels.extend(ungrouped_modal_labels(&named));
    }
    // Never offer Remove / Make Parent / Move unless active_group is set above.
    debug_assert!(
        active_group.is_some()
            || !labels.iter().any(|(id, _)| {
                matches!(
                    id.as_str(),
                    "ungroup-this" | "ungroup-one" | "ungroup-all" | "make-parent" | "move"
                )
            })
    );
    labels.push(("close".into(), "Close".into()));

    let dialog = adw::AlertDialog::new(Some(heading), Some(body));
    let response_refs: Vec<(&str, &str)> = labels
        .iter()
        .map(|(id, label)| (id.as_str(), label.as_str()))
        .collect();
    dialog.add_responses(&response_refs);
    dialog.set_default_response(Some("close"));
    dialog.set_close_response("close");
    dialog.set_response_appearance("ungroup-all", adw::ResponseAppearance::Destructive);

    let shell_clone = shell.clone();
    let id_clone = id.clone();
    let active_group_clone = active_group.clone();
    let groups_snapshot = groups.clone();
    let other_members = other_members;
    let ungrouped_peers = ungrouped_peers;

    dialog.connect_response(None, move |_, response| {
        match response {
            "establish" => {
                prompt_establish_group(&shell_clone, &id_clone);
            }
            "make-parent" => {
                if copper_shell_core::agents::groups::make_parent(&shell_clone, &id_clone) {
                    shell_clone.toast(
                        "This tab is now the Group Parent — previous parent stays in the group",
                    );
                } else {
                    shell_clone.toast("Already the Group Parent, or not in a group");
                }
            }
            "add-child" => {
                if let Some(gid) = &active_group_clone {
                    show_add_child_picker(&shell_clone, gid, &ungrouped_peers);
                }
            }
            "ungroup-this" => {
                copper_shell_core::agents::groups::remove(&shell_clone, &id_clone);
                shell_clone.toast("Removed from group");
            }
            "ungroup-one" => {
                show_ungroup_one_picker(&shell_clone, &other_members);
            }
            "ungroup-all" => {
                if let Some(gid) = &active_group_clone {
                    copper_shell_core::agents::groups::dissolve(&shell_clone, gid);
                    shell_clone.toast("Group disbanded");
                }
            }
            "move" => {
                show_move_to_group_dialog(
                    &shell_clone,
                    &id_clone,
                    active_group_clone.as_deref(),
                );
            }
            other if other.starts_with("join-") => {
                if let Ok(idx) = other.trim_start_matches("join-").parse::<usize>() {
                    if let Some(g) = groups_snapshot.get(idx) {
                        copper_shell_core::agents::groups::assign_id(
                            &shell_clone,
                            &id_clone,
                            &g.id,
                        );
                        shell_clone.toast(&format!("Added as child of '{}'", g.name));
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

/// Name modal for Establish Group (allowed exception while other popups retire).
/// BrowserOS `createTabGroup({ tabIds, title })` — Satellite has no multi-select,
/// so membership is every groupable tab in this container.
pub fn prompt_establish_group(shell: &Shell, id: &TabId) {
    if !asx_safety::feature_on(shell, keys::FEATURE_TAB_GROUPS) {
        shell.toast("Tab groups are off — enable them in Settings › Features");
        return;
    }
    let members = copper_shell_core::agents::groups::groupable_ids_for_leader(shell, id);
    if members.is_empty() {
        shell.toast("Pinned and private tabs cannot be grouped");
        return;
    }
    let prefill = copper_shell_core::agents::groups::default_establish_name(shell, id);
    let n = members.len();
    let body = format!(
        "{n} groupable tab{} in this container will sit under this name. Pinned and private tabs stay out.",
        if n == 1 { "" } else { "s" }
    );

    let dialog = adw::AlertDialog::new(Some("Establish Group"), Some(&body));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("create", "Create Group");
    dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("create"));
    dialog.set_close_response("cancel");

    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Group name"));
    entry.set_text(&prefill);
    entry.select_region(0, -1);
    entry.set_activates_default(true);
    dialog.set_extra_child(Some(&entry));

    let shell_clone = shell.clone();
    let id_clone = id.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "create" {
            return;
        }
        let name = entry.text().to_string();
        match copper_shell_core::agents::groups::establish_named(
            &shell_clone,
            &id_clone,
            &name,
        ) {
            Some(gid) => {
                let shown = copper_shell_core::agents::groups::names(&shell_clone)
                    .get(&gid)
                    .cloned()
                    .unwrap_or_else(|| {
                        let t = name.trim();
                        if t.is_empty() {
                            "Group".into()
                        } else {
                            t.to_string()
                        }
                    });
                shell_clone.toast(&format!("Grouped under “{shown}”"));
            }
            None => shell_clone.toast("Could not establish group"),
        }
    });

    let parent = shell
        .window()
        .visible_dialog()
        .map(|d| d.upcast::<gtk::Widget>())
        .unwrap_or_else(|| shell.window().clone().upcast());
    dialog.present(Some(&parent));
}

/// Pick an ungrouped tab to add as a child of `gid`.
fn show_add_child_picker(shell: &Shell, gid: &str, peers: &[(String, String)]) {
    if peers.is_empty() {
        shell.toast("No ungrouped tabs to add");
        return;
    }
    if peers.len() == 1 {
        let (tid, title) = &peers[0];
        copper_shell_core::agents::groups::assign_id(shell, &TabId(tid.clone()), gid);
        shell.toast(&format!("Added {title} as group child"));
        return;
    }

    let mut responses: Vec<(String, String)> = peers
        .iter()
        .enumerate()
        .map(|(i, (_id, title))| {
            let label = if title.trim().is_empty() {
                format!("Tab {}", i + 1)
            } else {
                title.chars().take(48).collect()
            };
            (format!("a-{i}"), label)
        })
        .collect();
    responses.push(("cancel".into(), "Cancel".into()));

    let dialog = adw::AlertDialog::new(
        Some("Add Group Children"),
        Some("Choose a tab to add to this group."),
    );
    let refs: Vec<(&str, &str)> = responses
        .iter()
        .map(|(id, label)| (id.as_str(), label.as_str()))
        .collect();
    dialog.add_responses(&refs);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let shell_c = shell.clone();
    let gid = gid.to_string();
    let peers = peers.to_vec();
    dialog.connect_response(None, move |_, response| {
        if let Some(i) = response
            .strip_prefix("a-")
            .and_then(|s| s.parse::<usize>().ok())
        {
            if let Some((tid, title)) = peers.get(i) {
                copper_shell_core::agents::groups::assign_id(&shell_c, &TabId(tid.clone()), &gid);
                shell_c.toast(&format!("Added {title} as group child"));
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

/// Pick which sibling to pull out of the current group.
fn show_ungroup_one_picker(shell: &Shell, members: &[(String, String)]) {
    if members.is_empty() {
        shell.toast("No other tab in this group");
        return;
    }
    if members.len() == 1 {
        let (tid, title) = &members[0];
        copper_shell_core::agents::groups::remove(shell, &TabId(tid.clone()));
        shell.toast(&format!("Ungrouped {title}"));
        return;
    }

    let mut responses: Vec<(String, String)> = members
        .iter()
        .enumerate()
        .map(|(i, (_id, title))| {
            let label = if title.trim().is_empty() {
                format!("Tab {}", i + 1)
            } else {
                title.chars().take(48).collect()
            };
            (format!("m-{i}"), label)
        })
        .collect();
    responses.push(("cancel".into(), "Cancel".into()));

    let dialog = adw::AlertDialog::new(
        Some("Ungroup One"),
        Some("Choose a tab to remove from this group:"),
    );
    let refs: Vec<(&str, &str)> = responses
        .iter()
        .map(|(id, label)| (id.as_str(), label.as_str()))
        .collect();
    dialog.add_responses(&refs);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let shell_clone = shell.clone();
    let members: Vec<(String, String)> = members.to_vec();
    dialog.connect_response(None, move |_, response| {
        if let Some(rest) = response.strip_prefix("m-") {
            if let Ok(idx) = rest.parse::<usize>() {
                if let Some((tid, title)) = members.get(idx) {
                    copper_shell_core::agents::groups::remove(
                        &shell_clone,
                        &TabId(tid.clone()),
                    );
                    shell_clone.toast(&format!("Ungrouped {title}"));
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

/// Show dialog to move grouped tab to a different group.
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

    let mut responses: Vec<(String, String)> = available
        .iter()
        .enumerate()
        .map(|(idx, g)| (idx.to_string(), g.name.clone()))
        .collect();
    responses.push(("cancel".into(), "Cancel".into()));

    let dialog = adw::AlertDialog::new(Some("Move to Group"), Some("Select destination group:"));
    let response_refs: Vec<(&str, &str)> = responses
        .iter()
        .map(|(idx, label)| (idx.as_str(), label.as_str()))
        .collect();
    dialog.add_responses(&response_refs);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let shell_clone = shell.clone();
    let id_clone = id.clone();
    let available_snapshot = available.clone();

    dialog.connect_response(None, move |_, response| {
        if response == "cancel" {
            return;
        }
        if let Ok(idx) = response.parse::<usize>() {
            if let Some(g) = available_snapshot.get(idx) {
                copper_shell_core::agents::groups::assign_id(&shell_clone, &id_clone, &g.id);
                shell_clone.toast(&format!("Moved to group '{}'", g.name));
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

/// Legacy stub — Group icon lives on Nav only. Kept for any external callers.
pub fn workspace_strip(shell: &Shell) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("asx-workspace-strip");
    let _ = shell;
    row
}

#[cfg(test)]
mod tests {
    use super::{grouped_modal_labels, ungrouped_modal_labels};

    #[test]
    fn one_tab_group_parent_only_removes_self() {
        let labels = grouped_modal_labels(1, false, false, true, false);
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].0, "ungroup-this");
        assert!(!labels.iter().any(|(id, _)| id == "ungroup-all"));
        assert!(!labels.iter().any(|(id, _)| id == "ungroup-one"));
        assert!(!labels.iter().any(|(id, _)| id == "make-parent"));
    }

    #[test]
    fn multi_tab_group_parent_offers_remove_child_and_disband() {
        let labels = grouped_modal_labels(3, true, false, true, false);
        let ids: Vec<&str> = labels.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["ungroup-this", "ungroup-one", "ungroup-all"]);
        assert!(!labels.iter().any(|(id, _)| id == "make-parent"));
    }

    #[test]
    fn group_child_offers_make_parent_not_add_or_eject_sibling() {
        let labels = grouped_modal_labels(3, true, false, false, false);
        let ids: Vec<&str> = labels.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["make-parent", "ungroup-this", "ungroup-all"]);
        assert!(!labels.iter().any(|(id, _)| id == "add-child"));
        assert!(!labels.iter().any(|(id, _)| id == "ungroup-one"));
    }

    #[test]
    fn grouped_modal_offers_move_when_other_groups_exist() {
        let labels = grouped_modal_labels(2, true, true, true, false);
        let ids: Vec<&str> = labels.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(
            ids,
            ["ungroup-this", "ungroup-one", "ungroup-all", "move"]
        );
    }

    #[test]
    fn ungrouped_never_offers_remove_or_make_parent() {
        let labels = ungrouped_modal_labels(&[(0, "Case".into())]);
        assert!(labels.iter().any(|(id, _)| id == "establish"));
        assert_eq!(
            labels.iter().find(|(id, _)| id == "establish").map(|(_, l)| l.as_str()),
            Some("Establish Group…")
        );
        assert!(labels.iter().any(|(id, _)| id == "join-0"));
        assert!(!labels.iter().any(|(id, _)| {
            matches!(
                id.as_str(),
                "ungroup-this" | "ungroup-one" | "ungroup-all" | "make-parent" | "move"
            )
        }));
    }
}
