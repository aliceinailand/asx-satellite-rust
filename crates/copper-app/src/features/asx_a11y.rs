//! Accessibility (`Aa`) — Construct menu page + header strip tools.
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
use crate::features::ui;
use crate::shell::{GtkShell, Shell};
use copper_core::TabId;
use copper_engine::{
    Frames, InjectionTime, PageView, ScriptId, StyleLevel, StyleSheetId, UserScript,
    UserStyleSheet, WeakPage, World,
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

const FILE: &str = "accessibility.json";

/// Class JS adds only after the skip-if-dark heuristic; CSS is gated on it.
const FORCE_DARK_CLASS: &str = "asx-force-dark";

/// Universe-purple glass (style-guide / ASX Satellite). No `filter: invert`.
const FORCE_DARK_CSS: &str = r#"
html.asx-force-dark {
  --asx-fd-canvas: #3C2446;
  --asx-fd-panel: #4A179E;
  --asx-fd-accent: #7E27ED;
  color-scheme: dark !important;
  background-color: #3C2446 !important;
  background-image: none !important;
  color: #F2F2EF !important;
}
html.asx-force-dark body {
  background-color: rgba(60, 36, 70, 0.94) !important;
  color: #F2F2EF !important;
}
html.asx-force-dark :where(p, li, h1, h2, h3, h4, h5, h6, span, label, td, th, dt, dd) {
  color: #F2F2EF;
}
html.asx-force-dark a { color: #A78BFA !important; }
html.asx-force-dark a:visited { color: #c4b5fd !important; }
html.asx-force-dark :where(
  header, nav, aside, footer,
  [role="dialog"], [role="menu"], [role="navigation"],
  [class*="modal"], [class*="card"], [class*="panel"],
  [class*="popover"], [class*="dropdown"]
) {
  background-color: rgba(74, 23, 158, 0.32) !important;
  backdrop-filter: blur(16px) saturate(1.15);
  -webkit-backdrop-filter: blur(16px) saturate(1.15);
  border-color: rgba(126, 39, 237, 0.45) !important;
  color: #F2F2EF !important;
}
html.asx-force-dark :where(input, textarea, select, button, [role="button"]) {
  background-color: rgba(60, 36, 70, 0.78) !important;
  color: #F2F2EF !important;
  border-color: rgba(126, 39, 237, 0.5) !important;
}
html.asx-force-dark :where(img, video, picture, canvas, svg, embed, object) {
  filter: none !important;
  isolation: isolate;
  background-color: transparent !important;
  mix-blend-mode: normal !important;
}
html.asx-force-dark ::selection {
  background: #7E27ED !important;
  color: #F2F2EF !important;
}
"#;

/// Clear overlay: drop class and any per-element tweaks we wrote.
const FORCE_DARK_CLEAR_JS: &str = r#"(function(){
  var html=document.documentElement;
  if(!html) return;
  html.classList.remove('asx-force-dark');
  html.removeAttribute('data-asx-force-dark');
  try{
    document.querySelectorAll('[data-asx-fd]').forEach(function(el){
      el.style.removeProperty('background-color');
      el.style.removeProperty('color');
      el.removeAttribute('data-asx-fd');
    });
  }catch(_){}
})();"#;

/// Skip-if-dark then add `html.asx-force-dark`. Darkens light computed backgrounds
/// without `filter:invert(1)`. Protects media.
const FORCE_DARK_APPLY_JS: &str = r#"(function(){
  var CLASS='asx-force-dark';
  function parseRgb(s){
    if(!s || s==='transparent' || s==='none') return null;
    var m=String(s).match(/rgba?\(\s*([0-9.]+)\s*,\s*([0-9.]+)\s*,\s*([0-9.]+)(?:\s*,\s*([0-9.]+))?\s*\)/i);
    if(!m) return null;
    return {r:+m[1],g:+m[2],b:+m[3],a:m[4]==null?1:+m[4]};
  }
  function luminance(c){
    function lin(v){ v/=255; return v<=0.03928?v/12.92:Math.pow((v+0.055)/1.055,2.4); }
    return 0.2126*lin(c.r)+0.7152*lin(c.g)+0.0722*lin(c.b);
  }
  function isMedia(el){
    if(!el||!el.tagName) return false;
    return /^(IMG|VIDEO|PICTURE|CANVAS|SVG|EMBED|OBJECT)$/.test(el.tagName);
  }
  function alreadyDark(){
    var html=document.documentElement;
    var body=document.body;
    if(!html) return false;
    var cls=(html.className||'')+' '+((body&&body.className)||'');
    if(/\b(dark|theme-dark|night|dark-mode)\b/i.test(cls)) return true;
    var theme=(html.getAttribute('data-theme')||html.getAttribute('data-color-mode')||html.getAttribute('data-bs-theme')||html.getAttribute('data-color-scheme')||'').toLowerCase();
    if(theme==='dark'||theme==='night') return true;
    var scheme='';
    try{ scheme=((getComputedStyle(html).colorScheme)||(body?getComputedStyle(body).colorScheme:'')||'').toLowerCase(); }catch(_){}
    if(/\bdark\b/.test(scheme) && !/\blight\b/.test(scheme)) return true;
    function bgOf(el){
      if(!el) return null;
      try{ return parseRgb(getComputedStyle(el).backgroundColor); }catch(_){ return null; }
    }
    var hb=bgOf(html), bb=bgOf(body);
    var solid=(hb && hb.a>0.4)?hb:(bb && bb.a>0.4)?bb:(hb||bb);
    if(solid && solid.a>0.4 && luminance(solid)<0.35) return true;
    var prefersDark=false;
    try{ prefersDark=window.matchMedia && matchMedia('(prefers-color-scheme: dark)').matches; }catch(_){}
    if(prefersDark){
      if(solid && solid.a>0.4 && luminance(solid)<0.45) return true;
      var color=null;
      try{ color=parseRgb(getComputedStyle(body||html).color); }catch(_){}
      if(color && luminance(color)>0.62 && (!solid || solid.a<0.15)) return true;
    }
    return false;
  }
  function protectMedia(root){
    try{
      root.querySelectorAll('img,video,picture,canvas,svg,embed,object').forEach(function(el){
        el.style.setProperty('filter','none','important');
        el.style.setProperty('background-color','transparent','important');
        el.style.isolation='isolate';
      });
    }catch(_){}
  }
  function darkenLightBackgrounds(root){
    if(!root) return;
    var n, count=0;
    var walker;
    try{ walker=document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT); }catch(_){ return; }
    while((n=walker.nextNode()) && count<3500){
      if(isMedia(n)){
        n.style.setProperty('filter','none','important');
        n.style.setProperty('background-color','transparent','important');
        n.style.isolation='isolate';
        continue;
      }
      var cs, bg;
      try{ cs=getComputedStyle(n); bg=parseRgb(cs.backgroundColor); }catch(_){ continue; }
      if(bg && bg.a>0.08 && luminance(bg)>0.55){
        n.style.setProperty('background-color','rgba(60, 36, 70, 0.92)','important');
        n.style.setProperty('color','#F2F2EF','important');
        n.setAttribute('data-asx-fd','1');
        count++;
      }
    }
  }
  var html=document.documentElement;
  if(!html) return;
  html.classList.remove(CLASS);
  html.removeAttribute('data-asx-force-dark');
  if(alreadyDark()) return;
  html.classList.add(CLASS);
  html.setAttribute('data-asx-force-dark','1');
  if(document.body){
    protectMedia(document);
    darkenLightBackgrounds(document.body);
  }
})();"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ColorFilter {
    #[default]
    None,
    /// Red-green (~5% of men). Viénot / Brettel & Mollon 1999.
    Deuteranopia,
    /// Red-blind (~1% of men).
    Protanopia,
    /// Blue-yellow (~0.01%).
    Tritanopia,
    /// Low vision / light sensitivity (saturate 0).
    Grayscale,
}

impl ColorFilter {
    /// Strip cycle: off → deuteranopia → protanopia → tritanopia → grayscale → off.
    pub fn cycle_next(self) -> Self {
        match self {
            Self::None => Self::Deuteranopia,
            Self::Deuteranopia => Self::Protanopia,
            Self::Protanopia => Self::Tritanopia,
            Self::Tritanopia => Self::Grayscale,
            Self::Grayscale => Self::None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "CVD off",
            Self::Deuteranopia => "Deuteranopia",
            Self::Protanopia => "Protanopia",
            Self::Tritanopia => "Tritanopia",
            Self::Grayscale => "Grayscale",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HighContrastMode {
    #[default]
    Off,
    WhiteOnBlack,
    BlackOnWhite,
    YellowOnBlack,
}

impl HighContrastMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::WhiteOnBlack => "White on black",
            Self::BlackOnWhite => "Black on white",
            Self::YellowOnBlack => "Yellow on black",
        }
    }

    pub fn css(self) -> &'static str {
        match self {
            Self::Off => "",
            Self::WhiteOnBlack => {
                r#"
html, body, body * {
  background-color: #000000 !important;
  background-image: none !important;
  color: #ffffff !important;
  border-color: #ffffff !important;
  box-shadow: none !important;
  text-shadow: none !important;
}
a, a * {
  color: #ffff00 !important;
  text-decoration: underline !important;
}
a:visited, a:visited * {
  color: #ff77ff !important;
}
button, input, select, textarea, [role="button"] {
  background-color: #000000 !important;
  color: #ffffff !important;
  border: 2px solid #ffffff !important;
}
::selection {
  background: #ffff00 !important;
  color: #000000 !important;
}
"#
            }
            Self::BlackOnWhite => {
                r#"
html, body, body * {
  background-color: #ffffff !important;
  background-image: none !important;
  color: #000000 !important;
  border-color: #000000 !important;
  box-shadow: none !important;
  text-shadow: none !important;
}
a, a * {
  color: #0000ee !important;
  text-decoration: underline !important;
}
a:visited, a:visited * {
  color: #551a8b !important;
}
button, input, select, textarea, [role="button"] {
  background-color: #ffffff !important;
  color: #000000 !important;
  border: 2px solid #000000 !important;
}
::selection {
  background: #000000 !important;
  color: #ffffff !important;
}
"#
            }
            Self::YellowOnBlack => {
                r#"
html, body, body * {
  background-color: #000000 !important;
  background-image: none !important;
  color: #ffff00 !important;
  border-color: #ffff00 !important;
  box-shadow: none !important;
  text-shadow: none !important;
}
a, a * {
  color: #00ffff !important;
  text-decoration: underline !important;
}
a:visited, a:visited * {
  color: #ff77ff !important;
}
button, input, select, textarea, [role="button"] {
  background-color: #000000 !important;
  color: #ffff00 !important;
  border: 2px solid #ffff00 !important;
}
::selection {
  background: #ffff00 !important;
  color: #000000 !important;
}
"#
            }
        }
    }
}

/// Which header-strip icons are visible.
///
/// `features.a11y_header_strip` owns the strip container (including Aa).
/// `show_group` is the quick-tools master (not Aa). Each `show_*` flag maps
/// 1:1 to one control — never hide the whole row for a single tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StripChrome {
    /// Quick tools master: hide zoom/audio/reader/etc. Aa stays.
    pub show_group: bool,
    /// Aa menu button only.
    pub show_aa: bool,
    /// Reading Mode icon only (not Aa, not the strip).
    pub show_reader: bool,
    pub show_print: bool,
    pub show_view_source: bool,
    pub show_zoom: bool,
    pub show_audio: bool,
    pub show_stop: bool,
    pub show_cvd: bool,
    pub show_contrast: bool,
    pub show_motion: bool,
    pub show_font: bool,
}

fn default_strip_layout() -> Vec<String> {
    default_strip_button_order()
}

/// Canonical header-strip controls (id, label).
pub fn strip_button_catalog() -> &'static [(&'static str, &'static str)] {
    &[
        ("aa", "Aa — Accessibility Options"),
        ("print", "Print active tab"),
        ("view_source", "View Source (</>)"),
        ("reader", "Reading Mode"),
        ("zoom_out", "Zoom out"),
        ("zoom_reset", "Actual size (100%)"),
        ("zoom_in", "Zoom in"),
        ("audio", "Read to Me (audio)"),
        ("stop", "Stop audio"),
        ("cvd", "Color vision filter"),
        ("contrast", "Dark / high contrast"),
        ("motion", "Reduce motion"),
        ("font", "Dyslexia font"),
        ("scroll_strip", "Page scroll strip"),
        ("tooltips", "Tooltips"),
    ]
}

pub fn default_strip_button_order() -> Vec<String> {
    [
        "aa",
        "print",
        "view_source",
        "reader",
        "zoom_out",
        "zoom_reset",
        "zoom_in",
        "audio",
        "stop",
        "cvd",
        "contrast",
        "motion",
        "font",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect()
}

impl Default for StripChrome {
    fn default() -> Self {
        Self {
            show_group: true,
            show_aa: true,
            show_reader: true,
            show_print: true,
            show_view_source: true,
            show_zoom: true,
            show_audio: true,
            show_stop: true,
            show_cvd: true,
            show_contrast: true,
            show_motion: true,
            show_font: true,
        }
    }
}

fn default_font_size_val() -> u32 {
    18
}

fn default_min_font_size_val() -> u32 {
    14
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct A11yState {
    pub text_size: f64,
    pub text_only_zoom: bool,
    #[serde(default = "default_font_size_val")]
    pub default_font_size: u32,
    #[serde(default = "default_min_font_size_val")]
    pub min_font_size: u32,
    pub font_family: String,
    pub line_height: f64,
    pub word_spacing: f64,
    pub letter_spacing: f64,
    pub high_contrast: bool,
    pub high_contrast_mode: HighContrastMode,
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
    /// Header strip icon visibility (Aa | tools). Persist in accessibility.json.
    pub strip: StripChrome,
    /// Display order of strip button ids (subset = hidden). Settings key `a11y.strip_layout`.
    #[serde(default = "default_strip_layout")]
    pub strip_layout: Vec<String>,
}

impl Default for A11yState {
    fn default() -> Self {
        Self {
            text_size: 1.0,
            text_only_zoom: false,
            default_font_size: 18,
            min_font_size: 14,
            font_family: "system".into(),
            line_height: 1.5,
            word_spacing: 0.0,
            letter_spacing: 0.0,
            high_contrast: false,
            high_contrast_mode: HighContrastMode::Off,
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
            strip: StripChrome::default(),
            strip_layout: default_strip_layout(),
        }
    }
}

impl A11yState {
    pub fn effective_high_contrast(&self) -> HighContrastMode {
        if self.high_contrast_mode != HighContrastMode::Off {
            self.high_contrast_mode
        } else if self.high_contrast {
            HighContrastMode::WhiteOnBlack
        } else {
            HighContrastMode::Off
        }
    }

    pub fn is_active(&self) -> bool {
        let d = Self::default();
        self.text_size != d.text_size
            || self.text_only_zoom
            || self.default_font_size != d.default_font_size
            || self.min_font_size != d.min_font_size
            || self.font_family != d.font_family
            || (self.line_height - d.line_height).abs() > 0.01
            || self.word_spacing > 0.0
            || self.letter_spacing > 0.0
            || self.effective_high_contrast() != HighContrastMode::Off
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

    /// Overlay CSS is injected, but the class is added only if the page is not already dark.
    fn wants_force_dark_overlay(&self) -> bool {
        self.force_dark
            && self.color_filter == ColorFilter::None
            && self.effective_high_contrast() == HighContrastMode::Off
    }

    fn restore_text_defaults(&mut self) {
        self.text_size = 1.0;
        self.text_only_zoom = false;
        self.default_font_size = default_font_size_val();
        self.min_font_size = default_min_font_size_val();
    }

    fn build_css(&self) -> String {
        let sz = self.text_size.clamp(0.5, 3.0);
        // Shared user stylesheet on every WebView, including asx:// pack HTML.
        // Size itself is WebKit zoom (apply_native always sets it, including 1.0).
        let mut rules = format!(":root, html {{ --asx-text-size: {sz:.3}; }}\n");
        // Optional bundled fonts (XDG data) as data: URLs — not in the ELF.
        if matches!(
            self.font_family.as_str(),
            "OpenDyslexic" | "Atkinson Hyperlegible"
        ) {
            rules.push_str(&bundled_font_face_css());
        }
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
            // Safe apply: skip icon-font classes (OpenDyslexic extension pattern).
            // Naive `* { font-family }` turns FA/Material glyphs into tofu.
            rules.push_str(&format!(
                r#":not(.fa):not([class*="fa-"]):not(.material-icons):not([class*="material-icons"]):not(.glyphicon):not([class*="glyphicon"]):not(.ionicons):not([class*="ion-"]):not(.mdi):not([class*="mdi-"]):not(.bi):not([class*="bi-"]):not([class*="Icon"]):not([class*="icon-"]) {{
  font-family: {fam} !important;
}}
"#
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
        if self.letter_spacing > 0.0 {
            rules.push_str(&format!(
                "body, p, li {{ letter-spacing: {}em !important; }}\n",
                self.letter_spacing
            ));
        }
        // Contrast / dark: applied when CVD is off so filters don't fight.
        if self.color_filter == ColorFilter::None {
            let hc = self.effective_high_contrast();
            if hc != HighContrastMode::Off {
                rules.push_str(hc.css());
            } else if self.force_dark {
                rules.push_str(FORCE_DARK_CSS);
            }
        }
        if self.reduce_motion {
            rules.push_str(
                "*, *::before, *::after {\n\
                   animation-duration: 0.01ms !important;\n\
                   animation-iteration-count: 1 !important;\n\
                   transition-duration: 0.01ms !important;\n\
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

    /// Viénot / Brettel & Mollon 1999 matrices (linearRGB). Empty for None/Grayscale.
    fn color_matrix(&self) -> String {
        let full: [f64; 20] = match self.color_filter {
            ColorFilter::Deuteranopia => [
                0.625, 0.375, 0.0, 0.0, 0.0, 0.700, 0.300, 0.0, 0.0, 0.0, 0.0, 0.300, 0.700, 0.0,
                0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
            ],
            ColorFilter::Protanopia => [
                0.567, 0.433, 0.0, 0.0, 0.0, 0.558, 0.442, 0.0, 0.0, 0.0, 0.0, 0.242, 0.758, 0.0,
                0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
            ],
            ColorFilter::Tritanopia => [
                0.950, 0.050, 0.0, 0.0, 0.0, 0.0, 0.433, 0.567, 0.0, 0.0, 0.0, 0.475, 0.525, 0.0,
                0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
            ],
            ColorFilter::None | ColorFilter::Grayscale => return String::new(),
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

fn fonts_data_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("asx-satellite").join("fonts")
}

/// Embed woff2 from `~/.local/share/asx-satellite/fonts/` as data URLs (WebKit-safe).
fn bundled_font_face_css() -> String {
    thread_local! {
        static CACHE: RefCell<Option<String>> = const { RefCell::new(None) };
    }
    CACHE.with(|c| {
        if let Some(cached) = c.borrow().as_ref() {
            return cached.clone();
        }
        let dir = fonts_data_dir();
        let mut out = String::new();
        let faces: &[(&str, &str, &str)] = &[
            ("OpenDyslexic-Regular.woff2", "OpenDyslexic", "normal"),
            ("OpenDyslexic-Bold.woff2", "OpenDyslexic", "bold"),
            ("AtkinsonHyperlegible-Regular.woff2", "Atkinson Hyperlegible", "normal"),
            ("AtkinsonHyperlegible-Bold.woff2", "Atkinson Hyperlegible", "bold"),
        ];
        for (file, family, weight) in faces {
            let path = dir.join(file);
            if let Ok(bytes) = std::fs::read(&path) {
                let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes);
                out.push_str(&format!(
                    "@font-face {{\n  font-family: '{family}';\n  src: url('data:font/woff2;base64,{b64}') format('woff2');\n  font-weight: {weight};\n  font-style: normal;\n  font-display: swap;\n}}\n"
                ));
            }
        }
        *c.borrow_mut() = Some(out.clone());
        out
    })
}

struct StripWidgets {
    row: glib::WeakRef<gtk::Box>,
    aa: glib::WeakRef<gtk::Widget>,
    print: glib::WeakRef<gtk::Widget>,
    view_source: glib::WeakRef<gtk::Widget>,
    reader: glib::WeakRef<gtk::Widget>,
    zoom_out: glib::WeakRef<gtk::Widget>,
    zoom_reset: glib::WeakRef<gtk::Widget>,
    zoom_in: glib::WeakRef<gtk::Widget>,
    audio: glib::WeakRef<gtk::Widget>,
    stop: glib::WeakRef<gtk::Widget>,
    cvd: glib::WeakRef<gtk::Widget>,
    contrast: glib::WeakRef<gtk::Widget>,
    motion: glib::WeakRef<gtk::Widget>,
    font: glib::WeakRef<gtk::Widget>,
    scroll_strip: glib::WeakRef<gtk::Widget>,
    tooltips: glib::WeakRef<gtk::Widget>,
}

thread_local! {
    static STATE: RefCell<A11yState> = RefCell::new(A11yState::default());
    static SHEETS: RefCell<HashMap<String, StyleSheetId>> = RefCell::new(HashMap::new());
    static FORCE_DARK_SCRIPTS: RefCell<HashMap<String, ScriptId>> = RefCell::new(HashMap::new());
    static BUTTONS: RefCell<Vec<glib::WeakRef<gtk::Button>>> = const { RefCell::new(Vec::new()) };
    static STRIP: RefCell<Option<StripWidgets>> = const { RefCell::new(None) };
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

/// Write `accessibility.json` now (quit / discrete Aa choices).
pub fn flush_save() {
    SAVE_GEN.set(SAVE_GEN.get().wrapping_add(1));
    STATE.with(|s| save_disk(&s.borrow()));
}

const FONT_IDS: [&str; 6] = [
    "system",
    "OpenDyslexic",
    "Atkinson Hyperlegible",
    "Lexie Read",
    "Verdana",
    "Arial",
];

fn apply_font_family(st: &mut A11yState, id: &str) {
    st.font_family = id.into();
    if id == "OpenDyslexic" || id == "Atkinson Hyperlegible" {
        if st.letter_spacing <= 0.0 {
            st.letter_spacing = 0.12;
        }
        if st.word_spacing <= 0.0 {
            st.word_spacing = 0.16;
        }
        if (st.line_height - 1.5).abs() < 0.01 {
            st.line_height = 1.6;
        }
    }
}

/// `None` when the GTK combo reports an invalid index (would otherwise
/// clobber the saved typeface with `"system"`).
fn font_id_at(index: usize) -> Option<&'static str> {
    FONT_IDS.get(index).copied()
}

fn mirror_strip_layout_to_settings(shell: &Shell, layout: &[String]) {
    use copper_core::settings::keys;
    if let Ok(json) = serde_json::to_value(layout) {
        shell.update_settings(|st| st.set(keys::A11Y_STRIP_LAYOUT, json));
    }
}

fn strip_label(id: &str) -> String {
    strip_button_catalog()
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| id.to_string())
}

fn widget_for_strip_id(refs: &StripWidgets, id: &str) -> Option<gtk::Widget> {
    let w = match id {
        "aa" => refs.aa.upgrade(),
        "print" => refs.print.upgrade(),
        "view_source" => refs.view_source.upgrade(),
        "reader" => refs.reader.upgrade(),
        "zoom_out" => refs.zoom_out.upgrade(),
        "zoom_reset" => refs.zoom_reset.upgrade(),
        "zoom_in" => refs.zoom_in.upgrade(),
        "audio" => refs.audio.upgrade(),
        "stop" => refs.stop.upgrade(),
        "cvd" => refs.cvd.upgrade(),
        "contrast" => refs.contrast.upgrade(),
        "motion" => refs.motion.upgrade(),
        "font" => refs.font.upgrade(),
        "scroll_strip" => refs.scroll_strip.upgrade(),
        "tooltips" => refs.tooltips.upgrade(),
        _ => None,
    };
    w
}

fn tool_visible(strip: &StripChrome, flag: bool) -> bool {
    strip.show_group && flag
}

fn strip_id_visible(id: &str, strip: &StripChrome) -> bool {
    match id {
        "aa" => strip.show_aa,
        "print" => tool_visible(strip, strip.show_print),
        "view_source" => tool_visible(strip, strip.show_view_source),
        "reader" => tool_visible(strip, strip.show_reader),
        "zoom_out" | "zoom_reset" | "zoom_in" => tool_visible(strip, strip.show_zoom),
        "audio" => tool_visible(strip, strip.show_audio),
        "stop" => tool_visible(strip, strip.show_stop),
        "cvd" => tool_visible(strip, strip.show_cvd),
        "contrast" => tool_visible(strip, strip.show_contrast),
        "motion" => tool_visible(strip, strip.show_motion),
        "font" => tool_visible(strip, strip.show_font),
        "scroll_strip" | "tooltips" => strip.show_group,
        _ => false,
    }
}

fn reorder_strip_row(refs: &StripWidgets, layout: &[String], strip: &StripChrome) {
    let Some(row) = refs.row.upgrade() else {
        return;
    };
    // Never unparent: a removed child with only WeakRefs is destroyed, and
    // the next refresh then leaves an empty strip (Aa + tools vanish).
    let mut last: Option<gtk::Widget> = None;
    for id in layout {
        if !strip_id_visible(id, strip) {
            continue;
        }
        let Some(w) = widget_for_strip_id(refs, id) else {
            continue;
        };
        if w.parent().is_none() {
            row.append(&w);
        }
        row.reorder_child_after(&w, last.as_ref());
        last = Some(w);
    }
}

/// HTML Customize section for Settings › Accessibility Construct.
pub fn strip_customize_construct_html(shell: &Shell) -> String {
    let layout = with_state(|s| s.strip_layout.clone());
    let mut rows = String::new();
    for (i, id) in layout.iter().enumerate() {
        let label = strip_label(id);
        let up_dis = if i == 0 { " disabled" } else { "" };
        rows.push_str(&format!(
            r#"<li class="strip-layout-row" data-id="{id}">
  <span><strong>{label}</strong> <code class="mono">{id}</code></span>
  <span class="actions">
    <button type="button"{up_dis} onclick="asx('stripLayout',{{op:'up',id:'{id}'}})">↑</button>
    <button type="button" onclick="asx('stripLayout',{{op:'down',id:'{id}'}})">↓</button>
    <button type="button" onclick="asx('stripLayout',{{op:'remove',id:'{id}'}})">Remove</button>
  </span>
</li>"#,
            id = crate::features::asx_chrome::html_escape_attr_public(id),
            label = crate::features::asx_chrome::html_escape_lite_public(&label),
            up_dis = up_dis,
        ));
    }
    let mut add_opts = String::new();
    for (id, label) in strip_button_catalog() {
        if layout.iter().any(|x| x == id) {
            continue;
        }
        add_opts.push_str(&format!(
            r#"<option value="{id}">{label}</option>"#,
            id = crate::features::asx_chrome::html_escape_attr_public(id),
            label = crate::features::asx_chrome::html_escape_lite_public(label),
        ));
    }
    let audit = r#"<p class="mono">On strip today (when enabled): Aa, Reading, Zoom−/100%/+, Audio, Stop, CVD, Contrast, Motion, Dyslexia font. <strong>Not on strip until you Add:</strong> Page scroll strip toggle, Tooltips toggle (were Settings-only).</p>"#;
    format!(
        r#"{audit}
<ol class="strip-layout-list">{rows}</ol>
<div class="actions">
  <select id="strip-add-select">{add_opts}</select>
  <button type="button" class="primary" onclick="var s=document.getElementById('strip-add-select');if(s&&s.value)asx('stripLayout',{{op:'add',id:s.value}})">Add to strip</button>
</div>
<p class="mono">Persisted as <code>a11y.strip_layout</code> (JSON array) + <code>accessibility.json</code>. Applies live.</p>"#
    )
}

pub fn strip_layout_message(shell: &Shell, body: &serde_json::Value) -> bool {
    let op = body.get("op").and_then(|v| v.as_str()).unwrap_or("");
    let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if id.is_empty() && op != "reset" {
        return true;
    }
    update_state(
        |st| {
            if st.strip_layout.is_empty() {
                st.strip_layout = default_strip_button_order();
            }
            let layout = &mut st.strip_layout;
            match op {
                "up" => {
                    if let Some(i) = layout.iter().position(|x| x == id) {
                        if i > 0 {
                            layout.swap(i, i - 1);
                        }
                    }
                }
                "down" => {
                    if let Some(i) = layout.iter().position(|x| x == id) {
                        if i + 1 < layout.len() {
                            layout.swap(i, i + 1);
                        }
                    }
                }
                "remove" => layout.retain(|x| x != id),
                "add" => {
                    if strip_button_catalog().iter().any(|(i, _)| *i == id)
                        && !layout.iter().any(|x| x == id)
                    {
                        layout.push(id.to_string());
                    }
                }
                "reset" => *layout = default_strip_button_order(),
                _ => {}
            }
        },
        shell,
    );
    let layout = with_state(|s| s.strip_layout.clone());
    mirror_strip_layout_to_settings(shell, &layout);
    shell.toast("Aa strip updated");
    true
}

fn strip_chrome_bool_row(key: &str, title: &str, subtitle: &str, on: bool) -> String {
    format!(
        r#"<label class="settings-toggle">
  <input type="checkbox" data-key="{key}" onchange="asx('a11yStrip',{{key:this.dataset.key,on:this.checked}})" {checked} />
  <span><strong>{title}</strong><br/><span class="mono" style="opacity:0.8">{subtitle}</span></span>
</label>"#,
        key = crate::features::asx_chrome::html_escape_attr_public(key),
        title = crate::features::asx_chrome::html_escape_lite_public(title),
        subtitle = crate::features::asx_chrome::html_escape_lite_public(subtitle),
        checked = if on { "checked" } else { "" },
    )
}

/// Construct body for Settings › Accessibility / Aa menu page.
pub fn accessibility_menu_construct_body(
    shell: &Shell,
    scroll_strip_row: &str,
    tooltips_row: &str,
    header_feature_row: &str,
    large_touch_row: &str,
) -> String {
    let strip = with_state(|s| s.strip.clone());
    let strip_icons = format!(
        r#"{show_aa}
{show_reader}
{show_print}
{show_view_source}
{show_zoom}
{show_audio}
{show_stop}
{show_cvd}
{show_contrast}
{show_motion}
{show_font}"#,
        show_aa = strip_chrome_bool_row(
            "show_aa",
            "Aa — Accessibility Options",
            "Opens the Accessibility Menu. Independent of Reading Mode and other tools.",
            strip.show_aa,
        ),
        show_reader = strip_chrome_bool_row(
            "show_reader",
            "Reading Mode",
            "Reader toggle only — does not hide Aa, zoom, CVD, or the rest of the strip",
            strip.show_reader,
        ),
        show_print = strip_chrome_bool_row(
            "show_print",
            "Print",
            "Print active tab on the strip",
            strip.show_print,
        ),
        show_view_source = strip_chrome_bool_row(
            "show_view_source",
            "View Source (</>)",
            "View Source on the strip",
            strip.show_view_source,
        ),
        show_zoom = strip_chrome_bool_row(
            "show_zoom",
            "Zoom − / Actual Size / Zoom +",
            "Page zoom tools on the strip",
            strip.show_zoom,
        ),
        show_audio = strip_chrome_bool_row(
            "show_audio",
            "Read to Me (audio)",
            "TTS play / pause on the strip",
            strip.show_audio,
        ),
        show_stop = strip_chrome_bool_row(
            "show_stop",
            "Stop audio",
            "TTS stop/eject while playing",
            strip.show_stop,
        ),
        show_cvd = strip_chrome_bool_row(
            "show_cvd",
            "Color vision filter",
            "Cycle CVD filters on the strip",
            strip.show_cvd,
        ),
        show_contrast = strip_chrome_bool_row(
            "show_contrast",
            "Dark / high contrast",
            "Cycle: Force dark (ASX theme) → high contrast → off",
            strip.show_contrast,
        ),
        show_motion = strip_chrome_bool_row(
            "show_motion",
            "Reduce motion",
            "Animations on / off from the strip",
            strip.show_motion,
        ),
        show_font = strip_chrome_bool_row(
            "show_font",
            "Dyslexia-friendly font",
            "Cycle OpenDyslexic / Atkinson / system",
            strip.show_font,
        ),
    );
    let typeface = {
        let current = with_state(|s| s.font_family.clone());
        let mut btns = String::new();
        for (id, label) in [
            ("system", "System"),
            ("OpenDyslexic", "OpenDyslexic"),
            ("Atkinson Hyperlegible", "Atkinson Hyperlegible"),
            ("Lexie Read", "Lexie Read"),
            ("Verdana", "Verdana"),
            ("Arial", "Arial"),
        ] {
            let sel = if id == current { " class=\"primary\"" } else { "" };
            btns.push_str(&format!(
                r#"<button type="button"{sel} onclick="asx('a11yPref',{{key:'font_family',value:'{id}'}})">{label}</button>"#,
                id = crate::features::asx_chrome::html_escape_attr_public(id),
                label = crate::features::asx_chrome::html_escape_lite_public(label),
                sel = sel,
            ));
        }
        btns
    };
    let text_size_btns = {
        let current = with_state(|s| s.text_size);
        let mut btns = String::new();
        for (v, label) in [
            (1.0_f64, "Regular (default)"),
            (1.25, "125%"),
            (1.5, "150%"),
            (1.75, "175%"),
            (2.0, "200%"),
            (3.0, "300%"),
        ] {
            let sel = if (current - v).abs() < 0.04 {
                " class=\"primary\""
            } else {
                ""
            };
            btns.push_str(&format!(
                r#"<button type="button"{sel} onclick="asx('a11yPref',{{key:'text_size',value:'{v}'}})">{label}</button>"#,
                v = v,
                label = label,
                sel = sel,
            ));
        }
        btns.push_str(
            r#"<button type="button" onclick="asx('a11yPref',{key:'text_size',value:'default'})">Restore default</button>"#,
        );
        btns
    };
    let force_dark_on = with_state(|s| s.force_dark);
    let force_dark_row = format!(
        r#"<label class="settings-toggle">
  <input type="checkbox" onchange="asx('a11yForceDark',{{on:this.checked}})" {checked} />
  <span><strong>Force dark (ASX theme)</strong><br/><span class="mono" style="opacity:0.8">Universe-purple glass (#3C2446 / #4A179E / #7E27ED) on light pages. Skips pages already dark. Media is not inverted. Toggle also lives on the Aa contrast cycle. Default off.</span></span>
</label>"#,
        checked = if force_dark_on { "checked" } else { "" },
    );
    let customize = strip_customize_construct_html(shell);
    format!(
        r##"
<p><a class="btn asx-back" href="asx://settings">Settings</a></p>
<h1>Accessibility Menu</h1>
<p class="lead">Aa on the header opens this page. Pick a section or tune the header strip below.</p>
<nav class="jump" aria-label="Accessibility sections">
  <a href="#sec-typeface">Typeface</a>
  <a href="#sec-text-size">Text size</a>
  <a href="#sec-strip-menu">Header tool menu</a>
  <a href="#sec-strip-icons">Strip icons</a>
  <a href="#sec-customize">Customize strip</a>
  <a href="#sec-scroll">Page scroll strip</a>
  <a href="#sec-touch">Large touch</a>
  <a href="#sec-force-dark">Force dark (ASX theme)</a>
  <a href="#sec-advanced">Text &amp; display</a>
</nav>

<div class="card" id="sec-typeface">
  <h2>Typeface</h2>
  <p class="lead">Page font. Saved in <code>accessibility.json</code> (a setting, not session chrome).</p>
  <div class="actions">{typeface}</div>
</div>

<div class="card" id="sec-text-size">
  <h2>Text size</h2>
  <p class="lead">Accessibility size for every page including <code>asx://</code>. Saved in <code>accessibility.json</code>. Restore default writes regular (100%) and applies it now.</p>
  <div class="actions">{text_size}</div>
</div>

<div class="card" id="sec-strip-menu">
  <h2>Header tool menu</h2>
  <p class="lead">The <strong>Aa</strong> button always opens this menu. Each strip icon has its own toggle. Turning off Reading Mode hides only Reading Mode.</p>
  {header_feature}
  {show_group}
</div>

<div class="card" id="sec-strip-icons">
  <h2>Which icons appear on the strip</h2>
  <p class="lead">Only applies when the header tool menu above is on.</p>
  {strip_icons}
</div>

<div class="card" id="sec-customize">
  <h2>Customize strip layout</h2>
  <p class="lead">Add, remove, or re-order header-strip buttons.</p>
  {customize}
  <div class="actions" style="margin-top:0.75rem">
    <button type="button" onclick="asx('stripLayout',{{op:'reset'}})">Reset strip to default</button>
  </div>
</div>

<div class="card" id="sec-scroll">
  <h2>Page scroll strip</h2>
  {scroll_strip}
  {tooltips}
</div>

<div class="card" id="sec-touch">
  <h2>Touch targets</h2>
  {touch}
</div>

<div class="card" id="sec-force-dark">
  <h2>Force dark (ASX theme)</h2>
  <p class="lead">WebKit user stylesheet + page JS on every frame. Not CSS invert. Pages that are already dark (luminance, <code>prefers-color-scheme</code>, <code>color-scheme</code>, <code>html.dark</code>, <code>data-theme=dark</code>) are left alone.</p>
  {force_dark}
</div>

<div class="card" id="sec-advanced">
  <h2>Text &amp; display (advanced)</h2>
  <p class="lead">Sliders and deep options — same matrix as before, in a focused window.</p>
  <div class="actions">
    <button type="button" class="primary" onclick="asx('openA11yAdvanced',{{}})">Open advanced accessibility</button>
    <button type="button" onclick="asx('runWin',{{action:'win.look::system'}})">Match system theme</button>
    <a class="btn" href="asx://settings/appearance">Appearance</a>
  </div>
</div>
"##,
        typeface = typeface,
        text_size = text_size_btns,
        header_feature = header_feature_row,
        show_group = strip_chrome_bool_row(
            "show_group",
            "Show quick tools on the header strip",
            "Hides tool icons only. Aa stays when the header accessibility feature is on.",
            strip.show_group,
        ),
        strip_icons = strip_icons,
        customize = customize,
        scroll_strip = scroll_strip_row,
        tooltips = tooltips_row,
        touch = large_touch_row,
        force_dark = force_dark_row,
    )
}

/// Typeface / text-size from the Aa Construct menu (`a11yPref`).
pub fn pref_message(shell: &Shell, body: &serde_json::Value) -> bool {
    let Some(key) = body.get("key").and_then(|v| v.as_str()) else {
        return true;
    };
    let Some(value) = body
        .get("value")
        .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| {
            v.as_f64()
                .map(|n| n.to_string())
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        }))
    else {
        return true;
    };
    match key {
        "font_family" => {
            if FONT_IDS.iter().any(|id| *id == value.as_str()) {
                update_state(|st| apply_font_family(st, &value), shell);
                shell.toast("Typeface saved");
            } else {
                shell.toast("Unknown typeface");
            }
        }
        "text_size" => {
            if value == "default" || value == "regular" {
                update_state(|st| st.restore_text_defaults(), shell);
                shell.toast("Text size restored to default");
            } else if let Ok(n) = value.parse::<f64>() {
                let n = n.clamp(0.5, 3.0);
                update_state(|st| st.text_size = n, shell);
                shell.toast("Text size saved");
            }
        }
        _ => {
            shell.toast("Unknown accessibility preference");
        }
    }
    true
}

/// Construct toggle for `force_dark` (`a11yForceDark` message).
pub fn force_dark_message(shell: &Shell, body: &serde_json::Value) -> bool {
    let on = body.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
    update_state(|st| st.force_dark = on, shell);
    shell.toast(if on {
        "Force dark (ASX theme) on"
    } else {
        "Force dark off"
    });
    true
}

/// `accessibility.json` strip chrome toggles from Construct (`a11yStrip` message).
pub fn strip_chrome_message(shell: &Shell, body: &serde_json::Value) -> bool {
    let Some(key) = body.get("key").and_then(|v| v.as_str()) else {
        return true;
    };
    let on = body.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
    let allowed = matches!(
        key,
        "show_group"
            | "show_aa"
            | "show_reader"
            | "show_print"
            | "show_view_source"
            | "show_zoom"
            | "show_audio"
            | "show_stop"
            | "show_cvd"
            | "show_contrast"
            | "show_motion"
            | "show_font"
    );
    if !allowed {
        shell.toast("Unknown accessibility strip key");
        return true;
    }
    update_state(
        |st| match key {
            "show_group" => st.strip.show_group = on,
            "show_aa" => st.strip.show_aa = on,
            "show_reader" => st.strip.show_reader = on,
            "show_print" => st.strip.show_print = on,
            "show_view_source" => st.strip.show_view_source = on,
            "show_zoom" => st.strip.show_zoom = on,
            "show_audio" => st.strip.show_audio = on,
            "show_stop" => st.strip.show_stop = on,
            "show_cvd" => st.strip.show_cvd = on,
            "show_contrast" => st.strip.show_contrast = on,
            "show_motion" => st.strip.show_motion = on,
            "show_font" => st.strip.show_font = on,
            _ => {}
        },
        shell,
    );
    shell.toast(if on { "On" } else { "Off" });
    true
}

/// Open the Accessibility Menu Construct (`asx://settings/accessibility`).
pub fn open_accessibility_menu(shell: &Shell) {
    crate::features::asx_settings_chrome::open(shell, Some("accessibility"));
}

fn repair_strip_layout_if_bare(layout: &mut Vec<String>) {
    const CORE: [&str; 4] = ["zoom_out", "audio", "cvd", "contrast"];
    if CORE.iter().all(|id| !layout.iter().any(|x| x == id)) {
        *layout = default_strip_button_order();
        ensure_page_tool_strip_ids(layout);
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
    // Discrete Aa choices must hit disk before quit; sliders used to lose
    // the last pick when the 500ms debounce never flushed on shutdown.
    flush_save();
    refresh_all(shell);
    refresh_buttons();
    refresh_strip_chrome(shell);
}

/// Apply master group flag + per-icon visibility to the live header strip.
/// Feature on → Aa stays unless `show_aa` is off. `show_reader` never hides the row.
pub fn refresh_strip_chrome(shell: &Shell) {
    use copper_core::settings::keys;
    let feature_on =
        crate::features::asx_safety::feature_on(shell, keys::FEATURE_A11Y_HEADER_STRIP);
    let strip = with_state(|s| s.strip.clone());
    let layout = with_state(|s| {
        let mut layout = if s.strip_layout.is_empty() {
            default_strip_button_order()
        } else {
            s.strip_layout.clone()
        };
        ensure_page_tool_strip_ids(&mut layout);
        layout
    });
    let row_visible = feature_on && layout.iter().any(|id| strip_id_visible(id, &strip));
    STRIP.with(|slot| {
        let slot = slot.borrow();
        let Some(refs) = slot.as_ref() else {
            return;
        };
        if let Some(row) = refs.row.upgrade() {
            row.set_visible(row_visible);
        }
        if !feature_on {
            return;
        }
        let tools_on = strip.show_group;
        let set = |w: &glib::WeakRef<gtk::Widget>, on: bool| {
            if let Some(widget) = w.upgrade() {
                widget.set_visible(on);
            }
        };
        set(&refs.aa, strip.show_aa);
        set(&refs.print, tools_on && strip.show_print);
        set(&refs.view_source, tools_on && strip.show_view_source);
        set(&refs.reader, tools_on && strip.show_reader);
        set(&refs.zoom_out, tools_on && strip.show_zoom);
        set(&refs.zoom_reset, tools_on && strip.show_zoom);
        set(&refs.zoom_in, tools_on && strip.show_zoom);
        set(&refs.audio, tools_on && strip.show_audio);
        // Stop/eject only while TTS is actually Playing (strip.show_stop = user may
        // include the control when playing; never show at idle/paused).
        set(
            &refs.stop,
            tools_on && strip.show_stop && asx_tts::is_playing(),
        );
        set(&refs.cvd, tools_on && strip.show_cvd);
        set(&refs.contrast, tools_on && strip.show_contrast);
        set(&refs.motion, tools_on && strip.show_motion);
        set(&refs.font, tools_on && strip.show_font);
        set(
            &refs.scroll_strip,
            tools_on && layout.iter().any(|x| x == "scroll_strip"),
        );
        set(
            &refs.tooltips,
            tools_on && layout.iter().any(|x| x == "tooltips"),
        );
        reorder_strip_row(refs, &layout, &strip);
    });
}

fn view_of(page: &WebKitPage) -> Option<webkit6::WebView> {
    page.widget().downcast::<webkit6::WebView>().ok()
}

/// WebKit zoom for this page. `asx://` always follows Aa. Other sites use Aa
/// when it is not Regular; Regular (1.0) keeps per-site zoom.
pub fn effective_webkit_zoom(text_size: f64, chrome: bool, site_zoom: f64) -> f64 {
    let a11y = text_size.clamp(0.5, 3.0);
    if chrome || (a11y - 1.0).abs() > 0.01 {
        a11y
    } else {
        site_zoom.clamp(0.5, 3.0)
    }
}

fn apply_native(state: &A11yState, page: &WebKitPage, chrome: bool, site_zoom: f64) {
    let Some(view) = view_of(page) else { return };
    let Some(settings) = webkit6::prelude::WebViewExt::settings(&view) else {
        return;
    };
    settings.set_zoom_text_only(state.text_only_zoom);
    settings.set_media_playback_requires_user_gesture(state.autoplay_off);
    settings.set_enable_caret_browsing(state.caret_browsing);
    if state.default_font_size > 0 {
        settings.set_default_font_size(state.default_font_size);
    }
    settings.set_minimum_font_size(state.min_font_size);
    // Always set zoom, including Regular (1.0). Skipping 1.0 left leftover 300%
    // on asx:// after the user picked default / Actual Size.
    page.set_zoom(effective_webkit_zoom(state.text_size, chrome, site_zoom));
}

fn user_stylesheet_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(proj) = directories::ProjectDirs::from("", "", "asx-satellite") {
        paths.push(proj.config_dir().join("user-styles.css"));
    }
    if let Some(base) = directories::BaseDirs::new() {
        paths.push(base.config_dir().join("asx-satellite").join("user-styles.css"));
        paths.push(base.config_dir().join("copper").join("user-styles.css"));
    }
    paths
}

fn load_user_stylesheet() -> String {
    for p in user_stylesheet_paths() {
        if let Ok(s) = std::fs::read_to_string(&p) {
            if !s.trim().is_empty() {
                return s;
            }
        }
    }
    String::new()
}

fn apply_css(state: &A11yState, page: &impl PageView) {
    let page_key = format!("{}", page.page_id());
    SHEETS.with(|m| {
        if let Some(sid) = m.borrow_mut().remove(&page_key) {
            let _ = page.remove_user_style_sheet(sid);
        }
    });
    let mut css = state.build_css();
    let user_css = load_user_stylesheet();
    if !user_css.trim().is_empty() {
        if !css.is_empty() {
            css.push('\n');
        }
        css.push_str(&user_css);
    }
    if css.trim().is_empty() {
        return;
    }
    let sheet = UserStyleSheet::new(css)
        .frames(Frames::All)
        .level(StyleLevel::User);
    let sid = page.add_user_style_sheet(&sheet);
    SHEETS.with(|m| {
        m.borrow_mut().insert(page_key, sid);
    });
}

fn force_dark_page_js(want: bool) -> &'static str {
    if want {
        FORCE_DARK_APPLY_JS
    } else {
        FORCE_DARK_CLEAR_JS
    }
}

fn inject_force_dark(state: &A11yState, page: &WebKitPage) {
    let want = state.wants_force_dark_overlay();
    let page_key = format!("{}", page.page_id());
    FORCE_DARK_SCRIPTS.with(|m| {
        if let Some(sid) = m.borrow_mut().remove(&page_key) {
            let _ = page.remove_user_script(sid);
        }
    });
    let js = force_dark_page_js(want);
    if want {
        let script = UserScript::new(js)
            .at(InjectionTime::DocumentEnd)
            .frames(Frames::All)
            .world(World::Page);
        let sid = page.add_user_script(&script);
        FORCE_DARK_SCRIPTS.with(|m| {
            m.borrow_mut().insert(page_key, sid);
        });
    }
    let weak = page.downgrade();
    let js = js.to_string();
    glib::spawn_future_local(async move {
        let Some(page) = weak.upgrade() else { return };
        let _ = page.eval(&js, &World::Page).await;
    });
}

fn inject_page_js(state: &A11yState, page: &WebKitPage) {
    let matrix = state.color_matrix();
    let want_cvd = state.color_filter != ColorFilter::None;
    let grayscale = state.color_filter == ColorFilter::Grayscale;
    let want_focus = state.focus_not_obscured;
    let want_aria = state.force_aria;
    let want_announce = state.announce_tab_changes;
    inject_force_dark(state, page);

    let mut js = String::from(
        r#"(function(){
  document.getElementById('asx-cvd-svg')?.remove();
  document.getElementById('asx-a11y-live')?.remove();
"#,
    );

    if want_cvd {
        let filter_inner = if grayscale {
            r#"<feColorMatrix type="saturate" values="0"/>"#.to_string()
        } else {
            format!(r#"<feColorMatrix type="matrix" values="{matrix}"/>"#)
        };
        // linearRGB is required — sRGB matrices look washed / wrong hue.
        js.push_str(&format!(
            r#"
  var wrap=document.createElement('div');
  wrap.id='asx-cvd-svg';
  wrap.setAttribute('aria-hidden','true');
  wrap.innerHTML='<svg width="0" height="0" style="position:absolute;display:none" aria-hidden="true"><defs><filter id="asx-cvd" color-interpolation-filters="linearRGB">{filter_inner}</filter></defs></svg>';
  (document.documentElement||document.body).insertAdjacentElement('afterbegin', wrap);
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

fn page_url(shell: &Shell, id: &TabId, page: &WebKitPage) -> Option<String> {
    page.url()
        .or_else(|| shell.browser().tab(id).map(|t| t.url.clone()))
}

fn apply(shell: &Shell, id: &TabId, page: &WebKitPage) {
    let state = with_state(|s| s.clone());
    let url = page_url(shell, id, page);
    let chrome = url
        .as_deref()
        .is_some_and(copper_shell_core::shell::is_internal_chrome);
    let site_zoom = url
        .as_deref()
        .and_then(copper_shell_core::shell::zoom_host)
        .map(|h| shell.settings().zoom_for(&h))
        .unwrap_or(1.0);
    apply_native(&state, page, chrome, site_zoom);
    apply_css(&state, page);
    inject_page_js(&state, page);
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

/// WCAG 2.1 AA large touch targets (`features.large_touch_targets`).
/// Default strip buttons stay ~32×32; flag raises chrome/strip to ≥44×44.
pub fn apply_large_touch_targets(shell: &Shell) {
    use copper_core::settings::keys;
    let large = crate::features::asx_safety::feature_on(shell, keys::FEATURE_LARGE_TOUCH_TARGETS);
    thread_local!(static PROVIDER: std::cell::RefCell<Option<gtk::CssProvider>> =
        const { std::cell::RefCell::new(None) });
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    PROVIDER.with(|slot| {
        if let Some(old) = slot.borrow_mut().take() {
            gtk::style_context_remove_provider_for_display(&display, &old);
        }
        if !large {
            return;
        }
        let provider = gtk::CssProvider::new();
        provider.load_from_string(
            r#"
/* WCAG 2.1 AA minimum touch target 44×44 CSS px */
.a11y-strip {
  min-height: 48px;
}
.a11y-strip .a11y-strip-btn {
  min-width: 48px;
  min-height: 48px;
  font-size: 18px;
}
.a11y-strip .a11y-aa {
  min-width: 48px;
  font-size: 18px;
}
.nav button, .copper-topbar .nav button,
.foot-button, menubutton.foot-button > button {
  min-width: 44px;
  min-height: 44px;
}
"#,
        );
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
        );
        *slot.borrow_mut() = Some(provider);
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
.a11y-strip {
  min-height: 32px;
}
.a11y-strip .a11y-strip-btn {
  min-width: 32px;
  min-height: 32px;
  padding: 2px;
  color: #e8e6e1;
  opacity: 1;
}
.a11y-strip .a11y-strip-btn:hover {
  color: #ffffff;
  background-color: rgba(167, 139, 250, 0.22);
}
.a11y-strip .a11y-aa {
  font-weight: 700;
  font-size: 14px;
  letter-spacing: 0.02em;
  color: #ddd6fe;
  min-width: 36px;
}
.a11y-strip .a11y-aa:hover {
  color: #ffffff;
  background-color: rgba(167, 139, 250, 0.36);
}
.a11y-strip .a11y-zoom {
  color: #c4b5fd;
  -gtk-icon-filter: none;
}
.a11y-strip .a11y-zoom:hover {
  color: #ddd6fe;
  background-color: rgba(167, 139, 250, 0.32);
}
.a11y-strip .a11y-zoom image,
.a11y-strip .a11y-zoom {
  -gtk-icon-style: symbolic;
}
@media (prefers-color-scheme: light) {
  .a11y-strip .a11y-strip-btn { color: #2a2040; }
  .a11y-strip .a11y-strip-btn:hover {
    color: #1a1028;
    background-color: rgba(109, 40, 217, 0.14);
  }
  .a11y-strip .a11y-aa { color: #6d28d9; }
  .a11y-strip .a11y-aa:hover {
    color: #5b21b6;
    background-color: rgba(109, 40, 217, 0.22);
  }
  .a11y-strip .a11y-zoom { color: #6d28d9; }
  .a11y-strip .a11y-zoom:hover {
    color: #5b21b6;
    background-color: rgba(109, 40, 217, 0.22);
  }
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

/// Re-apply after load finished so remembered per-site zoom cannot leave
/// asx:// stuck at an old WebKit zoom.
pub fn on_load_finished(shell: &Shell, id: &TabId) {
    on_navigated(shell, id);
}

/// Header / Ctrl+0 Actual Size: persist Regular in accessibility.json too.
pub fn on_actual_size(shell: &Shell) {
    update_state(
        |st| {
            st.text_size = 1.0;
        },
        shell,
    );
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

    // --- Header strip icons (group + each tool) ---
    let chrome = adw::PreferencesGroup::new();
    chrome.set_title("Header strip icons");
    chrome.set_description(Some(
        "Each icon is its own toggle. Reading Mode never hides Aa or the rest of the strip. Master feature: asx://flags → a11y header strip.",
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "Show quick tools (group)",
        "Hides tool icons only — Aa stays when the header feature is on",
        with_state(|s| s.strip.show_group),
        |s, on| update_state(|st| st.strip.show_group = on, s),
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "Aa (Accessibility Options)",
        "Far-left menu only — not Reading Mode",
        with_state(|s| s.strip.show_aa),
        |s, on| update_state(|st| st.strip.show_aa = on, s),
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "Reading Mode",
        "Reader icon only — does not hide Aa or other tools",
        with_state(|s| s.strip.show_reader),
        |s, on| update_state(|st| st.strip.show_reader = on, s),
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "Print",
        "Print active tab",
        with_state(|s| s.strip.show_print),
        |s, on| update_state(|st| st.strip.show_print = on, s),
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "View Source",
        "</> on the strip",
        with_state(|s| s.strip.show_view_source),
        |s, on| update_state(|st| st.strip.show_view_source = on, s),
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "Zoom − / +",
        "Page zoom tools",
        with_state(|s| s.strip.show_zoom),
        |s, on| update_state(|st| st.strip.show_zoom = on, s),
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "Audio (Read to Me)",
        "TTS play / pause on the strip",
        with_state(|s| s.strip.show_audio),
        |s, on| update_state(|st| st.strip.show_audio = on, s),
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "Stop audio",
        "TTS stop on the strip",
        with_state(|s| s.strip.show_stop),
        |s, on| update_state(|st| st.strip.show_stop = on, s),
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "CVD (color vision)",
        "Cycle color-vision filters",
        with_state(|s| s.strip.show_cvd),
        |s, on| update_state(|st| st.strip.show_cvd = on, s),
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "Dark / high contrast",
        "Cycle contrast modes",
        with_state(|s| s.strip.show_contrast),
        |s, on| update_state(|st| st.strip.show_contrast = on, s),
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "Reduce motion",
        "Kill / restore animations",
        with_state(|s| s.strip.show_motion),
        |s, on| update_state(|st| st.strip.show_motion = on, s),
    ));
    chrome.add(&settings_ui::switch(
        shell,
        "Dyslexia font",
        "Cycle OpenDyslexic / Atkinson / System",
        with_state(|s| s.strip.show_font),
        |s, on| update_state(|st| st.strip.show_font = on, s),
    ));
    page.add(&chrome);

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

    let def_opts = ["Default", "14px", "16px", "18px", "20px", "22px", "24px"];
    let def_vals = [0_u32, 14, 16, 18, 20, 22, 24];
    let def_sel = with_state(|s| {
        def_vals
            .iter()
            .position(|v| *v == s.default_font_size)
            .unwrap_or(3)
    });
    text.add(&settings_ui::combo(
        shell,
        "Default font size",
        "Base body size when pages omit one",
        &def_opts,
        def_sel,
        move |s, i| {
            let v = def_vals.get(i).copied().unwrap_or(18);
            update_state(|st| st.default_font_size = v, s);
        },
    ));

    let min_opts = ["None", "12px", "14px", "16px", "18px", "20px", "24px"];
    let min_vals = [0_u32, 12, 14, 16, 18, 20, 24];
    let min_sel = with_state(|s| {
        min_vals
            .iter()
            .position(|v| *v == s.min_font_size)
            .unwrap_or(2)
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
    let font_sel = with_state(|s| {
        FONT_IDS
            .iter()
            .position(|id| *id == s.font_family)
            .unwrap_or(0)
    });
    text.add(&settings_ui::combo(
        shell,
        "Font",
        "May improve comfort. Does not improve reading speed (evidence). Optional XDG fonts — not in ELF. Try 5 minutes on a familiar article; switch back if it does not help.",
        &fonts,
        font_sel,
        move |s, i| {
            let Some(id) = font_id_at(i) else {
                return;
            };
            update_state(|st| apply_font_family(st, id), s);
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
    let hc_opts = ["Off", "White on black", "Black on white", "Yellow on black"];
    let hc_vals = [
        HighContrastMode::Off,
        HighContrastMode::WhiteOnBlack,
        HighContrastMode::BlackOnWhite,
        HighContrastMode::YellowOnBlack,
    ];
    let hc_sel = with_state(|s| match s.effective_high_contrast() {
        HighContrastMode::Off => 0,
        HighContrastMode::WhiteOnBlack => 1,
        HighContrastMode::BlackOnWhite => 2,
        HighContrastMode::YellowOnBlack => 3,
    });
    display.add(&settings_ui::combo(
        shell,
        "High contrast",
        "Override page colors and borders for readability",
        &hc_opts,
        hc_sel,
        move |s, i| {
            let mode = hc_vals.get(i).copied().unwrap_or(HighContrastMode::Off);
            update_state(
                |st| {
                    st.high_contrast_mode = mode;
                    st.high_contrast = mode != HighContrastMode::Off;
                },
                s,
            );
        },
    ));
    display.add(&settings_ui::switch(
        shell,
        "Force dark (ASX theme)",
        "Universe-purple glass on light pages. Skips pages already dark. Not invert.",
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

    let cf_opts = [
        "None",
        "Deuteranopia",
        "Protanopia",
        "Tritanopia",
        "Grayscale",
    ];
    let cf_sel = with_state(|s| match s.color_filter {
        ColorFilter::None => 0,
        ColorFilter::Deuteranopia => 1,
        ColorFilter::Protanopia => 2,
        ColorFilter::Tritanopia => 3,
        ColorFilter::Grayscale => 4,
    });
    display.add(&settings_ui::combo(
        shell,
        "Color filter",
        "SVG feColorMatrix + linearRGB (Viénot / Brettel & Mollon 1999)",
        &cf_opts,
        cf_sel,
        move |s, i| {
            let f = match i {
                1 => ColorFilter::Deuteranopia,
                2 => ColorFilter::Protanopia,
                3 => ColorFilter::Tritanopia,
                4 => ColorFilter::Grayscale,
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

pub fn present_advanced_dialog(shell: &Shell) {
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

/// `Aa` Accessibility Options button (header strip; foot copy removed 0.8.76).
pub fn a11y_button(shell: &Shell) -> gtk::Button {
    install_css();
    let btn = gtk::Button::with_label("Aa");
    btn.add_css_class("foot-button");
    btn.add_css_class("flat");
    btn.set_valign(gtk::Align::Center);
    btn.set_tooltip_text(Some(
        "Accessibility Menu (Ctrl+Shift+A · Ctrl+Super+A)",
    ));
    btn.update_property(&[gtk::accessible::Property::Label("Accessibility")]);
    let weak = shell.downgrade();
    btn.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            open_accessibility_menu(&s);
        }
    });
    BUTTONS.with(|list| list.borrow_mut().push(btn.downgrade()));
    refresh_buttons();
    btn
}

/// CVD strip cycle: off → deuteranopia → protanopia → tritanopia → grayscale → off.
pub fn cycle_cvd(shell: &Shell) {
    let next = with_state(|s| s.color_filter.cycle_next());
    update_state(|st| st.color_filter = next, shell);
    shell.toast(next.label());
}

/// Contrast strip cycle: normal → dark → high contrast → normal.
pub fn cycle_contrast(shell: &Shell) {
    let label = with_state(|s| {
        let hc = s.effective_high_contrast() != HighContrastMode::Off;
        if !s.force_dark && !hc {
            "Force dark (ASX theme)"
        } else if s.force_dark && !hc {
            "High contrast (White on black)"
        } else {
            "Contrast off"
        }
    });
    update_state(
        |st| {
            let hc = st.effective_high_contrast() != HighContrastMode::Off;
            if !st.force_dark && !hc {
                st.force_dark = true;
                st.high_contrast = false;
                st.high_contrast_mode = HighContrastMode::Off;
            } else if st.force_dark && !hc {
                st.force_dark = false;
                st.high_contrast = true;
                st.high_contrast_mode = HighContrastMode::WhiteOnBlack;
            } else {
                st.force_dark = false;
                st.high_contrast = false;
                st.high_contrast_mode = HighContrastMode::Off;
            }
        },
        shell,
    );
    shell.toast(label);
}

pub fn toggle_reduce_motion(shell: &Shell) {
    let on = with_state(|s| !s.reduce_motion);
    update_state(|st| st.reduce_motion = on, shell);
    shell.toast(if on {
        "Reduce motion on"
    } else {
        "Reduce motion off"
    });
}

/// Dyslexia font strip: system → OpenDyslexic (+spacing) → Atkinson → system.
pub fn cycle_dyslexia_font(shell: &Shell) {
    let label = with_state(|s| match s.font_family.as_str() {
        "OpenDyslexic" => "Atkinson Hyperlegible",
        "Atkinson Hyperlegible" => "System font",
        _ => "OpenDyslexic",
    });
    update_state(
        |st| match st.font_family.as_str() {
            "OpenDyslexic" => {
                st.font_family = "Atkinson Hyperlegible".into();
                st.letter_spacing = 0.12;
                st.word_spacing = 0.16;
                st.line_height = 1.6;
            }
            "Atkinson Hyperlegible" => {
                st.font_family = "system".into();
                st.letter_spacing = 0.0;
                st.word_spacing = 0.0;
                st.line_height = 1.5;
            }
            _ => {
                st.font_family = "OpenDyslexic".into();
                st.letter_spacing = 0.12;
                st.word_spacing = 0.16;
                st.line_height = 1.6;
            }
        },
        shell,
    );
    shell.toast(label);
}

fn strip_toggle_button(icon: &str, tip: &str) -> gtk::Button {
    let b = ui::icon_button(icon, tip);
    b.add_css_class("a11y-strip-btn");
    b.set_focus_on_click(false);
    b
}

/// Header-start strip: **Aa** + Reading Mode, then Zoom− / Actual Size / Zoom+, then tools.
///
/// Layout: `Aa Reading | Zoom− 100% Zoom+ Audio Stop CVD ◐ motion font`
/// Aa opens Accessibility Options. Reading Mode is the next icon (was hamburger).
pub fn a11y_strip(shell: &Shell) -> gtk::Box {
    use copper_core::settings::keys;
    install_css();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    row.add_css_class("a11y-strip");
    row.set_valign(gtk::Align::Center);
    row.set_margin_start(4);
    row.set_margin_end(6);

    // Far left — Accessibility Options only.
    let aa = gtk::Button::with_label("Aa");
    aa.add_css_class("flat-icon");
    aa.add_css_class("a11y-strip-btn");
    aa.add_css_class("a11y-aa");
    aa.set_tooltip_text(Some(
        "Accessibility Menu (Ctrl+Shift+A · Ctrl+Super+A)",
    ));
    aa.update_property(&[gtk::accessible::Property::Label(
        "Accessibility Options",
    )]);
    aa.set_valign(gtk::Align::Center);
    aa.set_focus_on_click(false);
    {
        let weak = shell.downgrade();
        aa.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                open_accessibility_menu(&s);
            }
        });
    }

    // Print — immediately right of Aa (moved off foot).
    let print_btn = strip_toggle_button("printer-symbolic", "Print active tab (Ctrl+P)");
    print_btn.add_css_class("a11y-aa");
    print_btn.set_action_name(Some("win.print"));

    // View Source (</>) on the header strip. Save Page lives on Nav.
    let view_source_btn = gtk::Button::with_label("</>");
    view_source_btn.add_css_class("flat-icon");
    view_source_btn.add_css_class("a11y-strip-btn");
    view_source_btn.add_css_class("a11y-aa");
    view_source_btn.set_tooltip_text(Some("View Source (Ctrl+U)"));
    view_source_btn.update_property(&[gtk::accessible::Property::Label("View Source")]);
    view_source_btn.set_valign(gtk::Align::Center);
    view_source_btn.set_focus_on_click(false);
    view_source_btn.set_action_name(Some("win.view-source"));

    // Reading Mode — after page tools (moved off hamburger).
    let reader_btn = strip_toggle_button("view-reader-symbolic", "Reading Mode (Ctrl+Alt+R)");
    reader_btn.add_css_class("a11y-aa");
    reader_btn.set_action_name(Some("win.reader"));

    // Tools — Zoom − / Actual Size (100%) / Zoom +.
    let zoom_out = strip_toggle_button("zoom-out-symbolic", "Zoom out");
    zoom_out.add_css_class("a11y-zoom");
    zoom_out.set_action_name(Some("win.zoom-out"));
    let zoom_reset = strip_toggle_button("zoom-original-symbolic", "Actual Size (100% · Ctrl+0)");
    zoom_reset.add_css_class("a11y-zoom");
    zoom_reset.set_action_name(Some("win.zoom-reset"));
    let zoom_in = strip_toggle_button("zoom-in-symbolic", "Zoom in");
    zoom_in.add_css_class("a11y-zoom");
    zoom_in.set_action_name(Some("win.zoom-in"));

    let audio = asx_tts::tts_button(shell);
    audio.add_css_class("a11y-strip-btn");
    let stop = asx_tts::tts_stop_button(shell);
    stop.add_css_class("a11y-strip-btn");

    let cvd = strip_toggle_button(
        "preferences-color-symbolic",
        "Color vision filter (cycle)",
    );
    {
        let weak = shell.downgrade();
        cvd.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                cycle_cvd(&s);
            }
        });
    }

    let contrast = strip_toggle_button(
        "weather-clear-night-symbolic",
        "Dark / high contrast (cycle)",
    );
    {
        let weak = shell.downgrade();
        contrast.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                cycle_contrast(&s);
            }
        });
    }

    let motion = strip_toggle_button(
        "preferences-desktop-accessibility-symbolic",
        "Reduce motion",
    );
    {
        let weak = shell.downgrade();
        motion.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                toggle_reduce_motion(&s);
            }
        });
    }

    // Dyslexia font is a tool (not the Aa menu).
    let font = strip_toggle_button(
        "font-x-generic-symbolic",
        "Dyslexia font (cycle OpenDyslexic / Atkinson / System)",
    );
    {
        let weak = shell.downgrade();
        font.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                cycle_dyslexia_font(&s);
            }
        });
    }

    let scroll_strip_btn = strip_toggle_button(
        "go-down-symbolic",
        "Toggle page scroll strip (right edge)",
    );
    {
        let weak = shell.downgrade();
        scroll_strip_btn.connect_clicked(move |_| {
            let Some(s) = weak.upgrade() else {
                return;
            };
            let on = !s.settings().bool_or(keys::A11Y_PAGE_SCROLL_STRIP, true);
            s.update_settings(|st| st.set(keys::A11Y_PAGE_SCROLL_STRIP, on));
            crate::features::asx_scroll_arrows::apply_global_preference(&s);
            s.toast(if on { "Scroll strip on" } else { "Scroll strip off" });
        });
    }

    let tooltips_btn = strip_toggle_button(
        "dialog-information-symbolic",
        "Toggle tooltips",
    );
    {
        let weak = shell.downgrade();
        tooltips_btn.connect_clicked(move |_| {
            let Some(s) = weak.upgrade() else {
                return;
            };
            let on = !s.settings().bool_or(keys::UI_TOOLTIPS, true);
            s.update_settings(|st| st.set(keys::UI_TOOLTIPS, on));
            crate::features::asx_tooltips::apply_preference(&s);
            s.toast(if on { "Tooltips on" } else { "Tooltips off" });
        });
    }

    crate::features::asx_tooltips::wire_control(
        shell,
        &aa,
        "Accessibility Options",
        "Accessibility Menu (Ctrl+Shift+A · Ctrl+Super+A)",
    );

    // Parent every control now so WeakRefs stay valid after this function
    // returns. Visibility/order is applied in refresh_strip_chrome.
    for w in [
        aa.upcast_ref::<gtk::Widget>(),
        print_btn.upcast_ref::<gtk::Widget>(),
        view_source_btn.upcast_ref::<gtk::Widget>(),
        reader_btn.upcast_ref::<gtk::Widget>(),
        zoom_out.upcast_ref::<gtk::Widget>(),
        zoom_reset.upcast_ref::<gtk::Widget>(),
        zoom_in.upcast_ref::<gtk::Widget>(),
        audio.upcast_ref::<gtk::Widget>(),
        stop.upcast_ref::<gtk::Widget>(),
        cvd.upcast_ref::<gtk::Widget>(),
        contrast.upcast_ref::<gtk::Widget>(),
        motion.upcast_ref::<gtk::Widget>(),
        font.upcast_ref::<gtk::Widget>(),
        scroll_strip_btn.upcast_ref::<gtk::Widget>(),
        tooltips_btn.upcast_ref::<gtk::Widget>(),
    ] {
        row.append(w);
    }

    STRIP.with(|slot| {
        *slot.borrow_mut() = Some(StripWidgets {
            row: row.downgrade(),
            aa: aa.upcast::<gtk::Widget>().downgrade(),
            print: print_btn.upcast::<gtk::Widget>().downgrade(),
            view_source: view_source_btn.upcast::<gtk::Widget>().downgrade(),
            reader: reader_btn.upcast::<gtk::Widget>().downgrade(),
            zoom_out: zoom_out.upcast::<gtk::Widget>().downgrade(),
            zoom_reset: zoom_reset.upcast::<gtk::Widget>().downgrade(),
            zoom_in: zoom_in.upcast::<gtk::Widget>().downgrade(),
            audio: audio.upcast::<gtk::Widget>().downgrade(),
            stop: stop.upcast::<gtk::Widget>().downgrade(),
            cvd: cvd.upcast::<gtk::Widget>().downgrade(),
            contrast: contrast.upcast::<gtk::Widget>().downgrade(),
            motion: motion.upcast::<gtk::Widget>().downgrade(),
            font: font.upcast::<gtk::Widget>().downgrade(),
            scroll_strip: scroll_strip_btn.upcast::<gtk::Widget>().downgrade(),
            tooltips: tooltips_btn.upcast::<gtk::Widget>().downgrade(),
        });
    });
    refresh_strip_chrome(shell);
    row
}

/// Keep Print / </> in the strip when an older layout is loaded.
fn ensure_page_tool_strip_ids(layout: &mut Vec<String>) {
    const TOOLS: [&str; 2] = ["print", "view_source"];
    let after = layout.iter().position(|x| x == "aa").map(|i| i + 1).unwrap_or(0);
    let mut at = after;
    for id in TOOLS {
        if layout.iter().any(|x| x == id) {
            continue;
        }
        layout.insert(at, id.to_string());
        at += 1;
    }
    layout.retain(|id| id != "save_page");
}

pub fn register(shell: &Shell) {
    use copper_core::settings::keys;
    install_css();
    apply_large_touch_targets(shell);
    let loaded = load_disk();
    STATE.with(|s| *s.borrow_mut() = loaded);
    STATE.with(|s| repair_strip_layout_if_bare(&mut s.borrow_mut().strip_layout));
    if let Some(arr) = shell
        .settings()
        .get(keys::A11Y_STRIP_LAYOUT)
        .and_then(|v| v.as_array())
    {
        let layout: Vec<String> = arr
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        if !layout.is_empty() {
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.strip_layout = layout;
                ensure_page_tool_strip_ids(&mut st.strip_layout);
            });
        }
    }
    let layout = with_state(|s| {
        let mut layout = s.strip_layout.clone();
        ensure_page_tool_strip_ids(&mut layout);
        layout
    });
    STATE.with(|s| s.borrow_mut().strip_layout = layout.clone());
    mirror_strip_layout_to_settings(shell, &layout);
    refresh_buttons();
    refresh_strip_chrome(shell);
    // Ctrl+Shift+A; Ctrl+Super+A (Windows); Ctrl+Meta+A (Command on macOS /
    // Meta on some Linux layouts).
    register_action(
        shell,
        "accessibility",
        &["<Control><Shift>a", "<Control><Super>a", "<Control><Meta>a"],
        open_accessibility_menu,
    );
    register_command(
        shell,
        Command::new(
            "accessibility",
            "Accessibility",
            "preferences-desktop-accessibility-symbolic",
            open_accessibility_menu,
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

#[cfg(test)]
mod strip_chrome_tests {
    use super::*;

    fn layout() -> Vec<String> {
        default_strip_button_order()
    }

    #[test]
    fn reading_mode_off_keeps_aa_and_other_tools() {
        let mut strip = StripChrome::default();
        strip.show_reader = false;
        assert!(strip_id_visible("aa", &strip));
        assert!(!strip_id_visible("reader", &strip));
        assert!(strip_id_visible("zoom_in", &strip));
        assert!(strip_id_visible("cvd", &strip));
        assert!(strip_id_visible("print", &strip));
        assert!(
            layout().iter().any(|id| strip_id_visible(id, &strip)),
            "strip row must stay populated when only Reading Mode is off"
        );
    }

    #[test]
    fn show_aa_does_not_gate_reader_or_zoom() {
        let mut strip = StripChrome::default();
        strip.show_aa = false;
        assert!(!strip_id_visible("aa", &strip));
        assert!(strip_id_visible("reader", &strip));
        assert!(strip_id_visible("zoom_out", &strip));
        assert!(layout().iter().any(|id| strip_id_visible(id, &strip)));
    }

    #[test]
    fn each_tool_flag_is_1_to_1() {
        let d = StripChrome::default();
        let cases: &[(&str, fn(&mut StripChrome, bool))] = &[
            ("print", |s, v| s.show_print = v),
            ("view_source", |s, v| s.show_view_source = v),
            ("reader", |s, v| s.show_reader = v),
            ("audio", |s, v| s.show_audio = v),
            ("stop", |s, v| s.show_stop = v),
            ("cvd", |s, v| s.show_cvd = v),
            ("contrast", |s, v| s.show_contrast = v),
            ("motion", |s, v| s.show_motion = v),
            ("font", |s, v| s.show_font = v),
        ];
        for (id, set) in cases {
            let mut strip = d.clone();
            set(&mut strip, false);
            assert!(!strip_id_visible(id, &strip), "{id} should hide itself");
            assert!(strip_id_visible("aa", &strip), "{id} off must not hide Aa");
            assert!(
                strip_id_visible("zoom_in", &strip) || *id == "zoom_in",
                "{id} off must not hide zoom unless it is zoom"
            );
        }
        let mut zoom_off = d.clone();
        zoom_off.show_zoom = false;
        assert!(!strip_id_visible("zoom_out", &zoom_off));
        assert!(!strip_id_visible("zoom_reset", &zoom_off));
        assert!(!strip_id_visible("zoom_in", &zoom_off));
        assert!(strip_id_visible("aa", &zoom_off));
        assert!(strip_id_visible("reader", &zoom_off));
    }
}

#[cfg(test)]
mod force_dark_tests {
    use super::*;

    #[test]
    fn a11y_state_roundtrip_keeps_typeface_and_zoom() {
        let mut s = A11yState::default();
        s.font_family = "OpenDyslexic".into();
        s.text_size = 1.25;
        let bytes = serde_json::to_vec(&s).unwrap();
        let back: A11yState = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(back.font_family, "OpenDyslexic");
        assert!((back.text_size - 1.25).abs() < 0.001);
    }

    #[test]
    fn restore_text_defaults_writes_regular_not_leftover_large() {
        let leftover = r#"{"text_size":3.0,"text_only_zoom":true,"default_font_size":18,"min_font_size":16,"font_family":"system"}"#;
        let mut s: A11yState = serde_json::from_str(leftover).unwrap();
        assert!((s.text_size - 3.0).abs() < 0.001);
        s.restore_text_defaults();
        assert!((s.text_size - 1.0).abs() < 0.001);
        assert!(!s.text_only_zoom);
        assert_eq!(s.default_font_size, 18);
        assert_eq!(s.min_font_size, 14);
        let back: serde_json::Value = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(back["text_size"], 1.0);
        assert_eq!(back["text_only_zoom"], false);
        assert_eq!(back["min_font_size"], 14);
    }

    #[test]
    fn effective_zoom_always_applies_a11y_on_asx_pages() {
        assert_eq!(effective_webkit_zoom(1.0, true, 1.25), 1.0);
        assert_eq!(effective_webkit_zoom(3.0, true, 1.0), 3.0);
        assert_eq!(effective_webkit_zoom(1.5, false, 1.25), 1.5);
        assert_eq!(effective_webkit_zoom(1.0, false, 1.25), 1.25);
    }

    #[test]
    fn build_css_always_emits_asx_text_size_including_regular() {
        let d = A11yState::default();
        let css = d.build_css();
        assert!(css.contains("--asx-text-size: 1.000"), "{css}");
        let mut large = A11yState::default();
        large.text_size = 3.0;
        assert!(large.build_css().contains("--asx-text-size: 3.000"));
    }

    #[test]
    fn invalid_combo_index_does_not_map_to_system() {
        assert_eq!(font_id_at(0), Some("system"));
        assert_eq!(font_id_at(1), Some("OpenDyslexic"));
        assert!(font_id_at(usize::MAX).is_none());
        assert!(font_id_at(FONT_IDS.len()).is_none());
    }

    #[test]
    fn force_dark_false_by_default() {
        let s = A11yState::default();
        assert!(!s.force_dark);
        assert!(!s.wants_force_dark_overlay());
        assert!(!s.build_css().contains("invert(1)"));
        assert!(!s.build_css().contains("#3C2446"));
    }

    #[test]
    fn force_dark_css_uses_asx_palette_not_invert() {
        let mut s = A11yState::default();
        s.force_dark = true;
        let css = s.build_css();
        assert!(css.contains("#3C2446"), "canvas {css}");
        assert!(css.contains("#4A179E") || css.contains("74, 23, 158"), "brand {css}");
        assert!(css.contains("#7E27ED"), "accent {css}");
        assert!(css.contains("#A78BFA"));
        assert!(css.contains("#c4b5fd"));
        assert!(css.contains("html.asx-force-dark"));
        assert!(css.contains("color-scheme: dark"));
        assert!(!css.contains("invert(1)"));
        assert!(!css.contains("#121212"));
        assert!(!css.contains("#111"));
        assert!(FORCE_DARK_CSS.contains("isolation: isolate"));
        assert!(FORCE_DARK_CLASS == "asx-force-dark");
    }

    #[test]
    fn force_dark_js_skip_if_dark_heuristic() {
        let apply = force_dark_page_js(true);
        assert!(apply.contains("asx-force-dark"));
        assert!(apply.contains("alreadyDark"));
        assert!(apply.contains("prefers-color-scheme"));
        assert!(apply.contains("color-scheme") || apply.contains("colorScheme"));
        assert!(apply.contains("data-theme"));
        assert!(apply.contains("luminance"));
        assert!(!apply.contains("invert(1)"));
        let clear = force_dark_page_js(false);
        assert!(clear.contains("classList.remove('asx-force-dark')"));
    }
}
