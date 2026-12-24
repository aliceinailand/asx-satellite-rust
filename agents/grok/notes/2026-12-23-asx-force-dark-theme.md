# 2026-12-23 — Force dark (ASX theme) (face 0.8.155)

Replaced `filter: invert(1) hue-rotate(180deg)` in `A11yState.build_css`. Overlay is universe-purple glass (`#3C2446`, `#4A179E`, `#7E27ED`), gated on `html.asx-force-dark`. JS skip-if-dark: html/body luminance, `prefers-color-scheme`, `color-scheme`, `html.dark`, `data-theme=dark`. Media isolated, not inverted.

Injection: `UserStyleSheet` User / `Frames::All`; `UserScript` DocumentEnd / `Frames::All` / `World::Page`; live `eval` `World::Page`. Toggle: `force_dark` default false.

Uncommitted: overlaps ignore-list 0.8.154 on `asx_chrome.rs`, `Cargo.toml`, `CHANGELOG.md`.
