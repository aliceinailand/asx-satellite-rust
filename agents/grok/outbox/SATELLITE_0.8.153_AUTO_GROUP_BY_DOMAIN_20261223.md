# Satellite 0.8.153 — Auto-Group Tabs by Domain

**Date:** 2026-12-23  
**Lane:** GROK  
**Face:** 0.8.153 (Cargo.toml + `changelogs/0.8.152.md` + `changelogs/0.8.153.md`)  
**Naming:** Scorpion Clarification (not Hakiri)

## What shipped

Native Auto-Group by registrable domain (eTLD+1). No extension. Offline. Per-container. Session-scoped like Establish Group.

- **PSL:** Mozilla Public Suffix List bundled at `crates/copper-core/assets/public_suffix_list.dat` (**355,527 bytes**), parsed by crate `publicsuffix` 2.3.0. **Not fetched at runtime.** Monthly refresh: `scripts/update-psl.sh`.
- **Settings key:** `features.auto_group_by_domain` (default **ON**). Settings → Tabs: “Automatically group tabs by domain”; off label “Do not automatically group tabs”. Also on Settings → Features.
- Second tab of the same eTLD+1 in the current container creates the group (`mail.google.com` → Google). Existing auto group with matching `auto_domain` absorbs later tabs.
- Triggers: tab open, become active, lose focus (immediate). SPA url/title change debounced **500ms**. No polling.
- Never auto-group: pinned; `asx://` `chrome://` `about:` `file://` `view-source:`; `user_ungrouped` after drag-out of an auto group (until new domain or manual re-group); user-named groups (Establish Group / rename).

## HOLD (not this pass)

Scriptina wordmark, a11y-as-page, edit-container-as-tab.

## Tests

`cargo test -p copper-core --lib auto_group` — domain extraction (subdomains, co.uk, github.io), skip schemes, first/second tab, user_ungrouped, SPA leave, toggle off, cross-container, settings persist. copper-app help + feature default + changelog 0.8.153 entry.
