# ASX Satellite — Complete Optimization Reference

## Binary Size Baseline & Canary

**Current state (commit dbb3c25):**
- Binary size: **26 MB** (thin LTO, all features)
- **Hard ceiling: 30 MB** ("ASX Satellite is just 30 MB")
- Canary threshold: **35 MB** (5 MB slack before investigation)
- Absolute max (something's wrong): **50 MB**

**Tracking:**
```bash
# After every build, verify:
ls -lh target/release/asx-satellite
# Should be ≤ 30 MB. If > 35 MB, stop and investigate before committing.
```

**What's included in 26 MB:**
- GTK4 + libadwaita (dynamic)
- WebKitGTK (dynamic)
- GStreamer (dynamic)
- Rust runtime + copper-* crates
- 32+ features: YouTube, Games, Education, Terminal, Video recording, MCP, Cloud sync, etc.
- Memory monitor (400 KB)
- Split debug symbols (extracted post-build)

**Comparison:**
- Firefox: 500 MB
- Chrome: 1 GB
- **ASX Satellite: 30 MB** (browser + agent + MCP server + GStreamer + 32 features)

---

## 1. BINARY SIZE OPTIMIZATION

### 1.1 Cargo Profile (primary lever: 54 MB → 23 MB)

```toml
[profile.release]
opt-level = "s"        # Size-optimized (allows vectorization, unlike "z")
lto = "thin"           # Cross-crate DCE, ~95% of fat LTO quality
codegen-units = 1      # Maximum optimization context
panic = "abort"        # Removes unwinding tables (~5-10% smaller)
strip = "debuginfo"    # Keep symbol table for backtraces, remove DWARF
debug = false          # No debug metadata
```

**Why "s" not "z":** `"z"` disables loop vectorization, which can make rendering loops 10-20% slower. For a browser, `"s"` is the correct choice.

**Why "thin" not "fat":** Fat LTO uses 7-15× more memory (12-22 GB peak vs 3-5 GB). Thin LTO achieves 95% of the size reduction with 5× faster link time. Use fat only for final shipping builds via a separate `[profile.dist]`.

**Why "debuginfo" not "symbols":** `strip = "debuginfo"` keeps the symbol table so panic backtraces show `shell_core::tab::close_tab` instead of `0x55a3f2c1`. Costs 0 MB (DWARF is already excluded by `debug = false`).

### 1.2 Feature Flags (secondary lever: 23 MB → 18-19 MB)

```toml
[features]
default = ["games", "education", "youtube-satellite", "video-recording"]

games = []                          # No extra dep, gates #[cfg] code
education = []
youtube-satellite = ["dep:reqwest"]
video-recording = ["dep:gstreamer"] # Heaviest: ~2.5 MB
terminal = ["dep:reqwest"]
```

```bash
# Full (default): ~23 MB
cargo build --release

# Lean (no video, games, education): ~19 MB
cargo build --release --no-default-features --features youtube-satellite,terminal

# Minimal (browser shell only): ~14-16 MB
cargo build --release --no-default-features
```

**Rule:** Feature flags are multiplicative with LTO. Disabled code is never compiled, so LTO never sees it.

### 1.3 Allocator

```toml
[dependencies]
mimalloc = "0.1"
```

```rust
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
```

Reduces heap fragmentation for many small allocations (GTK widgets, WebKit IPC buffers). Typical savings: 5-15% runtime memory.

### 1.4 UPX (optional, post-build)

```bash
upx --best --lzma target/release/asx-satellite
```

Claims 50-70% reduction, but **untested with GTK4/WebKitGTK** (may break dynamic linker assumptions). If used, test thoroughly. Not recommended for a browser.

### 1.5 Split Debug Info (post-build, not in Cargo.toml)

```bash
# Linux (manual)
objcopy --only-keep-debug target/release/asx-satellite asx-satellite.debug
objcopy --strip-all target/release/asx-satellite
objcopy --add-gnu-debuglink=asx-satellite.debug target/release/asx-satellite

# macOS (automatic via Cargo.toml)
# split-debuginfo = "packed"  → produces .dSYM folder

# Windows MSVC (automatic)
# .pdb file produced alongside .exe
```

### 1.6 Size Verification

```bash
# Current binary
ls -lh target/release/asx-satellite

# Top size contributors
cargo bloat --release | head -20

# Per-function sizes
nm --size-sort target/release/asx-satellite | tail -20

# Reproducibility check
sha256sum target/release/asx-satellite
```

**Canary:** If binary exceeds 30 MB, something is wrong (wrong tree, missing profile, or debug build).

---

## 2. WEBKITGTK RUNTIME MEMORY OPTIMIZATION

### 2.1 Cache Model

```rust
// Use DOCUMENT_VIEWER instead of WEB_BROWSER (default)
// WEB_BROWSER keeps large object/page caches for cross-navigation reuse
// DOCUMENT_VIEWER is for apps that load one document at a time
webkit_web_context_set_cache_model(context, CacheModel::DocumentViewer);
```

**Savings:** 50-100 MB per WebKitWebProcess (reduced decoded resource cache).

### 2.2 Memory Pressure Settings

```rust
// Configure BEFORE the first WebKitWebProcess starts
let settings = MemoryPressureSettings {
    memory_limit: 512 * 1024 * 1024,  // 512 MB per web process
    conservative_threshold: 384 * 1024 * 1024,  // Start freeing at 384 MB
    kill_threshold: 0,  // 0 = never kill (let our own monitor handle it)
    poll_interval: 5,  // seconds
};
webkit_web_context_set_memory_pressure_settings(context, &settings);
```

**Note:** WebKitGTK defaults to `memory_limit = min(RAM, 3 GB)` with `kill_threshold = 0` (never kills). This is why a single tab can grow to 7 GB (see WebKit bug 328065).

### 2.3 Disable DMA-BUF Renderer (low-end GPU)

```rust
// In your main() before creating any WebKitWebView:
std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
```

**Savings:** 100-200 MB per web process (no GPU buffer allocation).
**Trade-off:** Software rendering (Cairo) instead of GPU compositing. Only use on machines without dedicated GPU.

### 2.4 Disable Compositing Mode (extreme)

```rust
std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
```

**Savings:** Additional 50-100 MB.
**Trade-off:** No hardware-accelerated CSS transforms/opacity. Only for low-RAM machines.

### 2.5 Tab Close: Kill the Web Process

```rust
// In the tab close handler, BEFORE removing the WebView:
web_view.evaluate_javascript(
    "document.querySelectorAll('video,audio').forEach(el => { el.pause(); el.removeAttribute('src'); }); \
     if (window.__audioContexts) window.__audioContexts.forEach(ctx => ctx.close());",
    None, None, None
);
web_view.set_is_muted(true);
web_view.terminate_web_process();  // CRITICAL: kills WebKitWebProcess
```

**Why:** `close()` leaves the WebKitWebProcess alive. Audio continues. ~50 MB leaked per tab. `terminate_web_process()` is the only function that actually kills the process.

### 2.6 Per-Tab Memory Monitor

```rust
// Background thread, every 5 seconds:
for (tab_id, pid) in &web_process_pids {
    let rss = read_proc_status(pid, "VmRSS");  // in KB
    if rss > 2048 * 1024 {  // > 2 GiB
        kill(*pid, SIGKILL);  // WebKit auto-restarts
    } else if rss > 676 * 1024 {  // > 676 MiB
        web_views[tab_id].reload();  // Force GC
    }
}
```

### 2.7 Weak References in Signal Handlers

```rust
// WRONG — creates reference cycle:
let web_view_clone = Rc::clone(&web_view);
connect_destroy(move || { /* holds Rc forever */ });

// CORRECT — weak ref, no cycle:
let weak = Rc::downgrade(&web_view);
connect_destroy(move || {
    if let Some(strong) = weak.upgrade() {
        // Safe to use
    }
});
```

**Why:** Strong refs in signal handler closures prevent the WebView from being dropped, which prevents the WebKitWebProcess from being terminated.

---

## 3. GTK4-SPECIFIC OPTIMIZATIONS

### 3.1 Renderer Selection

```bash
# For low-RAM machines (no GPU):
GSK_RENDERER=cairo ./asx-satellite
```

**Savings:** 2-3× reduction in GTK's own memory (100+ MB → 33 MB in one reported case).
**Trade-off:** No hardware acceleration for widget rendering.

### 3.2 CSS Optimization

- Keep CSS files small (GTK4 parses all CSS at startup)
- Avoid `box-shadow` on many widgets (expensive to composite)
- Use `Adw` widgets where possible (they cache rendered states)
- Third-party themes often cause memory leaks in GTK4 — stick with Adwaita

### 3.3 Widget Count

- Each GTK4 widget allocates a CSS state object
- Minimize widget count in always-visible panels
- Use `GtkStack` (not `GtkBox` with visibility toggles) for switching views — hidden stack children are not rendered

---

## 4. RUNTIME PERFORMANCE (PAGE LOADING)

### 4.1 Speculative Loading (Satellite Rules)

| Setting | Hover delay | Max concurrent | RAM cost |
|---------|-------------|---------------|----------|
| Off | — | 0 | 0 |
| Normal | 500 ms | 2 | ~200 MB |
| Fast | 100 ms | 3 | ~300 MB |
| Instant | 0 ms | 4 | ~400 MB |
| On Click | mousedown | 4 | ~400 MB |

Implementation: On hover (debounced), open background WebView, load URL. On click, make visible (instant). On mouse-leave (2s), close.

### 4.2 Persistent Page Cache

```
~/.local/share/copper/cache/{sha256_url}/
  index.html, styles.css, script.js, images/, meta.json
```

| Setting | Domains | TTL | Size |
|---------|---------|-----|------|
| Off | — | — | 0 |
| Normal | .gov/.edu/.org | 7 days | 500 MB |
| Instant | All | .com=1h | 2 GB |

**Auto-TTL (the moat):** Track ETag changes per URL. After 4+ observations, `learned_ttl = median(change_interval) / 2`.

### 4.3 Tab Hibernation

After N seconds of inactivity, `terminate_web_process()` the tab. On reactivation, reload from cache (if available) or network.

| Setting | Timeout | RAM saved per hibernated tab |
|---------|---------|------------------------------|
| Off | — | 0 |
| Normal | 60 s | ~50 MB |
| Aggressive | 30 s | ~50 MB |

---

## 5. COMPILE TIME OPTIMIZATION

### 5.1 LTO Impact on Build Time

| Mode | Cold build | Warm (1 file changed) | Peak memory |
|------|-----------|----------------------|-------------|
| No LTO | 2 m 04 s | 1 m 11 s | 2-4 GB |
| Thin LTO | 2 m 10 s (+3%) | 1 m 20 s (+12%) | 3-5 GB |
| Fat LTO | 3 m 39 s (+77%) | 2 m 50 s (+138%) | 6-30+ GB |

### 5.2 Recommended Profile Setup

```toml
[profile.release]
opt-level = "s"
lto = "thin"
codegen-units = 1
panic = "abort"
strip = "debuginfo"
debug = false

[profile.dist]
inherits = "release"
lto = "fat"           # Only for final shipping builds
strip = "none"        # Split manually with objcopy after build
debug = "line-tables-only"
```

```bash
# Day-to-day:
cargo build --release

# Final release:
cargo build --profile dist
objcopy --only-keep-debug target/dist/asx-satellite asx-satellite.debug
objcopy --strip-all target/dist/asx-satellite
objcopy --add-gnu-debuglink=asx-satellite.debug target/dist/asx-satellite
```

### 5.3 Incremental Compilation

- LTO **disables** incremental compilation for the linked crate
- Individual crate compilations still benefit from incremental (only the final link is non-incremental)
- For a single-file change in a 200-crate workspace: ~10-20 s added to link step

---

## 6. VERIFICATION CHECKLIST

After any optimization change:

```bash
# 1. Binary size (canary: must be 18-30 MB)
ls -lh target/release/asx-satellite

# 2. Tests pass
cargo test --release

# 3. No missing symbols (backtraces work)
./target/release/asx-satellite 2>&1 | head -5
# Trigger a panic, verify backtrace shows function names

# 4. Runtime memory (idle, 1 tab)
./target/release/asx-satellite &
sleep 10
ps -o rss= -p $(pgrep asx-satellite)  # Should be < 300 MB

# 5. Tab close doesn't leak
# Open 5 tabs, close all, check:
ps aux | grep WebKitWebProcess  # Should be 0 processes

# 6. Reproducibility
sha256sum target/release/asx-satellite
# Compare to previous build — should match if same commit + deps
```
