# Wave 2 Agent C: Hibernation + DnD + Integration

## Overview

You are Agent C, the single sequential writer for the integration phase. Your job:
1. Create `src/features/power_state.rs` (tab lifecycle management)
2. Create `src/features/dnd.rs` (drag-and-drop file handling)
3. Update `Cargo.toml` with `sha2` and `hex` dependencies
4. Wire all three into `src/window/column.rs` (the integration file)

**Golden rule:** Commit after EACH step. Run `cargo check` and `cargo test` before proceeding. If any test fails, STOP and report the error.

---

## Phase 1: Power State Module (Standalone)

### File: `src/features/power_state.rs`

Create a new file implementing the tab power state machine.

**Public API exports:**
```rust
pub enum TabPowerState {
    Active,        // User is viewing or interacting
    Throttled,     // Backgrounded but WebView alive (60s idle)
    Hibernated,    // WebView destroyed, session persisted (300s idle)
}

pub fn should_throttle(elapsed_ms: u64) -> bool
pub fn should_hibernate(elapsed_ms: u64) -> bool
pub fn hibernation_threshold_ms() -> u64  // 300_000 (300s)
pub fn throttle_threshold_ms() -> u64     // 60_000 (60s)
pub struct TabTimer { ... }
pub fn start_throttle_timer(tab_id: &str, throttle_ms: u64) -> TabTimer
pub fn start_hibernate_timer(tab_id: &str, hibernate_ms: u64) -> TabTimer
pub fn cancel_timer(timer: &mut TabTimer)
pub fn hibernate_tab(tab_index: usize) -> Result<SessionState, String>
pub fn wake_tab(tab_index: usize, session: &SessionState) -> Result<(), String>
```

**Implementation notes:**
- `TabPowerState` enum with serialize/deserialize
- Thresholds: 60_000ms (throttle), 300_000ms (hibernate)
- Timer management: use glib timeout callbacks (gtk4 style)
- Hibernation: save WebView session state before destroying
- Wake: restore session or fallback to load_uri
- Exclusions: do NOT throttle/hibernate tabs that are:
  - Currently active (focused)
  - Pinned
  - Playing audio (`webkit_web_view_is_playing_audio`)
  - Loading (`webkit_web_view_is_loading`)

**Validation:**
- `cargo check` must pass
- Write 8–12 unit tests (at least: state transitions, timer behavior, exclusions)
- Do NOT edit `column.rs` yet

**When done:**
```bash
cargo check
git commit "feat: power_state module (standalone)"
```

---

## Phase 2: DnD Module (Standalone)

### File: `src/features/dnd.rs`

Create a new file for drag-and-drop file handling.

**Public API exports:**
```rust
pub fn setup_webview_drop(webview: &webkit2gtk::WebView) -> Result<(), String>
pub fn setup_file_panel_drop(file_panel: &gtk4::Box) -> Result<(), String>
pub fn setup_file_injection_fallback(webview: &webkit2gtk::WebView) -> Result<(), String>
pub async fn handle_file_drop(files: &[std::path::PathBuf]) -> Result<(), String>
```

**Implementation notes:**
- Three `GtkDropTarget` controllers (WebView, file panel, fallback)
- Accept `GdkFileList` via `gtk_drop_target_set_types`
- Extension whitelist: `[".pdf", ".txt", ".json", ".csv", ".zip"]`
- Security checks:
  - Validate file paths (no path traversal `../`)
  - Check MIME types
  - Log all drops (timestamp, source, file count, size)
- Call `fms_ingest(path)` for each dropped file (from `features::fms` module)
- Fallback: if WebView drop target fails, inject files via JavaScript

**Validation:**
- `cargo check` must pass
- Write 6–10 unit tests (at least: target setup, extension filtering, security checks)
- Verify `features::fms::fms_ingest` is callable
- Do NOT edit `column.rs` yet

**When done:**
```bash
cargo check
git commit "feat: dnd module (standalone)"
```

---

## Phase 3: Dependencies

### File: `Cargo.toml`

Add two dependencies to the `[dependencies]` section.

**Add these lines:**
```toml
sha2 = "0.10"
hex = "0.4"
```

**Validation:**
- `cargo check` must pass
- Verify that `fms.rs` can now use `sha2::Sha256` and `hex::encode` (replace TODO comments)
- Run `cargo test --lib features::fms` to verify FMS tests pass with real SHA-256

**When done:**
```bash
cargo check
git commit "chore: add sha2, hex dependencies"
```

---

## Phase 4: Integration into column.rs

**CRITICAL RULES FOR THIS PHASE:**

1. **READ `column.rs` in full FIRST.** Do not make edits until you understand the entire file. Show me a 5-line summary of each logical section (tab creation, footer, file panel, settings, etc.).

2. **For EACH edit, show me BEFORE applying:**
   - Exact line number
   - 3 lines of context (before + after insertion point)
   - Your new code
   - Wait for confirmation from the supervisor before applying

3. **Do NOT refactor.** Do NOT rename variables. Do NOT "clean up" existing code. Only ADD function calls.

4. **If unsure, ASK.** Examples: "Should this call go before or after the signal connection?" Don't guess.

5. **After each insertion: `cargo test`.** If a test that was passing before now fails, REVERT that insertion and report the issue. Do not attempt to "fix" the test.

6. **Maximum 3 insertions per commit.** If you need more than 3 changes to `column.rs`, split into multiple commits.

### Wiring Checklist

#### Checkpoint 4a: Power State Timer on Tab Create
When a new tab is created (`fn new_tab(...)`), call:
```rust
let mut timer = power_state::start_throttle_timer(&tab_id, 60_000);
// Store timer in tab struct for later cancellation
```

Commit: `"integrate: wire power_state timer on tab create"`

#### Checkpoint 4b: Cancel Timer on Tab Activation
When a tab is activated (focused), call:
```rust
power_state::cancel_timer(&mut tab.timer);
let mut timer = power_state::start_throttle_timer(&tab_id, 60_000);
// Restart throttle timer
```

Commit: `"integrate: wire power_state timer on tab activation"`

#### Checkpoint 4c: DropTarget on WebView
When a WebView is created, call:
```rust
dnd::setup_webview_drop(&webview)?;
```

Commit: `"integrate: wire DropTarget on WebView creation"`

#### Checkpoint 4d: DropTarget on File Panel
When the file panel is initialized, call:
```rust
dnd::setup_file_panel_drop(&file_panel)?;
```

Commit: `"integrate: wire DropTarget on file panel"`

#### Checkpoint 4e: Tab Rename Dialog
On right-click menu → "Rename Tab", call:
```rust
let dialog = tab_rename::show_rename_dialog(&window, &mut tab);
// Connect dialog response signal to apply rename
```

Commit: `"integrate: wire tab rename dialog to right-click menu"`

#### Checkpoint 4f: File Panel Refresh
After `fms_ingest` completes, refresh the file panel:
```rust
fms::refresh_file_panel(&file_panel)?;
```

Commit: `"integrate: wire file panel refresh after FMS ingest"`

#### Checkpoint 4g: Settings UI
Add two settings rows to the settings panel:
```rust
// New rows:
// throttle_after: Spin button (default 60 seconds)
// hibernate_after: Spin button (default 300 seconds)
```

Commit: `"integrate: add hibernation settings to UI"`

---

## Validation & Commit

After all 7 checkpoints complete:

```bash
cargo check
cargo test  # All 72 existing + 11 FMS + 19 Tab Rename + new power_state/dnd tests
```

**Expected result:** ✅ All tests pass, no warnings

**Final commit:**
```bash
git commit "feat: full integration complete — hibernation + DnD + tab rename"
```

---

## If You Get Stuck

| Scenario | Action |
|----------|--------|
| Type error in `column.rs` | Show me the error. I will confirm the fix or we revert and retry. Do not guess. |
| Test fails after insertion | Revert the insertion. Report which test failed and why. |
| Unsure where to insert code | Ask me first. Show the code context and ask "should this go before or after X?" |
| Need to refactor to make it work | STOP. Tell me the refactor needed. Do not proceed without approval. |

---

## Success Criteria

- ✅ `cargo check` passes
- ✅ `cargo test` passes (all tests, no flakes)
- ✅ Binary size < 30 MB
- ✅ 7 checkpoint commits with clean diffs
- ✅ No refactoring, no variable renames, only additions

**Start by reading `column.rs` in full and reporting back the structure summary.**
