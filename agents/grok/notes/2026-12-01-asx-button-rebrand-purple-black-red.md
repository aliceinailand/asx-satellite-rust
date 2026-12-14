# 2026-12-01 — Button rebrand purple / black / red (0.8.10)

## Rule
- Primary / Open / Confirm / filled pill → **purple** (`--asx-action`)
- Cancel / dismiss → **black** (`#0A0809` Cosmic / `#1A1228` Light)
- Clear / Delete / Remove / destructive → **red** (`--asx-fail`)

## Code
- `style/asx-palette.css` — suggested, cancel, destructive, Adw accent define-colors
- `ui::pill` / `pill_danger` / `pill_cancel`
- Clear All / Clear list / Clear today / Remove All / History Clear → `pill_danger`
