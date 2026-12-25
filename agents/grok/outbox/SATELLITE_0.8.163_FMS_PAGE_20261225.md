# Satellite 0.8.163 — FMS page per container (no modal)

**Date:** 2026-12-25  
**Lane:** GROK  
**Face:** 0.8.163  
**Route:** `asx://fms/{container-id}` (alias `asx://container/{id}/fms`)

## Where New File already lived

- Sidebar strip: `crates/copper-app/src/window/column.rs` (`new_tab_row`, **New File**).
- 0.8.157 wired it to `fms_ui::prompt_new_file` (GTK `FileDialog`).
- Store: `features/fms.rs` → `~/.local/share/asx-satellite/fms/{sha256}/` + `index.json` / `activity.jsonl`, `space_id` on seal.

## What 0.8.163 does

- **New File** and sidebar **Files** navigate to the FMS **page** for that container. Not a GTK FMS modal.
- Page **New File** still uses the existing OS picker + `fms_ingest_for_space`, but the `spaceId` is the URL container (not whatever is focused).
- Help / Dashboard / Quick Links mention the route.

## HOLD / UNVERIFIED

- **HOLD:** VersionedSegmentVault is not in this face (monorepo Phase 2).
- **UNVERIFIED:** reconstructable payload copy is not claimed; ingest remains path + hash (PDF extract already present).
- ASXP-### display ids are a monorepo lock; this page binds Satellite `Space.id`.
- FMS PR #3 / Foundation PR #79 **not merged**.

## Tests

- `asx_fms`: no modal; URL includes container id; New File `data-space-id` scoped.
- `fms::list_denotations_is_scoped_to_space`
- `fms_integration` ingest duplicate still ok
