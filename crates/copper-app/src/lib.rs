//! Copper for Linux: the GTK4 / libadwaita browser shell.
//!
//! The model — tabs, pages, sessions, downloads, crash records, private
//! tabs, the control API — is `copper-shell-core`, shared with Windows;
//! this crate is its GTK view and the lanes not moved there yet.
//!
//! Module map (who owns what, for the lanes that build on this shell):
//!
//! | Module | What |
//! |---|---|
//! | [`app`] | `adw::Application`, startup, single window |
//! | [`platform`] | copper-shell-core on GTK: the WebKitGTK engine, GLib main loop and this window as the shell's view |
//! | [`shell`] | [`shell::Shell`] (copper-shell-core's, for GTK): the state + every operation the UI, the actions and [`control`] use; pages per tab |
//! | [`window`] | the window: tab column / tab row, the stage (page stack, progress line, find bar, crash and error pages) |
//! | [`palette`] | the one field: ⌘L / ⌘T / ⌘K card with inline completion and suggestions |
//! | [`spaces`] | space header, chips, menu, editor, delete dialog (colours: copper-shell-core) |
//! | [`session`] | loading and saving `session.json`, history, settings (copper-shell-core) |
//! | [`private`] | private tabs: ephemeral profiles, private tint (copper-shell-core) |
//! | [`crash`] | `crashes.json` (copper-shell-core) |
//! | [`downloads`] | where downloads go and who hears about them (copper-shell-core) |
//! | [`actions`] | every action + shortcut, and the `register_*` hooks later lanes add theirs through |
//! | [`control`] | the internal command API automation (MCP) drives the app with (copper-shell-core) |
//! | [`screenshot`] | PNG of the whole window (debug QA) |

pub mod actions;
pub mod addons; // Addons: Copper's slots, filled from ASX Cloud (docs/addons.md)
pub mod agents;
pub mod app;
pub mod canvas;
pub mod changelog;
pub mod drafting;
pub mod cloud;
pub mod features;
pub mod i18n;
pub mod icons;
pub mod forms;
pub mod memory_monitor; // Per-tab WebKitWebProcess memory monitoring
mod net; // Issue #2: GLib-safe hop onto the dedicated Tokio runtime
pub mod palette;
pub mod platform;
pub mod screenshot;
#[cfg(debug_assertions)]
pub mod selftest;
pub mod shell;
pub mod spaces;
pub mod style;
pub mod window;

pub use copper_shell_core::{control, crash, downloads, options, private, session};

pub use shell::Shell;

/// The application id (D-Bus name, desktop file, icon).
pub const APP_ID: &str = "com.alison.ASX";

/// User-facing product name in titles, About, and Settings copy.
pub const PRODUCT_NAME: &str = "Alison Scorpion Satellite";

/// Entry point of the `asx-satellite` binary.
pub fn main() -> std::process::ExitCode {
    use std::process::ExitCode;
    let filter = tracing_subscriber::EnvFilter::try_from_env("COPPER_LOG").unwrap_or_else(|_| {
        tracing_subscriber::EnvFilter::new(
            "warn,copper_app=info,copper_shell_core=info,copper_cloud::sync=info",
        )
    });
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();

    let opts = match options::Options::parse(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("asx-satellite: {e}\n\n{}", options::USAGE);
            return ExitCode::from(2);
        }
    };
    if opts.help {
        print!("{}", options::USAGE);
        return ExitCode::SUCCESS;
    }
    if opts.version {
        println!("{} {}", crate::PRODUCT_NAME, copper_core::version::app());
        return ExitCode::SUCCESS;
    }
    if cfg!(not(debug_assertions)) && opts.scripted() {
        eprintln!("asx-satellite: --screenshot and --selftest-ui exist only in debug builds");
        return ExitCode::from(2);
    }
    // Panic capture before GTK: local JSON + JSONL log (Submit copies into the repo).
    features::asx_crash_report::install_panic_hook();
    window::mark_program_started();
    app::run(opts)
}
