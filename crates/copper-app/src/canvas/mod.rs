//! Canvas in the GTK app: the "New Canvas" action and the palette's canvas
//! commands. Canvas itself — the `copper://canvas` page, the bridge, the
//! list, the history on disk, the `canvas_*` tools — is copper-shell-core's
//! [`copper_shell_core::canvas`], re-exported here.

pub use copper_shell_core::canvas::*;

use crate::actions::{Command, register_action, register_command};
use crate::shell::Shell;

/// Turn canvas on ([`start`]) and add its action and commands.
pub fn register(shell: &Shell) {
    start(shell);

    register_action(shell, "new-canvas", &["<Control><Shift>e"], |s| {
        new_canvas(s, None)
    });
    register_command(
        shell,
        Command::new("new-canvas", "New Canvas", "document-edit-symbolic", |s| {
            new_canvas(s, None)
        })
        .shortcut("Ctrl+Shift+E"),
    );
    register_action(shell, "personal-canvas", &["<Control><Shift>o"], open_canvas);
    register_command(
        shell,
        Command::new(
            "personal-canvas",
            "Canvas",
            "document-edit-symbolic",
            open_canvas,
        )
        .shortcut("Ctrl+Shift+O"),
    );
}

/// Ctrl+Shift+O: the default canvas board (`copper://canvas`).
fn open_canvas(s: &Shell) {
    show(s, copper_core::canvas::PERSONAL_CANVAS_ID, true);
}
