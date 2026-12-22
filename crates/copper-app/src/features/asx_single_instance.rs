//! Single-instance policy, New window spawn, and settings sync.
//!
//! Default: one process (GApplication unique). Second launches focus the
//! running window and forward URLs via [`GApplication`] command line / `Open`.
//! When Settings › “Allow multiple instances” is on, detached spawns are allowed.

use crate::shell::Shell;
use copper_core::settings::keys;
use std::process::{Command, Stdio};

/// Same as [`copper_core::settings::Settings::allow_multiple_instances`].
pub fn allow_multiple(shell: &Shell) -> bool {
    shell.settings().allow_multiple_instances()
}

/// Persist allow-multiple and keep legacy `app.single_instance` in sync.
pub fn set_allow_multiple(shell: &Shell, on: bool) {
    shell.update_settings(|st| {
        st.set(keys::ALLOW_MULTIPLE_INSTANCES, on);
        st.set(keys::SINGLE_INSTANCE, !on);
    });
}

/// Spawn another Satellite process (only when allow-multiple is on).
pub fn spawn_new_window(shell: &Shell) {
    if !allow_multiple(shell) {
        shell.toast("Turn on “Allow multiple instances” in Settings › General");
        return;
    }
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            shell.toast(&format!("Could not find asx-satellite: {e}"));
            return;
        }
    };
    let mut cmd = Command::new(&exe);
    if std::env::var_os("COPPER_WORLD").is_none() {
        cmd.env("COPPER_WORLD", "asx");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match cmd.spawn() {
        Ok(_) => shell.toast("Opening a new window…"),
        Err(e) => shell.toast(&format!("New window failed: {e}")),
    }
}

/// Icon-only New window control for Construct Settings hub (when allow-multiple).
pub fn hub_new_window_button(shell: &Shell) -> String {
    if !allow_multiple(shell) {
        return String::new();
    }
    r#"<button type="button" class="icon-only" title="New window" aria-label="New window" onclick="asx('newWindow',{})">
  <svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M3 2.5A1.5 1.5 0 0 1 4.5 1h9A1.5 1.5 0 0 1 15 2.5v9a1.5 1.5 0 0 1-1.5 1.5H9.621a.5.5 0 0 1-.448-.277L8 11.5H4.5A1.5 1.5 0 0 1 3 10V2.5zm1 0v7.5h4.379a.5.5 0 0 1 .448.277L9.5 12.5h4v-10h-9z"/></svg>
</button>"#
        .into()
}