//! On-restore load policy — how many tabs get a WebView when opening a
//! session / crash snapshot / launch restore while Startup Hibernation is on.
//!
//! Settings › Features › Crash Recovery: Active / Adjacent / All / First N.

use crate::features::asx_safety;
use crate::shell::Shell;
use copper_core::TabId;
use copper_core::settings::keys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreLoad {
    /// Only the selected / first tab wakes.
    Active,
    /// Selected ± one neighbor.
    Adjacent,
    /// Every tab wakes (same as Startup Hibernation off).
    All,
    /// First `n` tabs in open order wake.
    FirstN(usize),
}

pub fn mode(shell: &Shell) -> RestoreLoad {
    if !asx_safety::feature_on(shell, keys::FEATURE_HIBERNATION) {
        return RestoreLoad::All;
    }
    let settings = shell.settings();
    let raw = settings.string(keys::RESTORE_LOAD).unwrap_or("active");
    match raw {
        "adjacent" => RestoreLoad::Adjacent,
        "all" => RestoreLoad::All,
        "first_n" => {
            let n = shell
                .settings()
                .number(keys::RESTORE_LOAD_N)
                .unwrap_or(3.0)
                .round()
                .clamp(1.0, 50.0) as usize;
            RestoreLoad::FirstN(n.max(1))
        }
        _ => RestoreLoad::Active,
    }
}

/// Whether tab index `i` (0 = first opened / selected-first) should sleep.
pub fn should_hibernate(mode: RestoreLoad, i: usize, active_i: usize) -> bool {
    match mode {
        RestoreLoad::All => false,
        RestoreLoad::Active => i != active_i,
        RestoreLoad::Adjacent => i.abs_diff(active_i) > 1,
        RestoreLoad::FirstN(n) => i >= n,
    }
}

/// After Copper launch restore (everything asleep but active), wake extra
/// tabs per Settings › Features › On restore load.
pub fn apply_after_launch(shell: &Shell) {
    let m = mode(shell);
    if matches!(m, RestoreLoad::Active) {
        return;
    }
    let space = shell.browser().current_space_id().to_string();
    let row: Vec<(TabId, bool)> = shell
        .browser()
        .row(&space)
        .into_iter()
        .map(|t| (t.id.clone(), t.sleeping))
        .collect();
    if row.is_empty() {
        return;
    }
    let active = shell.active_id();
    let active_i = active
        .as_ref()
        .and_then(|a| row.iter().position(|(id, _)| id == a))
        .unwrap_or(0);
    for (i, (id, sleeping)) in row.iter().enumerate() {
        if !sleeping {
            continue;
        }
        if should_hibernate(m, i, active_i) {
            continue;
        }
        shell.with_browser(|b| {
            let _ = b.set_sleeping(id, false);
        });
        let _ = shell.ensure_page(id);
    }
}
