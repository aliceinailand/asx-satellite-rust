# 2026-12-01 — Accessibility Aa modal (0.8.26)

Brave.ai full a11y matrix → Tier-1 shipped in `features/asx_a11y.rs`.

## Locked
- Instant apply, no Apply button
- Persist `~/.config/copper/accessibility.json`
- CVD SVG uses `color-interpolation-filters="linearRGB"`
- Force ARIA only adds; never overwrites
- No `display:none` on semantic elements in injected CSS
- Backend TTS stays Piper (Read aloud wires win.read-to-me)

## Tier-2 parked
Voice commands, live captions, translation, visual audio tab flash.
