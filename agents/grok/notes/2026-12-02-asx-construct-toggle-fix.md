# 2026-12-02 — Construct panel toggle fix (0.8.34)

Alice: click Note again should close; review toggle systems (Construct*).

## Bug
`panels::showing(id)` only looked at `BUILT` (history/bookmarks/downloads). Notes + Construct register via `register_panel` without inserting into BUILT, so `showing` was always false → every click re-opened.

## Fix
- `Stage::is_panel_showing(id)` = revealer open && visible child == id
- `panels::showing` / `toggle` use Stage when a live shell exists
