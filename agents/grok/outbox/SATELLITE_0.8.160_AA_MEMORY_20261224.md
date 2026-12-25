# Satellite 0.8.160 — Aa persist + ASX Satellite Memory

**Face:** 0.8.160  
**Date:** 2026-12-24

## Root cause (Aa)

Aa typeface/text-size lived in the GTK advanced dialog, writing `~/.config/copper/accessibility.json` on a 500ms debounce that never flushed on quit. ComboRow `selected_notify` with `GTK_INVALID_LIST_POSITION` could rewrite `font_family` to `"system"`. The Construct Aa page (what the header button opens) had no typeface/text-size controls.

## Fix

Immediate write of `accessibility.json`; flush on window close / GApplication shutdown; ignore invalid combo index; typeface + text size radios on `asx://settings/accessibility`.

## Memory

`session.memory` = `off` | `tabs` | `full` (default). Settings including Aa persist in all modes. `features.remember_containers` stays in sync.
