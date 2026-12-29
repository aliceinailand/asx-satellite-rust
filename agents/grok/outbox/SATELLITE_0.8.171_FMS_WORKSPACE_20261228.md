# Satellite 0.8.171 — FMS container workspace

**Date:** 2026-12-28  
**Face:** copper-app 0.8.171  
**Class:** IMPLEMENTATION (Satellite face)

## What changed

`asx://fms/{Space.id}` is a three-column **container workspace**, not a thin seal list:

- **Files** — seals for this `space_id` with size, MIME, ingest counts.
- **File detail** — FMS id (sha256), timestamps, payload/extract, accepted vs `rejected_duplicate`.
- **Alison Scorpion** — **placeholder**. No LLM POST this face.
- **How it works** — HOLD / UNVERIFIED cards moved off the main canvas (not a GTK dialog; page `hidden` panel).
- **Import URL** — control present, disabled (`data-fms-import-url="hold"`).
- **List / Treemap / Heatmap** — sealed-size bars/cells only. Not Diskhoji. Not a live disk scan.

## Not this face

- VersionedSegmentVault, edges.jsonl (PLAN Task 4 Alice A/B), AREAD L0–L4, URL fetch ingest, Cloudflare Worker chat, FMS PR #3 / Foundation #79.

## Tests

`cargo test -p copper-app --lib asx_fms::` plus `activity_counts_accepted_and_duplicate`.
