//! The look: one static stylesheet, and the per-space tint written as a
//! second one whenever the space, the window's appearance or the private
//! state changes (Mac: `Design.swift` `Palette`, `Fork/SpaceTint.swift`).
//!
//! Nothing in the column has a border. Separation is spacing, a single
//! hairline, and the live row being a paper pill in a stronger shade of the
//! column's own hue.

use crate::spaces::colour::{Palette, Rgb, Theme, Tint};

/// Style Guide v2 token sheet (Cosmic / Light / White). Loaded at startup.
pub const ASX_PALETTE: &str = include_str!("style/asx-palette.css");

/// GTK4 Client-Side Decorations (CSD) titlebar styling. Pure GTK4 CSS, no variables.
/// Loaded after ASX_PALETTE to override with valid GTK4 syntax.
/// Neutrals match canvas CSS (light paper / dark night); controls stay brand purple.
pub const GTK_CSD_TITLEBAR: &str = r#"
/* GTK4 Client-Side Decorations titlebar — canvas CSS + ASX purple */
headerbar,
headerbar.titlebar,
.titlebar {
  background-color: #19191B;
  color: #F2F2EF;
  border-bottom: 1px solid #39393C;
}

headerbar.titlebar button.titlebutton,
.titlebar button.titlebutton {
  color: #A78BFA;
  background-color: transparent;
  border: none;
  padding: 4px 8px;
  min-width: 32px;
  min-height: 32px;
}

headerbar.titlebar button.titlebutton:hover,
.titlebar button.titlebutton:hover {
  color: #C8A35A;
  background-color: rgba(167, 139, 250, 0.1);
}

headerbar.titlebar button.titlebutton:active,
.titlebar button.titlebutton:active {
  color: #22D3EE;
  background-color: rgba(167, 139, 250, 0.15);
}

@media (prefers-color-scheme: light) {
  headerbar,
  headerbar.titlebar,
  .titlebar {
    background-color: #F4F4F1;
    color: #1D1D1F;
    border-bottom: 1px solid #E9E9E5;
  }

  headerbar.titlebar button.titlebutton,
  .titlebar button.titlebutton {
    color: #6D28D9;
  }

  headerbar.titlebar button.titlebutton:hover,
  .titlebar button.titlebutton:hover {
    color: #5B21B6;
    background-color: rgba(109, 40, 217, 0.1);
  }

  headerbar.titlebar button.titlebutton:active,
  .titlebar button.titlebutton:active {
    color: #0E7490;
    background-color: rgba(109, 40, 217, 0.15);
  }
}
"#;

/// Load Alison Scorpion Production Style Guide v2 CSS for the display.
pub fn load_asx_palette() {
    let Some(display) = gtk4::gdk::Display::default() else {
        tracing::warn!("ASX palette: no display yet");
        return;
    };
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(ASX_PALETTE);
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 10,
    );
}

/// Load GTK4 CSD titlebar CSS (pure GTK4 syntax, overrides web CSS issues).
pub fn load_gtk_csd_titlebar_css() {
    let Some(display) = gtk4::gdk::Display::default() else {
        tracing::warn!("CSD titlebar CSS: no display yet");
        return;
    };
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(GTK_CSD_TITLEBAR);
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 20,
    );
}

/// The stylesheet that does not change.
pub const BASE: &str = r#"
window.copper { background: transparent; }
.copper-root { background-color: @copper_ground; color: @copper_ink; }

/* — the column — */
/* Path B: paned position owns sidebar width. CSS must NOT set
   min-width/max-width on .copper-column / .sidebar-collapsed host. */
.copper-column {
  padding: 0;
}
/* Flush-left Home/nav; collapse button stays end via spacer. */
.copper-column .column-top { min-height: 46px; padding: 0 6px 0 2px; }
.copper-column .column-body { padding: 0 10px 8px 10px; }
.copper-column .column-foot { min-height: 44px; padding: 0 8px 0 10px; }
.copper-column .nav { margin: 0; padding: 0; }
.copper-column scrollbar { background: transparent; }
/* Base (no .sidebar-collapsed) = expanded. Labels visible. */
.copper-column .tab-label,
.copper-column .title {
  opacity: 1;
  transition: opacity 150ms ease-in-out;
}
.copper-column .tab-icon-generic {
  opacity: 0;
  min-width: 0;
  max-width: 0;
  padding: 0;
  margin: 0;
  transition: opacity 150ms ease-in-out;
}
.copper-column .tab-icon-site {
  opacity: 1;
  transition: opacity 150ms ease-in-out;
}
.copper-column.sidebar-collapsed {
  /* Paned owns width; clip overflow so labels cannot push allocation. */
  padding: 0;
  overflow: hidden;
}
/* Collapsed mini bar: icon-only vertical stack (nav → tabs → foot). */
.copper-column.sidebar-collapsed .column-top {
  min-height: 0;
  padding: 2px 0;
  spacing: 2px;
}
.copper-column.sidebar-collapsed .column-body { padding: 2px 0 4px 0; }
.copper-column.sidebar-collapsed .column-foot {
  min-height: 0;
  padding: 2px 0;
}
.copper-column.sidebar-collapsed .nav,
.copper-column.sidebar-collapsed .nav-tab-tools {
  margin: 0;
  padding: 0;
}
.copper-column.sidebar-collapsed .tab-label,
.copper-column.sidebar-collapsed .title,
.copper-column.sidebar-collapsed .close,
.copper-column.sidebar-collapsed .foot-uptime,
.copper-column.sidebar-collapsed .container-uptime,
.copper-column.sidebar-collapsed .clear-seam,
.copper-column.sidebar-collapsed .hairline,
.copper-column.sidebar-collapsed .count,
.copper-column.sidebar-collapsed .space-head .name,
.copper-column.sidebar-collapsed .vpn-provider-badge {
  opacity: 0;
  min-width: 0;
  max-width: 0;
  padding: 0;
  margin: 0;
}
/* Collapsed: generic tab glyph; site favicon hidden. */
.copper-column.sidebar-collapsed .tab-icon-generic {
  opacity: 1;
  min-width: 20px;
  max-width: 20px;
  min-height: 20px;
}
.copper-column.sidebar-collapsed .tab-icon-site {
  opacity: 0;
  min-width: 0;
  max-width: 0;
  padding: 0;
  margin: 0;
}
@media (prefers-reduced-motion: reduce) {
  .copper-column .tab-label,
  .copper-column .title {
    transition: none;
  }
}
.no-animations .copper-column,
.no-animations .copper-column * {
  transition-duration: 0ms !important;
  animation-duration: 0ms !important;
}
.copper-column.sidebar-collapsed .vpn-provider-badge {
  /* Keep the badge hittable via icon/tooltip; hide text label width. */
  font-size: 0;
  min-width: 28px;
  max-width: 36px;
  opacity: 1;
}
.copper-column.sidebar-collapsed .copper-row,
.copper-column.sidebar-collapsed .folder-head.tab-chip {
  min-height: 40px;
  max-height: 40px;
  max-width: 40px;
  min-width: 40px;
  margin-left: auto;
  margin-right: auto;
  padding: 0;
  border-radius: 8px;
  justify-content: center;
}
.copper-column.sidebar-collapsed .copper-row.tab-chip .title,
.copper-column.sidebar-collapsed .folder-head.tab-chip .title {
  opacity: 0;
  min-width: 0;
  max-width: 0;
}
.copper-column.sidebar-collapsed .copper-row .favicon,
.copper-column.sidebar-collapsed .copper-row.tab-chip .mark,
.copper-column.sidebar-collapsed .copper-row > .mark,
.copper-column.sidebar-collapsed .nav button image,
.copper-column.sidebar-collapsed .foot-button image,
.copper-column.sidebar-collapsed .space-chip image {
  margin-left: auto;
  margin-right: auto;
  min-width: 20px;
  min-height: 20px;
}
.copper-column.sidebar-collapsed .group-chevron,
.copper-column.sidebar-collapsed .group-parent-mark,
.copper-column.sidebar-collapsed .group-count {
  opacity: 0;
  min-width: 0;
  max-width: 0;
  padding: 0;
  margin: 0;
}
.copper-column.sidebar-collapsed .column-collapse {
  margin: 4px auto 6px auto;
  min-width: 40px;
  max-width: 40px;
  min-height: 40px;
  max-height: 40px;
  padding: 0;
  -gtk-icon-size: 20px;
}
.copper-column.sidebar-collapsed .column-collapse image {
  min-width: 20px;
  min-height: 20px;
}
.copper-column.sidebar-collapsed .nav button,
.copper-column.sidebar-collapsed .foot-button,
.copper-column.sidebar-collapsed .space-chip,
.copper-column.sidebar-collapsed .nav-tab-tools button {
  min-width: 40px;
  max-width: 40px;
  min-height: 40px;
  max-height: 40px;
  margin-left: auto;
  margin-right: auto;
  padding: 0;
}
/* One icon per row in the mini bar (nav, tools, containers). */
.copper-column.sidebar-collapsed .nav,
.copper-column.sidebar-collapsed .nav-tab-tools,
.copper-column.sidebar-collapsed .column-foot,
.copper-column.sidebar-collapsed .space-chips {
  min-width: 40px;
}
.copper-column .column-collapse-spacer {
  min-width: 0;
}
.asx-sidebar-paned > separator {
  background: alpha(@copper_ink, 0.08);
  min-width: 5px;
}
.asx-sidebar-paned > separator:hover {
  background: alpha(@accent_color, 0.35);
}
/* Collapsed: reclaim handle pixels for the 48px icon strip. */
.asx-sidebar-paned.sidebar-collapsed-paned > separator {
  min-width: 0;
  background: none;
  box-shadow: none;
  margin: 0;
}

/* Page scroll strip (a11y): always dark ASX night chrome — not theme paper/white. */
.scroll-control-strip {
  min-width: 40px;
  padding: 6px 4px;
  border-radius: 12px;
  background: rgba(25, 25, 27, 0.92);
  border: 1px solid #39393C;
  color: #F2F2EF;
  opacity: 0;
  transition: opacity 200ms ease-out, background-color 150ms ease-out;
}
.scroll-control-strip.visible {
  opacity: 1;
}
.scroll-control-strip:hover {
  background: #19191B;
}
.scroll-control-strip.user-disabled {
  opacity: 0 !important;
  pointer-events: none;
}
.scroll-arrow {
  min-width: 36px;
  min-height: 36px;
  padding: 4px;
  border-radius: 99px;
  background: transparent;
  box-shadow: none;
  color: #F2F2EF;
}
.scroll-arrow:hover {
  background: rgba(242, 242, 239, 0.1);
}
.scroll-arrow:disabled {
  opacity: 0.35;
}
.scroll-arrow image {
  -gtk-icon-size: 22px;
}
.scroll-arrow-home image,
.scroll-arrow-end image {
  -gtk-icon-size: 24px;
}
.no-animations .scroll-control-strip,
.no-animations .scroll-arrow {
  transition-duration: 0ms !important;
}
@media (prefers-reduced-motion: reduce) {
  .scroll-control-strip,
  .scroll-arrow { transition: none; }
}

.nav button, .copper-topbar .nav button {
  min-width: 28px; min-height: 28px; padding: 0; border-radius: 7px;
  background: transparent; box-shadow: none;
  transition: background-color 120ms ease-out, opacity 120ms ease-out;
}
.nav button:disabled { opacity: .35; }
.nav .nav-uptime, .copper-topbar .nav .nav-uptime,
.column-foot .nav-uptime, .column-foot .foot-uptime,
.space-head .container-uptime, .top-space .container-uptime {
  font-size: 11px;
  font-variant-numeric: tabular-nums;
  font-family: monospace;
  opacity: 0.72;
  min-width: 4.6em;
  padding: 0 4px;
}

.copper-row {
  min-height: 34px; padding: 0 6px 0 9px; border-radius: 9px;
  transition: background-color 120ms ease-out, box-shadow 120ms ease-out;
}
.copper-row .title { font-size: 14px; }
.copper-row.live .title { font-weight: 500; }
.copper-row.sleeping .title { opacity: .58; }
.copper-row .favicon { border-radius: 4px; }
.copper-row .close {
  min-width: 22px; min-height: 22px; padding: 0; border-radius: 6px;
  background: transparent; box-shadow: none; opacity: 0;
  transition: opacity 100ms ease-out, background-color 100ms ease-out;
}
.copper-row:hover .close, .copper-row:focus-visible .close { opacity: .75; }
.copper-row .close:hover { opacity: 1; }
.copper-row .badge { opacity: .6; }
/* Pin: strip (left of Star) + favourites-square unpin. */
.pin-btn {
  min-width: 24px; min-height: 24px; padding: 4px; border-radius: 4px;
  background: transparent; box-shadow: none; opacity: .75;
  transition: opacity 100ms ease-out, background-color 100ms ease-out, color 100ms ease-out;
}
.pin-btn:hover { opacity: 1; background: alpha(@accent_bg_color, 0.12); }
.pin-btn.asx-pin-on { opacity: 1; color: #a78bfa; }
.pin-square-btn {
  min-width: 18px; min-height: 18px; padding: 2px; margin: 1px;
  opacity: .7;
}
.pin-square-btn:hover { opacity: 1; }
.copper-row.crashed .title { opacity: .6; }
.copper-row:focus-visible { outline: 2px solid alpha(@accent_color, .6); outline-offset: -2px; }

.chip {
  min-width: 16px; min-height: 16px; border-radius: 4px;
  font-size: 9px; font-weight: 700;
}
.chip.big { min-width: 22px; min-height: 22px; border-radius: 6px; font-size: 12px; }
.ignore-tag {
  padding: 2px 6px;
  border-radius: 999px;
  background-color: alpha(@copper_ink, .08);
}
.ignore-tag-remove { min-width: 16px; min-height: 16px; padding: 0; }

.folder-head .title { font-weight: 600; }
.folder-head .count {
  font-size: 11px; margin-right: 3px; opacity: 0;
  color: @copper_accent;
  transition: opacity 100ms ease-out;
}
.folder-head:hover .count, .folder-head:focus-visible .count { opacity: 1; }
/* ASX group pip — brand purple when no per-folder hue class wins */
.folder-head .folder-mark { color: @copper_accent; }
.folder-head.asx-group {
  box-shadow: inset 3px 0 0 @copper_accent;
}

.new-tab-row { min-height: 34px; }
.new-tab-row .new-container-cell,
.new-tab-row .new-tab-cell,
.new-tab-row .new-file-cell,
.new-tab-row .file-cabinet-cell {
  min-height: 34px; padding: 0 6px 0 8px; border-radius: 9px;
  transition: background-color 120ms ease-out;
}
.new-tab-row .title { font-size: 13px; }
.new-tab-row image { opacity: .8; }
.copper-column.sidebar-collapsed .new-tab-row {
  flex-direction: column;
}
.copper-column.sidebar-collapsed .new-container-cell,
.copper-column.sidebar-collapsed .new-tab-cell,
.copper-column.sidebar-collapsed .new-file-cell,
.copper-column.sidebar-collapsed .file-cabinet-cell {
  padding: 0;
  justify-content: center;
}

/* — dragging a tab in the column: where it will land — */
.column-body:drop(active) { box-shadow: none; outline: none; }
.drop-marker { min-height: 3px; margin: 0 8px; border-radius: 2px; }
.save-slot {
  min-height: 32px; margin: 4px 0 2px 0; padding: 0 9px; border-radius: 9px;
  transition: background-color 100ms ease-out, color 100ms ease-out;
}
.save-slot .title { font-size: 13px; }

.pins { margin: 2px 0 10px 0; }
.pins > flowboxchild { padding: 0; }
.pin {
  min-height: 42px; border-radius: 11px;
  transition: background-color 120ms ease-out, box-shadow 120ms ease-out;
}
.pin:focus-visible { outline: 2px solid alpha(@accent_color, .6); outline-offset: -2px; }
.pin .letter { font-size: 13px; font-weight: 600; }

.space-head {
  min-height: 30px; padding: 0 6px 0 4px; border-radius: 8px; margin: 2px 0 4px 0;
  background: transparent; box-shadow: none;
}
.space-head .name { font-size: 13px; font-weight: 600; }
.space-head .count { font-size: 12px; }
.hairline { min-height: 1px; margin: 6px 6px; }
button.clear-seam {
  min-width: 12px; min-height: 12px; padding: 0; border-radius: 99px;
  box-shadow: none; transition: opacity 120ms ease-out;
}

.space-chip {
  min-width: 26px; min-height: 26px; padding: 0; border-radius: 7px;
  background: transparent; box-shadow: none; font-size: 13px; font-weight: 600;
  transition: background-color 120ms ease-out;
}
.space-chip .dot { min-width: 7px; min-height: 7px; border-radius: 99px; }
.foot-button, menubutton.foot-button > button {
  min-width: 26px; min-height: 26px; padding: 0; border-radius: 7px;
  background: transparent; box-shadow: none;
}
/* Incognito Container ON: stealth glyph + lilac pill (off = plain face-cool). */
button.asx-incognito-toggle.incognito-on {
  color: #C4B5FD;
  background-color: rgba(167, 139, 250, 0.22);
  box-shadow: inset 0 0 0 1px rgba(167, 139, 250, 0.45);
}
button.asx-incognito-toggle.incognito-on:hover {
  color: #DDD6FE;
  background-color: rgba(167, 139, 250, 0.32);
}
button.space-head.incognito-container,
button.space-chip.incognito-container {
  box-shadow: inset 0 0 0 1px rgba(167, 139, 250, 0.35);
}

/* — the header over the page (tabs in the column) — */
.copper-header { min-height: 46px; padding: 0 4px 0 8px; }
.copper-field {
  min-height: 32px; border-radius: 9px; padding: 0 12px;
  transition: background-color 120ms ease-out, box-shadow 120ms ease-out;
}
.copper-field text { font-size: 13.5px; background: transparent; }
.copper-field .private-tag, .copper-card .private-tag {
  font-size: 11px; font-weight: 600; padding: 1px 7px; border-radius: 99px;
}
.copper-field image.site { opacity: .7; }

/* — the row of tabs (tabs on top) — */
.copper-topbar { min-height: 44px; padding: 0 6px 0 8px; }
.copper-topbar.copper-bottombar {
  border-top: 1px solid alpha(@copper_ink, 0.08);
  padding: 0 6px 0 8px;
}
.tab-pill {
  min-height: 30px; border-radius: 9px; padding: 0 4px 0 9px;
  transition: background-color 120ms ease-out, box-shadow 120ms ease-out;
}
.tab-pill .title { font-size: 13px; }
.tab-pill.live .title { font-weight: 500; }
.tab-pill.sleeping .title { opacity: .58; }
.tab-pill.compact { padding: 0; }
.tab-pill .close {
  min-width: 20px; min-height: 20px; padding: 0; border-radius: 6px;
  background: transparent; box-shadow: none; opacity: 0;
  transition: opacity 100ms ease-out;
}
.tab-pill:hover .close { opacity: .75; }
.tab-pill:focus-visible, .top-pin:focus-visible { outline: 2px solid alpha(@accent_color, .6); outline-offset: -2px; }
.top-pin { min-width: 34px; min-height: 30px; border-radius: 9px; }
.top-space {
  min-height: 30px; padding: 0 8px; border-radius: 9px; background: transparent; box-shadow: none;
}
.top-space .name { font-size: 13px; font-weight: 600; }
.overflow-count { font-size: 12px; font-weight: 600; min-height: 30px; padding: 0 8px; border-radius: 9px; background: transparent; box-shadow: none; }

/* — the stage — */
.copper-stage { background-color: @copper_ground; }
.copper-progress { min-height: 2px; }
.copper-progress trough { min-height: 2px; background: transparent; border: none; box-shadow: none; }
.copper-progress progress { min-height: 2px; border-radius: 0 2px 2px 0; background-color: @copper_accent; border: none; }
.copper-hover {
  font-size: 12px; padding: 3px 9px; margin: 0 0 8px 8px; border-radius: 7px;
}
.copper-status { background-color: @copper_ground; }
.copper-status .title { font-size: 20px; font-weight: 600; }
.copper-status .description { opacity: .7; }
.copper-status button.pill { padding: 8px 22px; font-weight: 500; }
.copper-empty .line { font-size: 14px; }

.find-bar {
  margin: 10px 14px 0 0; padding: 4px 4px 4px 12px; border-radius: 11px;
}
.find-bar text { min-width: 200px; font-size: 13.5px; }
.find-bar .count { font-size: 12px; margin: 0 6px; }
.find-bar button { min-width: 26px; min-height: 26px; padding: 0; border-radius: 7px; background: transparent; box-shadow: none; }

/* — the card (Ctrl+T, Ctrl+K) — */
.copper-scrim.over { background-color: rgba(0,0,0,.10); }
.copper-card { border-radius: 14px; padding: 0; }
.copper-card .card-head { min-height: 54px; padding: 0 16px 0 18px; }
.copper-card .card-text { font-size: 17px; background: transparent; }
.copper-card .glass { opacity: .5; }
.copper-card .card-rule { margin: 0 12px; min-height: 1px; }
.copper-card list.copper-suggestions { padding: 6px; background: transparent; }

list.copper-suggestions { background: transparent; }
list.copper-suggestions row.copper-suggestion {
  min-height: 38px; padding: 0 10px; border-radius: 9px;
  transition: background-color 80ms ease-out;
}
row.copper-suggestion .title { font-size: 13.5px; }
row.copper-suggestion .detail { font-size: 12.5px; }
row.copper-suggestion .hint { font-size: 12px; opacity: 0; }
row.copper-suggestion:selected .hint { opacity: 1; }
row.copper-suggestion .mark { min-width: 16px; min-height: 16px; }
.suggestion-header { padding: 8px 10px 3px 10px; font-size: 11.5px; font-weight: 600; }
list.copper-suggestions > label.suggestion-header:first-child { padding-top: 2px; }

.copper-dropdown { padding: 6px; border-radius: 12px; }

/* — the Calendar pin's card (`CalendarPeekCard`) — */
.calendar-peek > contents { padding: 0 0 4px 0; }
.calendar-peek .heading { font-size: 11px; font-weight: 500; opacity: .6; margin: 12px 14px 6px 14px; }
.calendar-peek .note { font-size: 13px; margin: 0 14px 10px 14px; }
.calendar-peek .quiet { font-size: 13px; opacity: .6; margin: 0 14px 10px 14px; }
.calendar-peek .error { font-size: 11.5px; opacity: .7; margin: 4px 14px 8px 14px; }
.calendar-peek .meeting { padding: 8px 12px 8px 14px; }
.calendar-peek .meeting .title { font-size: 13px; font-weight: 500; }
.calendar-peek .meeting .when { font-size: 11.5px; opacity: .6; }
.calendar-peek .meeting .when.now { color: @accent_color; opacity: 1; }
.calendar-peek .rule { margin-left: 31px; }
.calendar-peek button.pill { min-height: 24px; padding: 0 12px; font-size: 12px; font-weight: 500; }
.calendar-peek button.settings { margin: 0 14px 10px 14px; }

/* — space editor — */
.swatch { min-width: 26px; min-height: 26px; padding: 0; border-radius: 99px; }
.swatch.chosen { box-shadow: 0 0 0 2px @window_bg_color, 0 0 0 4px @copper_ink; }
"#;

/// The appearance-dependent palette and every tinted surface.
pub fn tint_css(column: &Tint, private: &Tint, bar: &Tint, accent: Rgb, dark: bool) -> String {
    let p = Palette::new(dark);
    let mut css = String::new();
    css.push_str(&format!(
        "@define-color copper_ground {ground};\n@define-color copper_ink {ink};\n@define-color copper_accent {accent};\n",
        ground = p.ground.hex(),
        ink = p.ink.hex(),
        accent = accent.hex(),
    ));

    css.push_str(&surface(".copper-column", column));
    css.push_str(&surface(".copper-column.private", private));
    css.push_str(&surface(".copper-topbar", bar));
    css.push_str(&surface(".copper-topbar.private", private));

    // Header / stage / card: canvas CSS --surface (#fff / #252527).
    let card_bg = if dark {
        Rgb::new(0.1451, 0.1451, 0.1529) // #252527
    } else {
        Rgb::WHITE
    };
    let hover = if dark {
        Rgb::WHITE.css(0.07)
    } else {
        Rgb::BLACK.css(0.045)
    };
    let selected = if dark {
        Rgb::WHITE.css(0.10)
    } else {
        Rgb::BLACK.css(0.06)
    };
    css.push_str(&format!(
        r#"
.copper-header {{ background-color: {ground}; box-shadow: inset 0 -1px {hair}; }}
.copper-field {{ background-color: {wash}; color: {ink}; }}
.copper-field:hover {{ background-color: {wash_hover}; }}
.copper-field.focused {{ background-color: {card}; box-shadow: 0 0 0 1px {hair}, 0 1px 3px {shadow}; }}
.copper-field .muted {{ color: {muted}; }}
.copper-field.private {{ background-color: {pwash}; }}
.private-tag {{ background-color: {ptag}; color: {ptag_ink}; }}
.copper-header .nav button {{ color: {muted}; }}
.copper-header .nav button:hover {{ background-color: {hover}; color: {ink}; }}
.copper-header .nav .nav-uptime, .copper-topbar .nav .nav-uptime {{ color: {muted}; }}
.copper-stage .muted {{ color: {muted}; }}
.copper-empty .line {{ color: {muted}; }}
.copper-hover {{ background-color: {card}; color: {muted}; box-shadow: 0 0 0 1px {hair}, 0 2px 6px {shadow}; }}
.copper-card, .find-bar {{
  background-color: {card}; color: {ink};
  box-shadow: 0 0 0 1px {rim}, 0 2px 4px {shadow}, 0 18px 48px {deep};
}}
.copper-card.private {{ box-shadow: 0 0 0 1px {prim}, 0 2px 4px {shadow}, 0 18px 48px {deep}; }}
.copper-card .card-rule {{ background-color: {hair}; }}
.copper-card .card-text, .find-bar text {{ color: {ink}; caret-color: {ink}; }}
.find-bar .count {{ color: {muted}; }}
.find-bar button {{ color: {muted}; }}
.find-bar button:hover {{ background-color: {hover}; color: {ink}; }}
row.copper-suggestion {{ color: {ink}; background: transparent; }}
row.copper-suggestion:hover {{ background-color: {hover}; }}
row.copper-suggestion:selected {{ background-color: {selected}; }}
row.copper-suggestion .detail, row.copper-suggestion .hint, row.copper-suggestion .mark {{ color: {muted}; }}
.suggestion-header {{ color: {muted}; }}
.copper-dropdown {{ background-color: {card}; box-shadow: 0 0 0 1px {rim}, 0 8px 28px {deep}; }}
"#,
        ground = p.ground.hex(),
        ink = p.ink.hex(),
        muted = p.muted.hex(),
        hair = p.hairline.hex(),
        wash = p.wash.hex(),
        wash_hover = p.wash.mixed(p.ink, 0.035).hex(),
        card = card_bg.hex(),
        hover = hover,
        selected = selected,
        shadow = Rgb::BLACK.css(if dark { 0.35 } else { 0.06 }),
        deep = Rgb::BLACK.css(if dark { 0.45 } else { 0.14 }),
        rim = if dark { Rgb::WHITE.css(0.08) } else { Rgb::BLACK.css(0.07) },
        prim = private.dot().css(0.55),
        pwash = private.ground().mixed(p.ground, if dark { 0.35 } else { 0.55 }).hex(),
        ptag = private.dot().css(if dark { 0.30 } else { 0.18 }),
        ptag_ink = if dark { private.dot().mixed(Rgb::WHITE, 0.5).hex() } else { private.dot().mixed(Rgb::BLACK, 0.35).hex() },
    ));
    css
}

/// Alison Scorpion chat follows the window look with explicit colors.
/// The transcript's scrolled window otherwise keeps the light canvas, because
/// the palette's dark variables wait on `prefers-color-scheme` and the desktop
/// can stay light while Satellite itself is dark.
pub fn chat_css(dark: bool) -> String {
    let (ground, panel, ink, muted, line) = if dark {
        ("#19191B", "#252527", "#F2F2EF", "#CACACD", "#39393C")
    } else {
        ("#F4F4F1", "#FFFFFF", "#1D1D1F", "#48484C", "#E9E9E5")
    };
    format!(
        r#"
.copper-addon-pane,
.asx-alison-chat,
.asx-alison-chat scrolledwindow,
.asx-alison-chat viewport,
.asx-alison-chat scrolledwindow viewport {{
  background-color: {ground};
  color: {ink};
}}
.asx-alison-chat .panel-head {{
  background-color: {panel};
  color: {ink};
  border-bottom: 1px solid {line};
}}
.asx-alison-chat .panel-title,
.asx-alison-chat label {{
  color: {ink};
}}
.asx-alison-chat .dim-label,
.asx-alison-chat .caption-heading {{
  color: {muted};
}}
.asx-alison-chat entry,
.asx-alison-chat entry text {{
  background-color: {panel};
  color: {ink};
  caret-color: {ink};
}}
.asx-alison-chat button.flat-icon {{
  color: {muted};
}}
"#
    )
}

/// Every surface of a tinted area (`scope` is a CSS selector).
fn surface(scope: &str, t: &Tint) -> String {
    let ink = t.ink();
    format!(
        r#"
{scope} {{ background: {bg}; color: {ink}; }}
{scope} .muted {{ color: {muted}; }}
{scope} .faint {{ color: {faint}; }}
{scope} .hairline {{ background-color: {hair}; }}
{scope} .chip {{ background-color: {chip}; color: {muted}; }}
{scope} .nav button {{ color: {muted}; }}
{scope} .nav .nav-uptime {{ color: {muted}; }}
{scope} .nav button:hover, {scope} .foot-button:hover, {scope} .space-chip:hover, {scope} .space-head:hover, {scope} .top-space:hover, {scope} .overflow-count:hover {{ background-color: {hover}; color: {ink}; }}
{scope} .nav button:active, {scope} .foot-button:active, {scope} .space-chip:active {{ background-color: {press}; }}
{scope} .foot-button, {scope} .space-chip, {scope} .overflow-count {{ color: {muted}; }}
{scope} .space-chip.current {{ background-color: {square}; color: {ink}; }}
{scope} .copper-row:hover, {scope} .tab-pill:hover, {scope} .top-pin:hover {{ background-color: {hover}; }}
{scope} .copper-row:active, {scope} .tab-pill:active {{ background-color: {press}; }}
{scope} .copper-row.live, {scope} .tab-pill.live, {scope} .top-pin.live {{
  background-color: {pill}; box-shadow: inset 0 0 0 1px {rim}, 0 1px 2px {lift};
}}
{scope} .copper-row .close, {scope} .tab-pill .close {{ color: {muted}; }}
{scope} .copper-row .close:hover, {scope} .tab-pill .close:hover {{ background-color: {hover}; color: {ink}; }}
{scope} .pin {{ background-color: {square}; }}
{scope} .pin:hover {{ background-color: {hover2}; }}
{scope} .pin.live {{ background-color: {pill}; box-shadow: inset 0 0 0 1px {rim}, 0 1px 2px {lift}; }}
{scope} button.clear-seam {{ background-color: {hover}; color: {muted}; }}
{scope} .new-tab-row {{ color: {faint}; }}
{scope} .new-tab-row:hover {{ color: {muted}; background-color: {hover}; }}
{scope} .drop-before {{ box-shadow: inset 0 2px {dot}; }}
{scope} .drop-after {{ box-shadow: inset 0 -2px {dot}; }}
{scope} .drop-into {{ box-shadow: inset 0 0 0 2px {dot_soft}; }}
{scope} .drop-marker {{ background-color: {marker}; box-shadow: 0 0 0 1px {pill}; }}
{scope} .save-slot, {scope} .pin-slot {{ color: {muted}; box-shadow: inset 0 0 0 1px {hair}; }}
{scope} .armed .save-slot {{ color: {ink}; background-color: {hover}; box-shadow: inset 0 0 0 2px {dot}; }}
"#,
        bg = t.background_css(),
        ink = ink.hex(),
        muted = t.muted(),
        faint = t.faint(),
        hair = t.hairline(),
        chip = t.chip(),
        hover = t.hover(),
        hover2 = t.press(),
        press = t.press(),
        square = t.square(),
        pill = t.pill(),
        rim = t.rim(),
        lift = t.lift(),
        dot = t.dot().css(0.9),
        dot_soft = t.dot().css(0.5),
        marker = ink.css(0.85),
    )
}

/// The neutral tint of the tab row (tabs on top): the app's wash, not the
/// space's colour — the space shows in its chip.
pub fn bar_tint(dark: bool) -> Tint {
    Tint::new(
        Theme {
            colors: vec![Rgb::grey(0.5)],
            intensity: 0.16,
            tone: 0.0,
        },
        dark,
    )
}

/// Space-dot accent (pins / marks). Prefer [`brand_accent`] for chrome.
pub fn accent(column: &Tint) -> Rgb {
    column.dot()
}

/// Style Guide v2 action / brand purple (Cosmic lavender, Light deep purple).
pub fn brand_accent(dark: bool) -> Rgb {
    if dark {
        Rgb::new(0.6549, 0.5451, 0.9804) // #A78BFA
    } else {
        Rgb::new(0.4275, 0.1569, 0.8510) // #6D28D9
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copper_core::session::Space;

    #[test]
    fn tint_css_has_every_surface_for_both_looks() {
        for dark in [false, true] {
            let col = Tint::of(&Space::new("Construct"), dark);
            let css = tint_css(
                &col,
                &crate::private::tint(dark),
                &bar_tint(dark),
                accent(&col),
                dark,
            );
            for needle in [
                ".copper-column {",
                ".copper-column.private {",
                ".copper-topbar {",
                "@define-color copper_ground",
                ".copper-row.live",
                ".pin.live",
                "row.copper-suggestion:selected",
            ] {
                assert!(css.contains(needle), "{needle} missing (dark {dark})");
            }
            assert!(!css.contains("NaN"));
        }
    }

    #[test]
    fn the_tab_row_is_quiet() {
        let light = bar_tint(false).ground();
        assert!(
            light.luminance() > 0.75 && light.luminance() < 0.95,
            "{light:?}"
        );
        assert!(bar_tint(true).ground().luminance() < 0.05);
    }

    #[test]
    fn chrome_css_matches_canvas_tokens() {
        assert!(
            !ASX_PALETTE.contains("background-color: #FFFFFF !important"),
            "FORCE * paint must not override canvas/theme"
        );
        assert!(BASE.lines().filter(|line| line.contains("!important")).all(|line| {
            let line = line.trim();
            line.starts_with("transition-duration:") || line.starts_with("animation-duration:")
        }));
        assert!(ASX_PALETTE.contains("--asx-canvas: #F4F4F1"));
        assert!(ASX_PALETTE.contains("--asx-canvas: #19191B"));
        assert!(ASX_PALETTE.contains("--asx-panel: #FFFFFF"));
        assert!(ASX_PALETTE.contains("--asx-panel: #252527"));
        assert!(GTK_CSD_TITLEBAR.contains("background-color: #F4F4F1"));
        assert!(GTK_CSD_TITLEBAR.contains("background-color: #19191B"));
        let light = tint_css(
            &Tint::of(&Space::new("Construct"), false),
            &crate::private::tint(false),
            &bar_tint(false),
            brand_accent(false),
            false,
        );
        let dark = tint_css(
            &Tint::of(&Space::new("Construct"), true),
            &crate::private::tint(true),
            &bar_tint(true),
            brand_accent(true),
            true,
        );
        assert!(light.contains("#f4f4f1"), "light copper_ground: {light}");
        assert!(dark.contains("#19191b"), "dark copper_ground: {dark}");
        assert!(dark.contains("#252527"), "dark card surface: {dark}");
    }

    #[test]
    fn chat_css_follows_the_look() {
        let dark = chat_css(true);
        let light = chat_css(false);
        assert!(dark.contains("#19191B"), "{dark}");
        assert!(dark.contains("#F2F2EF"), "{dark}");
        assert!(!dark.contains("#F4F4F1"), "{dark}");
        assert!(light.contains("#F4F4F1"), "{light}");
        assert!(light.contains("#1D1D1F"), "{light}");
        assert!(dark.contains(".asx-alison-chat scrolledwindow"), "{dark}");
    }
}
