//! Accessibility (`Aa`) modal — Brave.ai Tier-1 matrix.
//!
//! Instant apply via WebKitGTK settings + user style sheets + page JS.
//! Persist: `~/.config/copper/accessibility.json`.
//! Screen-reader safety: never `display:none` on semantics; Force ARIA only adds.

use crate::actions::{
    Command, SettingsPage, register_action, register_command, register_settings_page,
};
use crate::features::asx_tts;
use crate::features::reader;
use crate::features::settings as settings_ui;
use crate::shell::{GtkShell, Shell};
use copper_core::TabId;
use copper_engine::{
    Frames, PageView, StyleLevel, StyleSheetId, UserStyleSheet, WeakPage, World,
};
use copper_engine_webkitgtk::WebKitPage;
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const FILE: &str = "accessibility.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ColorFilter {
    #[default]
    None,
    Protanopia,
    Deuteranopia,
    Tritanopia,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct A11yState {
    pub text_size: f64,
    pub text_only_zoom: bool,
    pub min_font_size: u32,
    pub font_family: String,
    pub line_height: f64,
    pub word_spacing: f64,
    pub high_contrast: bool,
    pub force_dark: bool,
    pub reduce_motion: bool,
    pub color_filter: ColorFilter,
    pub color_filter_severity: f64,
    pub large_cursor: bool,
    pub autoplay_off: bool,
    pub caret_browsing: bool,
    pub force_aria: bool,
    pub focus_not_obscured: bool,
    pub announce_tab_changes: bool,
}

impl Default for A11yState {
    fn default() -> Self {
        Self {
            text_size: 1.0,
            text_only_zoom: false,
            min_font_size: 0,
            font_family: "system".into(),
            line_height: 1.5,
            word_spacing: 0.0,
            high_contrast: false,
            force_dark: false,
            reduce_motion: false,
            color_filter: ColorFilter::None,
            color_filter_severity: 1.0,
            large_cursor: false,
            autoplay_off: false,
            caret_browsing: false,
            force_aria: false,
            focus_not_obscured: false,
            announce_tab_changes: false,
        }
    }
}

impl A11yState {
    pub fn is_active(&self) -> bool {
        let d = Self::default();
        self.text_size != d.text_size
            || self.text_only_zoom
            || self.min_font_size != 0
            || self.font_family != d.font_family
            || (self.line_height - d.line_height).abs() > 0.01
            || self.word_spacing > 0.0
            || self.high_contrast
            || self.force_dark
            || self.reduce_motion
            || self.color_filter != ColorFilter::None
            || self.large_cursor
            || self.autoplay_off
            || self.caret_browsing
            || self.force_aria
            || self.focus_not_obscured
            || self.announce_tab_changes
    }

    fn build_css(&self) -> String {
        let mut rules = String::new();
        if self.min_font_size > 0 {
            // Prefer native minimum_font_size; CSS is a belt-and-suspenders.
            rules.push_str(&format!(
                "html {{ font-size: max(100%, {}px); }}\n",
                self.min_font_size
            ));
        }
        if self.font_family != "system" {
            let fam = match self.font_family.as_str() {
                "OpenDyslexic" => {
                    "'OpenDyslexic', 'Atkinson Hyperlegible', Verdana, Arial, sans-serif"
                }
                "Atkinson Hyperlegible" => {
                    "'Atkinson Hyperlegible', Verdana, Arial, sans-serif"
                }
                "Lexie Read" => "'Lexie Readable', Verdana, Arial, sans-serif",
                "Verdana" => "Verdana, Arial, sans-serif",
                "Arial" => "Arial, Helvetica, sans-serif",
                other => other,
            };
            rules.push_str(&format!(
                "body, p, li, td, th, input, textarea, button, a {{ font-family: {fam} !important; }}\n"
            ));
        }
        if (self.line_height - 1.5).abs() > 0.01 {
            rules.push_str(&format!(
                "body, p, li {{ line-height: {} !important; }}\n",
                self.line_height
            ));
        }
        if self.word_spacing > 0.0 {
            rules.push_str(&format!(
                "body, p, li {{ word-spacing: {}em !important; }}\n",
                self.word_spacing
            ));
        }
        if self.high_contrast {
            rules.push_str(
                ":root { filter: contrast(1.5) brightness(1.1) !important; }\n",
            );
        }
        if self.force_dark {
            rules.push_str(
                "html { background-color: #111 !important; filter: invert(1) hue-rotate(180deg) !important; }\n\
                 img, video, picture, canvas, svg, embed, object, iframe, [style*=\"background-image\"] {\n\
                   filter: invert(1) hue-rotate(180deg) !important;\n\
                 }\n",
            );
        }
        if self.reduce_motion {
            rules.push_str(
                "*, *::before, *::after {\n\
                   animation: none !important;\n\
                   transition: none !important;\n\
                   scroll-behavior: auto !important;\n\
                 }\n",
            );
        }
        if self.large_cursor {
            rules.push_str(
                "* { cursor: url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='32' height='32'%3E%3Ccircle cx='16' cy='16' r='12' fill='white' stroke='black' stroke-width='2'/%3E%3C/svg%3E\") 16 16, auto !important; }\n",
            );
        }
        if self.focus_not_obscured {
            rules.push_str(":root { scroll-padding-top: 80px; }\n");
            rules.push_str(
                "a, button, input, select, textarea, [tabindex] { scroll-margin-top: 80px; }\n",
            );
        }
        if self.color_filter != ColorFilter::None {
            rules.push_str(":root { filter: url(#asx-cvd) !important; }\n");
        }
        rules
    }

    fn color_matrix(&self) -> String {
        let full: [f64; 20] = match self.color_filter {
            ColorFilter::Protanopia => [
                0.152, 0.848, 0.0, 0.0, 0.0, 0.114, 0.886, 0.0, 0.0, 0.0, 0.0, 0.521, 0.479, 0.0,
                0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
            ],
            ColorFilter::Deuteranopia => [
                0.367, 0.633, 0.0, 0.0, 0.0, 0.189, 0.811, 0.0, 0.0, 0.0, 0.0, 0.42, 0.58, 0.0, 0.0,
                0.0, 0.0, 0.0, 1.0, 0.0,
            ],
            ColorFilter::Tritanopia => [
                0.95, 0.05, 0.0, 0.0, 0.0, 0.0, 0.433, 0.567, 0.0, 0.0, 0.0, 0.475, 0.525, 0.0, 0.0,
                0.0, 0.0, 0.0, 1.0, 0.0,
            ],
            ColorFilter::None => return String::new(),
        };
        let identity: [f64; 20] = [
            1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0,
        ];
        let sev = self.color_filter_severity.clamp(0.0, 1.0);
        (0..20)
            .map(|i| {
                let v = identity[i] + (full[i] - identity[i]) * sev;
                format!("{v:.5}")
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

thread_local! {
    static STATE: RefCell<A11yState> = RefCell::new(A11yState::default());
    static SHEETS: RefCell<HashMap<String, StyleSheetId>> = RefCell::new(HashMap::new());
    static BUTTONS: RefCell<Vec<glib::WeakRef<gtk::Button>>> = const { RefCell::new(Vec::new()) };
    static SAVE_GEN: Cell<u64> = const { Cell::new(0) };
    static DIALOG: RefCell<Option<glib::WeakRef<adw::Dialog>>> = const { RefCell::new(None) };
}

fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("copper").join(FILE)
}

fn load_disk() -> A11yState {
    std::fs::read(config_path())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_disk(state: &A11yState) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(b) = serde_json::to_vec_pretty(state) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, b).is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }
}

/// Accessibility "Block autoplay" — YouTube Shorts policy must Deny when on.
pub fn autoplay_blocked() -> bool {
    with_state(|s| s.autoplay_off)
}

fn with_state<R>(f: impl FnOnce(&A11yState) -> R) -> R {
    STATE.with(|s| f(&s.borrow()))
}

fn update_state(mut f: impl FnMut(&mut A11yState), shell: &Shell) {
    STATE.with(|s| f(&mut s.borrow_mut()));
    schedule_save();
    refresh_all(shell);
    refresh_buttons();
}

fn schedule_save() {
    let save_gen = SAVE_GEN.get() + 1;
    SAVE_GEN.set(save_gen);
    glib::timeout_add_local_once(Duration::from_millis(500), move || {
        if SAVE_GEN.get() != save_gen {
            return;
        }
        STATE.with(|s| save_disk(&s.borrow()));
    });
}

fn view_of(page: &WebKitPage) -> Option<webkit6::WebView> {
    page.widget().downcast::<webkit6::WebView>().ok()
}

fn apply_native(state: &A11yState, page: &WebKitPage) {
    let Some(view) = view_of(page) else { return };
    let Some(settings) = webkit6::prelude::WebViewExt::settings(&view) else {
        return;
    };
    settings.set_zoom_text_only(state.text_only_zoom);
    settings.set_media_playback_requires_user_gesture(state.autoplay_off);
    settings.set_enable_caret_browsing(state.caret_browsing);
    settings.set_minimum_font_size(state.min_font_size);
    // Text size: only nudge when a11y zoom differs from default; leave
    // per-site zoom alone when text_size is 1.0.
    if (state.text_size - 1.0).abs() > 0.01 {
        page.set_zoom(state.text_size.clamp(0.5, 3.0));
    }
}

fn apply_css(state: &A11yState, page: &impl PageView) {
    let page_key = format!("{}", page.page_id());
    SHEETS.with(|m| {
        if let Some(sid) = m.borrow_mut().remove(&page_key) {
            let _ = page.remove_user_style_sheet(sid);
        }
    });
    let css = state.build_css();
    if css.trim().is_empty() {
        return;
    }
    let sheet = UserStyleSheet::new(css)
        .frames(Frames::TopOnly)
        .level(StyleLevel::User);
    let sid = page.add_user_style_sheet(&sheet);
    SHEETS.with(|m| {
        m.borrow_mut().insert(page_key, sid);
    });
}

fn inject_page_js(state: &A11yState, page: &WebKitPage) {
    let matrix = state.color_matrix();
    let want_cvd = state.color_filter != ColorFilter::None;
    let want_focus = state.focus_not_obscured;
    let want_aria = state.force_aria;
    let want_announce = state.announce_tab_changes;

    let mut js = String::from(
        r#"(function(){
  document.getElementById('asx-cvd-svg')?.remove();
  document.getElementById('asx-a11y-live')?.remove();
"#,
    );

    if want_cvd {
        js.push_str(&format!(
            r#"
  var wrap=document.createElement('div');
  wrap.id='asx-cvd-svg';
  wrap.setAttribute('aria-hidden','true');
  wrap.innerHTML='<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs><filter id="asx-cvd" color-interpolation-filters="linearRGB"><feColorMatrix type="matrix" values="{matrix}"/></filter></defs></svg>';
  (document.body||document.documentElement).prepend(wrap);
"#
        ));
    }

    if want_focus {
        js.push_str(
            r#"
  if(!window.__asxFocusGuard){
    window.__asxFocusGuard=true;
    document.addEventListener('focusin',function(e){
      var el=e.target; if(!el||!el.getBoundingClientRect) return;
      var r=el.getBoundingClientRect();
      var h=document.querySelector('header,nav[role="banner"],[class*="sticky"],[class*="fixed"]');
      if(h && r.top < h.getBoundingClientRect().height){
        try{ el.scrollIntoView({block:'start',behavior:'instant'}); }catch(_){ el.scrollIntoView(true); }
      }
    }, true);
  }
"#,
        );
    }

    if want_aria {
        // Only ADD missing labels — never overwrite existing a11y names.
        js.push_str(
            r#"
  document.querySelectorAll('a:not([aria-label]):not([aria-labelledby])').forEach(function(a){
    if(a.getAttribute('aria-label')) return;
    if(a.textContent && a.textContent.trim()) return;
    if(a.title) { a.setAttribute('aria-label', a.title); return; }
    a.setAttribute('aria-label','link');
  });
  document.querySelectorAll('button:not([aria-label]):not([aria-labelledby])').forEach(function(b){
    if(b.getAttribute('aria-label')) return;
    if(b.textContent && b.textContent.trim()) return;
    if(b.title) { b.setAttribute('aria-label', b.title); return; }
    b.setAttribute('aria-label','button');
  });
  document.querySelectorAll('input:not([aria-label]):not([aria-labelledby]):not([id])').forEach(function(i){
    if(i.getAttribute('aria-label')) return;
    if(i.placeholder) { i.setAttribute('aria-label', i.placeholder); return; }
    if(i.name) { i.setAttribute('aria-label', i.name); return; }
    i.setAttribute('aria-label','input field');
  });
"#,
        );
    }

    if want_announce {
        js.push_str(
            r#"
  if(!document.getElementById('asx-a11y-live')){
    var live=document.createElement('div');
    live.id='asx-a11y-live';
    live.setAttribute('role','status');
    live.setAttribute('aria-live','polite');
    live.setAttribute('aria-atomic','true');
    live.style.cssText='position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0,0,0,0);';
    (document.body||document.documentElement).appendChild(live);
  }
  var liveEl=document.getElementById('asx-a11y-live');
  if(liveEl){
    var t=document.title||location.href;
    liveEl.textContent='';
    setTimeout(function(){ liveEl.textContent='Page: '+t; }, 50);
  }
"#,
        );
    }

    js.push_str("})();");

    let weak = page.downgrade();
    glib::spawn_future_local(async move {
        let Some(page) = weak.upgrade() else { return };
        let _ = page.eval(&js, &World::Page).await;
    });
}

fn apply(shell: &Shell, _id: &TabId, page: &WebKitPage) {
    let state = with_state(|s| s.clone());
    apply_native(&state, page);
    apply_css(&state, page);
    inject_page_js(&state, page);
    let _ = shell; // reserved for future toast/debug
}

fn refresh_all(shell: &Shell) {
    let pages: Vec<(TabId, WebKitPage)> = shell
        .pages_map()
        .borrow()
        .iter()
        .map(|(id, slot)| (id.clone(), slot.page.clone()))
        .collect();
    for (id, page) in pages {
        apply(shell, &id, &page);
    }
}

fn refresh_buttons() {
    let active = with_state(|s| s.is_active());
    BUTTONS.with(|list| {
        list.borrow_mut().retain(|w| {
            if let Some(btn) = w.upgrade() {
                if active {
                    btn.add_css_class("asx-a11y-active");
                } else {
                    btn.remove_css_class("asx-a11y-active");
                }
                true
            } else {
                false
            }
        });
    });
}

fn install_css() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(
        r#"
button.asx-a11y-active {
  box-shadow: inset 0 -2px 0 #a78bfa;
}
"#,
    );
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
}

/// Hook: new page before first load.
pub fn dress(shell: &Shell, id: &TabId, page: &WebKitPage) {
    apply(shell, id, page);
}

pub fn on_navigated(shell: &Shell, id: &TabId) {
    let Some(page) = shell.page(id) else { return };
    apply(shell, id, &page);
}

fn open_system_a11y() {
    // Best-effort: GNOME Settings → Accessibility, else generic.
    let candidates = [
        &["gnome-control-center", "accessibility"][..],
        &["xdg-open", "ms-settings:easeofaccess"][..],
        &["xdg-open", "x-apple.systempreferences:com.apple.preference.universalaccess"][..],
    ];
    for args in candidates {
        if std::process::Command::new(args[0])
            .args(&args[1..])
            .spawn()
            .is_ok()
        {
            return;
        }
    }
}

fn reset_all(shell: &Shell) {
    update_state(|s| *s = A11yState::default(), shell);
    shell.toast("Accessibility reset");
}

/// Shared Tier-1 controls for the Aa modal and Settings › Accessibility.
pub fn preferences_page(shell: &Shell) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    // --- Text & Display ---
    let text = adw::PreferencesGroup::new();
    text.set_title("Text & Display");

    let size_row = adw::ActionRow::new();
    size_row.set_title("Text size");
    size_row.set_subtitle("Page zoom for accessibility (50%–300%)");
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.5, 3.0, 0.05);
    scale.set_draw_value(true);
    scale.set_value_pos(gtk::PositionType::Right);
    scale.set_hexpand(true);
    scale.set_width_request(180);
    with_state(|s| scale.set_value(s.text_size));
    let weak = shell.downgrade();
    scale.connect_value_changed(move |sc| {
        let v = sc.value();
        if let Some(s) = weak.upgrade() {
            update_state(|st| st.text_size = v, &s);
        }
    });
    size_row.add_suffix(&scale);
    text.add(&size_row);

    text.add(&settings_ui::switch(
        shell,
        "Text-only zoom",
        "Scale text without enlarging images",
        with_state(|s| s.text_only_zoom),
        |s, on| update_state(|st| st.text_only_zoom = on, s),
    ));

    let min_opts = ["None", "12px", "14px", "16px", "18px"];
    let min_vals = [0_u32, 12, 14, 16, 18];
    let min_sel = with_state(|s| {
        min_vals
            .iter()
            .position(|v| *v == s.min_font_size)
            .unwrap_or(0)
    });
    text.add(&settings_ui::combo(
        shell,
        "Minimum font size",
        "Override tiny site text",
        &min_opts,
        min_sel,
        move |s, i| {
            let v = min_vals.get(i).copied().unwrap_or(0);
            update_state(|st| st.min_font_size = v, s);
        },
    ));

    let fonts = [
        "System",
        "OpenDyslexic",
        "Atkinson Hyperlegible",
        "Lexie Read",
        "Verdana",
        "Arial",
    ];
    let font_ids = [
        "system",
        "OpenDyslexic",
        "Atkinson Hyperlegible",
        "Lexie Read",
        "Verdana",
        "Arial",
    ];
    let font_sel = with_state(|s| {
        font_ids
            .iter()
            .position(|id| *id == s.font_family)
            .unwrap_or(0)
    });
    text.add(&settings_ui::combo(
        shell,
        "Font",
        "Install OpenDyslexic / Atkinson on the system for best results",
        &fonts,
        font_sel,
        move |s, i| {
            let id = font_ids.get(i).copied().unwrap_or("system");
            update_state(|st| st.font_family = id.into(), s);
        },
    ));

    let lh_opts = ["Normal (1.5)", "1.4", "1.8", "2.0"];
    let lh_vals = [1.5_f64, 1.4, 1.8, 2.0];
    let lh_sel = with_state(|s| {
        lh_vals
            .iter()
            .position(|v| (*v - s.line_height).abs() < 0.05)
            .unwrap_or(0)
    });
    text.add(&settings_ui::combo(
        shell,
        "Line spacing",
        "",
        &lh_opts,
        lh_sel,
        move |s, i| {
            let v = lh_vals.get(i).copied().unwrap_or(1.5);
            update_state(|st| st.line_height = v, s);
        },
    ));

    let ws_opts = ["Normal", "Wide (0.1em)", "Wider (0.25em)"];
    let ws_vals = [0.0_f64, 0.1, 0.25];
    let ws_sel = with_state(|s| {
        ws_vals
            .iter()
            .position(|v| (*v - s.word_spacing).abs() < 0.01)
            .unwrap_or(0)
    });
    text.add(&settings_ui::combo(
        shell,
        "Word spacing",
        "",
        &ws_opts,
        ws_sel,
        move |s, i| {
            let v = ws_vals.get(i).copied().unwrap_or(0.0);
            update_state(|st| st.word_spacing = v, s);
        },
    ));
    page.add(&text);

    // --- Display ---
    let display = adw::PreferencesGroup::new();
    display.set_title("Display");
    display.add(&settings_ui::switch(
        shell,
        "High contrast",
        "",
        with_state(|s| s.high_contrast),
        |s, on| update_state(|st| st.high_contrast = on, s),
    ));
    display.add(&settings_ui::switch(
        shell,
        "Force dark mode",
        "CSS invert (may stack with Dark Mode)",
        with_state(|s| s.force_dark),
        |s, on| update_state(|st| st.force_dark = on, s),
    ));
    display.add(&settings_ui::switch(
        shell,
        "Reduce motion",
        "Disable animations and transitions",
        with_state(|s| s.reduce_motion),
        |s, on| update_state(|st| st.reduce_motion = on, s),
    ));

    let cf_opts = ["None", "Protanopia", "Deuteranopia", "Tritanopia"];
    let cf_sel = with_state(|s| match s.color_filter {
        ColorFilter::None => 0,
        ColorFilter::Protanopia => 1,
        ColorFilter::Deuteranopia => 2,
        ColorFilter::Tritanopia => 3,
    });
    display.add(&settings_ui::combo(
        shell,
        "Color filter",
        "SVG matrix with linearRGB (Viénot / Machado)",
        &cf_opts,
        cf_sel,
        move |s, i| {
            let f = match i {
                1 => ColorFilter::Protanopia,
                2 => ColorFilter::Deuteranopia,
                3 => ColorFilter::Tritanopia,
                _ => ColorFilter::None,
            };
            update_state(|st| st.color_filter = f, s);
        },
    ));

    let sev_row = adw::ActionRow::new();
    sev_row.set_title("Filter severity");
    sev_row.set_subtitle("0% identity → 100% full correction");
    let sev = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.05);
    sev.set_draw_value(true);
    sev.set_hexpand(true);
    sev.set_width_request(160);
    with_state(|s| sev.set_value(s.color_filter_severity));
    let weak = shell.downgrade();
    sev.connect_value_changed(move |sc| {
        let v = sc.value();
        if let Some(s) = weak.upgrade() {
            update_state(|st| st.color_filter_severity = v, &s);
        }
    });
    sev_row.add_suffix(&sev);
    display.add(&sev_row);

    display.add(&settings_ui::switch(
        shell,
        "Large cursor",
        "Bigger pointer via CSS (page content)",
        with_state(|s| s.large_cursor),
        |s, on| update_state(|st| st.large_cursor = on, s),
    ));
    page.add(&display);

    // --- Reading ---
    let reading = adw::PreferencesGroup::new();
    reading.set_title("Reading");
    let read_aloud = settings_ui::switch(
        shell,
        "Read aloud",
        "Speaks the current selection (Piper / espeak)",
        false,
        |s, on| {
            if on {
                asx_tts::primary_click(s);
            } else {
                asx_tts::stop_reading(s);
            }
        },
    );
    reading.add(&read_aloud);
    reading.add(&settings_ui::switch(
        shell,
        "Reading mode",
        "Strip clutter (Ctrl+Alt+R)",
        false,
        |s, on| {
            let _ = on;
            reader::toggle(s);
        },
    ));
    reading.add(&settings_ui::switch(
        shell,
        "Auto-play off",
        "Media requires a user gesture",
        with_state(|s| s.autoplay_off),
        |s, on| update_state(|st| st.autoplay_off = on, s),
    ));
    page.add(&reading);

    // --- Interaction ---
    let interact = adw::PreferencesGroup::new();
    interact.set_title("Interaction");
    interact.add(&settings_ui::switch(
        shell,
        "Caret browsing",
        "Arrow keys move a page caret (F7-class)",
        with_state(|s| s.caret_browsing),
        |s, on| update_state(|st| st.caret_browsing = on, s),
    ));
    interact.add(&settings_ui::switch(
        shell,
        "Force ARIA labels",
        "Only adds missing labels — never overwrites",
        with_state(|s| s.force_aria),
        |s, on| update_state(|st| st.force_aria = on, s),
    ));
    interact.add(&settings_ui::switch(
        shell,
        "Focus not obscured",
        "scroll-margin + sticky-header guard (WCAG 2.4.11)",
        with_state(|s| s.focus_not_obscured),
        |s, on| update_state(|st| st.focus_not_obscured = on, s),
    ));
    page.add(&interact);

    // --- Screen reader ---
    let sr = adw::PreferencesGroup::new();
    sr.set_title("Screen reader");
    sr.set_description(Some(
        "ASX Satellite works with Orca (Linux AT-SPI). Ensure Orca is running. Injected CSS never uses display:none on semantic elements.",
    ));
    sr.add(&settings_ui::switch(
        shell,
        "Announce tab changes",
        "Polite aria-live region on navigation",
        with_state(|s| s.announce_tab_changes),
        |s, on| update_state(|st| st.announce_tab_changes = on, s),
    ));
    page.add(&sr);

    // --- Actions (also used by Settings › Accessibility) ---
    let actions = adw::PreferencesGroup::new();
    actions.set_title("Actions");
    let reset_row = adw::ActionRow::new();
    reset_row.set_title("Reset All");
    reset_row.set_subtitle("Restore every accessibility control to default");
    let reset = settings_ui::button("Reset All", false);
    let weak = shell.downgrade();
    reset.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            reset_all(&s);
        }
    });
    reset_row.add_suffix(&reset);
    reset_row.set_activatable_widget(Some(&reset));
    actions.add(&reset_row);

    let sys_row = adw::ActionRow::new();
    sys_row.set_title("System Accessibility");
    sys_row.set_subtitle("Open the desktop accessibility settings");
    let sys = settings_ui::button("Open…", false);
    sys.connect_clicked(|_| open_system_a11y());
    sys_row.add_suffix(&sys);
    sys_row.set_activatable_widget(Some(&sys));
    actions.add(&sys_row);
    page.add(&actions);

    page
}

fn present_modal(shell: &Shell) {
    if let Some(existing) = DIALOG.with(|d| d.borrow().as_ref().and_then(|w| w.upgrade())) {
        existing.present(Some(shell.window()));
        return;
    }

    let dialog = adw::Dialog::new();
    dialog.set_title("Accessibility");
    dialog.set_content_width(520);
    dialog.set_content_height(640);

    let view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);
    let title = gtk::Label::new(Some("Accessibility"));
    title.add_css_class("heading");
    header.set_title_widget(Some(&title));
    view.add_top_bar(&header);

    let page = preferences_page(shell);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&page));
    view.set_content(Some(&scroll));

    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    foot.set_margin_start(12);
    foot.set_margin_end(12);
    foot.set_margin_top(8);
    foot.set_margin_bottom(12);

    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    foot.append(&spacer);

    let close = gtk::Button::with_label("Close");
    close.add_css_class("pill");
    close.add_css_class("suggested-action");
    let d = dialog.clone();
    close.connect_clicked(move |_| {
        d.close();
    });
    foot.append(&close);

    view.add_bottom_bar(&foot);
    dialog.set_child(Some(&view));
    DIALOG.with(|slot| *slot.borrow_mut() = Some(dialog.downgrade()));
    dialog.present(Some(shell.window()));
}

/// Front-face `Aa` — sits immediately left of New Container +.
pub fn a11y_button(shell: &Shell) -> gtk::Button {
    install_css();
    let btn = gtk::Button::with_label("Aa");
    btn.add_css_class("foot-button");
    btn.add_css_class("flat");
    btn.set_valign(gtk::Align::Center);
    btn.set_tooltip_text(Some(
        "Accessibility (Ctrl+Shift+A · Ctrl+Super+A)",
    ));
    btn.update_property(&[gtk::accessible::Property::Label("Accessibility")]);
    let weak = shell.downgrade();
    btn.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            present_modal(&s);
        }
    });
    BUTTONS.with(|list| list.borrow_mut().push(btn.downgrade()));
    refresh_buttons();
    btn
}

pub fn register(shell: &Shell) {
    install_css();
    let loaded = load_disk();
    STATE.with(|s| *s.borrow_mut() = loaded);
    refresh_buttons();
    // Ctrl+Shift+A; Ctrl+Super+A (Windows); Ctrl+Meta+A (Command on macOS /
    // Meta on some Linux layouts).
    register_action(
        shell,
        "accessibility",
        &["<Control><Shift>a", "<Control><Super>a", "<Control><Meta>a"],
        present_modal,
    );
    register_command(
        shell,
        Command::new(
            "accessibility",
            "Accessibility",
            "preferences-desktop-accessibility-symbolic",
            present_modal,
        )
        .shortcut("Ctrl+Shift+A"),
    );
    register_settings_page(
        shell,
        SettingsPage {
            id: "accessibility".into(),
            title: "Accessibility".into(),
            icon: "preferences-desktop-accessibility-symbolic".into(),
            build: Rc::new(preferences_page),
        },
    );
}
