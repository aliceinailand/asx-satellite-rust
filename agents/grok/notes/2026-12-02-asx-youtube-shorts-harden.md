# YouTube Shorts harden 0.8.44

Alice: still all of (no autoplay / black / one-shot stuck). Host WebKitGTK **2.52.6**.

## Changes
- caps + dress: `requires_user_gesture=false` unless a11y Block autoplay.
- JS: remount black-while-playing; ended/timeupdate advance; `/shorts/` page = host; `asxSkipShort`.
- Next Short strip → `asxSkipShort`.

## Limit
Bug 320588 native fix is 2.54+. Workaround remounts the `<video>` when the layer never attaches.
