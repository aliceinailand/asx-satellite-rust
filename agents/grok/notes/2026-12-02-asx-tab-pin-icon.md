# 2026-12-02 — Tab pin icon (0.8.29)

## Ask
Pin was right-click only on tabs. Add always-visible icon; when pinned, icon reads as unpin. Brave paste mapped onto existing Copper pin (favourites strip), not a new SQLite response-pin store.

## Ship
- `tabs::pin_toggle_button` → `win.tab-pin::{id}`
- Sidebar `tab_row`, `pin_square` overlay, topbar `pill` + `top-pin`
- CSS `.pin-btn` / `.asx-pin-on` / `.pin-square-btn`
- Icon: Adwaita `view-pin-symbolic` (outline/filled names missing)

## Verify
Restart → pin icon on each non-private tab → click moves tab to favourites strip with unpin control → right-click Pin/Unpin still works.
