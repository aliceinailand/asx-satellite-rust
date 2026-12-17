//! ASX Satellite: the GTK4 / libadwaita browser shell (binary `asx-satellite`).
//!
//! `asx-satellite --mcp-stdio` (the stdio bridge), CLI verbs, cloud pairing,
//! and botpass are answered here without a display; everything else is the
//! browser (`copper_app::main`, which also prints `--version` before GTK starts).
//! Internal crate names remain `copper_*` (engine lineage); the product face is ASX.

use std::process::ExitCode;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    // Everything shared reads "this build" from here (copper_core::version).
    copper_core::version::set_app(env!("CARGO_PKG_VERSION"));
    
    // FIX 3: JSC JIT workaround for WebKitGTK 2.52.x GC crash
    // This addresses the MarkedBlock::aboutToMarkSlow crash on WebAssembly-heavy
    // pages (Proton Mail) and WebRTC pages (TextNow).
    let webkit_version = std::process::Command::new("pkg-config")
        .args(["--modversion", "webkitgtk-6.0"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    if webkit_version.starts_with("2.52") {
        unsafe { std::env::set_var("JSC_useDFGJIT", "0"); }
        eprintln!("[startup] WebKitGTK {}: DFG JIT disabled (GC crash workaround).", webkit_version);
        eprintln!("[startup] JavaScript execution ~50% slower. Remove when upstream fix ships.");
    }

    // Before GTK/WebKit spawn (incl. WebKitWebProcess children). Reduces NVIDIA
    // EGL / DMABUF segfaults on YouTube video load (kernel: libnvidia-eglcore).
    unsafe {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
        std::env::set_var("GDK_DISABLE_DMABUF", "1");
    }
    
    let args: Vec<String> = std::env::args().skip(1).collect();
    let exit = |code: i32| ExitCode::from(code.clamp(0, 255) as u8);
    if copper_botpass::cli::is_botpass(&args) {
        return exit(copper_botpass::cli::run(&args));
    }
    if copper_mcp::cloud_cli::is_cloud(&args) {
        return exit(copper_mcp::cloud_cli::run(
            &args,
            &copper_app::cloud::open_in_browser,
        ));
    }
    if let Some(code) = copper_app::agents::cli::dispatch(&args) {
        return exit(code);
    }
    copper_app::main()
}
