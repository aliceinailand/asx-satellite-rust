# Satellite 0.8.88 — Eject Play-only · ASX Privacy/Terms rebrand

**UTC:** 2026-12-16T10:49:50Z  
**Face:** Alison Scorpion Satellite **0.8.88**  
**Binary:** `~/.local/bin/asx-satellite` (~27.3 MiB ELF / 28617872 bytes)  
**Branch (satellite repo):** `shell-polish`  
**Commit:** not committed (operator must ask)

## A. Eject / Stop visibility

| State | Foot Stop/eject |
|-------|-----------------|
| Idle | **hidden** (`set_visible(false)`) |
| Playing | **visible** |
| Paused | **hidden** |

- Default on create: hidden.
- Prefer hide over grayed disable.
- Audio modal: Stop **omitted** when not Playing (no disabled Stop when idle).

## B. Rebrand path decisions (honest)

| Surface | Decision |
|---------|----------|
| Product name | **ASX / Alison Scorpion** only |
| ASX workspace | `~/.local/share/asx-satellite/` (+ `~/.config/asx-satellite/` when used) |
| Engine session (cookies/history) | Still `~/.local/share/copper/` — **legacy path name**, disclosed plainly in Privacy/Version/Accounts |
| Engine settings | Still `~/.config/copper/` — legacy path |
| JS bridge | `__COPPER_STATE__` kept (symbol); product copy says ASX |
| Scheme | `copper://canvas/…` kept as engine URL; labeled as such |
| Env | Prefer **`ASX_DEBUG_WEB`**; legacy alias `COPPER_DEBUG_WEB` still honored |
| Cloud | User copy = optional multi-device sync; no “Copper Cloud” marketing in Privacy/Terms/Settings Cloud lead |
| README lineage | Upstream Copper-for-Linux fork attribution remains under Lineage (not product chrome) |

## C. Privacy / Terms

- Local-first: no account/cloud required.
- Leaves machine: pages, favicons, optional update/features operator enables.
- Never leaves (defaults): stats, ops ledger, loopback MCP, no telemetry.
- Portability/erasure: ASX dataset + engine tree disclosed accurately.
- Terms: single-operator; local accounts ≠ cloud identity.
- About: Orca before Satellite; Stay Awake cgroup releases on `kill -9`.

## D. asx-skills.md

- ASX **is** a browser (general browsing OK).
- When NOT = DRM / proprietary CDMs (Netflix etc.).
- Live MCP tool names only — no invented `fms_seal`.

## E. Parked

- Full aria-label / hover TTS announce → `agents/grok/notes/2026-12-16-asx-hover-focus-tts-announce-park.md`
- Mandelbrot / Alice Fractals blog — not written this slice
- Legal case content — not on product surfaces

## Verify

```bash
export CARGO_TARGET_DIR=/home/alice/alisonscorpion/external-tools/asx-satellite-rust/target
cargo test -p copper-app --lib -- asx_tts_invariants privacy_terms_asx_language asx_nav_policy
# → 18 passed
cargo build --release -p copper-app --bin asx-satellite
install -m 755 target/release/asx-satellite ~/.local/bin/asx-satellite
asx-satellite --version   # → Alison Scorpion Satellite 0.8.88
```

Manual: Idle → no eject; Play → eject appears; Pause → eject hides; `asx://about/privacy` has Portability + ASX paths.

## Files (satellite repo)

- `crates/copper-app/src/features/asx_tts.rs` — Play-only stop; modal omit
- `crates/copper-app/src/features/asx_tts_invariants.rs` — Paused → stop hidden
- `crates/copper-app/src/features/asx_nav_policy.rs` — `ASX_DEBUG_WEB` + legacy alias
- `crates/copper-app/src/features/asx_chrome.rs` — About/Privacy/Terms/Help/Version/Welcome
- `crates/copper-app/src/features/asx_settings_chrome.rs` — Accounts + Cloud lead
- `crates/copper-app/src/features/mod.rs` — comment
- `crates/copper-app/Cargo.toml` — 0.8.88
- `crates/copper-app/changelogs/0.8.88.md`
- `CHANGELOG.md`, `readme.md` / `README.md`, `games/README.md`, `asx-skills.md`

## Monorepo receipts

- `agents/grok/outbox/SATELLITE_0.8.88_EJECT_ASX_REBRAND_20261216.md` (this file)
- `agents/grok/notes/2026-12-16-asx-hover-focus-tts-announce-park.md`

## Blockers

- None for ship. Disk paths not migrated (honest legacy `copper/` remains).
- Optional Cloud editor still opens engine-focused UI; Settings lead reworded.
