# Crash Recovery toast vs always-on remember (2026-12-02)

## Conflict Alice named
Tabs are already remembered (`session.json` + per-container autosave) and restored instantly on launch. Showing “Restore previous session?” after that is redundant — if they are already remembered, they are already restored.

No “do not remember containers” setting exists yet. Closest knobs: Settings › Features › **Crash Recovery** (`FEATURE_AUTO_SAVE`) and per-space `extra.auto_save_enabled` (defaults true; skips that container from the crash snapshot when false).

## Fix (0.8.42)
- `maybe_show_restore_bar`: if `live_covers_pending` (every crash-file URL already open live), `discard_file()` and return — no toast.
- Toast remains when live session is empty / missing pending URLs (session.json failed or incomplete).

## Alice choice
Silence toast when tabs already restored; no new setting this slice.
