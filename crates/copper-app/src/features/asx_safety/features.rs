//! Feature toggle helpers. Keys live in settings.json (`features.*`).
//!
//! Settings → Features groups (UI order):
//! Core · Tabs · Containers · Page · Privacy · Research

use crate::shell::Shell;
use copper_core::settings::keys;

/// Default ON except alerts/blocks / deprecated / reason_llm.
/// Tuple: (key, default_on, group, one-line description).
pub const ALL: &[(&str, bool, &str, &str)] = &[
    // ── Core ────────────────────────────────────────────────────────────
    (
        keys::FEATURE_AUTO_SAVE,
        true,
        "Core",
        "Crash recovery — restore open tabs after a force-quit",
    ),
    // ── Tabs (per-tab / tab-chrome tools) ────────────────────────────────
    (
        keys::FEATURE_NOTES,
        true,
        "Tabs",
        "Per-URL tab notes (side panel). Also gates Container Note.",
    ),
    (
        keys::FEATURE_STAR_SYSTEM,
        true,
        "Tabs",
        "Star System — star pages (Ctrl+D), article cache, domain-grouped panel",
    ),
    // Reading List merged into Star System (0.8.0). Flag kept for settings
    // migration only — UI no longer registers Save for Later.
    (
        keys::FEATURE_READING_LIST,
        false,
        "Tabs",
        "Deprecated — merged into Star System",
    ),
    (
        keys::FEATURE_SEARCH_ALL_TABS,
        true,
        "Tabs",
        "Search text across open tabs (Ctrl+Shift+F)",
    ),
    (
        keys::FEATURE_HIBERNATION,
        true,
        "Tabs",
        // Default ON: restore/Open Container keeps background tabs sleeping (no WebView)
        // until clicked. Off = Wake All Tabs on restore. Idle sleep still uses Copper
        // tabs.sleep / sleep.after (throttle). Reap mode is a later Settings path.
        "Startup Hibernation — background tabs stay asleep until you click them (default)",
    ),
    (
        keys::FEATURE_NEWTAB,
        true,
        "Tabs",
        "ASX new-tab page instead of blank",
    ),
    (
        keys::FEATURE_HOME_BUTTON,
        true,
        "Tabs",
        "Home button left of Back / Forward / Reload (opens new-tab / blank)",
    ),
    (
        keys::FEATURE_SHOW_INACTIVE_CHROME,
        false, // default: hide until actionable (no grey ghosts)
        "Tabs",
        "Show inactive buttons as disabled — Back / Forward / Reopen stay visible but greyed when they can't act (off = hide them)",
    ),
    (
        keys::FEATURE_VIMIUM,
        true,
        "Tabs",
        "Vim-style tab keys (Alt+J/K next/prev, Alt+T new, Alt+X close)",
    ),
    (
        keys::FEATURE_TAB_GROUPS,
        true,
        "Tabs",
        "Tab groups — Establish Group asks for a name; drag onto the group label to join, onto an ungrouped tab to leave (pinned and private stay out)",
    ),
    (
        keys::FEATURE_AUTO_GROUP_BY_DOMAIN,
        true,
        "Tabs",
        "Automatically group tabs by domain — same registrable domain (eTLD+1) in this container. Off: Do not automatically group tabs (existing auto groups stay). Ignore list: Settings → Tabs → Ignore Auto-Grouping Patterns (`autogroup.ignore_domains`)",
    ),
    // ── Containers (whole-space / Form-scoped) ───────────────────────────
    (
        keys::FEATURE_REMEMBER_CONTAINERS,
        true,
        "Containers",
        "Remember Containers — restore tabs/containers on next launch (off → empty start; Crash Recovery toast still available)",
    ),
    (
        keys::FEATURE_SESSIONS,
        true,
        "Containers",
        "Saved Containers — named save/load of a whole container (Form + tabs)",
    ),
    (
        keys::FEATURE_FIND_IN_CONTAINER,
        true,
        "Containers",
        "Find phrase in active container tabs only (Ctrl+Alt+F)",
    ),
    (
        keys::FEATURE_STATS,
        true,
        "Containers",
        "Local session stats / Info for the active container (never telemetry)",
    ),
    (
        keys::FEATURE_SPECULATIVE_WARMUP,
        true, // default ON — Optional in Settings copy; active tab only
        "Containers",
        "Optional DNS Warm (default on) — when tabs launch / restore, warm DNS for the active tab only (the one you left on). Other tabs stay cold until opened.",
    ),
    // ── Page (current document tools) ───────────────────────────────────
    (
        keys::FEATURE_VIEW_SOURCE,
        true,
        "Page",
        "View page source (Ctrl+U)",
    ),
    (
        keys::FEATURE_EXPORT_AS,
        true,
        "Page",
        "Download Tab — export as HTML / MHTML / Markdown / TXT / PDF",
    ),
    (
        keys::FEATURE_PAGE_TOOLS,
        true,
        "Page",
        "Word count, find, copy text / markdown",
    ),
    (
        keys::FEATURE_FULL_PAGE_SHOT,
        true,
        "Page",
        "Screenshot — Full Page or Visible, save as PNG / JPG / PDF",
    ),
    (
        keys::FEATURE_DARK_READER,
        true,
        "Page",
        "Dark mode for web pages (global or per site)",
    ),
    (
        keys::FEATURE_PROPERTIES,
        true,
        "Page",
        "Page + domain properties popover",
    ),
    // ── Accessibility ───────────────────────────────────────────────────
    (
        keys::FEATURE_A11Y_HEADER_STRIP,
        true,
        "Accessibility",
        "Header accessibility strip (Aa + tools). Off hides the whole strip. Each icon has its own toggle on Accessibility — Reading Mode never hides Aa or the rest of the strip.",
    ),
    (
        keys::FEATURE_LARGE_TOUCH_TARGETS,
        false,
        "Accessibility",
        "Large touch targets — header strip / chrome buttons ≥44×44 px (WCAG 2.1 AA). Default 32px.",
    ),
    // ── Privacy ─────────────────────────────────────────────────────────
    (
        keys::FEATURE_INCOGNITO,
        true,
        "Privacy",
        "Don't-record flag (tab eye + Incognito Container)",
    ),
    (
        keys::FEATURE_CLEAR_URLS,
        true,
        "Privacy",
        "Strip tracking parameters (utm_, fbclid, gclid, …) from URLs",
    ),
    (
        keys::FEATURE_WARP,
        true,
        "Privacy",
        "Free VPN per container — Cloudflare WARP / Proton / GuardWire",
    ),
    (
        keys::FEATURE_ACTIVITY_LOG,
        true,
        "Privacy",
        "Track time spent per domain (local Activity panel)",
    ),
    (
        keys::FEATURE_ALERTS,
        false,
        "Privacy",
        "Notify when a domain hits a daily time threshold",
    ),
    (
        keys::FEATURE_BLOCKS,
        false,
        "Privacy",
        "Block a domain after a daily time threshold",
    ),
    (
        keys::FEATURE_PER_SITE_DATA,
        true,
        "Privacy",
        "Clear site data / reset activity from the tab menu",
    ),
    // ── Research ────────────────────────────────────────────────────────
    (
        keys::FEATURE_SUMMARIZE,
        true, // deterministic extractive (fread --summary); no LLM
        "Research",
        // Current-tab extractive summary (TF-IDF + position). No network.
        // "Summarize Site" stays greyed (sitemap fetch parked).
        "Summarize this page — source-grounded extractive passages + top terms (local, no LLM)",
    ),
    (
        keys::FEATURE_DEEP_THOUGHT,
        true,
        "Research",
        "Deep Thought Brief (form 42) — structured local answer from open research tabs",
    ),
    (
        keys::FEATURE_REASON,
        true,
        "Research",
        "Reason panel — deterministic FactSheet (lien / SOL / notarial / contradiction)",
    ),
    (
        keys::FEATURE_REASON_LLM,
        false, // prose escalation off until intentional
        "Research",
        "Reason LLM escalation via bridge (constrained; default off)",
    ),
];

pub fn feature_on(shell: &Shell, key: &str) -> bool {
    let default = ALL
        .iter()
        .find(|(k, _, _, _)| *k == key)
        .map(|(_, d, _, _)| *d)
        .unwrap_or(true);
    // Nested `features` object support: features.auto_save → features → auto_save
    if let Some(nested) = shell.settings().get("features")
        && let Some(obj) = nested.as_object()
    {
        let short = key.strip_prefix("features.").unwrap_or(key);
        if let Some(v) = obj.get(short) {
            return match v {
                serde_json::Value::Bool(b) => *b,
                serde_json::Value::String(s) => s == "true",
                _ => default,
            };
        }
    }
    shell.settings().bool_or(key, default)
}

pub fn set_feature(shell: &Shell, key: &str, on: bool) {
    shell.update_settings(|s| {
        s.set(key, on);
    });
}

/// Write missing defaults once so Settings → Features shows every toggle.
pub fn ensure_defaults(shell: &Shell) {
    shell.update_settings(|s| {
        for (key, default, _, _) in ALL {
            if s.get(key).is_none() {
                s.set(*key, *default);
            }
        }
        if s.get(keys::AUTO_SAVE_INTERVAL).is_none() {
            s.set(keys::AUTO_SAVE_INTERVAL, 30.0);
        }
        if s.get(keys::RESTORE_LOAD).is_none() {
            s.set(keys::RESTORE_LOAD, "active");
        }
        if s.get(keys::RESTORE_LOAD_N).is_none() {
            s.set(keys::RESTORE_LOAD_N, 3.0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_groups_flag_is_on_by_default_under_tabs() {
        let row = ALL
            .iter()
            .find(|(k, _, _, _)| *k == keys::FEATURE_TAB_GROUPS)
            .expect("features.tab_groups");
        assert!(row.1);
        assert_eq!(row.2, "Tabs");
        assert!(row.3.contains("Establish Group"));
        assert!(row.3.contains("group label"));
    }

    #[test]
    fn auto_group_by_domain_flag_is_on_by_default_under_tabs() {
        let row = ALL
            .iter()
            .find(|(k, _, _, _)| *k == keys::FEATURE_AUTO_GROUP_BY_DOMAIN)
            .expect("features.auto_group_by_domain");
        assert!(row.1);
        assert_eq!(row.2, "Tabs");
        assert!(row.3.contains("Automatically group tabs by domain"));
        assert!(row.3.contains("Do not automatically group tabs"));
        assert!(row.3.contains("autogroup.ignore_domains"));
    }
}
