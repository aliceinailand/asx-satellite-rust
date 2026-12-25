//! Settings → Features panel (Phase 1 infrastructure).

use super::{group, switch};
use crate::features::asx_safety;
use crate::shell::{GtkShell, Shell};
use copper_core::settings::keys;
use gtk4 as gtk;
use libadwaita as adw;
use libadwaita::prelude::*;

pub fn page(shell: &Shell) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    page.set_title("Features");
    page.set_icon_name(Some("application-x-addon-symbolic"));

    let mut current_group: Option<&str> = None;
    let mut pref_group: Option<adw::PreferencesGroup> = None;

    for (key, default, group_name, desc) in asx_safety::features::ALL {
        // Reading List merged into Star System (0.8.0) — keep key for migration, hide row.
        if *key == keys::FEATURE_READING_LIST || *key == keys::FEATURE_REMEMBER_CONTAINERS {
            let _ = default;
            continue;
        }
        if current_group != Some(*group_name) {
            if let Some(g) = pref_group.take() {
                page.add(&g);
            }
            let g = group(Some(group_name));
            current_group = Some(group_name);
            pref_group = Some(g);
        }
        let on = asx_safety::feature_on(shell, key);
        let title = short_title(key);
        let row = switch(shell, title, desc, on, {
            let key = (*key).to_string();
            move |s, on| {
                asx_safety::set_feature(s, &key, on);
                if key == keys::FEATURE_AUTO_SAVE && on {
                    asx_safety::snapshot_now(s);
                }
                // Turning Remember off: flush an empty session so the next
                // launch starts clean (Crash Recovery file is separate).
                if key == keys::FEATURE_REMEMBER_CONTAINERS && !on {
                    s.save_now();
                }
                if key == keys::FEATURE_LARGE_TOUCH_TARGETS {
                    crate::features::asx_a11y::apply_large_touch_targets(s);
                }
                if key == keys::FEATURE_A11Y_HEADER_STRIP {
                    crate::features::asx_a11y::refresh_strip_chrome(s);
                }
                if key == keys::FEATURE_SHOW_INACTIVE_CHROME
                    || key == keys::FEATURE_HOME_BUTTON
                    || key == keys::FEATURE_TAB_GROUPS
                {
                    s.ui()
                        .refresh(s, &crate::window::Refresh::spaces());
                }
                let _ = default;
            }
        });
        if let Some(g) = pref_group.as_ref() {
            g.add(&row);
        }
    }
    if let Some(g) = pref_group.take() {
        page.add(&g);
    }

    // Crash Recovery interval + On restore load policy.
    let interval = group(Some("Crash Recovery"));
    let row = adw::ComboRow::new();
    row.set_title("Auto-save interval");
    row.set_subtitle("How often open tabs are written for crash recovery");
    let model = gtk::StringList::new(&["15 seconds", "30 seconds", "1 minute", "5 minutes"]);
    row.set_model(Some(&model));
    let secs = shell
        .settings()
        .number(keys::AUTO_SAVE_INTERVAL)
        .unwrap_or(30.0) as u64;
    let idx = match secs {
        15 => 0,
        60 => 2,
        300 => 3,
        _ => 1,
    };
    row.set_selected(idx);
    let weak = shell.downgrade();
    row.connect_selected_notify(move |r| {
        let Some(s) = weak.upgrade() else { return };
        let v = match r.selected() {
            0 => 15.0,
            2 => 60.0,
            3 => 300.0,
            _ => 30.0,
        };
        s.update_settings(|set| set.set(keys::AUTO_SAVE_INTERVAL, v));
    });
    interval.add(&row);

    let restore = adw::ComboRow::new();
    restore.set_title("On restore load");
    restore.set_subtitle(
        "When Startup Hibernation is on: how many tabs get a WebView after restore / Open Container. Off hibernation always loads All.",
    );
    restore.set_model(Some(&gtk::StringList::new(&[
        "Active only",
        "Adjacent (±1)",
        "All",
        "First N",
    ])));
    let restore_idx = match shell
        .settings()
        .string(keys::RESTORE_LOAD)
        .unwrap_or("active")
    {
        "adjacent" => 1,
        "all" => 2,
        "first_n" => 3,
        _ => 0,
    };
    restore.set_selected(restore_idx);
    let first_n = adw::SpinRow::with_range(1.0, 50.0, 1.0);
    first_n.set_title("First N tabs");
    first_n.set_subtitle("Used when On restore load is First N");
    first_n.set_digits(0);
    first_n.set_numeric(true);
    let n = shell
        .settings()
        .number(keys::RESTORE_LOAD_N)
        .unwrap_or(3.0)
        .clamp(1.0, 50.0);
    first_n.set_value(n);
    first_n.set_sensitive(restore_idx == 3);
    let first_n_weak = first_n.downgrade();
    let weak = shell.downgrade();
    restore.connect_selected_notify(move |r| {
        let Some(s) = weak.upgrade() else { return };
        let (key, enable_n) = match r.selected() {
            1 => ("adjacent", false),
            2 => ("all", false),
            3 => ("first_n", true),
            _ => ("active", false),
        };
        s.update_settings(|set| set.set(keys::RESTORE_LOAD, key));
        if let Some(spin) = first_n_weak.upgrade() {
            spin.set_sensitive(enable_n);
        }
    });
    let weak = shell.downgrade();
    first_n.connect_value_notify(move |r| {
        let Some(s) = weak.upgrade() else { return };
        let v = r.value().round().clamp(1.0, 50.0);
        s.update_settings(|set| set.set(keys::RESTORE_LOAD_N, v));
    });
    interval.add(&restore);
    interval.add(&first_n);
    page.add(&interval);

    page
}

fn short_title(key: &str) -> &str {
    match key {
        keys::FEATURE_SESSIONS => "Saved Containers",
        keys::FEATURE_REMEMBER_CONTAINERS => "Remember Containers",
        keys::FEATURE_AUTO_SAVE => "Crash Recovery",
        keys::FEATURE_INCOGNITO => "Incognito",
        keys::FEATURE_VIEW_SOURCE => "View Source",
        keys::FEATURE_NOTES => "Notes (Tab + Container)",
        keys::FEATURE_READING_LIST => "Reading List (merged into Star System)",
        keys::FEATURE_STAR_SYSTEM => "Star System",
        keys::FEATURE_SEARCH_ALL_TABS => "Search All Tabs",
        keys::FEATURE_FIND_IN_CONTAINER => "Find in Container",
        keys::FEATURE_EXPORT_AS => "Download Tab",
        keys::FEATURE_PAGE_TOOLS => "Page Tools",
        keys::FEATURE_HIBERNATION => "Startup Hibernation",
        keys::FEATURE_CLEAR_URLS => "Clear Tracking URLs",
        keys::FEATURE_FULL_PAGE_SHOT => "Screenshot",
        keys::FEATURE_SPECULATIVE_WARMUP => "DNS Warm (Optional)",
        keys::FEATURE_DARK_READER => "Dark Reader",
        keys::FEATURE_NEWTAB => "New Tab Page",
        keys::FEATURE_HOME_BUTTON => "Home Button",
        keys::FEATURE_SHOW_INACTIVE_CHROME => "Show Inactive Buttons",
        keys::FEATURE_VIMIUM => "Vimium Keys",
        keys::FEATURE_TAB_GROUPS => "Tab Groups",
        keys::FEATURE_AUTO_GROUP_BY_DOMAIN => "Automatically group tabs by domain",
        keys::FEATURE_WARP => "VPN (WARP / Proton / GuardWire)",
        keys::FEATURE_PROPERTIES => "Website Properties",
        keys::FEATURE_STATS => "Local Session Stats",
        keys::FEATURE_SUMMARIZE => "Summarize",
        keys::FEATURE_DEEP_THOUGHT => "Deep Thought Brief",
        keys::FEATURE_REASON => "Reason",
        keys::FEATURE_REASON_LLM => "Reason LLM",
        keys::FEATURE_ACTIVITY_LOG => "Activity Log",
        keys::FEATURE_ALERTS => "Alerts",
        keys::FEATURE_BLOCKS => "Blocks",
        keys::FEATURE_PER_SITE_DATA => "Per-Site Data",
        keys::FEATURE_A11Y_HEADER_STRIP => "Header accessibility strip",
        keys::FEATURE_LARGE_TOUCH_TARGETS => "Large touch targets",
        _ => key,
    }
}
