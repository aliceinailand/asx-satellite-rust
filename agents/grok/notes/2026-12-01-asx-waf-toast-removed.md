# 2026-12-01 — WAF auto toast removed (0.8.21)

## Why
Desktop default browser is Satellite (`asx-browser.desktop`). Auto toast
“Open in Alison Scorpion Satellite?” while already inside Satellite was a
no-op loop.

## Change
- `asx_waf::on_navigated` / `on_load_finished` no longer offer a toast.
- Manual **Open in System Browser** (Ctrl+Alt+O / Tools / palette) kept.
