//! Page context menu: **Define** and **Search** when text is selected.
//!
//! Define → Free Dictionary API (network) with `webster` offline fallback.
//! Search → new tab on Settings default engine **and** Construct side panel
//! with a structured hit list ([`SearchPack`]).

use crate::features::asx_search_pack;
use crate::shell::{GtkShell, Shell};
use copper_engine::{PageView, World};
use gtk4 as gtk;
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;

const SELECTION_JS: &str = r#"(function(){
  var sel = window.getSelection();
  var t = sel ? (sel.toString() || '') : '';
  return t.replace(/\s+/g, ' ').trim();
})()"#;

thread_local! {
    /// Last known selection for menu labels (JS is async; hit-test only has a flag).
    static LAST_SELECTION: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Append Define / Search when the hit test includes a text selection.
pub fn append_context_items(
    shell: &Shell,
    menu: &webkit6::ContextMenu,
    hit: &webkit6::HitTestResult,
) {
    if !hit.context_is_selection() {
        return;
    }

    let cached = LAST_SELECTION.with(|c| c.borrow().clone());
    let label_word = if selection_ok(&cached) {
        Some(truncate_label(&cached))
    } else {
        None
    };

    let engine = shell.settings().search_engine();
    let define_label = match &label_word {
        Some(w) => format!("Define “{w}”"),
        None => "Define".to_string(),
    };
    let search_label = match &label_word {
        Some(w) => format!("Search “{w}”"),
        None => format!("Search with {}", engine.name),
    };

    menu.append(&webkit6::ContextMenuItem::new_separator());
    menu.append(&webkit6::ContextMenuItem::from_gaction(
        &ensure_action(shell, "selection-define", ActionKind::Define),
        &define_label,
        None,
    ));
    menu.append(&webkit6::ContextMenuItem::from_gaction(
        &ensure_action(shell, "selection-search", ActionKind::Search),
        &search_label,
        None,
    ));

    // Refresh cache for the next right-click (non-blocking).
    refresh_selection_cache(shell);
}

#[derive(Clone, Copy)]
enum ActionKind {
    Define,
    Search,
}

fn ensure_action(shell: &Shell, name: &str, kind: ActionKind) -> gio::SimpleAction {
    let win = shell.window();
    win.remove_action(name);
    let action = gio::SimpleAction::new(name, None);
    let weak = shell.downgrade();
    action.connect_activate(move |_, _| {
        let Some(s) = weak.upgrade() else { return };
        match kind {
            ActionKind::Define => define_selected(&s),
            ActionKind::Search => search_selected(&s),
        }
    });
    win.add_action(&action);
    action
}

fn selection_ok(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty() && t.len() <= 100 && !t.contains('\n') && !t.contains('\r')
}

fn truncate_label(s: &str) -> String {
    let t = s.trim();
    if t.chars().count() <= 40 {
        t.to_string()
    } else {
        let cut: String = t.chars().take(37).collect();
        format!("{cut}…")
    }
}

/// First token for dictionary lookup; full string for search.
fn define_word(selection: &str) -> String {
    selection
        .split_whitespace()
        .next()
        .unwrap_or(selection)
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-')
        .to_string()
}

fn refresh_selection_cache(shell: &Shell) {
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let Some(s) = weak.upgrade() else { return };
        if let Some(text) = read_selection(&s).await {
            if selection_ok(&text) {
                LAST_SELECTION.with(|c| *c.borrow_mut() = text);
            }
        }
    });
}

async fn read_selection(shell: &Shell) -> Option<String> {
    let id = shell.active_id()?;
    let page = shell.ensure_page(&id)?;
    match page.eval(SELECTION_JS, &World::Page).await {
        Ok(v) => {
            let s = v.as_str()?.trim().to_string();
            if selection_ok(&s) {
                Some(s)
            } else {
                None
            }
        }
        Err(_) => None,
    }
}

fn search_selected(shell: &Shell) {
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let Some(s) = weak.upgrade() else { return };
        let Some(text) = read_selection(&s).await else {
            s.toast("Select a word or phrase to search.");
            return;
        };
        LAST_SELECTION.with(|c| *c.borrow_mut() = text.clone());
        asx_search_pack::run_query(&s, &text);
    });
}

fn define_selected(shell: &Shell) {
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let Some(s) = weak.upgrade() else { return };
        let Some(text) = read_selection(&s).await else {
            s.toast("Select a word to define.");
            return;
        };
        LAST_SELECTION.with(|c| *c.borrow_mut() = text.clone());
        let word = define_word(&text);
        if word.is_empty() {
            s.toast("Select a word to define.");
            return;
        }
        s.toast(&format!("Looking up “{word}”…"));
        // Dictionary HTTP must not run on GLib (Issue #2 / no Tokio reactor).
        match lookup_definition(&word).await {
            Ok(def) => {
                if let Some(s) = weak.upgrade() {
                    show_definition_dialog(&s, def);
                }
            }
            Err(msg) => {
                if let Some(s) = weak.upgrade() {
                    s.toast(&msg);
                }
            }
        }
    });
}

#[derive(Clone)]
struct Definition {
    word: String,
    phonetic: String,
    entries: Vec<DefEntry>,
    source: &'static str,
}

#[derive(Clone)]
struct DefEntry {
    part_of_speech: String,
    definitions: Vec<String>,
}

async fn lookup_definition(word: &str) -> Result<Definition, String> {
    let w = word.to_string();
    match crate::net::on_runtime(async move { fetch_dictionary_api(&w).await }).await {
        Ok(Ok(d)) => return Ok(d),
        Ok(Err(net_err)) => match lookup_offline(word, net_err).await {
            Ok(d) => return Ok(d),
            Err(e) => return Err(e),
        },
        Err(e) => return Err(e),
    }
}

async fn lookup_offline(word: &str, net_err: String) -> Result<Definition, String> {
    let w = word.to_string();
    let offline = gio::spawn_blocking(move || webster::dictionary(&w).map(str::to_string))
        .await
        .ok()
        .flatten();
    match offline {
        Some(text) => Ok(Definition {
            word: word.to_string(),
            phonetic: String::new(),
            entries: vec![DefEntry {
                part_of_speech: String::new(),
                definitions: vec![text],
            }],
            source: "offline (webster)",
        }),
        None => Err(if net_err.contains("No definition") {
            format!("No definition found for “{word}”.")
        } else {
            format!("No definition found for “{word}” ({net_err}).")
        }),
    }
}

async fn fetch_dictionary_api(word: &str) -> Result<Definition, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .user_agent(format!(
            "ASX-Satellite/{}",
            env!("CARGO_PKG_VERSION")
        ))
        .build()
        .map_err(|e| e.to_string())?;

    let url = format!(
        "https://api.dictionaryapi.dev/api/v2/entries/en/{}",
        urlencoding_lightweight(word)
    );
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    let body = resp.text().await.map_err(|e| e.to_string())?;
    if status.as_u16() == 404 {
        return Err("No definition found".into());
    }
    if !status.is_success() {
        return Err(format!("dictionary API {status}"));
    }
    parse_dictionary_json(&body)
}

fn urlencoding_lightweight(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'\'' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn parse_dictionary_json(body: &str) -> Result<Definition, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let arr = v
        .as_array()
        .ok_or_else(|| "No definition found".to_string())?;
    let first = arr
        .first()
        .ok_or_else(|| "No definition found".to_string())?;
    let word = first
        .get("word")
        .and_then(|w| w.as_str())
        .unwrap_or("word")
        .to_string();
    let phonetic = first
        .get("phonetic")
        .and_then(|p| p.as_str())
        .unwrap_or("")
        .to_string();
    let mut entries = Vec::new();
    if let Some(meanings) = first.get("meanings").and_then(|m| m.as_array()) {
        for meaning in meanings {
            let pos = meaning
                .get("partOfSpeech")
                .and_then(|p| p.as_str())
                .unwrap_or("")
                .to_string();
            let mut defs = Vec::new();
            if let Some(list) = meaning.get("definitions").and_then(|d| d.as_array()) {
                for d in list.iter().take(3) {
                    if let Some(text) = d.get("definition").and_then(|t| t.as_str()) {
                        defs.push(text.to_string());
                    }
                }
            }
            if !defs.is_empty() {
                entries.push(DefEntry {
                    part_of_speech: pos,
                    definitions: defs,
                });
            }
        }
    }
    if entries.is_empty() {
        return Err("No definition found".into());
    }
    // Cap total shown definitions across parts of speech at ~3 first entries' defs already capped.
    Ok(Definition {
        word,
        phonetic,
        entries,
        source: "dictionaryapi.dev",
    })
}

fn show_definition_dialog(shell: &Shell, def: Definition) {
    let dialog = adw::Dialog::new();
    dialog.set_title(&format!("Define — {}", def.word));
    dialog.set_content_width(420);
    dialog.set_content_height(360);

    let view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);
    let title = gtk::Label::new(Some(&def.word));
    title.add_css_class("heading");
    header.set_title_widget(Some(&title));
    view.add_top_bar(&header);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    list.set_margin_start(12);
    list.set_margin_end(12);
    list.set_margin_top(8);
    list.set_margin_bottom(8);

    if !def.phonetic.is_empty() {
        let row = adw::ActionRow::new();
        row.set_title("Pronunciation");
        row.set_subtitle(&def.phonetic);
        list.append(&row);
    }

    for entry in &def.entries {
        if !entry.part_of_speech.is_empty() {
            let row = adw::ActionRow::new();
            row.set_title(&entry.part_of_speech);
            row.add_css_class("heading");
            list.append(&row);
        }
        for (i, d) in entry.definitions.iter().enumerate() {
            let row = adw::ActionRow::new();
            row.set_title(&format!("{}.", i + 1));
            row.set_subtitle(d);
            row.set_subtitle_lines(0);
            list.append(&row);
        }
    }

    let source = adw::ActionRow::new();
    source.set_title("Source");
    source.set_subtitle(def.source);
    list.append(&source);

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&list));
    view.set_content(Some(&scroll));

    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    foot.set_margin_start(12);
    foot.set_margin_end(12);
    foot.set_margin_top(8);
    foot.set_margin_bottom(12);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    foot.append(&spacer);
    let close = crate::features::ui::pill("Close", false);
    let d = dialog.clone();
    close.connect_clicked(move |_| {
        d.close();
    });
    foot.append(&close);
    view.add_bottom_bar(&foot);

    dialog.set_child(Some(&view));
    dialog.present(Some(shell.window()));
}
