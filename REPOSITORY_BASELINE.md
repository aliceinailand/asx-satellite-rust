# ASX Satellite Repository Baseline

**Locked as of commit dbb3c25 (2026-12-11).**

This document establishes the canonical baseline for ASX Satellite development. All new features and changes must maintain or improve these metrics.

---

## Core Metrics

| Metric | Value | Status | Canary | Notes |
|--------|-------|--------|--------|-------|
| **Binary size** | 26 MB | ✅ | 35 MB (halt if exceeded) | Thin LTO. Hard ceiling: 30 MB. |
| **Build time (dev)** | 2–3 min | ✅ | > 5 min (investigate) | `just check`: thin LTO, full rebuild. |
| **Build time (ship)** | 10–15 min | ✅ | > 20 min (investigate) | `just release`: fat LTO, full rebuild. |
| **Test suite** | 23/23 ✅ | ✅ | Any red (halt before commit) | All roundtrip, copper-core, memory monitor. |
| **Code coverage (core)** | Unknown | ⚠️ | N/A | Will add in Phase 4. |
| **Dependencies (direct)** | 85 | ✅ | > 100 (review) | No new deps without RFC. |
| **Unsafe blocks** | 0 (excluding WebKit FFI) | ✅ | Any introduced (block PR) | No unsafe in Rust code. |

---

## Memory Monitor

**Status: Live (commit dbb3c25)**

| Component | Value | Status |
|-----------|-------|--------|
| Soft limit | 676 MiB per tab | ✅ Triggers reload |
| Hard limit | 2 GiB per tab | ✅ SIGKILL (WebKit restart) |
| Poll interval | 5 seconds | ✅ Configurable via code |
| Memory overhead | ~400 KB | ✅ Negligible |
| Thread safety | Arc<Mutex> | ✅ No panics on cross-thread access |

---

## Build Pipeline

**Status: Automated (commit dbb3c25)**

```bash
# Dev (2–3 min)
just check            # cargo build --release (thin LTO)

# Shipping (10–15 min)
just release          # cargo build --profile dist (fat LTO)
                      # Extracts .debug to ~/.local/share/copper/symbols/
                      # Strips binary

# Testing
just test             # cargo test --lib + roundtrip
just lint             # cargo clippy (all targets, all features)
just fmt              # cargo fmt
```

**Profile configuration (Cargo.toml):**
- `[profile.release]`: thin LTO, `opt-level = "s"`, `codegen-units = 1`
- `[profile.dist]`: fat LTO (inherits release), 10–20% smaller

---

## Feature Completeness (Phase 3)

**Implemented (Phase 1–2):**
- ✅ Core browser (tabs, spaces, navigation)
- ✅ Session persistence
- ✅ Cloud sync
- ✅ MCP integration
- ✅ Ad blocker
- ✅ Memory monitor (commit dbb3c25)
- ✅ Debug symbols extraction (commit dbb3c25)
- ✅ Build automation (commit dbb3c25)

**Next (Phase 3, 10–20 min each):**
- #9 Recently closed tabs (Ctrl+Shift+T) — ~15 KB
- #11 Password reveal — ~5 KB
- #14 Calculator — ~5 KB
- #30 asx://changelog — ~5 KB
- #27 Memory limit per tab — **live** (commit dbb3c25)

**Deferred (Phase 4+):**
- Crash report integration with copper/symbols
- Code coverage metrics
- Telemetry baseline (opt-in)
- Localization framework

---

## Security & Quality Gates

| Gate | Requirement | Status |
|------|-------------|--------|
| **Build** | Must compile with `cargo build --release` | ✅ Green |
| **Tests** | 23/23 roundtrip + lib tests must pass | ✅ Green |
| **Lint** | `cargo clippy` with no warnings (preset exclusions OK) | ✅ Green |
| **Format** | `cargo fmt --check` must pass | ✅ Green |
| **Dependencies** | No new deps without review | ✅ Locked |
| **Binary size** | ≤ 30 MB; canary at 35 MB | ✅ 26 MB |

---

## Marketing Line

**"ASX Satellite is just 30 MB."**

This is the canonical claim. Update in:
- README.md ✅
- OPTIMIZATION.md ✅
- CHANGELOG (future releases) ✅
- `.desktop` file (comment field) — to be updated
- asx://changelog page — Phase 3 task

---

## Commands for Maintainers

```bash
# Build and verify
just check && ls -lh target/release/asx-satellite

# Full CI check
just check-all

# View changelog
asx://changelog (Phase 3)

# Inspect binary
just info

# Release build
just release

# Check metrics
grep -A 5 "Binary size:" REPOSITORY_BASELINE.md
```

---

## Historical Notes

| Date | Commit | Event |
|------|--------|-------|
| 2026-12-11 | dbb3c25 | Baseline established. Memory monitor live. Build automation added. |

