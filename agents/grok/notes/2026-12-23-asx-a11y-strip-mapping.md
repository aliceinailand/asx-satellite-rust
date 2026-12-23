# Aa strip mapping — 2026-12-23

Operator: unchecking Reading Mode must not remove the whole Aa strip.

Was: `show_aa` mislabeled as Reading Mode + gated `row_visible` and reader.

Now: `show_reader` / `show_print` / `show_view_source` 1:1; `show_group` hides tools only.
