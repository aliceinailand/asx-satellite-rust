//! Light Vimium-style tab keys (when feature on).
//! Bound as GTK actions — they fire when the window has focus and the
//! focused widget does not handle the key (address bar / inputs win).

use crate::actions::{Command, register_action, register_command};
use crate::features::asx_safety;
use crate::shell::{GtkShell, Shell};
use copper_core::settings::keys;

pub fn register(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_VIMIUM) {
        return;
    }
    // Alt+ chords so capture-phase shortcuts do not steal typing in the page.
    register_action(shell, "vim-next-tab", &["<Alt>j"], |s| s.cycle_tab(true));
    register_action(shell, "vim-prev-tab", &["<Alt>k"], |s| s.cycle_tab(false));
    register_action(shell, "vim-first-tab", &["<Alt>g"], |s| s.select_nth(Some(0)));
    register_action(shell, "vim-last-tab", &["<Alt><Shift>g"], |s| s.select_nth(None));
    register_action(shell, "vim-new-tab", &["<Alt>t"], |s| {
        if crate::features::asx_container_lock::refuse_current(s, "create a tab") {
            return;
        }
        s.ui().card.open(s, crate::palette::Mode::Launch);
    });
    register_action(shell, "vim-close-tab", &["<Alt>x"], |s| s.close_active());
    register_action(shell, "vim-reopen-tab", &["<Alt>u"], |s| {
        let _ = s.reopen();
    });

    register_command(
        shell,
        Command::new("vim-next-tab", "Next Tab (Alt+J)", "go-down-symbolic", |s| {
            s.cycle_tab(true)
        })
        .shortcut("Alt+J"),
    );
    register_command(
        shell,
        Command::new("vim-prev-tab", "Previous Tab (Alt+K)", "go-up-symbolic", |s| {
            s.cycle_tab(false)
        })
        .shortcut("Alt+K"),
    );
}
