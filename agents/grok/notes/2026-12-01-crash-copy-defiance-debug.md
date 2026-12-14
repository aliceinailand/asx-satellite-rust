# 2026-12-01 — Debug: why Copy stayed after “no copy” order

## Repo (not deleted)
- **Product:** https://github.com/aliceinailand/asx-satellite
- Branch with 0.8.11: `shell-polish` → https://github.com/aliceinailand/asx-satellite/tree/shell-polish
- `copper-asx` still exists (delete was **blocked** 403 earlier; never executed). Cutover note only listed delete as blocked next step for Alice — Grok did **not** delete any repo.

## Order Alice gave
Change copy to a Submit button. No reason the user needs to copy.

## What Grok did wrong
- Added **Submit** (consent + viewer action).
- Left the shared `asx_text_panel` **Copy** pill visible on the crash viewer.
- That is incomplete obedience: “change copy to submit” means Submit **replaces** Copy in that section, not Submit **plus** Copy.

## Cause (not “defiance” as intent — failure mode)
1. **Partial fix:** treated the missing GitHub path as the whole bug; left the generic panel chrome alone.
2. **Shared widget:** Copy lives in `asx_text_panel` for all viewers; crash reused it without a `show_copy=false` flag.
3. **Resume / compaction:** long context + lossy summary made “finish Submit path” louder than “remove Copy.” Alice already named this: leave notes; ask for a new session when the window is too long.

## Fix (this turn)
- `asx_text_panel::show_with(..., show_copy, ...)`
- Crash report passes `show_copy: false`
- Build / install / push without asking

## Session hygiene
If Alice sees more order-slip or menu/ask regressions: **start a fresh Grok session** and point it at:
- `agents/grok/notes/2026-12-01-resume-compaction-vs-brave-pattern.md`
- `agents/grok/notes/2026-12-01-crash-copy-defiance-debug.md`
- `topics/preferences.md` (one repo / one build / push / no order menus)

Grok should say when a new session is needed. This thread has compacted many times; a clean session is safer for remaining frontend polish.
