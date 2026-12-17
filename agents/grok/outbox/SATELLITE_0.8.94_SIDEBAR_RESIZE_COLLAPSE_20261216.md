# SATELLITE 0.8.94 — Sidebar resize + collapse strip

**Date:** 2026-12-16  
**Face:** 0.8.94  
**Binary:** `~/.local/bin/asx-satellite`

## Feasibility

Yes. Left column already respected `sidebar.width` (200–420) at layout time but had **no** draggable splitter. Collapse was session-only full hide via Ctrl+S (`toggle_fold`). Shipped: GtkPaned resize + persisted narrow strip.

## User controls

| Action | How |
|--------|-----|
| **Resize** | Drag the vertical divider between the tab column and the page |
| **Collapse** | Sidebar icon in column header, or **Ctrl+Shift+B** |
| **Expand** | Chevron on the thin strip, or **Ctrl+Shift+B** again |
| **Full hide** (unchanged) | **Ctrl+S** — session only, not `sidebar.collapsed` |

## Settings

- `sidebar.width` — px from paned drag
- `sidebar.collapsed` — bool, narrow strip vs full column

## Files

- `crates/copper-core/src/settings.rs` — `sidebar.collapsed` key
- `crates/copper-app/src/window/column.rs` — collapse UI, strip, width helpers
- `crates/copper-app/src/window/mod.rs` — `left_paned`, sync, toggle
- `crates/copper-app/src/actions.rs` — `win.toggle-sidebar-collapse`
- `crates/copper-app/src/style.rs` — paned + strip CSS
- `crates/copper-app/changelogs/0.8.94.md`, `CHANGELOG.md`, `Cargo.toml`

## Build

```bash
export CARGO_TARGET_DIR=/home/alice/alisonscorpion/external-tools/asx-satellite-rust/target
cd /home/alice/alisonscorpion/external-tools/asx-satellite-rust
cargo build --release -p copper-app --bin asx-satellite
install -m 755 target/release/asx-satellite ~/.local/bin/asx-satellite
asx-satellite --version   # → Alison Scorpion Satellite 0.8.94
```