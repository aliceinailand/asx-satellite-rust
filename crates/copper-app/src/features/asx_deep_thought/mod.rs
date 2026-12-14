//! Deep Thought Brief (form 42): deterministic research answer-form from open tabs.
//! Pure transform in [`compose`]; this module wires persistence + palette UI.

mod compose;

pub use compose::{
    compose_brief, domain_of, DeepThoughtBrief, Evidence, FORM_ID, ResearchInput,
};

/// GTK accelerator for Deep Thought Brief.
/// Must stay off pin-tab (`<Control><Shift>d` in `actions.rs`).
pub const DEEP_THOUGHT_ACCEL_GTK: &str = "<Control><Shift>b";
/// Human-readable shortcut shown in the command palette.
pub const DEEP_THOUGHT_ACCEL_LABEL: &str = "Ctrl+Shift+B";

use crate::actions::{Command, register_action, register_command};
use crate::features::asx_notes;
use crate::features::asx_safety;
use crate::features::asx_sessions;
use crate::shell::{GtkShell, Shell};
use copper_core::settings::keys;
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn briefs_dir() -> PathBuf {
    asx_safety::config_dir().join("deep-thought")
}

fn now_stamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".into())
}

/// Load note text for a URL from notes.json (best-effort).
fn note_for_url(url: &str) -> Option<String> {
    asx_notes::note_text_for_url(url)
}

pub fn register(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_DEEP_THOUGHT) {
        return;
    }
    let _ = std::fs::create_dir_all(briefs_dir());
    // Ctrl+Shift+D is pin-tab (actions.rs); Brief uses Ctrl+Shift+B (free).
    register_action(
        shell,
        "deep-thought-brief",
        &[DEEP_THOUGHT_ACCEL_GTK],
        prompt_brief,
    );
    register_command(
        shell,
        Command::new(
            "deep-thought-brief",
            "Deep Thought Brief",
            "emblem-documents-symbolic",
            prompt_brief,
        )
        .shortcut(DEEP_THOUGHT_ACCEL_LABEL),
    );
}

fn collect_inputs(shell: &Shell) -> Vec<ResearchInput> {
    shell
        .browser()
        .all_tabs()
        .map(|t| ResearchInput {
            title: t.title.clone(),
            url: t.url.clone(),
            note: note_for_url(&t.url),
            private: t.private,
            incognito: t.incognito,
        })
        .collect()
}

fn prompt_brief(shell: &Shell) {
    let prefill = shell.browser().current_space().name.clone();
    let dialog = adw::AlertDialog::new(
        Some("Deep Thought Brief"),
        Some("Form 42 — structured local answer from open research tabs (Incognito skipped). No LLM."),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("compose", "Compose");
    dialog.set_response_appearance("compose", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("compose"));
    dialog.set_close_response("cancel");

    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Research question…"));
    entry.set_text(&prefill);
    entry.select_region(0, -1);
    entry.set_activates_default(true);
    dialog.set_extra_child(Some(&entry));

    let weak = shell.downgrade();
    dialog.connect_response(None, move |_, response| {
        if response != "compose" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        let question = entry.text().to_string();
        run_compose(&s, &question);
    });
    dialog.present(Some(shell.window()));
}

fn run_compose(shell: &Shell, question: &str) {
    let inputs = collect_inputs(shell);
    compose_from_inputs(shell, question, &inputs);
}

/// Compose a Brief from arbitrary research inputs (open tabs **or** a search pack).
pub fn compose_from_inputs(shell: &Shell, question: &str, inputs: &[ResearchInput]) {
    let brief = compose_brief(question, inputs, &now_stamp());
    match persist(&brief) {
        Ok((json_path, md_path)) => {
            show_brief_dialog(shell, &brief, &json_path, &md_path);
            shell.toast(&format!(
                "Deep Thought Brief saved ({} evidence)",
                brief.stats.evidence_count
            ));
        }
        Err(e) => shell.toast(&format!("Brief save failed: {e}")),
    }
}

fn persist(brief: &DeepThoughtBrief) -> std::io::Result<(PathBuf, PathBuf)> {
    let dir = briefs_dir();
    std::fs::create_dir_all(&dir)?;
    let base = format!("{}-{}", brief.slug, brief.created);
    let json_path = dir.join(format!("{base}.json"));
    let md_path = dir.join(format!("{base}.md"));
    let tmp = json_path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(brief).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, e)
    })?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, &json_path)?;
    std::fs::write(&md_path, &brief.answer_body)?;
    Ok((json_path, md_path))
}

fn show_brief_dialog(shell: &Shell, brief: &DeepThoughtBrief, json_path: &PathBuf, md_path: &PathBuf) {
    let heading = format!(
        "Deep Thought Brief — form {} ({} evidence)",
        brief.form, brief.stats.evidence_count
    );
    let footer = format!(
        "\n\n---\nsaved: {}\nmarkdown: {}\n",
        json_path.display(),
        md_path.display()
    );
    let body = format!("{}{footer}", brief.answer_body);
    crate::features::asx_text_panel::show(shell, &heading, "Local brief · no LLM", &body);
}

// Re-export path helper used by notes bridge — keep sessions normalize available.
#[allow(dead_code)]
fn _normalize(url: &str) -> String {
    asx_sessions::normalize_url(url)
}
