//! ASX Satellite workspace chrome: container Clear/Open/Save, Group, Notes icons,
//! and top-bar Complexity (auto default).
//!
//! Icon strip (unique glyphs + hover tooltips):
//! - Open container — popover: new window / open here / append
//! - Save container — named save of current container into `sessions/`
//! - Establish group — folder icon (active tab)
//! - Ungroup all — list-remove-all (after Establish Group)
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
use gtk4 as gtk;
use gtk4::prelude::*;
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
    // Chrome strip: session + group + notes.
    register_action(shell, "new-session", &[], new_session);
    register_action(shell, "establish-group-active", &[], establish_group_active);
    register_action(shell, "ungroup-all-active", &[], ungroup_all_active);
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
            "establish-group-active",
            "Establish Group Tab",
            "folder-new-symbolic",
            establish_group_active,
        ),
    );
    register_command(
        shell,
        Command::new(
            "ungroup-all-active",
            "Ungroup All",
            crate::window::tabs::ungroup_menu_icon_name(),
            ungroup_all_active,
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

fn establish_group_active(shell: &Shell) {
    let Some(id) = shell.active_id() else {
        shell.toast("No active tab");
        return;
    };
    let browser = shell.browser();
    let Some(t) = browser.tab(&id) else {
        return;
    };
    if t.private || t.is_pinned() {
        shell.toast("Pinned and private tabs stay out of groups");
        return;
    }
    if t.group.is_some() {
        shell.toast("Already in a group — use the tab menu to change it");
        return;
    }
    drop(browser);
    copper_shell_core::agents::groups::establish(shell, &id);
    shell.toast("Group established");
}

/// Dissolve every group that currently has member tabs. Tabs stay open.
fn ungroup_all_active(shell: &Shell) {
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
        "Establish Group",
        "win.establish-group-active",
    ));
    row.append(&action_icon(
        crate::window::tabs::ungroup_menu_icon_name(),
        "Ungroup All",
        "win.ungroup-all-active",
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
    row.append(&crate::features::asx_youtube::media_strip(shell));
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
    // TTS button moved to footer only
    if asx_safety::feature_on(shell, keys::FEATURE_INCOGNITO) {
        row.append(&crate::features::asx_safety::incognito_foot_button(shell));
    }
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    row.append(&spacer);
    row
}
