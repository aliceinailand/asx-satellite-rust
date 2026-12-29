# FMS PLAN audit — face 0.8.172 (2026-12-28)

**Plans:** `/home/alice/alisonscorpion/docs/FMS_FILE_MEMORY_SYSTEM.md` + `docs/FMS_FILE_MEMORY_SYSTEM_PLAN.md`  
**Face:** copper-app **0.8.172** · branch `asx-satellite`  
**Class:** IMPLEMENTATION_STATUS (not court FACT)

## File map vs PLAN

| Path | Role | This face |
|------|------|-----------|
| `crates/copper-app/src/features/fms.rs` | MISS copy `payload.bin`, HIT no recopy, `open_payload_at`, `execute_fms_open_seal`, activity JSON | PROVED (unit + `tests/fms_integration.rs`) |
| `crates/copper-app/src/features/asx_fms.rs` | `asx://fms/{Space.id}` page, `data-fms-open` / `data-fms-missing-payload` | PROVED (HTML tests) |
| `crates/copper-app/src/features/fms_ui.rs` | File Cabinet / Files / New File / Open toast UNVERIFIED | PROVED (source) |
| `crates/copper-app/src/features/asx_chrome.rs` | Route + `fmsOpenSeal` / `fmsNewFile`; not Dashboard/Settings dest | PROVED (`fms_is_not_settings`) |
| `crates/copper-app/src/window/column.rs` | Foot File Cabinet **then** Quick Links | PROVED (append order) |
| Monorepo `segment_vault.py` | VersionedSegmentVault | **HOLD** — not ported |
| FMS PR #3 / Foundation #79 | | **not merged** |
| Diskhoji | | **not this face** |

## PLAN tasks

| Task | Verdict | Evidence |
|------|---------|----------|
| 1 FMS off Settings | **PROVED** | Help: container File Cabinet; dashboard has no `asx://fms` |
| 2 payload.bin on MISS | **PROVED** (code+tests) | `ingest_copies_payload_bytes_under_hash_dir`; re-hash; HIT `hit_does_not_rewrite_payload` |
| 3 Open from page | **PROVED** (automated) / **UNVERIFIED** (live GTK click) | `fms_open_seal_chrome_body_reconstructs_after_source_gone`; missing payload toast path |
| 4 HIT edges | **HOLD** (step 1 PROVED) | `two_spaces_same_bytes_reject_duplicate_first_space_unchanged` — Alice A; no `edges.jsonl` |
| 5 Activity fields | **PROVED** JSON | `disposition`, `at`, `sha256`, `first_seen`, `extract_status`; no TAR |
| 6 AREAD | **HOLD** | |
| 7 user_notes / Assist Log UI | **HOLD** | |
| 8 ASXP-### | **HOLD** | binds `Space.id` only |
| 9 Vault / Merkle / ED / TAR / GDPR | **HOLD** | no invented vault |

## Live operator store (`~/.local/share/asx-satellite/fms/`)

Inspected 2026-12-28: **0** `payload.bin`; 8 hash dirs are 0.8.163 **path-only** seals; original OS paths **gone**; `index.json` empty. Reconstruct must stay **UNVERIFIED** — bytes are not invented. Next **New File** MISS will write `payload.bin`.

## Tests run (NVMe `CARGO_TARGET_DIR=$PWD/target`)

- `ingest_copies_payload` PASS  
- `asx_fms::` 8 PASS  
- `two_spaces_same_bytes` PASS  
- `fms_open_seal` 2 PASS  
- `fms_is_not_settings` PASS  
- `--test fms_integration` PASS  

## Install

`~/.local/bin/asx-satellite` from `target/release/asx-satellite` face 0.8.172.
