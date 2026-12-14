//! Saved Containers — autosave / load / list / delete a container's Form.
//!
//! Unit of persistence = Container (not a free-floating tab session).
//! Each open container is written silently to
//! `{asx-satellite config}/sessions/{space-id}.json` (debounced + on exit).
//! Path folder name `sessions/` kept for compatibility; face language is Container.
//! Cross-platform via [`crate::features::asx_safety::auto_save::config_dir`].

mod store;
mod ui;

use crate::actions::{Command, register_action, register_command};
use crate::features::asx_safety;
use crate::shell::Shell;
use copper_core::settings::keys;

pub use store::{
    ContainerForm, NamedSession, SessionTab, autosave_all, autosave_space,
    delete as delete_session, delete_autosaved, list as list_sessions,
    load as load_session_file, load_any as load_session_any, normalize_url,
    save as save_session_file, slugify,
};
pub use ui::{
    LoadTarget, load_session, load_session_at, load_session_path, open_session_button,
    open_session_new_window, prompt_save, session_file_path, show_open_session_dialog,
};

pub fn register(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_SESSIONS) {
        return;
    }
    let _ = store::ensure_dir();
    // Silent flush — containers autosave; strip Open/Save icons are gone.
    register_action(shell, "save-session", &["<Control><Shift>s"], |s| {
        store::autosave_all(s);
        s.toast("Containers saved");
    });
    register_action(shell, "save-close-session", &[], |s| {
        store::autosave_all(s);
        s.toast("Containers saved");
    });
    register_action(shell, "open-session", &["<Control><Shift>o"], |s| {
        show_open_session_dialog(s);
    });
    register_command(
        shell,
        Command::new(
            "save-session",
            "Save Containers Now",
            "document-save-symbolic",
            |s| {
                // Explicit Save always writes — even when Remember Containers is off.
                store::autosave_all(s);
                s.toast("Containers saved");
            },
        )
        .shortcut("Ctrl+Shift+S"),
    );
    ui::register_sidebar_hook(shell);
    start_autosave(shell);
}

/// Hook into safety-net debounce + exit flush; seed disk for every open container.
fn start_autosave(shell: &Shell) {
    // write_default_now / mark_clean_shutdown (tab changes, quit, close).
    asx_safety::set_extra_flush(|s| {
        if asx_safety::feature_on(s, keys::FEATURE_REMEMBER_CONTAINERS) {
            store::autosave_all(s);
        }
    });
    // Brand-new containers get a file immediately (SpacesChanged also flushes).
    if asx_safety::feature_on(shell, keys::FEATURE_REMEMBER_CONTAINERS) {
        store::autosave_all(shell);
    }
    // Launch restore: Copper left everything asleep but active; wake per policy.
    crate::features::asx_restore_load::apply_after_launch(shell);
}
