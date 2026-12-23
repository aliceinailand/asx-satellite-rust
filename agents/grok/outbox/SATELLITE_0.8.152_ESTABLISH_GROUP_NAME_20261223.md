# Satellite 0.8.152 — Establish Group name modal

**Date:** 2026-12-23  
**Lane:** GROK  
**Face:** 0.8.152 (Cargo.toml + `changelogs/0.8.152.md`; not committed unless operator asks)

## What shipped in tree

- Name field for Establish Group; UUID group; all groupable tabs in the container under the label.
- `features.tab_groups` on Settings › Features; Help (`asx://help`) + Welcome note.
- Tab-group DnD: join on grouped tab / group label; leave on ungrouped tab or pull before the leader. Reuses `drop_tab` / `drop_on_group` / `sidedrop`.

## BrowserOS URLs

- https://github.com/browseros-ai/BrowserOS/blob/b07d4297/packages/browseros-agent/apps/server/src/tools/browser/tab-groups.ts
- https://github.com/browseros-ai/BrowserOS/blob/b07d4297/packages/browseros/chromium_patches/third_party/blink/public/devtools_protocol/domains/Browser.pdl
- https://github.com/browseros-ai/skills/blob/main/skills/browseros/references/cli-commands.md
- https://docs.browseros.com/browseros/features/use-with-claude-code

## Tests

`cargo test -p copper-core -p copper-shell-core -p copper-app --lib` (Landlock: may need `all`).
