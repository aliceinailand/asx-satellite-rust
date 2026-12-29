# Satellite 0.8.168 — FMS Open chrome handler (UNCOMPLETE goal)

**Date:** 2026-12-27  
**Face:** 0.8.168  
**Git:** `1baf372` on `asx-satellite` (pushed)  
**Plan:** `docs/FMS_FILE_MEMORY_SYSTEM_PLAN.md` Tasks 2–5 face slices

## What this face contains

- `execute_fms_open_seal` — same JSON the page sends (`op: fmsOpenSeal`, `sha256`). Reconstructs a named temp copy from `{sha256}/payload.bin`. Does not open the original OS path.
- `fms_ui::open_sealed_payload_from_chrome` — restores compile after `d095281` (Summarizer) already called that helper.
- Accept `activity.jsonl` includes doctrine `extract_status` (`none` / `extracted` / `extract_failed`).
- HIT across containers still `rejected_duplicate`; SPACE-B listing stays empty (PLAN Task 4 Alice A; no `edges.jsonl`).

## Tests (not live GTK)

`CARGO_TARGET_DIR=/tmp/asx-sat-release`: `features::fms::tests` 22, `asx_fms` 6, `fms_is_not_settings_or_dashboard_chrome`, `fms_integration` — PASS.

**Live GTK Open click: UNVERIFIED.** Existing `~/.local/share/asx-satellite/fms/` hash dirs (inspected 2026-12-25) had **zero** `payload.bin` (pre-0.8.167 path-only seals). New MISS ingest is required before Open can succeed on the live store.

## HOLD (not this face)

VersionedSegmentVault, Diskhoji, FMS PR #3, Foundation #79, Task 4 Alice B (`edges.jsonl`), AREAD, Assist Log UI, ASXP-###, Merkle, ED, TAR, GDPR cascade.
