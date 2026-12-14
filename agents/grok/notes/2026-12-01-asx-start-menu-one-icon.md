# 2026-12-01 — One Start Menu Alison Scorpion Satellite icon

Alice: three icons → remove two; only need one.

## Kept
- `~/.local/share/applications/asx-browser.desktop`
  - Name=Alison Scorpion Satellite
  - Exec=`~/bin/asx-browser` (wrapper 0.3.1 → Satellite)

## Removed
- `~/.local/share/applications/com.alison.ASX.desktop`
- `~/.local/share/applications/com.copperbrowser.Copper.desktop` (was renamed to Alison Scorpion Satellite)

## Hidden (not deleted; needs no sudo)
- User override `com.copperbrowser.Copper.desktop` with `NoDisplay=true` / `Hidden=true` so stock `/usr/share/.../Copper.desktop` stays off the menu.

## Left alone (different products)
- `asx-desktop.desktop` — ASX Desktop / Asteroids
- `asx-menu-rename.desktop` — rename tool
- `/usr/share/applications/alison-scorpion.desktop` — Alison Scorpion desktop shell (`/opt/Alison Scorpion/`)
