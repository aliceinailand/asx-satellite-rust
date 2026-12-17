//! Per-URL tab notes (`notes.json`) and per-container notes
//! (`container_notes.json`) under ASX config.
//!
//! UI: side panels (same pattern as Find in Container / Search All Tabs),
//! not modals. Large full-height textarea; Save in the foot. Confirm/toast
//! stays for destructive actions only.

use crate::actions::{Command, Panel, register_action, register_action_with_id, register_command, register_panel};
use crate::features::asx_safety;
use crate::features::asx_sessions;
use crate::features::panels;
use crate::features::ui;
use crate::shell::Shell;
use copper_core::settings::keys;
use copper_core::TabId;
use gtk4 as gtk;
use gtk4::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

const PANEL_TAB: &str = "notes";
const PANEL_CONTAINER: &str = "container-note";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Note {
    text: String,
    /// Unix seconds as decimal string (matches sessions stamp style).
    modified: String,
}

type NotesMap = HashMap<String, Note>;

fn notes_path() -> PathBuf {
    asx_safety::config_dir().join("notes.json")
}

fn container_notes_path() -> PathBuf {
    asx_safety::config_dir().join("container_notes.json")
}

fn load_all() -> NotesMap {
    let path = notes_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return NotesMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_all(map: &NotesMap) -> std::io::Result<()> {
    let dir = asx_safety::config_dir();
    std::fs::create_dir_all(&dir)?;
    let path = notes_path();
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(map).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, e)
    })?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

fn load_container() -> NotesMap {
    let path = container_notes_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return NotesMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_container(map: &NotesMap) -> std::io::Result<()> {
    let dir = asx_safety::config_dir();
    std::fs::create_dir_all(&dir)?;
    let path = container_notes_path();
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(map).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, e)
    })?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Whole-container note body (Edit Container › Notes). Empty if none.
pub fn container_note_text(space_id: &str) -> String {
    load_container()
        .get(space_id)
        .map(|n| n.text.clone())
        .unwrap_or_default()
}

/// Persist whole-container note from Edit Container › Notes. Empty clears.
pub fn set_container_note_text(space_id: &str, text: &str) -> std::io::Result<()> {
    let mut map = load_container();
    if text.trim().is_empty() {
        map.remove(space_id);
    } else {
        map.insert(
            space_id.to_string(),
            Note {
                text: text.to_string(),
                modified: now_stamp(),
            },
        );
    }
    save_container(&map)
}

fn now_stamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".into())
}

/// Look up a saved note for `url` (normalized). Used by Deep Thought Brief.
pub fn note_text_for_url(url: &str) -> Option<String> {
    let key = asx_sessions::normalize_url(url);
    if key.is_empty() {
        return None;
    }
    load_all()
        .get(&key)
        .map(|n| n.text.clone())
        .filter(|t| !t.trim().is_empty())
}

pub fn register(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_NOTES) {
        return;
    }
    register_tab_panel(shell);
    register_container_panel(shell);

    register_action_with_id(shell, "tab-note", |s, id| {
        open_tab_note(s, &TabId(id.to_string()));
    });
    register_action(shell, "container-note", &[], open_container_note_active);
    register_command(
        shell,
        Command::new(
            "tab-note-active",
            "Tab Note",
            "accessories-text-editor-symbolic",
            |s| {
                if let Some(id) = s.active_id() {
                    open_tab_note(s, &id);
                } else {
                    s.toast("No active tab");
                }
            },
        ),
    );
    register_command(
        shell,
        Command::new(
            "container-note",
            "Container Note",
            "x-office-document-symbolic",
            open_container_note_active,
        ),
    );
}

/// Open the Notes side panel for a tab (chrome strip + tab menu).
pub fn prompt_note_for(shell: &Shell, id: &TabId) {
    open_tab_note(shell, id);
}

/// Note for the active container (whole-space metadata, not per-URL).
pub fn prompt_container_note_active(shell: &Shell) {
    open_container_note_active(shell);
}

pub fn prompt_container_note(shell: &Shell, space_id: &str, space_name: &str) {
    if !asx_safety::feature_on(shell, keys::FEATURE_NOTES) {
        shell.toast("Notes is off in Settings → Features");
        return;
    }
    TARGET_CONTAINER.with(|t| {
        *t.borrow_mut() = Some(ContainerTarget {
            space_id: space_id.to_string(),
            space_name: space_name.to_string(),
        });
    });
    // Same Container Note action again → close.
    let _ = panels::present_keyed(shell, PANEL_CONTAINER, &format!("container:{space_id}"));
}

fn open_container_note_active(shell: &Shell) {
    let space = shell.browser().current_space().clone();
    prompt_container_note(shell, &space.id, &space.name);
}

fn open_tab_note(shell: &Shell, id: &TabId) {
    if !asx_safety::feature_on(shell, keys::FEATURE_NOTES) {
        shell.toast("Notes is off in Settings → Features");
        return;
    }
    let (url, title) = {
        let b = shell.browser();
        let Some(tab) = b.tab(id) else {
            shell.toast("Tab gone");
            return;
        };
        (tab.url.clone(), tab.title.clone())
    };
    if url.is_empty() || url == "about:blank" {
        shell.toast("Open a page before adding a note");
        return;
    }
    let key = asx_sessions::normalize_url(&url);
    TARGET_TAB.with(|t| {
        *t.borrow_mut() = Some(TabTarget {
            tab_id: id.0.clone(),
            url_key: key.clone(),
            title,
        });
    });
    // Same Tab Note action for this URL again → close.
    let _ = panels::present_keyed(shell, PANEL_TAB, &format!("tab:{key}"));
}

#[derive(Clone)]
struct TabTarget {
    tab_id: String,
    url_key: String,
    title: String,
}

#[derive(Clone)]
struct ContainerTarget {
    space_id: String,
    space_name: String,
}

thread_local! {
    static TARGET_TAB: RefCell<Option<TabTarget>> = const { RefCell::new(None) };
    static TARGET_CONTAINER: RefCell<Option<ContainerTarget>> = const { RefCell::new(None) };
}

struct NotesEditor {
    frame: ui::Frame,
    view: gtk::TextView,
    status: gtk::Label,
    key: RefCell<String>,
    kind: NoteKind,
}

#[derive(Clone, Copy)]
enum NoteKind {
    Tab,
    Container,
}

impl NotesEditor {
    fn build(shell: &Shell, kind: NoteKind, title: &str) -> (gtk::Widget, Rc<dyn Fn(&Shell)>) {
        let weak = shell.downgrade();
        let frame = ui::frame(title, move || {
            if let Some(s) = weak.upgrade() {
                panels::close(&s);
            }
        });
        frame.subtitle.set_visible(true);

        let view = gtk::TextView::new();
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        view.set_accepts_tab(false);
        view.set_editable(true);
        view.set_cursor_visible(true);
        view.set_left_margin(12);
        view.set_right_margin(12);
        view.set_top_margin(10);
        view.set_bottom_margin(10);
        view.set_vexpand(true);
        view.set_hexpand(true);
        view.add_css_class("notes-editor");

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_vexpand(true);
        scroll.set_hexpand(true);
        scroll.set_child(Some(&view));
        frame.body.append(&scroll);

        let status = ui::count("");
        status.set_hexpand(true);
        frame.foot.append(&status);

        let save = ui::pill("Save", true);
        frame.foot.append(&save);
        panels::escape_closes(shell, &frame.root);

        let editor = Rc::new(NotesEditor {
            frame,
            view,
            status,
            key: RefCell::new(String::new()),
            kind,
        });

        let weak = shell.downgrade();
        let e = editor.clone();
        save.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                e.save(&s);
            }
        });

        let root = editor.frame.root.clone().upcast();
        let e = editor.clone();
        let refresh: Rc<dyn Fn(&Shell)> = Rc::new(move |s: &Shell| {
            e.reload(s);
            e.view.grab_focus();
        });
        (root, refresh)
    }

    fn reload(self: &Rc<Self>, _shell: &Shell) {
        match self.kind {
            NoteKind::Tab => {
                let target = TARGET_TAB.with(|t| t.borrow().clone());
                let Some(t) = target else {
                    self.frame.subtitle.set_text("No tab selected");
                    self.view.buffer().set_text("");
                    self.status.set_text("Open Notes from a page");
                    *self.key.borrow_mut() = String::new();
                    return;
                };
                let heading = if t.title.trim().is_empty() {
                    t.url_key.clone()
                } else {
                    t.title.clone()
                };
                self.frame.title.set_text("Tab Note");
                self.frame.subtitle.set_text(&t.url_key);
                self.frame.subtitle.set_tooltip_text(Some(&heading));
                let existing = load_all()
                    .get(&t.url_key)
                    .map(|n| n.text.clone())
                    .unwrap_or_default();
                self.view.buffer().set_text(&existing);
                *self.key.borrow_mut() = t.url_key;
                let n = existing.chars().count();
                self.status.set_text(&format!(
                    "{n} character{} · per-URL",
                    if n == 1 { "" } else { "s" }
                ));
                let _ = t.tab_id;
            }
            NoteKind::Container => {
                let target = TARGET_CONTAINER.with(|t| t.borrow().clone());
                let Some(t) = target else {
                    self.frame.subtitle.set_text("No container selected");
                    self.view.buffer().set_text("");
                    self.status.set_text("Open Container Note from the strip");
                    *self.key.borrow_mut() = String::new();
                    return;
                };
                let name = if t.space_name.trim().is_empty() {
                    t.space_id.clone()
                } else {
                    t.space_name.clone()
                };
                self.frame.title.set_text("Container Note");
                self.frame.subtitle.set_text(&format!("Container “{name}”"));
                let existing = load_container()
                    .get(&t.space_id)
                    .map(|n| n.text.clone())
                    .unwrap_or_default();
                self.view.buffer().set_text(&existing);
                *self.key.borrow_mut() = t.space_id;
                let n = existing.chars().count();
                self.status.set_text(&format!(
                    "{n} character{} · whole container",
                    if n == 1 { "" } else { "s" }
                ));
            }
        }
    }

    fn save(self: &Rc<Self>, shell: &Shell) {
        let key = self.key.borrow().clone();
        if key.is_empty() {
            shell.toast("Nothing to save");
            return;
        }
        let buf = self.view.buffer();
        let text = buf
            .text(&buf.start_iter(), &buf.end_iter(), false)
            .to_string();
        let result = match self.kind {
            NoteKind::Tab => {
                let mut map = load_all();
                if text.trim().is_empty() {
                    map.remove(&key);
                } else {
                    map.insert(
                        key.clone(),
                        Note {
                            text: text.clone(),
                            modified: now_stamp(),
                        },
                    );
                }
                save_all(&map).map(|_| "Note saved")
            }
            NoteKind::Container => {
                let mut map = load_container();
                if text.trim().is_empty() {
                    map.remove(&key);
                } else {
                    map.insert(
                        key.clone(),
                        Note {
                            text: text.clone(),
                            modified: now_stamp(),
                        },
                    );
                }
                save_container(&map).map(|_| "Container note saved")
            }
        };
        match result {
            Ok(msg) => {
                let n = text.chars().count();
                self.status.set_text(&format!(
                    "{n} character{} · saved",
                    if n == 1 { "" } else { "s" }
                ));
                shell.toast(msg);
            }
            Err(e) => shell.toast(&format!("Note save failed: {e}")),
        }
    }
}

fn register_tab_panel(shell: &Shell) {
    register_panel(
        shell,
        Panel {
            id: PANEL_TAB.into(),
            title: "Tab Note".into(),
            icon: "accessories-text-editor-symbolic".into(),
            build: Rc::new(|s| {
                let (w, refresh) = NotesEditor::build(s, NoteKind::Tab, "Tab Note");
                let weak = s.downgrade();
                let r = refresh.clone();
                w.connect_map(move |_| {
                    if let Some(s) = weak.upgrade() {
                        r(&s);
                    }
                });
                w
            }),
        },
    );
}

fn register_container_panel(shell: &Shell) {
    register_panel(
        shell,
        Panel {
            id: PANEL_CONTAINER.into(),
            title: "Container Note".into(),
            icon: "x-office-document-symbolic".into(),
            build: Rc::new(|s| {
                let (w, refresh) =
                    NotesEditor::build(s, NoteKind::Container, "Container Note");
                let weak = s.downgrade();
                let r = refresh.clone();
                w.connect_map(move |_| {
                    if let Some(s) = weak.upgrade() {
                        r(&s);
                    }
                });
                w
            }),
        },
    );
}
