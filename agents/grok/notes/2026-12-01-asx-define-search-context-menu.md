# 2026-12-01 — Define + Search context menu (0.8.12)

## Done
- `features/asx_selection_menu.rs` wired from existing `wire_page_context_menu`
  (Brave prompt said unwired — already hooked in copper-app).
- Items only when `hit.context_is_selection()`; separator + Define + Search.
- Define: dictionaryapi.dev → webster offline; AdwDialog with POS + defs.
- Search: `addons::view::open_tab` + Settings `search_template`.
- Face **0.8.12**; binary installed; one Satellite restarted.

## Verify
1. Select a word on a page → right-click → Define / Search appear.
2. Define → dialog with definitions.
3. Search → new tab on default engine.
