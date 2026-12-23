# 2026-12-23 — Establish Group name modal (face 0.8.152)

## BrowserOS pattern (mirrored, not copied)

Repo: [browseros-ai/BrowserOS](https://github.com/browseros-ai/BrowserOS)

- CDP `Browser.createTabGroup({ tabIds, title })` — named group from **selected tab ids**; color auto-assigned; `collapsed`; `groupId`.
- `Browser.addTabsToGroup`, `updateTabGroup` (title/color/collapsed), `ungroup`, `close`.
- Agent tool: `tab_groups` action `create` with `pages` + optional `title`.
  Source: `packages/browseros-agent/apps/server/src/tools/browser/tab-groups.ts`
- PDL: `packages/browseros/chromium_patches/third_party/blink/public/devtools_protocol/domains/Browser.pdl`

Satellite has **no multi-select**. Establish Group therefore files every **groupable** tab in the **current container** (not pinned, not private). That is the intended set.

## Behaviour

1. Nav Group / tab Group… / `win.tab-establish-group` → **name field** (allowed popup).
2. Confirm: `TabGroup::new` UUID via `ids::new_uuid`, unique display name, membership on `Tab::group`.
3. Establishing tab is group parent (`make_parent`).
4. Toggle `features.tab_groups` (default on) on `asx://settings/features`.
5. **DnD (reuse tab drag):** drop on grouped tab / group label → join; drop on ungrouped tab or before the leader → leave. Column `sidedrop` `Anchor::Into` is drop-on-label. Top bar leader middle-half is `IntoLabel`. Collapsed chip already called `drop_on_group`.

## HOLD (this pass)

- Advanced a11y as page (not dialog) — not done.
- Edit Container as `asx://container/{uuid}` tab — not done.
- Scriptina “Alison Scorpion” foot wordmark + font MB — not done.
- No commit (operator git rule; changelog/version files ready).
