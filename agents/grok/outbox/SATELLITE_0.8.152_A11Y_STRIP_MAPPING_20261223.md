# Satellite — Aa strip 1:1 mapping (Reading Mode)

**Date:** 2026-12-23  
**Lane:** GROK  
**Face:** 0.8.152 notes added as a **distinct** changelog bullet (grouping agent owns version / Establish Group). Not committed.

## Root cause

Construct labeled `strip.show_aa` as **Reading Mode icon**. Unchecking it:

1. Set `strip.show_aa = false`
2. `refresh_strip_chrome` used `row_visible = feature_on && strip.show_aa` → hid the **entire** address-bar strip
3. `strip_id_visible("reader")` was `show_group && show_aa` (reader aliased to Aa)

## Fix

- `strip.show_reader` controls Reading Mode only
- `row_visible` = header feature on **and** any layout id still visible
- Aa stays when `features.a11y_header_strip` is on (unless `show_aa` itself is off)
- Print / View Source get their own flags (`show_print`, `show_view_source`)

## Tests

`cargo test -p copper-app --lib strip_chrome_tests` — 3 passed  
`cargo check -p copper-app -p copper-core`
