# Satellite 0.8.167 — FMS payload copy + Open

**Date:** 2026-12-25  
**Face:** 0.8.167  
**Plan:** `/home/alice/alisonscorpion/docs/FMS_FILE_MEMORY_SYSTEM.md` §3.4; `docs/FMS_FILE_MEMORY_SYSTEM_PLAN.md` Tasks 2–3.

## Task 2

- MISS ingest copies bytes to `~/.local/share/asx-satellite/fms/{sha256}/payload.bin`.
- `seal.json` / `index.json` record `payload_ref: "payload.bin"`.
- HIT: no second copy. New File ingest path unchanged.
- APIs: `fms_ingest_at_for_space`, `PAYLOAD_BIN`, `open_payload` / `open_payload_at`.

## Task 3

- FMS page lists `data-fms-open="{sha256}"` when payload exists; `data-fms-missing-payload` when not.
- Chrome op `fmsOpenSeal` → `fms_ui::open_sealed_payload` → `reconstruct_named_copy_at` (temp named from original basename) → `asx_file_drop::open_local_file`.
- Missing payload: toast `UNVERIFIED: no sealed payload copy`. Does not open the original OS path as the product object.
- No GTK FMS modal.

## HOLD (PLAN Tasks 4–9; not this face)

| Item | Citation |
|------|----------|
| Cross-container edges on HIT | PLAN Task 4 — Alice pick A vs B |
| AREAD L0–L4 | PLAN Task 6 |
| ASX Assist Log UI | PLAN Task 7; doctrine locker notes |
| ASXP-### mapping | PLAN Task 8 |
| VersionedSegmentVault / Merkle / ED / TAR / GDPR cascade | PLAN Task 9 |
| Diskhoji | `docs/FMS_DISKHOJI_INTEGRATION.md` — not this goal |

## Tests

Release `CARGO_TARGET_DIR=/tmp/asx-sat-release`: `ingest_copies_payload_bytes_under_hash_dir`, `open_payload_uses_copy_not_source_path`, `fms_integration`, `asx_fms` page Open attrs — PASS.

## UNVERIFIED

- Live File Cabinet Open click in a running GTK session (page HTML + handler wired; click not exercised in this pass).
- Pre-0.8.167 seals without `payload.bin` remain UNVERIFIED (no invented bytes).
