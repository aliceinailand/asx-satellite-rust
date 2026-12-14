# 2026-12-02 — YouTube Shorts autoplay (0.8.39)

Brave paste: Shorts stall = cross-origin iframe autoplay + IO video layer.

## Applied
- `asx_youtube`: decide-policy `use_with_policies(Allow)` for YT/googlevideo.
- WebView default AllowWithoutSound; `media_playback_allows_inline`.
- Shorts JS workaround when WebKitGTK < 2.54 (host 2.52.6).
- a11y Block autoplay → Deny.

## Parked
- Ad mute / auto-skip / Experiencing-interruptions overlay.
- Toolbar Skip Short / seek buttons.
