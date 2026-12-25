//! Settings, keyed exactly like the Mac's `UserDefaults` (Mac: `Prefs.swift`,
//! `Shield.swift`, `Sleep.swift`, `Fork/Sections.swift`,
//! `Fork/Cloud/CloudMerge.swift` `CloudSettingsKeys`).
//!
//! Linux and Windows have no `UserDefaults`, so the same keys live in one
//! flat JSON object, `$XDG_CONFIG_HOME/copper/settings.json` (Windows:
//! `%LOCALAPPDATA%\Copper\Data\settings.json`;
//! [`crate::store::DataFile::Settings`]).
//! Keys this build does not know survive untouched. Typed accessors apply
//! the Mac's defaults; the cloud `settings` document carries the
//! [`CLOUD_SETTINGS_KEYS`] subset as strings.
//!
//! Linux-only keys (ignored by a Mac): `search.engine`.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Mac setting keys.
pub mod keys {
    /// `light` | `dark` | `system`. Default `dark`.
    pub const LOOK: &str = "look";
    /// Tabs down the left (true) or across the top (false). Default false;
    /// legacy `manner == "side"` means true. Prefer [`TABS_POSITION`] when set.
    pub const SIDEBAR: &str = "sidebar";
    /// Legacy layout key read when `sidebar` is absent.
    pub const MANNER: &str = "manner";
    /// `left` | `top` | `right`. When set, wins over [`SIDEBAR`] / [`MANNER`].
    pub const TABS_POSITION: &str = "tabs.position";
    /// Launch splash Three.js animation. Default true; false → brand still image.
    pub const SPLASH_ANIMATION: &str = "splash.animation";
    /// Column width in points.
    pub const SIDEBAR_WIDTH: &str = "sidebar.width";
    /// Left tab column collapsed to the narrow strip (not fully hidden).
    pub const SIDEBAR_COLLAPSED: &str = "sidebar.collapsed";
    /// `letters` | `icons`. Default `icons`: a site's own mark, its letter
    /// only where it has none.
    pub const GLYPH: &str = "glyph";
    /// `row` | `recent`. Default `row`.
    pub const TABS_SWITCHING: &str = "tabs.switching";
    /// `system` | `natural` | `inverted`. Default `system`.
    pub const SPACES_SWIPE: &str = "spaces.swipe";
    /// Put idle tabs to sleep. Default true.
    pub const TABS_SLEEP: &str = "tabs.sleep";
    /// Select a newly opened tab. Default true.
    pub const TABS_FOCUS_ON_OPEN: &str = "tabs.focus_on_open";
    /// Seconds before an idle tab sleeps (0/absent = 1800).
    pub const SLEEP_AFTER: &str = "sleep.after";
    /// How many pages stay loaded however long they are left (0/absent:
    /// from the computer's memory). For measurements, as on the Mac.
    pub const SLEEP_KEEP: &str = "sleep.keep";
    /// Ad blocker on. Default true.
    pub const SHIELD: &str = "shield";
    /// Hosts the ad blocker is off for, sorted.
    pub const SHIELD_PAUSED: &str = "shield.paused";
    /// Passkeys (not on Linux v1).
    pub const PASSKEYS: &str = "passkeys";
    /// Download folder path.
    pub const DOWNLOADS: &str = "downloads";
    /// Ask where to save each download. Default **true** (Feature 25).
    pub const DOWNLOADS_ASK: &str = "downloads.ask";
    /// Offer to save passwords. Default true.
    pub const PASSWORDS_SAVE: &str = "passwords.save";
    /// Fill saved passwords. Default true.
    pub const PASSWORDS_FILL: &str = "passwords.fill";
    /// Fill a two-step code on its own, right after a picked sign-in.
    /// Default true.
    pub const PASSWORDS_CODES: &str = "passwords.codes";
    /// Fill identities, cards, fields too. Default true.
    pub const AUTOFILL_EVERYTHING: &str = "autofill.everything";
    /// Where new passwords go.
    pub const PASSWORDS_BACKEND: &str = "passwords.backend";
    /// The welcome has been shown.
    pub const WELCOMED: &str = "welcomed";
    /// Spell check in page input fields (WebKit/enchant). Satellite default ON.
    pub const AUTOCORRECT: &str = "autocorrect";
    /// One-time toast when spell check is on but no en_US dictionary is installed.
    pub const SPELL_DICT_TOAST_SHOWN: &str = "spell_check.dict_toast_shown";
    /// Read to Me: after pause, resume from the pause point (true) or restart from the selection start (false).
    pub const TTS_RESUME_AFTER_PAUSE: &str = "tts.resume_after_pause";
    /// Piper voice id (onnx stem), e.g. `en_GB-cori-medium`. Default British female.
    pub const TTS_PIPER_VOICE: &str = "tts.piper_voice";
    /// Read to Me speaking rate multiplier. `1.0` = normal. Typical range `0.5`–`2.0`.
    pub const TTS_SPEED: &str = "tts.speed";
    /// When true, only one Alison Scorpion Satellite process; a second launch
    /// focuses the existing window (GApplication unique). Legacy — prefer
    /// [`ALLOW_MULTIPLE_INSTANCES`] (inverse). Default when unset: single instance.
    pub const SINGLE_INSTANCE: &str = "app.single_instance";
    /// When true, multiple Satellite processes may run; Settings shows New window.
    /// Default false (single instance, focus + URL handoff).
    pub const ALLOW_MULTIPLE_INSTANCES: &str = "app.allow_multiple_instances";
    /// `h12` | `h24` | `h48` | `never`. Default `h24`.
    pub const SECTIONS_ARCHIVE: &str = "sections.archive";
    /// `zoom.<host>`: a site's zoom (number; absent = 100%; Mac
    /// `Tab.rememberZoom`, host as `URL.host()` gives it, `www.` and all).
    /// Not synced (not in `CloudSettingsKeys` on the Mac).
    pub const ZOOM_PREFIX: &str = "zoom.";
    /// Last open settings page.
    pub const SETTINGS_PAGE: &str = "settings.page";
    /// Linux only: search engine id (see [`crate::address::ENGINES`]).
    pub const SEARCH_ENGINE: &str = "search.engine";
    /// Linux only: custom search URL template (`{q}` or `%s`) when engine is `custom`.
    pub const SEARCH_CUSTOM_URL: &str = "search.custom_url";
    /// Brave Search API subscription token (`X-Subscription-Token`). Prefer
    /// env `BRAVE_SEARCH_API_KEY` when set. Never log the value.
    pub const BRAVE_SEARCH_API_KEY: &str = "search.brave_api_key";

    // ASX Satellite feature toggles (flat keys; nested `features` object also accepted).
    pub const FEATURE_SESSIONS: &str = "features.sessions";
    pub const FEATURE_AUTO_SAVE: &str = "features.auto_save";
    pub const FEATURE_VIEW_SOURCE: &str = "features.view_source";
    pub const FEATURE_NOTES: &str = "features.notes";
    pub const FEATURE_SEARCH_ALL_TABS: &str = "features.search_all_tabs";
    /// Phrase find across active tabs in the active container only (Ctrl+Alt+F).
    pub const FEATURE_FIND_IN_CONTAINER: &str = "features.find_in_container";
    pub const FEATURE_EXPORT_AS: &str = "features.export_as";
    pub const FEATURE_ACTIVITY_LOG: &str = "features.activity_log";
    pub const FEATURE_ALERTS: &str = "features.alerts";
    pub const FEATURE_BLOCKS: &str = "features.blocks";
    pub const FEATURE_PER_SITE_DATA: &str = "features.per_site_data";
    pub const FEATURE_INCOGNITO: &str = "features.incognito";
    pub const FEATURE_PAGE_TOOLS: &str = "features.page_tools";
    pub const FEATURE_HIBERNATION: &str = "features.hibernation";
    /// Persist containers/tabs across launches (`session.json` + silent
    /// container autosave). Default true. When false, quit leaves an empty
    /// session; Crash Recovery can still offer a restore toast.
    /// Kept in sync with [`SESSION_MEMORY`] (`off` → false, `tabs`/`full` → true).
    pub const FEATURE_REMEMBER_CONTAINERS: &str = "features.remember_containers";
    /// ASX Satellite Memory: `off` | `tabs` | `full`. Default `full`
    /// (today’s remember-everything behavior). Absent +
    /// [`FEATURE_REMEMBER_CONTAINERS`] false → `off`.
    pub const SESSION_MEMORY: &str = "session.memory";
    /// Last window width (points). Session chrome; restored only when
    /// [`SESSION_MEMORY`] is `full`.
    pub const WINDOW_WIDTH: &str = "window.width";
    /// Last window height (points). Session chrome; restored only when
    /// [`SESSION_MEMORY`] is `full`.
    pub const WINDOW_HEIGHT: &str = "window.height";
    /// On restore load policy when Startup Hibernation is on:
    /// `active` | `adjacent` | `all` | `first_n`. Default `active`.
    pub const RESTORE_LOAD: &str = "session.restore_load";
    /// How many tabs to wake when [`RESTORE_LOAD`] is `first_n`. Default 3.
    pub const RESTORE_LOAD_N: &str = "session.restore_load_n";
    /// Strip tracking query params (utm_, fbclid, gclid, …) on navigate.
    pub const FEATURE_CLEAR_URLS: &str = "features.clear_urls";
    /// Screenshot (Full Page / Visible × PNG / JPG / PDF). Legacy key kept.
    pub const FEATURE_FULL_PAGE_SHOT: &str = "features.full_page_shot";
    /// Alias for FEATURE_FULL_PAGE_SHOT (Feature 20 name).
    pub const FEATURE_SCREENSHOT: &str = "features.screenshot";
    /// Default screenshot format: `png` | `jpg` | `pdf`.
    pub const SCREENSHOT_DEFAULT_FORMAT: &str = "screenshot.default_format";
    /// Default region: `full` | `visible`.
    pub const SCREENSHOT_DEFAULT_REGION: &str = "screenshot.default_region";
    /// JPEG quality 1–100 (default 90).
    pub const SCREENSHOT_JPG_QUALITY: &str = "screenshot.jpg_quality";
    /// Speculative warm-up: visit stats + DIY DNS on session open.
    pub const FEATURE_SPECULATIVE_WARMUP: &str = "features.speculative_warmup";
    /// Per-site / global page dark mode (CSS invert filter).
    pub const FEATURE_DARK_READER: &str = "features.dark_reader";
    /// Custom new-tab page (clock + last session hint).
    pub const FEATURE_NEWTAB: &str = "features.newtab";
    /// Show Home in the nav chrome (left of Back). Default on.
    pub const FEATURE_HOME_BUTTON: &str = "features.home_button";
    /// When true, inactive chrome (Back/Forward/Reopen/…) stays visible but
    /// greyed. When false (default), those controls are hidden until they work.
    pub const FEATURE_SHOW_INACTIVE_CHROME: &str = "features.show_inactive_chrome";
    /// Vimium-style keyboard shortcuts for tabs.
    pub const FEATURE_VIMIUM: &str = "features.vimium";
    /// Tab groups (Establish Group name modal, collapse, parent/child chrome).
    /// Default on. Off hides the Nav Group control and Group… tab menu.
    pub const FEATURE_TAB_GROUPS: &str = "features.tab_groups";
    /// Auto-group tabs in the current container by registrable domain (eTLD+1).
    /// Default on. Settings → Tabs; off leaves existing auto groups untouched.
    pub const FEATURE_AUTO_GROUP_BY_DOMAIN: &str = "features.auto_group_by_domain";
    /// Global auto-group ignore patterns (blacklist). JSON array of strings.
    /// Exact domain, `*.example.com`, scheme prefix (`asx://`), or `host:port`.
    /// Not regex. Not a whitelist. Not per-container.
    pub const AUTOGROUP_IGNORE_DOMAINS: &str = "autogroup.ignore_domains";
    /// Cloudflare WARP / free VPN per container (Compatibility Container).
    pub const FEATURE_WARP: &str = "features.warp";
    /// VPN backend: `warp` (default), `proton`, or `guardwire` (custom SOCKS).
    pub const VPN_PROVIDER: &str = "vpn.provider";
    /// GuardWire custom SOCKS URI, e.g. `socks5://127.0.0.1:1080`.
    pub const VPN_CUSTOM_PROXY: &str = "vpn.custom_proxy";
    pub const FEATURE_PROPERTIES: &str = "features.properties";
    pub const FEATURE_STATS: &str = "features.stats";
    pub const FEATURE_SUMMARIZE: &str = "features.summarize";
    /// Deep Thought Brief (form 42): deterministic research answer-form from open tabs.
    pub const FEATURE_DEEP_THOUGHT: &str = "features.deep_thought";
    /// Reason panel: deterministic FactSheet (asx-fact) + optional bridge.
    pub const FEATURE_REASON: &str = "features.reason";
    /// Optional LLM escalation for Reason (default OFF; router/prose behind bridge).
    pub const FEATURE_REASON_LLM: &str = "features.reason_llm";
    /// Auto-save interval seconds (15 / 30 / 60 / 300). Default 30.
    pub const AUTO_SAVE_INTERVAL: &str = "auto_save.interval_secs";
    /// Save for Later / Reading List (URL bookmarks; not offline page download).
    pub const FEATURE_READING_LIST: &str = "features.reading_list";
    /// Star System — global starred URL references (no article cache).
    pub const FEATURE_STAR_SYSTEM: &str = "features.star_system";
    /// WCAG 2.1 AA touch targets — strip/chrome buttons ≥44×44 CSS px.
    pub const FEATURE_LARGE_TOUCH_TARGETS: &str = "features.large_touch_targets";
    /// Show the header a11y/tool strip (Aa | tools). Per-icon visibility
    /// lives in accessibility.json (`strip.*`); one tool flag must not hide Aa.
    pub const FEATURE_A11Y_HEADER_STRIP: &str = "features.a11y_header_strip";
    /// Right-edge page scroll strip (Home / Page Up / Page Down / End). Default on.
    /// Styling stays dark ASX chrome even in light theme.
    pub const A11Y_PAGE_SCROLL_STRIP: &str = "a11y.page_scroll_strip";
    /// Crash report consent: `ask` (default) | `always` | `never`.
    /// Local reports always save; network submit only when Ask→Submit or Always.
    pub const CRASH_REPORTS_MODE: &str = "crash_reports.mode";
    /// Experimental flag: keep the machine awake via `systemd-inhibit`
    /// while Satellite is open (`asx://flags/experimental`). Default false.
    pub const FLAGS_STAY_AWAKE: &str = "flags.stay_awake";
    /// Experimental: mirror horizontal tab strip + open-tab insert for RTL
    /// (`asx://flags/experimental/rtl-tabs`). Default false.
    pub const FLAGS_RTL_TABS: &str = "flags.rtl_tabs";
    /// When true, enable [`FLAGS_RTL_TABS`] when the primary UI locale is RTL.
    pub const FLAGS_RTL_TABS_AUTO: &str = "flags.rtl_tabs_auto";
    /// User-facing reading / tab-strip direction: `ltr` | `rtl` | `auto`.
    /// `auto` follows GTK locale direction (app) or primary UI locale (shell).
    pub const UI_READING_DIRECTION: &str = "ui.reading_direction";
    /// BCP-47 language code for on-demand UI pack (`en`, `ar`, …).
    pub const UI_LANGUAGE_PACK: &str = "ui.language_pack";
    /// Show GTK tooltips on chrome controls (aria-labels stay on). Default true.
    pub const UI_TOOLTIPS: &str = "ui.tooltips";
    /// Ordered header Aa-strip button ids (JSON string array). Mirror of accessibility.json.
    pub const A11Y_STRIP_LAYOUT: &str = "a11y.strip_layout";
    /// Experimental: force `document.documentElement.dir=rtl` on web pages.
    pub const FLAGS_FORCE_PAGE_RTL: &str = "flags.force_page_rtl";
}

/// ISO 639-1 prefixes treated as right-to-left for tab chrome.
pub const RTL_LANGUAGE_PREFIXES: &[&str] = &[
    "he", "ar", "fa", "ur", "yi", "dv", "ps", "sd", "ku", "ug", "arc",
];

/// Whether `tag` (BCP 47, e.g. `he-IL`) is an RTL language.
pub fn language_tag_is_rtl(tag: &str) -> bool {
    let base = tag
        .split('-')
        .next()
        .unwrap_or(tag)
        .to_ascii_lowercase();
    RTL_LANGUAGE_PREFIXES
        .iter()
        .any(|p| base.as_str() == *p)
}

/// Primary UI language tag from `LANGUAGE` / `LC_*` / `LANG` (first entry).
pub fn primary_ui_language_tag() -> String {
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    let raw = set("LANGUAGE")
        .or_else(|| set("LC_ALL"))
        .or_else(|| set("LC_MESSAGES"))
        .or_else(|| set("LANG"))
        .unwrap_or_default();
    for entry in raw.split(':') {
        let base = entry.trim().split('@').next().unwrap_or(entry);
        let base = base.split('.').next().unwrap_or(base);
        if base.is_empty() || base.eq_ignore_ascii_case("c") || base.eq_ignore_ascii_case("posix") {
            continue;
        }
        let mut parts = base.split(['_', '-']);
        let lang = match parts.next() {
            Some(l) if (2..=3).contains(&l.len()) && l.chars().all(|c| c.is_ascii_alphabetic()) => {
                l.to_ascii_lowercase()
            }
            _ => continue,
        };
        let mut out = lang;
        for p in parts {
            if p.is_empty() {
                continue;
            }
            out.push('-');
            if p.len() == 2 {
                out.push_str(&p.to_ascii_uppercase());
            } else {
                out.push_str(&p.to_ascii_lowercase());
            }
        }
        return out;
    }
    "en-US".to_string()
}

/// Flip `p + 1` insert semantics to `p` when mirroring tab open for RTL.
pub fn rtl_mirror_open_index(explicit: Option<usize>, at_end: bool) -> Option<usize> {
    if at_end {
        return explicit;
    }
    match explicit {
        Some(i) if i > 0 => Some(i - 1),
        other => other,
    }
}

/// The keys the cloud `settings` document may carry (`CloudSettingsKeys.allowed`).
pub const CLOUD_SETTINGS_KEYS: [&str; 9] = [
    keys::LOOK,
    keys::SIDEBAR,
    keys::GLYPH,
    keys::TABS_SWITCHING,
    keys::TABS_SLEEP,
    keys::SPACES_SWIPE,
    keys::SHIELD,
    keys::AUTOCORRECT,
    keys::SECTIONS_ARCHIVE,
];

/// Light, dark, or follow the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Look {
    Light,
    #[default]
    Dark,
    System,
}

/// What a tab wears beside its title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Glyph {
    Letters,
    #[default]
    Icons,
}

/// What Ctrl+Tab chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabSwitching {
    #[default]
    Row,
    Recent,
}

/// When Today tabs are archived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArchiveAfter {
    H12,
    #[default]
    H24,
    H48,
    Never,
}

/// Chrome reading order for tabs and bidi alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReadingDirection {
    #[default]
    Auto,
    Ltr,
    Rtl,
}

impl ReadingDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            ReadingDirection::Ltr => "ltr",
            ReadingDirection::Rtl => "rtl",
            ReadingDirection::Auto => "auto",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "ltr" => Some(ReadingDirection::Ltr),
            "rtl" => Some(ReadingDirection::Rtl),
            "auto" => Some(ReadingDirection::Auto),
            _ => None,
        }
    }
}

/// How much of the last run to restore. Settings prefs (including this
/// radio and Aa appearance) always persist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionMemory {
    /// No `session.json` / geometry / tab restore. Next launch starts clean.
    Off,
    /// Tabs (and containers) only. No window size, sidebar width, split, or
    /// per-site zoom restore.
    Tabs,
    /// Window size, tabs, splits, sidebar geometry (current default).
    Full,
}

impl SessionMemory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Tabs => "tabs",
            Self::Full => "full",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "off" | "none" | "never" => Some(Self::Off),
            "tabs" | "tabs_only" | "tabs-only" => Some(Self::Tabs),
            "full" | "session" | "all" => Some(Self::Full),
            _ => None,
        }
    }

    pub fn remembers_tabs(self) -> bool {
        self != Self::Off
    }

    pub fn remembers_geometry(self) -> bool {
        self == Self::Full
    }
}

/// Where the tabs are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabsPosition {
    /// Across the top (Mac `sidebar == false`).
    #[default]
    Top,
    /// Down the left (Mac `sidebar == true`).
    Left,
    /// Down the right (ASX; column after the page).
    Right,
    /// Across the bottom (ASX; vertical mirror of Top).
    Bottom,
}

impl TabsPosition {
    pub fn as_str(self) -> &'static str {
        match self {
            TabsPosition::Top => "top",
            TabsPosition::Left => "left",
            TabsPosition::Right => "right",
            TabsPosition::Bottom => "bottom",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "top" => Some(TabsPosition::Top),
            "left" => Some(TabsPosition::Left),
            "right" => Some(TabsPosition::Right),
            "bottom" => Some(TabsPosition::Bottom),
            _ => None,
        }
    }
    /// Column beside the page (left or right), not the top/bottom bar.
    pub fn is_side(self) -> bool {
        matches!(self, TabsPosition::Left | TabsPosition::Right)
    }
    /// Tab row integrated in the window chrome (top or bottom).
    pub fn is_bar(self) -> bool {
        matches!(self, TabsPosition::Top | TabsPosition::Bottom)
    }
}

macro_rules! string_enum {
    ($t:ty { $($v:ident = $s:literal),* $(,)? }) => {
        impl $t {
            /// The stored string.
            pub fn as_str(self) -> &'static str {
                match self { $(<$t>::$v => $s),* }
            }
            /// From the stored string.
            pub fn parse(s: &str) -> Option<Self> {
                match s { $($s => Some(<$t>::$v),)* _ => None }
            }
        }
    };
}
string_enum!(Look { Light = "light", Dark = "dark", System = "system" });
string_enum!(Glyph { Letters = "letters", Icons = "icons" });
string_enum!(TabSwitching { Row = "row", Recent = "recent" });
string_enum!(ArchiveAfter { H12 = "h12", H24 = "h24", H48 = "h48", Never = "never" });

impl ArchiveAfter {
    /// The window in hours; `None` for never (`Sections.Archive.hours`).
    pub fn hours(self) -> Option<f64> {
        match self {
            ArchiveAfter::H12 => Some(12.0),
            ArchiveAfter::H24 => Some(24.0),
            ArchiveAfter::H48 => Some(48.0),
            ArchiveAfter::Never => None,
        }
    }
}

/// The settings object. Mutations bump [`Settings::generation`]; persist
/// [`Settings::values`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    values: Map<String, Value>,
    generation: u64,
}

impl Settings {
    /// From the file's object.
    pub fn new(values: Map<String, Value>) -> Self {
        Settings {
            values,
            generation: 0,
        }
    }

    /// Every stored key, as written to the file.
    pub fn values(&self) -> &Map<String, Value> {
        &self.values
    }

    /// Bumped on every change.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// A raw value.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// Set a raw value (no-op if unchanged).
    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        let value = value.into();
        if self.values.get(key) != Some(&value) {
            self.values.insert(key.to_string(), value);
            self.generation += 1;
        }
    }

    /// Remove a key.
    pub fn remove(&mut self, key: &str) {
        if self.values.remove(key).is_some() {
            self.generation += 1;
        }
    }

    /// Settings › “Allow multiple instances” (default off → single instance).
    pub fn allow_multiple_instances(&self) -> bool {
        if self.values.contains_key(keys::ALLOW_MULTIPLE_INSTANCES) {
            return self.bool_or(keys::ALLOW_MULTIPLE_INSTANCES, false);
        }
        if self.values.contains_key(keys::SINGLE_INSTANCE) {
            return !self.bool_or(keys::SINGLE_INSTANCE, false);
        }
        false
    }

    /// A bool, or `default`. Accepts `"true"`/`"false"` strings and 0/1 too.
    pub fn bool_or(&self, key: &str, default: bool) -> bool {
        match self.values.get(key) {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) if s == "true" || s == "false" => s == "true",
            Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(default),
            _ => default,
        }
    }

    /// A string, if stored as one.
    pub fn string(&self, key: &str) -> Option<&str> {
        self.values.get(key).and_then(Value::as_str)
    }

    /// A number, if stored as one.
    pub fn number(&self, key: &str) -> Option<f64> {
        self.values.get(key).and_then(Value::as_f64)
    }

    /// Light/dark/system (default dark).
    pub fn look(&self) -> Look {
        self.string(keys::LOOK)
            .and_then(Look::parse)
            .unwrap_or_default()
    }
    pub fn set_look(&mut self, v: Look) {
        self.set(keys::LOOK, v.as_str());
    }

    /// Tabs on top, left, or right.
    pub fn tabs_position(&self) -> TabsPosition {
        if let Some(p) = self.string(keys::TABS_POSITION).and_then(TabsPosition::parse) {
            return p;
        }
        let left = match self.values.get(keys::SIDEBAR) {
            Some(_) => self.bool_or(keys::SIDEBAR, false),
            None => self.string(keys::MANNER) == Some("side"),
        };
        if left {
            TabsPosition::Left
        } else {
            TabsPosition::Top
        }
    }
    pub fn set_tabs_position(&mut self, p: TabsPosition) {
        self.set(keys::TABS_POSITION, p.as_str());
        // Keep Mac/cloud `sidebar` in sync: only Left is a sidebar there.
        self.set(keys::SIDEBAR, p == TabsPosition::Left);
    }

    /// Column width, if one was dragged.
    pub fn sidebar_width(&self) -> Option<f64> {
        self.number(keys::SIDEBAR_WIDTH)
    }
    pub fn set_sidebar_width(&mut self, w: f64) {
        self.set(keys::SIDEBAR_WIDTH, w);
    }

    pub fn sidebar_collapsed(&self) -> bool {
        self.bool_or(keys::SIDEBAR_COLLAPSED, false)
    }
    pub fn set_sidebar_collapsed(&mut self, collapsed: bool) {
        self.set(keys::SIDEBAR_COLLAPSED, collapsed);
    }

    pub fn glyph(&self) -> Glyph {
        self.string(keys::GLYPH)
            .and_then(Glyph::parse)
            .unwrap_or_default()
    }
    pub fn set_glyph(&mut self, v: Glyph) {
        self.set(keys::GLYPH, v.as_str());
    }

    pub fn tab_switching(&self) -> TabSwitching {
        self.string(keys::TABS_SWITCHING)
            .and_then(TabSwitching::parse)
            .unwrap_or_default()
    }
    pub fn set_tab_switching(&mut self, v: TabSwitching) {
        self.set(keys::TABS_SWITCHING, v.as_str());
    }

    /// Idle tabs sleep (default true).
    pub fn sleeps_tabs(&self) -> bool {
        self.bool_or(keys::TABS_SLEEP, true)
    }
    pub fn set_sleeps_tabs(&mut self, on: bool) {
        self.set(keys::TABS_SLEEP, on);
    }

    /// Newly opened tabs take focus (default true).
    pub fn focus_tabs_on_open(&self) -> bool {
        self.bool_or(keys::TABS_FOCUS_ON_OPEN, true)
    }
    pub fn set_focus_tabs_on_open(&mut self, on: bool) {
        self.set(keys::TABS_FOCUS_ON_OPEN, on);
    }

    /// Seconds before an idle tab sleeps (default 30 minutes).
    pub fn sleep_after_secs(&self) -> f64 {
        self.number(keys::SLEEP_AFTER)
            .filter(|s| *s > 0.0)
            .unwrap_or(1800.0)
    }

    /// `sleep.after` was set by hand (measurements): every tab past it
    /// sleeps, whatever the memory budget says (Mac `sleepIdle`).
    pub fn sleep_after_set(&self) -> bool {
        self.number(keys::SLEEP_AFTER).is_some_and(|s| s > 0.0)
    }

    /// `sleep.keep`, when set: how many pages stay loaded.
    pub fn sleep_keep(&self) -> Option<usize> {
        self.number(keys::SLEEP_KEEP)
            .filter(|n| *n >= 1.0)
            .map(|n| n as usize)
    }

    /// The ad blocker (default on).
    pub fn shield(&self) -> bool {
        self.bool_or(keys::SHIELD, true)
    }
    pub fn set_shield(&mut self, on: bool) {
        self.set(keys::SHIELD, on);
    }

    /// Hosts the ad blocker is off for.
    pub fn shield_paused(&self) -> Vec<String> {
        match self.values.get(keys::SHIELD_PAUSED) {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        }
    }
    /// Whether the ad blocker is off on `host`.
    pub fn shield_paused_on(&self, host: &str) -> bool {
        self.shield_paused().iter().any(|h| h == host)
    }
    /// Turn the ad blocker off (or back on) for one host; stored sorted.
    pub fn set_shield_paused(&mut self, host: &str, off: bool) {
        let mut hosts = self.shield_paused();
        hosts.retain(|h| h != host);
        if off {
            hosts.push(host.to_string());
        }
        hosts.sort();
        hosts.dedup();
        self.set(keys::SHIELD_PAUSED, Value::from(hosts));
    }
    /// Whether the shield applies to `host`.
    pub fn shield_active_on(&self, host: &str) -> bool {
        self.shield() && !self.shield_paused_on(host)
    }

    /// Patterns that skip Auto-Group (`autogroup.ignore_domains`). Empty default.
    pub fn autogroup_ignore_domains(&self) -> Vec<String> {
        match self.values.get(keys::AUTOGROUP_IGNORE_DOMAINS) {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .filter(|s| !s.trim().is_empty())
                .collect(),
            Some(Value::String(s)) => s
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn set_autogroup_ignore_domains(&mut self, patterns: Vec<String>) {
        self.set(keys::AUTOGROUP_IGNORE_DOMAINS, Value::from(patterns));
    }

    /// The download folder, if chosen.
    pub fn downloads_dir(&self) -> Option<&str> {
        self.string(keys::DOWNLOADS)
    }
    pub fn set_downloads_dir(&mut self, path: &str) {
        self.set(keys::DOWNLOADS, path);
    }
    pub fn downloads_ask(&self) -> bool {
        self.bool_or(keys::DOWNLOADS_ASK, true)
    }
    pub fn set_downloads_ask(&mut self, ask: bool) {
        self.set(keys::DOWNLOADS_ASK, ask);
    }
    pub fn saves_passwords(&self) -> bool {
        self.bool_or(keys::PASSWORDS_SAVE, true)
    }
    pub fn fills_passwords(&self) -> bool {
        self.bool_or(keys::PASSWORDS_FILL, true)
    }
    pub fn fills_codes(&self) -> bool {
        self.bool_or(keys::PASSWORDS_CODES, true)
    }
    pub fn fills_everything(&self) -> bool {
        self.bool_or(keys::AUTOFILL_EVERYTHING, true)
    }
    pub fn welcomed(&self) -> bool {
        self.bool_or(keys::WELCOMED, false) || self.values.contains_key(keys::GLYPH)
    }
    /// Spell check in editable fields. Satellite default **true**.
    pub fn autocorrect(&self) -> bool {
        self.bool_or(keys::AUTOCORRECT, true)
    }
    pub fn archive_after(&self) -> ArchiveAfter {
        self.string(keys::SECTIONS_ARCHIVE)
            .and_then(ArchiveAfter::parse)
            .unwrap_or_default()
    }
    pub fn set_archive_after(&mut self, v: ArchiveAfter) {
        self.set(keys::SECTIONS_ARCHIVE, v.as_str());
    }

    /// ASX Satellite Memory (`session.memory`). Default [`SessionMemory::Full`].
    pub fn session_memory(&self) -> SessionMemory {
        if let Some(m) = self.string(keys::SESSION_MEMORY).and_then(SessionMemory::parse) {
            return m;
        }
        if self.bool_or(keys::FEATURE_REMEMBER_CONTAINERS, true) {
            SessionMemory::Full
        } else {
            SessionMemory::Off
        }
    }

    pub fn set_session_memory(&mut self, memory: SessionMemory) {
        self.set(keys::SESSION_MEMORY, memory.as_str());
        self.set(keys::FEATURE_REMEMBER_CONTAINERS, memory.remembers_tabs());
    }

    pub fn remembers_tabs(&self) -> bool {
        self.session_memory().remembers_tabs()
    }

    pub fn remembers_geometry(&self) -> bool {
        self.session_memory().remembers_geometry()
    }

    /// The zoom kept for `host` (1.0 when none).
    pub fn zoom_for(&self, host: &str) -> f64 {
        self.number(&format!("{}{host}", keys::ZOOM_PREFIX))
            .unwrap_or(1.0)
    }
    /// Keep `zoom` for `host`; 100% forgets it (Mac `Tab.rememberZoom`).
    pub fn set_zoom_for(&mut self, host: &str, zoom: f64) {
        let key = format!("{}{host}", keys::ZOOM_PREFIX);
        if (zoom - 1.0).abs() < 0.01 {
            self.remove(&key);
        } else {
            self.set(&key, zoom);
        }
    }

    /// The search engine (Linux; Brave by default).
    pub fn search_engine(&self) -> &'static crate::address::SearchEngine {
        crate::address::SearchEngine::by_id(
            self.string(keys::SEARCH_ENGINE)
                .unwrap_or(crate::address::DEFAULT_ENGINE_ID),
        )
    }
    pub fn set_search_engine(&mut self, id: &str) {
        self.set(keys::SEARCH_ENGINE, id);
    }

    /// Custom search URL template (`{q}` or `%s`). Empty → Brave template fallback.
    pub fn search_custom_url(&self) -> String {
        self.string(keys::SEARCH_CUSTOM_URL)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("https://search.brave.com/search?q={q}")
            .to_string()
    }
    pub fn set_search_custom_url(&mut self, url: &str) {
        let t = url.trim();
        if t.is_empty() {
            self.remove(keys::SEARCH_CUSTOM_URL);
        } else {
            self.set(keys::SEARCH_CUSTOM_URL, t);
        }
    }

    /// Template used for omnibox search (Custom uses `search.custom_url`).
    pub fn search_template(&self) -> String {
        let engine = self.search_engine();
        if engine.id == "custom" {
            self.search_custom_url()
        } else {
            engine.template.to_string()
        }
    }

    pub fn flags_rtl_tabs(&self) -> bool {
        self.bool_or(keys::FLAGS_RTL_TABS, false)
    }

    pub fn set_flags_rtl_tabs(&mut self, on: bool) {
        self.set(keys::FLAGS_RTL_TABS, on);
    }

    pub fn flags_rtl_tabs_auto(&self) -> bool {
        self.bool_or(keys::FLAGS_RTL_TABS_AUTO, false)
    }

    pub fn set_flags_rtl_tabs_auto(&mut self, on: bool) {
        self.set(keys::FLAGS_RTL_TABS_AUTO, on);
    }

    pub fn reading_direction(&self) -> ReadingDirection {
        self.string(keys::UI_READING_DIRECTION)
            .and_then(ReadingDirection::parse)
            .unwrap_or_default()
    }

    pub fn set_reading_direction(&mut self, d: ReadingDirection) {
        self.set(keys::UI_READING_DIRECTION, d.as_str());
    }

    pub fn reading_direction_explicit(&self) -> bool {
        self.string(keys::UI_READING_DIRECTION).is_some()
    }

    pub fn flags_force_page_rtl(&self) -> bool {
        self.bool_or(keys::FLAGS_FORCE_PAGE_RTL, false)
    }

    pub fn set_flags_force_page_rtl(&mut self, on: bool) {
        self.set(keys::FLAGS_FORCE_PAGE_RTL, on);
    }

    /// RTL tab chrome when `system_auto_rtl` is GTK locale direction (or fallback).
    pub fn rtl_tabs_effective_for(&self, system_auto_rtl: bool) -> bool {
        if self.flags_rtl_tabs() {
            return true;
        }
        match self.reading_direction() {
            ReadingDirection::Rtl => true,
            ReadingDirection::Ltr => false,
            ReadingDirection::Auto => {
                if system_auto_rtl {
                    return true;
                }
                if !self.reading_direction_explicit() && self.flags_rtl_tabs_auto() {
                    return language_tag_is_rtl(&primary_ui_language_tag());
                }
                false
            }
        }
    }

    /// Manual RTL tabs or auto when primary locale is RTL (no GTK; tab insert paths).
    pub fn rtl_tabs_effective(&self) -> bool {
        let locale_rtl = language_tag_is_rtl(&primary_ui_language_tag());
        self.rtl_tabs_effective_for(locale_rtl)
    }

    /// The cloud `settings` document's values for this device: the allowed
    /// keys that are set, as strings (`CloudApply`).
    pub fn cloud_values(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        out.insert(keys::LOOK.into(), self.look().as_str().into());
        out.insert(
            keys::SIDEBAR.into(),
            (self.tabs_position() == TabsPosition::Left).to_string(),
        );
        out.insert(keys::GLYPH.into(), self.glyph().as_str().into());
        out.insert(
            keys::TABS_SWITCHING.into(),
            self.tab_switching().as_str().into(),
        );
        out.insert(keys::TABS_SLEEP.into(), self.sleeps_tabs().to_string());
        out.insert(
            keys::SPACES_SWIPE.into(),
            self.string(keys::SPACES_SWIPE)
                .unwrap_or("system")
                .to_string(),
        );
        out.insert(keys::SHIELD.into(), self.shield().to_string());
        out.insert(keys::AUTOCORRECT.into(), self.autocorrect().to_string());
        out.insert(
            keys::SECTIONS_ARCHIVE.into(),
            self.archive_after().as_str().into(),
        );
        filter_cloud_values(&out)
    }

    /// Apply a cloud document's values (filtered first). Booleans are stored
    /// as booleans, enums as strings.
    pub fn apply_cloud_values(&mut self, values: &BTreeMap<String, String>) {
        for (k, v) in filter_cloud_values(values) {
            match k.as_str() {
                keys::SIDEBAR | keys::TABS_SLEEP | keys::SHIELD | keys::AUTOCORRECT => {
                    self.set(&k, v == "true")
                }
                _ => self.set(&k, v),
            }
        }
    }
}

/// Only the allowed keys, and only values of the expected shape
/// (`CloudSettingsKeys.filter`).
pub fn filter_cloud_values(values: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    values
        .iter()
        .filter(|(k, v)| {
            CLOUD_SETTINGS_KEYS.contains(&k.as_str())
                && match k.as_str() {
                    keys::LOOK => ["light", "dark", "system"].contains(&v.as_str()),
                    keys::GLYPH => ["letters", "icons"].contains(&v.as_str()),
                    keys::TABS_SWITCHING => ["row", "recent"].contains(&v.as_str()),
                    keys::SPACES_SWIPE => ["system", "natural", "inverted"].contains(&v.as_str()),
                    keys::SECTIONS_ARCHIVE => ["h12", "h24", "h48", "never"].contains(&v.as_str()),
                    _ => v.as_str() == "true" || v.as_str() == "false",
                }
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Read `settings.json` before GTK starts. Default **false** (single instance).
pub fn peek_allow_multiple_instances() -> bool {
    let path = crate::store::Paths::from_env().config.join("settings.json");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    let Some(obj) = v.as_object() else {
        return false;
    };
    if let Some(b) = json_bool(obj.get(keys::ALLOW_MULTIPLE_INSTANCES)) {
        return b;
    }
    if let Some(b) = json_bool(obj.get(keys::SINGLE_INSTANCE)) {
        return !b;
    }
    false
}

fn json_bool(v: Option<&Value>) -> Option<bool> {
    match v? {
        Value::Bool(b) => Some(*b),
        Value::String(s) if s == "true" || s == "false" => Some(s == "true"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_round_trip() {
        let mut s = Settings::default();
        assert_eq!(s.look(), Look::Dark);
        assert!(s.shield());
        assert_eq!(s.tabs_position(), TabsPosition::Top);
        s.set(keys::MANNER, "side");
        assert_eq!(s.tabs_position(), TabsPosition::Left);
        s.set_tabs_position(TabsPosition::Top);
        assert_eq!(s.tabs_position(), TabsPosition::Top);
        s.set_tabs_position(TabsPosition::Right);
        assert_eq!(s.tabs_position(), TabsPosition::Right);
        assert_eq!(s.string(keys::TABS_POSITION), Some("right"));
        assert!(!s.bool_or(keys::SIDEBAR, true), "Right is not Mac sidebar");
        s.set_tabs_position(TabsPosition::Bottom);
        assert_eq!(s.tabs_position(), TabsPosition::Bottom);
        assert_eq!(TabsPosition::parse("bottom"), Some(TabsPosition::Bottom));
        assert!(TabsPosition::Right.is_side());
        assert!(!TabsPosition::Top.is_side());
        assert!(TabsPosition::Bottom.is_bar());
        s.set_shield_paused("b.test", true);
        s.set_shield_paused("a.test", true);
        assert_eq!(s.shield_paused(), vec!["a.test", "b.test"]);
        assert!(!s.shield_active_on("a.test"));
        s.set_shield_paused("a.test", false);
        assert!(s.shield_active_on("a.test"));
        assert_eq!(s.search_engine().id, "brave");
        let mut cloud = BTreeMap::new();
        cloud.insert("look".to_string(), "dark".to_string());
        cloud.insert("glyph".to_string(), "weird".to_string());
        cloud.insert("passkeys".to_string(), "true".to_string());
        cloud.insert("shield".to_string(), "false".to_string());
        s.apply_cloud_values(&cloud);
        assert_eq!(s.look(), Look::Dark);
        assert!(!s.shield());
        assert!(s.get("passkeys").is_none());
        assert_eq!(s.cloud_values()["look"], "dark");
    }

    #[test]
    fn zoom_is_kept_per_host_and_forgotten_at_100() {
        let mut s = Settings::default();
        assert_eq!(s.zoom_for("www.example.com"), 1.0);
        s.set_zoom_for("www.example.com", 1.25);
        assert_eq!(s.number("zoom.www.example.com"), Some(1.25));
        assert_eq!(s.zoom_for("www.example.com"), 1.25);
        assert_eq!(s.zoom_for("example.com"), 1.0);
        assert!(!s.cloud_values().contains_key("zoom.www.example.com"));
        s.set_zoom_for("www.example.com", 1.0);
        assert!(s.get("zoom.www.example.com").is_none());
        assert_eq!(ArchiveAfter::H48.hours(), Some(48.0));
        assert_eq!(ArchiveAfter::Never.hours(), None);
    }

    #[test]
    fn rtl_locale_and_mirror() {
        assert!(language_tag_is_rtl("he-IL"));
        assert!(language_tag_is_rtl("ar"));
        assert!(!language_tag_is_rtl("en-US"));
        assert_eq!(rtl_mirror_open_index(Some(3), false), Some(2));
        assert_eq!(rtl_mirror_open_index(Some(0), false), Some(0));
        assert_eq!(rtl_mirror_open_index(Some(2), true), Some(2));
        let mut s = Settings::default();
        assert!(!s.rtl_tabs_effective());
        s.set_flags_rtl_tabs(true);
        assert!(s.rtl_tabs_effective());
        s.set_flags_rtl_tabs(false);
        s.set_reading_direction(ReadingDirection::Rtl);
        assert!(s.rtl_tabs_effective());
        s.set_reading_direction(ReadingDirection::Ltr);
        assert!(!s.rtl_tabs_effective());
        s.set_reading_direction(ReadingDirection::Auto);
        assert!(s.rtl_tabs_effective_for(true));
        assert!(!s.rtl_tabs_effective_for(false));
    }

    #[test]
    fn auto_group_by_domain_defaults_on_and_persists_off() {
        let mut s = Settings::default();
        assert!(
            s.bool_or(keys::FEATURE_AUTO_GROUP_BY_DOMAIN, true),
            "absent key → default ON"
        );
        s.set(keys::FEATURE_AUTO_GROUP_BY_DOMAIN, false);
        assert!(!s.bool_or(keys::FEATURE_AUTO_GROUP_BY_DOMAIN, true));
        s.set(keys::FEATURE_AUTO_GROUP_BY_DOMAIN, true);
        assert!(s.bool_or(keys::FEATURE_AUTO_GROUP_BY_DOMAIN, true));
        assert_eq!(
            keys::FEATURE_AUTO_GROUP_BY_DOMAIN,
            "features.auto_group_by_domain"
        );
    }

    #[test]
    fn session_memory_defaults_full_and_migrates_remember_containers() {
        let mut s = Settings::default();
        assert_eq!(s.session_memory(), SessionMemory::Full);
        assert!(s.remembers_tabs());
        assert!(s.remembers_geometry());
        s.set(keys::FEATURE_REMEMBER_CONTAINERS, false);
        assert_eq!(s.session_memory(), SessionMemory::Off);
        assert!(!s.remembers_tabs());
        assert!(!s.remembers_geometry());
        s.set_session_memory(SessionMemory::Tabs);
        assert_eq!(s.string(keys::SESSION_MEMORY), Some("tabs"));
        assert!(s.bool_or(keys::FEATURE_REMEMBER_CONTAINERS, false));
        assert!(s.remembers_tabs());
        assert!(!s.remembers_geometry());
        s.set_session_memory(SessionMemory::Full);
        assert_eq!(s.session_memory(), SessionMemory::Full);
        s.set_session_memory(SessionMemory::Off);
        assert!(!s.bool_or(keys::FEATURE_REMEMBER_CONTAINERS, true));
        assert_eq!(keys::SESSION_MEMORY, "session.memory");
        assert_eq!(keys::WINDOW_WIDTH, "window.width");
        assert_eq!(keys::WINDOW_HEIGHT, "window.height");
    }

    fn autogroup_ignore_domains_default_empty_and_persists() {
        let mut s = Settings::default();
        assert!(s.autogroup_ignore_domains().is_empty());
        assert_eq!(keys::AUTOGROUP_IGNORE_DOMAINS, "autogroup.ignore_domains");
        s.set_autogroup_ignore_domains(vec![
            "reddit.com".into(),
            "*.example.com".into(),
            "asx://".into(),
            "localhost:3000".into(),
        ]);
        assert_eq!(
            s.autogroup_ignore_domains(),
            vec![
                "reddit.com",
                "*.example.com",
                "asx://",
                "localhost:3000"
            ]
        );
        s.set_autogroup_ignore_domains(Vec::new());
        assert!(s.autogroup_ignore_domains().is_empty());
    }
}
