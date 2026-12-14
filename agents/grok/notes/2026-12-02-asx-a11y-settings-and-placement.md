# 2026-12-02 — Aa left of New Container + + Settings › Accessibility (0.8.28)

## Ask
Alice: present Aa to help users find it; add Ctrl+Command+A / Ctrl+Windows; place left of the "+" (container). Clarified: one front-face control; the second surface is Settings (Accessibility tab), not a second chrome icon.

## Ship
- `spaces/ui.rs` `chips()`: `a11y_button` immediately before New Container `list-add`.
- `column.rs` foot: dropped the post-Search Aa (chips owns it); TTS stays on foot.
- `topbar.rs`: removed Aa (avoid duplicate on Top layout).
- `asx_a11y.rs`: `preferences_page()` shared by modal + `register_settings_page` id `accessibility`.
- Accels: `<Control><Shift>a`, `<Control><Super>a`, `<Control><Meta>a`.

## Verify
Restart Satellite → Aa left of container + → click opens modal → Settings shows Accessibility in A–Z rail → Ctrl+Super+A opens modal.
