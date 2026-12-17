# Satellite 0.8.89 — Container menu retire · VPS Construct · foot Incognito

**UTC:** 2026-12-16T11:46:04Z  
**Face:** Alison Scorpion Satellite **0.8.89**  
**Binary:** `~/.local/bin/asx-satellite` (~27.3 MiB ELF / 28623760 bytes)  
**Branch (satellite repo):** `shell-polish`  
**Commit:** not committed (operator must ask)

## What was removed

| Widget | Was | Now |
|--------|-----|-----|
| `spaces::ui::menu` / `popover` | `gio::Menu` + `PopoverMenu` on header / chips / topbar | **Deleted** — functions gone |
| Header chevron (`pan-down-symbolic`) | Menu affordance | Gone; header click → edit modal |
| Topbar space chevron | Menu affordance | Gone; click → edit modal |
| Chip right-click / current-chip click menu | Popover | Right-click → edit; current click no-op |

## Dispersal map

| Old menu item | New home |
|---------------|----------|
| New Container | Foot chips `+` only (already there) |
| VPN / VPS radios | `asx://settings/vps` (alias `asx://vps`, `asx://vpn`) — all sections on **one** page |
| Incognito Container | Foot Secret-Agent toggle (`win.toggle-space-incognito`) |
| Edit Container | Foot **name** click + header/topbar click → Adw editor |
| Switch / Move / Remove | Chips switch + drag reorder; trash on foot |

## Foot layout order (L→R)

`scorpion · notch · HH:MM:SS · VPS badge · container name · Incognito · chips (+/trash) · Note · Search · door · reopen · restart · dashboard`

## Incognito icon

| Pick | Name | Why |
|------|------|-----|
| **Preferred** | `face-cool-symbolic` | Closest Adwaita “Secret Agent” vibe (sunglasses); eye glyphs reserved elsewhere |
| Fallback | `avatar-default-symbolic` | If theme lacks `face-cool-symbolic` |
| Surveyed | `user-invisible`, `channel-secure`, `system-users`, `applications-games`, `face-smirk` | Rejected as weaker “agent” signal |

Tooltip + ARIA update with on/off state. Nav eye control **removed** (container toggle is foot-only).

## VPS page sections (`asx://settings/vps`)

1. Status (active container + routing)
2. Feature flag (`features.warp`)
3. This container — Off / WARP / Proton / GuardWire buttons
4. Cloudflare WARP section
5. Proton VPN section
6. GuardWire (custom SOCKS) section + Save URI
7. Also / pointers

Settings hub Quick includes **VPS** (Fixes pattern). Privacy page links here.

## Incognito correctness

Verified: `Browser::open_tab` forces `private = true` when the target space is Incognito; `set_space_incognito` recycles pages to ephemeral profiles. Unit test `incognito_container_forces_tabs_and_new_opens` **PASS**.

## Verify

```bash
export CARGO_TARGET_DIR=/home/alice/alisonscorpion/external-tools/asx-satellite-rust/target
cargo test -p copper-core --lib -- incognito_container_forces_tabs_and_new_opens
cargo test -p copper-app --lib -- secret_agent_icon_name_is_documented_pick chrome_pages_are_nonempty_html
cargo build --release -p copper-app --bin asx-satellite
install -m 755 target/release/asx-satellite ~/.local/bin/asx-satellite
asx-satellite --version   # → Alison Scorpion Satellite 0.8.89
```

Manual: click foot name → editor; foot Incognito toggles container; `asx://settings/vps` shows all sections; no container overflow menu on header/chips/topbar.

## Files (satellite repo)

- `crates/copper-app/src/spaces/ui.rs` — menu/popover deleted; edit on header/chips
- `crates/copper-app/src/window/column.rs` — clickable name; foot Incognito; VPS badge → settings
- `crates/copper-app/src/window/mod.rs` — Nav Incognito removed
- `crates/copper-app/src/window/topbar.rs` — edit, not menu
- `crates/copper-app/src/features/asx_safety/incognito.rs` — container foot toggle + face-cool
- `crates/copper-app/src/features/asx_settings_chrome.rs` — `page_vps` + `vpsPick`
- `crates/copper-app/src/features/asx_chrome.rs` — `asx://vps` alias + help/catalog
- `crates/copper-app/src/features/asx_warp.rs` — comment → Construct VPS
- `crates/copper-app/Cargo.toml` — 0.8.89
- `crates/copper-app/changelogs/0.8.89.md`
- `CHANGELOG.md`, `readme.md` / `README.md`, `asx-skills.md`
