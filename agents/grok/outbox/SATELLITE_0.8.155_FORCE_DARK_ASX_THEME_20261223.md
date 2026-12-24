# Satellite 0.8.155 — Force dark (ASX theme)

**Date:** 2026-12-23  
**Lane:** GROK  
**Face:** 0.8.155 (ignore-list worker owns 0.8.154)  
**Naming:** Scorpion Clarification (not Hakiri)  
**Commit:** none — overlap with uncommitted ignore-list on `asx_chrome.rs` / `Cargo.toml` / `CHANGELOG.md`

## Injection path

1. `asx_a11y::dress` / `on_navigated` → `apply` → `apply_css` + `inject_page_js`.
2. CSS: `UserStyleSheet` User level, `Frames::All`, selectors `html.asx-force-dark …`.
3. JS: `UserScript` DocumentEnd, `Frames::All`, `World::Page` when overlay wanted; plus `page.eval(..., World::Page)` so the toggle applies without a reload.
4. Toggle off: CSS omitted; eval `FORCE_DARK_CLEAR_JS` removes `html.asx-force-dark`.

## Skip heuristic

`alreadyDark()` in `FORCE_DARK_APPLY_JS`: `html.dark` / theme classes; `data-theme` / `data-color-mode` / `data-bs-theme` = dark; computed `color-scheme` dark without light; html/body background luminance &lt; 0.35; `prefers-color-scheme: dark` plus dark bg or light text on transparent canvas. If skip, class is not added — no purple overlay.

## Palette tokens

`#3C2446` canvas, `#4A179E` panel, `#7E27ED` accent; text `#F2F2EF`; links `#A78BFA` / `#c4b5fd`; glass `rgba(74, 23, 158, 0.32)` + blur.

## Invert

Removed from a11y force-dark. `asx_dark_reader.rs` still uses invert (separate optional Dark Reader feature).

## Tests

`cargo test -p copper-app --lib force_dark` — 3 passed. `current_version_has_an_entry` passed for 0.8.155.
