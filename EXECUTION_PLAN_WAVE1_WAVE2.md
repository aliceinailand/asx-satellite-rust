# Multi-Wave Execution Plan: Phase 4 (Hibernation, FMS, Tab Rename)

**Status:** Wave 1 in progress (parallel agents launched)  
**Timeline:** Started 2026-12-13 21:32 UTC  
**Execution Model:** Autonomous parallel agents with checkpoint discipline

---

## Wave 1: Parallel Feature Development (IN PROGRESS)

### Conflict Prevention ✅

**Problem:** Two agents simultaneously modifying `features/mod.rs` → merge conflict  
**Solution:** Pre-seeded module declarations  
**Commit:** 5c95e70 "chore: pre-seed module declarations for Wave 1 parallel agents"

```rust
// In features/mod.rs (pre-seeded BEFORE agents started)
pub mod fms;           // Agent A will create
pub mod tab_rename;    // Agent B will create
```

Result: **Neither agent touches `mod.rs`. Zero merge conflicts.**

---

### Agent A: FMS Ingest Layer (be9e954f-7861-42ae-a7a8-5e72c0ac308a)

**Status:** Running (68s)  
**Output:** `src/features/fms.rs`  
**Scope:** File Memory System data layer (no GTK, no UI, pure data)

**What it's building:**
- `fms_ingest(path)` → SHA-256 compute, seal.json, activity.jsonl append
- `fms_load_index()` → fast O(1) lookup from index.json
- `fms_index_rebuild()` → rebuild from append-only source of truth
- Mock SHA-256 (TODO comments for sha2 dep)

**Files created:** 1  
**Files modified:** 0  
**Tests:** 4+ new tests (ingest, index rebuild, nonexistent file error)  
**Expected lines:** 150-200  
**Validation:** `cargo check` passes, TODO comments present

---

### Agent B: Tab Rename Feature (7cecc8e6-e370-4ea8-93e9-0edb4a9fb024)

**Status:** Running (58s)  
**Output:** `src/features/tab_rename.rs`  
**Scope:** Tab custom title persistence + undo/restore (no UI, no GTK yet)

**What it's building:**
- `Tab::rename(new_title)` → store in history, set custom_title
- `Tab::undo_rename()` → pop from history
- `Tab::restore_original()` → clear all, revert to original title
- `Tab::display_title()` → custom_title if set, else page title, else "Untitled"
- Schema v4→v5 migration (custom_title: Option, title_history: Vec)

**Files created:** 1  
**Files modified:** 0 (schema migration is in existing Tab struct, snapshot code handles it)  
**Tests:** 6+ new tests (rename, undo, restore, display_title edge cases, v4→v5 migration)  
**Expected lines:** 200-250  
**Validation:** `cargo test` passes (72 existing + new tests all pass)

---

### Wave 1: Merge Strategy

When both agents finish:

```bash
# Merge order (order doesn't matter — no conflicts):
git merge <agent-a-branch>   # Only changes: src/features/fms.rs
git merge <agent-b-branch>   # Only changes: src/features/tab_rename.rs

# Verify:
cargo check                  # Should pass (TODO comments OK)
cargo test                   # 72 existing + N new tests pass
```

**Risk level:** Very low (additive changes, no overlapping files)

---

### Wave 1 Success Criteria

- ✅ Both agents finish without errors
- ✅ `cargo check` passes (TODO comments for sha2, hex expected)
- ✅ All existing tests still pass (regression)
- ✅ New tests pass (fms: 4+, tab_rename: 6+)
- ✅ Binary still compiles (no breaking changes)

---

## Wave 2: Integration (PENDING)

**Start condition:** Wave 1 merges successfully + `cargo check` passes  
**Strategy:** Choose one of two execution paths

### Path A: Original Wave 2 (Single Sequential Agent)

**Timing:** 1 agent, 2-3 hours  
**Agents:** 1 (Agent C, general-purpose)

**Scope:**
- Write `src/features/power_state.rs` (standalone)
- Write `src/features/dnd.rs` (standalone)
- Add `sha2`, `hex` to `Cargo.toml`
- Wire everything into `column.rs` (single writer, checkpoint after each step)

**Checkpoint commits:** 7 total
1. `feat: add power_state module (standalone)`
2. `feat: add dnd module (standalone)`
3. `chore: add sha2, hex to Cargo.toml`
4. `feat: wire power state into column.rs`
5. `feat: wire DropTarget controllers into column.rs`
6. `feat: wire tab rename dialog into column.rs`
7. `feat: full integration complete`

**Risk:** Medium (single agent, complex integration)  
**Recovery:** Reset to last checkpoint if failure detected

---

### Path B: Optimized Wave 2a + 2b (Parallelized Writing, Then Sequential Wiring)

**Timing:** 2 parallel agents + 1 sequential = ~2.5-3 hours total  
**Agents:** 3 (Agents D, E, F in parallel, then Agent G sequential)

**Wave 2a (parallel):**
- Agent D: Write `src/features/power_state.rs` (standalone, no column.rs)
- Agent E: Write `src/features/dnd.rs` (standalone, no column.rs)
- Agent F: Add `sha2`, `hex` to `Cargo.toml`, verify FMS deps compile

**Wave 2b (sequential):**
- Agent G: Wire everything into `column.rs` (after 2a merges)

**Risk:** Low-medium (parallelization reduces risk; writing phase is defensive)  
**Recovery:** Each agent checkpoints independently; if G fails, reset to last checkpoint

---

## Wave 2 Failure Recovery Playbook

**Scenario:** Agent C/G fails at checkpoint 4 (column.rs wiring fails)

**Recovery:**
```bash
git log --oneline | head -10
# Shows:
# abc1234 feat: add dnd module (standalone)      ← checkpoint 2
# abc1235 chore: add sha2, hex to Cargo.toml    ← checkpoint 3
# abc1236 feat: wire power state into column.rs ← checkpoint 4 (failed here)

git reset --hard abc1235          # Reset to last good state
# Now retry checkpoint 4 with the error message from the first attempt
```

**Escalation:** If the error is a type mismatch or API misunderstanding, provide the agent with:
1. The exact error message
2. A code snippet showing the type signature
3. What the code is trying to do

If the error persists, manually fix it (20 lines max) and resume agent at the next checkpoint.

---

## Validation Checkpoints

### Post-Wave 1

```bash
cargo check              # Must pass (TODO comments OK for sha2, hex)
cargo test               # Must pass (72 existing + 10+ new = 82+)
```

### Post-Wave 2

```bash
cargo check              # Must pass (no TODOs)
cargo test               # Must pass (all tests including integration tests)
cargo build --release   # Must pass
du target/release/asx-satellite   # Must be < 30 MB
readelf -SW target/release/asx-satellite | grep ALLOC  # Measure true size
```

### Manual Testing

- [ ] 60s idle → tab transitions to Throttled (ops ledger records it)
- [ ] 300s idle → tab transitions to Hibernated (WebView destroyed, placeholder shown)
- [ ] Click hibernated tab → WebView recreated, page restored to same scroll/state
- [ ] Drag file to File Panel → FMS ingest, index updates
- [ ] Right-click tab → rename dialog appears
- [ ] Rename tab → custom_title persists, ops ledger records it
- [ ] Undo rename → reverts to previous title
- [ ] Restore original → title_history cleared, custom_title = None

---

## Decision Point (AFTER Wave 1 Merges)

**Question:** Should we do Path A (simple, sequential) or Path B (optimized, parallel writing)?

| Criterion | Path A | Path B |
|-----------|--------|--------|
| Wall time | ~3 hours | ~2.5-3 hours (savings in parallel window) |
| Complexity | Low | Medium |
| Failure recovery | Simple (1 agent) | Medium (3 agents, 2 sequential) |
| Risk | Medium | Low-medium |
| Recommended for | Safety-first, known structure | Speed-first, risk-tolerant |

**Recommendation:** Path A for now (single agent reduces surprise failures). Once Wave 2 is proven stable, Path B can be used for Wave 3+.

---

## Files Involved

### Wave 1 (New)
- `src/features/fms.rs`
- `src/features/tab_rename.rs`

### Wave 1 (Modified, Preventive)
- `src/features/mod.rs` (pre-seeded with 2 lines)

### Wave 2 (New)
- `src/features/power_state.rs`
- `src/features/dnd.rs`
- `docs/WAVE2_HIBERNATION_SPEC.md`

### Wave 2 (Modified)
- `src/features/mod.rs` (register() calls, if needed)
- `src/window/column.rs` (integration: timers, DropTargets, rename dialog)
- `Cargo.toml` (sha2, hex)

### No Touch
- `src/features/asx_tts.rs` (Phase 3, locked)
- `src/features/asx_tts_invariants.rs` (Phase 3, locked)
- `docs/container-model.md` (Phase 3, locked)

---

## Timeline (Actual Wall Time)

```
Now (2026-12-13 21:32)  ─→ Wave 1 (parallel)
                           Agents A & B running
                           ├── Agent A: 15-30 min (FMS)
                           └── Agent B: 15-30 min (Tab Rename)
                           
Wave 1 Complete        ─→ Merge + validate
(~45 min from now)        cargo check, cargo test
                           
Wave 2a (optional)     ─→ Parallel writing
(~50 min from Wave 1)      Agents D, E, F run simultaneously
                           (~30 min window)
                           
Wave 2a Complete       ─→ Merge D, E, F
(~80 min from start)       
                           
Wave 2b (sequential)   ─→ Integration
(~110 min from start)      Agent G wires everything into column.rs
                           Checkpoint commits after each step
                           
Wave 2 Complete        ─→ Full validation
(~210 min = 3.5 hrs)       cargo test, binary size, manual testing
```

---

## Success = All Four Outputs

When this plan completes, you will have:

1. **FMS Ingest Layer** — files can be inducted into the Container via SHA-256 + metadata sealing
2. **Tab Rename Feature** — users can annotate tabs with custom titles, undo, restore
3. **Hibernation System** — tabs automatically transition to low-power states, wake on demand
4. **Drop Targets** — DnD routing to FMS panel, WebView injection, security checks in place

**Binary status:** 26 MB → ~27-28 MB (new features add <2 MB)  
**Test coverage:** 72 → 82+ (10+ new tests from Wave 1)  
**Ops ledger:** Complete for all actions (state changes, renames, file ingest)

---

**Next action:** Wait for Wave 1 agents to complete. I will monitor their progress and report when both finish.
