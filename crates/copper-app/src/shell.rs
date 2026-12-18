//! The shell, on GTK: copper-shell-core's [`copper_shell_core::Shell`] for
//! the [`Gtk`] platform, under the names the rest of the app uses
//! ([`Shell`], [`WeakShell`], [`pages::PageSlot`], [`TabView`]), plus what
//! only the GTK app reaches through it ([`GtkShell`]: the window, the
//! widgets, the action registry).
//!
//! [`build`] makes the one shell of the process: the model and its window,
//! then the widgets, then every action and lane, then the session on
//! screen.

use crate::actions::Registry;
use crate::options::Options;
use crate::platform::{Gtk, GtkView};
use crate::window::Ui;
use copper_engine_webkitgtk::WebKitEngine;
use gtk4::gdk;
use libadwaita as adw;
use std::cell::RefCell;

pub use copper_shell_core::shell::{OpenTab, host_of, languages};

/// The shell (cheap to clone; main thread only).
pub type Shell = copper_shell_core::Shell<Gtk>;
/// A weak handle, for closures that widgets and pages keep.
pub type WeakShell = copper_shell_core::WeakShell<Gtk>;
/// What the tab lists draw for one tab.
pub type TabView = copper_shell_core::TabView<gdk::Texture>;
/// The current space's tabs, as the column lays them out.
pub type Visible = copper_shell_core::Visible<gdk::Texture>;

/// Pages: one live `WebKitPage` per awake tab, in its [`GtkFrame`].
///
/// [`GtkFrame`]: crate::platform::GtkFrame
pub mod pages {
    pub use copper_shell_core::shell::pages::{icon_rel, profile_id, profile_key};

    /// A tab's live page and the frame it sits in on the stage.
    pub type PageSlot = copper_shell_core::shell::pages::PageSlot<crate::platform::Gtk>;
}

/// Build the shell and its window, restore the session, show the window.
pub fn build(app: &adw::Application, options: Options) -> Shell {
    build_with_progress(app, options, |_| {})
}

/// Headless mode: build shell without GTK window (MCP server only).
pub fn build_headless(app: &adw::Application, options: Options) -> Shell {
    // For headless mode, we build the shell normally but skip window presentation.
    // The shell's view will be created but not shown.
    build_with_progress(app, options, |_| {})
}

/// Same as [`build`], reporting real init phases as 0–100 fractions for the
/// splash progress bar. Callback may be called several times on the GTK thread.
pub fn build_with_progress(
    app: &adw::Application,
    options: Options,
    mut on_progress: impl FnMut(f64),
) -> Shell {
    on_progress(8.0);
    let shell = Shell::new(options.clone(), WebKitEngine::new, |options| {
        GtkView::new(app, options)
    });
    on_progress(28.0);
    
    // In headless mode, skip UI setup
    if !options.headless {
        shell.view().set_ui(Ui::build(&shell));
    } else {
        // For headless, we still need UI but don't present the window
        shell.view().set_ui(Ui::build(&shell));
    }
    
    on_progress(48.0);
    crate::actions::register_core(&shell);
    on_progress(58.0);
    crate::actions::register_lanes(&shell);
    on_progress(72.0);
    
    // In headless mode, skip window presentation
    if !options.headless {
        shell.start();
    }
    
    on_progress(88.0);
    
    // Start memory monitor and wire event handling.
    start_memory_monitor(&shell);
    
    shell
}

/// Start the memory monitor thread and wire memory events to the UI.
///
/// THREAD SAFETY: The background thread only reads /proc and sends MonitorEvents
/// (plain integers). The main thread polls the channel and calls GTK functions.
fn start_memory_monitor(shell: &Shell) {
    use crate::memory_monitor::{MemoryMonitor, MemoryMonitorConfig, MonitorEvent};
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::sync::Mutex;

    // Create the channel and PID map (shared between threads)
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let pid_map: Arc<Mutex<HashMap<u32, i32>>> = Arc::new(Mutex::new(HashMap::new()));
    let pid_map_bg = Arc::clone(&pid_map);

    // Create the monitor (background thread) with the channel and PID map
    let monitor = MemoryMonitor::new(MemoryMonitorConfig::default(), event_tx, pid_map_bg);
    let handle = monitor.start();

    // Store the handle so tabs can call track/untrack on it.
    crate::features::asx_session_stats::set_memory_monitor_handle(handle);

    // Poll the channel on the MAIN thread using glib::timeout_add_local.
    // This is called ~100ms on the main GTK thread, so we can safely call view.reload().
    let event_rx = std::rc::Rc::new(std::cell::RefCell::new(event_rx));
    let event_rx_clone = std::rc::Rc::clone(&event_rx);
    let weak = shell.downgrade();
    let mut tick: u32 = 0;

    glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
        tick = tick.wrapping_add(1);
        let Some(shell) = weak.upgrade() else {
            return glib::ControlFlow::Continue;
        };

        // Refresh YouTube/audio exemptions ~1/s so media tabs are not reloaded/killed.
        if tick % 10 == 0 {
            crate::features::asx_session_stats::refresh_memory_exemptions(&shell);
        }

        // Drain all pending events from the channel (non-blocking try_recv)
        while let Ok(event) = event_rx_clone.borrow_mut().try_recv() {
            match event {
                MonitorEvent::SoftLimit { tab_id, pid, rss_mb } => {
                    eprintln!(
                        "[memory-monitor-ui] Tab {} (PID {}): {} MiB soft limit. Notify only (no reload).",
                        tab_id, pid, rss_mb
                    );
                    crate::features::asx_session_stats::handle_soft_limit_exceeded(
                        &shell, tab_id, rss_mb,
                    );
                }
                MonitorEvent::HardLimit { tab_id, pid, rss_mb } => {
                    eprintln!(
                        "[memory-monitor-ui] Tab {} (PID {}): {} MiB hard limit. Web process killed.",
                        tab_id, pid, rss_mb
                    );
                    crate::features::asx_session_stats::handle_hard_limit_exceeded(tab_id, rss_mb);
                }
                MonitorEvent::HighMemory { tab_id, pid, rss_mb } => {
                    let _ = pid;
                    crate::features::asx_session_stats::handle_high_memory(
                        &shell, tab_id, rss_mb,
                    );
                }
                MonitorEvent::ProcessDied { tab_id, pid } => {
                    eprintln!("[memory-monitor-ui] Tab {} (PID {}): process died.", tab_id, pid);
                    crate::features::asx_session_stats::handle_process_died(tab_id);
                }
            }
        }
        glib::ControlFlow::Continue
    });
}

/// What the GTK app reaches through the shell besides the model: its
/// view's window, widgets and registry.
pub trait GtkShell {
    /// Every widget the shell talks to.
    fn ui(&self) -> &Ui;
    /// None until the window widgets are installed.
    fn try_ui(&self) -> Option<&Ui>;
    fn window(&self) -> &adw::ApplicationWindow;
    fn app(&self) -> &adw::Application;
    /// What the lanes added: commands, settings pages, panels, menu items.
    fn registry(&self) -> &RefCell<Registry>;
    /// A new private tab, in front, with the card asking where to.
    fn new_private_tab(&self);
}

impl GtkShell for Shell {
    fn ui(&self) -> &Ui {
        self.view().ui()
    }

    fn try_ui(&self) -> Option<&Ui> {
        self.view().try_ui()
    }

    fn window(&self) -> &adw::ApplicationWindow {
        self.view().window()
    }

    fn app(&self) -> &adw::Application {
        self.view().app()
    }

    fn registry(&self) -> &RefCell<Registry> {
        self.view().registry()
    }

    fn new_private_tab(&self) {
        self.ui()
            .card
            .open(self, crate::palette::Mode::LaunchPrivate);
    }
}
