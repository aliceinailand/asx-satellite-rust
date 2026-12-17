# Hover / focus TTS announce — DESIGN PARK (2026-12-16)

Alice ask: optional toggle so focus (and optionally hover) announces the
control name via WebKit speak and/or `aria-live`, for a11y.

## Already shipped (do not reinvent)

- Accessibility → **Announce tab changes**: polite `aria-live` region on
  navigation (`asx_a11y.rs`). Screen readers pick this up; no Piper.
- TTS strip (Piper → WAV → `aplay` / espeak / spd-say): page/selection speak,
  not per-control hover.

## Proposed toggle (not coded this turn)

| Key | Default | Behaviour |
|-----|---------|-----------|
| `announce_focus` | off | On `focusin`, push accessible name (aria-label / text / title) into existing `#asx-a11y-live` polite region |
| `announce_hover` | off | Debounced `mouseover` → same live region; skip if reduce-motion or pointer coarse |
| `tts_announce_focus` | off | Same text through Piper/espeak path used by TTS strip — **expensive**; rate-limit ≥400ms |

## Why park (not small)

1. Hover announce is noisy; needs debounce + skip decorative nodes.
2. WebKitGTK has no first-class “speak string” API we already wrap; TTS path is
   Piper CLI, not `speechSynthesis` in the page (changelog 0.8.25).
3. Focus-only `aria-live` is the cheap half (~20 LOC in `inject_page_js`) and
   can ship next face if Alice wants it without Piper.

## Wire when greenlit

1. Add `announce_focus` / `announce_hover` to `A11yState` + accessibility.json.
2. Settings Construct accessibility rows + Aa panel.
3. Inject listeners beside existing `want_announce` block.
4. Keep Piper path behind a separate flag so screen-reader users are not
   double-spoken.

**Not cloud.** Local a11y preference only.
