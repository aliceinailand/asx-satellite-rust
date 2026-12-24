# SATELLITE 0.8.128 — Stats Copy/Export + ZIP ship

**Face:** 0.8.128  
**Install:** `~/.local/bin/asx-satellite` (shipped 2026-12-21)  
**Sibling:** Brave AI_DATA gap audit — see `agents/grok/outbox/BRAVE_AI_DATA_GAP_AUDIT_20261221.md` and latest line in `crates/copper-app/drafting/handoff.jsonl` (not blocking this ship).

## Stats Copy/Export (`asx://stats`)

- **Copy:** JSON or Markdown to clipboard (Construct actions).
- **Export…:** chooser then GTK save dialog — **JSON · JSONL · MD · TXT · PDF · ZIP**.
- **ZIP:** in-tree `zip = "2"` with `default-features = false`, `features = ["deflate"]` only (no bzip2/zstd). Archive contains `{base}.json`, `{base}.md`, `{base}.jsonl`, `README.txt`.
- **JSONL:** natural stream — container row + per-tab + per-domain lines.

**Code:** `crates/copper-app/src/features/asx_session_stats.rs` (`present_export_chooser`, `export_bytes`, `stats_as_zip`).

## ELF size (pre-ZIP ship baseline vs installed)

| | Bytes | MiB |
|---|------:|----:|
| Pre-ship `~/.local/bin/asx-satellite` | 33,750,680 | 32.19 |
| Post 0.8.128 install | 33,896,280 | 32.33 |
| **Delta** | **+145,600** | **+0.14** |

ZIP export links existing `zip` crate (already depended for other paths); marginal ELF growth ~0.14 MiB vs prior installed binary.

## Build note

Agent shells may set `CARGO_TARGET_DIR` to a sandbox cache; release artifact path may be under that dir, not `external-tools/asx-satellite-rust/target/release/`. Install: copy the built `asx-satellite` executable to `~/.local/bin/` or `env -u CARGO_TARGET_DIR cargo build --release -p copper-app --bin asx-satellite` from repo root.

## Verify (operator)

1. `~/.local/bin/asx-satellite --version` → `0.8.128`
2. Open `asx://stats` → Export → ZIP → unpack → four files above.
3. Settings hub rows: Features / Fixes / Accessibility (not on Stats strip).

## Pending (unchanged)

- **rr1** Russian Roulette
- **sz1** full ELF size write-up (partial delta recorded here)