//! The application: one `adw::Application` (`com.alison.ASX`), one window.
//! A second `asx-satellite example.com` hands its addresses to the running
//! one. Scripted runs (`--screenshot`, `--selftest-ui`) and test worlds
//! (`COPPER_WORLD`) never join a running Satellite.
//!
//! `copper://cloud/join?code=…` (legacy scheme) never opens as a tab: it opens
//! Settings › Cloud with the code ([`crate::cloud::open_join`]), whether it
//! came on this command line, from a second process, or through
//! `GApplication.Open`.

use crate::control;
use crate::options::Options;
use crate::shell::GtkShell;
use crate::shell::{OpenTab, Shell};
use gtk4::prelude::*;
use libadwaita as adw;
use std::cell::RefCell;
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

thread_local! {
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
}

/// The process exit code a scripted run sets.
static EXIT: AtomicI32 = AtomicI32::new(0);

/// Set the exit code (the self-test's verdict).
pub fn set_exit(code: i32) {
    EXIT.store(code, Ordering::SeqCst);
}

/// Quote a path for `sh -c` (single-quoted, embedded `'` escaped).
pub(crate) fn sh_single_quote(path: &str) -> String {
    format!("'{}'", path.replace('\'', "'\\''"))
}

/// Detached mini-launcher script: wait until `old_pid` exits (D-Bus name frees),
/// then `exec` the binary. Caps wait at ~5s so a stuck parent cannot block forever.
///
/// This *is* the separate launcher — a short-lived `sh` child, not a second
/// installed product. No `.dmg` / helper binary required on Linux.
pub(crate) fn restart_shell_command(exe: &str, old_pid: u32) -> String {
    format!(
        "pid={old_pid}; i=0; while kill -0 \"$pid\" 2>/dev/null; do \
         sleep 0.1; i=$((i+1)); [ \"$i\" -gt 50 ] && break; done; \
         sleep 0.05; exec {}",
        sh_single_quote(exe)
    )
}

/// Prefer the branded wrapper when it exists so a Restart from a raw binary
/// still picks up COPPER_WORLD / addon env the next cold start would get.
fn restart_target_exe(current: &std::path::Path) -> std::path::PathBuf {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    if let Some(home) = home {
        let wrapper = home.join("bin/asx-browser");
        if wrapper.is_file() {
            return wrapper;
        }
    }
    current.to_path_buf()
}

/// Save session, schedule a clean relaunch, then quit.
/// A **setsid**-detached `sh` waits for this PID to die, then execs the target.
/// Without a new session, the child dies with the parent (SIGHUP) and Restart
/// looks like a plain Quit — that was the relaunch bug.
pub fn restart(shell: &Shell) {
    // Drop Stay Awake inhibitor before quitting so sleep is not left blocked.
    crate::features::asx_flags::release_stay_awake();
    shell.shutdown();
    match std::env::current_exe() {
        Ok(current) => {
            let target = restart_target_exe(&current);
            let cmd = restart_shell_command(&target.to_string_lossy(), std::process::id());
            // Log path for diagnosis when relaunch fails.
            let log = std::env::temp_dir().join("asx-restart.log");
            let log_q = sh_single_quote(&log.to_string_lossy());
            let wrapped = format!("({cmd}) >{log_q} 2>&1");
            // setsid: new session so quitting Satellite does not SIGHUP the waiter.
            let mut spawn = Command::new("setsid");
            spawn
                .arg("sh")
                .arg("-c")
                .arg(&wrapped)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            match spawn.spawn() {
                Ok(_) => tracing::info!(%cmd, "restart scheduled (setsid)"),
                Err(e) => {
                    // Fallback without setsid (still better than nothing).
                    tracing::warn!(error = %e, "setsid failed; trying plain sh");
                    match Command::new("sh")
                        .arg("-c")
                        .arg(format!("nohup sh -c {wrapped} >/dev/null 2>&1 &", wrapped = sh_single_quote(&wrapped)))
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                    {
                        Ok(_) => tracing::info!("restart scheduled (nohup fallback)"),
                        Err(e2) => {
                            tracing::error!(error = %e2, "restart spawn failed");
                            shell.toast(&format!("Restart failed: {e2}"));
                            return;
                        }
                    }
                }
            }
        }
        Err(e) => {
            tracing::error!(error = %e, "restart: current_exe failed");
            shell.toast(&format!("Restart failed: {e}"));
            return;
        }
    }
    shell.app().quit();
}

/// Peek `app.single_instance` from settings.json before GApplication starts.
/// Default false → multiple instances allowed (current behavior).
fn settings_want_single_instance() -> bool {
    let path = copper_core::store::Paths::from_env()
        .config
        .join("settings.json");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    match v.get(copper_core::settings::keys::SINGLE_INSTANCE) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s == "true",
        _ => false,
    }
}

pub fn run(opts: Options) -> ExitCode {
    // Set WebKitGTK environment variables to prevent memory runaway on Pi
    unsafe {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
        // Enable remote Web Inspector (zero cost, enables debugging)
        std::env::set_var("WEBKIT_INSPECTOR_HTTP_SERVER", "127.0.0.1:9222");
    }

    // Headless mode: set GDK backend before GTK initialization
    if opts.headless {
        unsafe {
            std::env::set_var("GDK_BACKEND", "headless");
        }
    }

    let world = std::env::var("COPPER_WORLD").is_ok_and(|w| !w.trim().is_empty());
    let mut flags =
        gio::ApplicationFlags::HANDLES_COMMAND_LINE | gio::ApplicationFlags::HANDLES_OPEN;
    // Scripted / COPPER_WORLD / headless always allow parallel. Otherwise honor
    // Settings › "Allow only single instance" (default off → NON_UNIQUE).
    let single = !opts.scripted() && !world && !opts.headless && settings_want_single_instance();
    if !single {

        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }
    let app = adw::Application::new(Some(crate::APP_ID), flags);
    // Logging out of a desktop that speaks the session protocol asks the app
    // to quit, which runs `shutdown` (and the session is written).
    app.set_register_session(true);
    app.connect_startup(|_| {
        // After GTK init: window switcher / dialogs use Alison Scorpion mark.
        gtk4::Window::set_default_icon_name(crate::APP_ID);
        // Style Guide v2 (Cosmic / Light / White tokens; zero brand-orange).
        crate::style::load_asx_palette();
        // GTK4 CSD titlebar CSS (pure GTK4 syntax, fixes parse errors in asx-palette.css).
        crate::style::load_gtk_csd_titlebar_css();
        // Disable right-click → window menu on GtkWindowHandle (window-handle areas).
        // ASX uses a custom headerbar, so this doesn't affect titlebar right-click.
        // This prevents the default GTK window menu from appearing on right-click.
        if let Some(settings) = gtk4::Settings::default() {
            settings.set_property("gtk-titlebar-right-click", "none");
        }
        quit_on_signals();
    });
    app.connect_command_line(|app, cmd| {
        let args: Vec<String> = cmd
            .arguments()
            .iter()
            .skip(1)
            .map(|a| a.to_string_lossy().to_string())
            .collect();
        let opts = Options::parse(args).unwrap_or_default();
        activate(app, opts);
        glib::ExitCode::SUCCESS
    });
    // Second launch of a unique instance (desktop icon): focus the open window.
    // Cold start without a command-line hand-off also lands here.
    app.connect_activate(|app| {
        let existing = SHELL.with(|s| s.borrow().clone());
        if let Some(shell) = existing {
            shell.window().present();
            return;
        }
        activate(app, Options::default());
    });
    // `GApplication.Open` (a launcher that activates over D-Bus): the same
    // as addresses on the command line.
    app.connect_open(|app, files, _hint| {
        let open: Vec<String> = files.iter().map(|f| f.uri().to_string()).collect();
        activate(
            app,
            Options {
                open,
                ..Default::default()
            },
        );
    });
    app.connect_shutdown(|_| {
        crate::window::tab_rendezvous::release();
        SHELL.with(|s| {
            if let Some(shell) = s.borrow_mut().take() {
                shell.shutdown();
            }
        });
    });
    let args: Vec<String> = std::env::args().collect();
    let code = app.run_with_args(&args);
    let scripted = EXIT.load(Ordering::SeqCst);
    if scripted != 0 {
        return ExitCode::from(scripted.clamp(1, 255) as u8);
    }
    if code == glib::ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn activate(app: &adw::Application, opts: Options) {
    // Headless mode: skip window creation and UI
    if opts.headless {
        // Start MCP server without GTK window
        let shell = crate::shell::build_headless(app, opts.clone());
        SHELL.with(|s| *s.borrow_mut() = Some(shell.clone()));
        // Keep the application running (block on main loop)
        return;
    }

    let existing = SHELL.with(|s| s.borrow().clone());
    let shell = match existing {
        Some(s) => {
            s.window().present();
            s
        }
        None => {
            // Cold start: brand splash while real shell init runs. Progress bar
            // tracks build phases (not fake stage labels / "Ready").
            // Skipped when ASX_NO_SPLASH=1 or the HTML asset is missing.
            let splash = crate::features::asx_splash::show_splash(app.upcast_ref());
            if let Some(ref s) = splash {
                crate::features::asx_splash::update_progress(s, 4.0);
            }
            let splash_for_progress = splash.clone();
            let shell = crate::shell::build_with_progress(app, opts.clone(), move |pct| {
                if let Some(ref s) = splash_for_progress {
                    crate::features::asx_splash::update_progress(s, pct);
                }
            });
            // Warm DNS for restored/open hosts while the splash still holds.
            if splash.is_some() {
                let urls: Vec<String> = shell
                    .browser()
                    .all_tabs()
                    .map(|t| t.url.clone())
                    .collect();
                crate::features::asx_speculative::warm_dns_for_urls(&shell, &urls);
                if let Some(ref s) = splash {
                    crate::features::asx_splash::update_progress(s, 92.0);
                }
            }
            if let Some(splash) = splash {
                crate::features::asx_splash::hold_then_reveal(splash, shell.window());
            }
            control::install(&shell);
            SHELL.with(|s| *s.borrow_mut() = Some(shell.clone()));
            hooks(&shell, &opts);
            shell
        }
    };
    let mut first = true;
    let mut joined = false;
    for address in &opts.open {
        // ASX Cloud's own links before anything reads it as an address.
        if copper_shell_core::cloud::join::is_cloud_link(address) {
            join_when_shown(&shell, address.clone());
            joined = true;
            continue;
        }
        if let Some(url) = command_line_url(address).or_else(|| shell.destination(address)) {
            shell.open(
                &url,
                OpenTab {
                    foreground: first,
                    ..Default::default()
                },
            );
            first = false;
        }
    }
    // ASX: restore a session JSON into a new container (hibernated background).
    if let Some(path) = opts.asx_session.clone() {
        open_asx_session_arg(&shell, &path);
    }
    if !joined
        && shell.active_id().is_some()
        && let Some(p) = shell.active_page()
    {
        crate::palette::p_focus(&p);
    }
}

fn open_asx_session_arg(shell: &Shell, path: &std::path::Path) {
    use crate::features::asx_sessions::{self, LoadTarget};
    // Resolve slug → sessions/{slug}.json when the path is not a file yet.
    let resolved = if path.is_file() {
        path.to_path_buf()
    } else {
        let slug = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim_end_matches(".json");
        let candidate = asx_sessions::session_file_path(slug);
        if candidate.is_file() {
            candidate
        } else {
            path.to_path_buf()
        }
    };
    // Defer until idle so Copper's own session restore finishes first.
    let weak = shell.downgrade();
    glib::idle_add_local_once(move || {
        let Some(s) = weak.upgrade() else { return };
        asx_sessions::load_session_path(&s, &resolved, LoadTarget::NewContainer);
    });
}

/// [`crate::cloud::open_join`] once the window is on screen (a first launch
/// with the link builds the window just now; Settings opens over it).
fn join_when_shown(shell: &Shell, link: String) {
    let window = shell.window().clone();
    if window.is_mapped() {
        crate::cloud::open_join(shell, &link);
        return;
    }
    let weak = shell.downgrade();
    let pending = std::rc::Rc::new(std::cell::Cell::new(Some(link)));
    window.connect_map(move |_| {
        let Some(link) = pending.take() else { return };
        let weak = weak.clone();
        glib::idle_add_local_once(move || {
            if let Some(shell) = weak.upgrade() {
                crate::cloud::open_join(&shell, &link);
            }
        });
    });
}

// GLib's Unix signal source (glib-rs 0.22 moved its wrapper to the
// `glib-unix` crate; the function is in libglib, already linked).
#[link(name = "glib-2.0")]
unsafe extern "C" {
    fn g_unix_signal_add_full(
        priority: i32,
        signum: i32,
        handler: glib::ffi::GSourceFunc,
        user_data: glib::ffi::gpointer,
        notify: glib::ffi::GDestroyNotify,
    ) -> u32;
}

const SIGHUP: i32 = 1;
const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;

/// How many quit signals have arrived.
static SIGNALS: AtomicI32 = AtomicI32::new(0);

/// SIGTERM (logout, shutdown, `systemctl --user stop`, `kill`), SIGINT
/// (Ctrl+C in a terminal) and SIGHUP (the terminal went away) quit the way
/// Quit does: the main loop stops, `shutdown` writes the session, history
/// and settings, then the process exits. Without this a tab closed in the
/// last half second (the saver's debounce) came back after a logout. A
/// second signal while that is under way exits at once.
fn quit_on_signals() {
    for signum in [SIGHUP, SIGINT, SIGTERM] {
        // SAFETY: GLib owns the source on the default main context; the
        // callback is a plain function and its data is the signal number
        // carried in the pointer (never dereferenced).
        unsafe {
            g_unix_signal_add_full(
                glib::ffi::G_PRIORITY_HIGH,
                signum,
                Some(on_signal),
                signum as usize as glib::ffi::gpointer,
                None,
            );
        }
    }
}

unsafe extern "C" fn on_signal(data: glib::ffi::gpointer) -> glib::ffi::gboolean {
    let signum = data as usize as i32;
    if SIGNALS.fetch_add(1, Ordering::SeqCst) > 0 {
        eprintln!("copper: signal {signum} again, exiting now");
        std::process::exit(128 + signum);
    }
    tracing::info!(signal = signum, "quitting on signal");
    match gio::Application::default() {
        Some(app) => app.quit(),
        None => std::process::exit(128 + signum),
    }
    glib::ffi::GTRUE
}

/// An argument that is already a whole address (`data:` with spaces
/// included) or a file that exists.
pub fn command_line_url(arg: &str) -> Option<String> {
    if let Ok(u) = url::Url::parse(arg)
        && matches!(
            u.scheme(),
            "http" | "https" | "file" | "data" | "about" | "asx" | "copper"
        )
    {
        return Some(u.to_string());
    }
    let path = std::path::Path::new(arg);
    if (arg.starts_with('/') || arg.starts_with('.')) && path.exists() {
        let abs = std::fs::canonicalize(path).ok()?;
        return url::Url::from_file_path(abs).ok().map(|u| u.to_string());
    }
    None
}

/// The debug hooks: `--screenshot`, `--selftest-ui`.
fn hooks(shell: &Shell, opts: &Options) {
    if let Some(path) = opts.screenshot.clone() {
        let weak = shell.downgrade();
        glib::spawn_future_local(async move {
            settle(&weak, Duration::from_secs(10)).await;
            let Some(s) = weak.upgrade() else { return };
            match crate::screenshot::save(s.window().upcast_ref(), &path) {
                Ok(()) => println!("copper: saved {}", path.display()),
                Err(e) => {
                    eprintln!("copper: screenshot failed: {e}");
                    set_exit(1);
                }
            }
            s.shutdown();
            s.app().quit();
        });
    }
    #[cfg(debug_assertions)]
    if let Some(phase) = opts.selftest.clone() {
        let out = opts
            .selftest_out
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("copper-selftest"));
        crate::selftest::start(shell, phase, out);
    }
}

/// Wait until the window is drawn and the selected page has loaded (or
/// `limit` passes), then a beat more for the last paint.
pub async fn settle(weak: &crate::shell::WeakShell, limit: Duration) {
    use copper_engine::PageView;
    let start = Instant::now();
    loop {
        glib::timeout_future(Duration::from_millis(100)).await;
        let Some(s) = weak.upgrade() else { return };
        let drawn = s.window().width() > 0;
        let loaded = match s.active_page() {
            Some(p) => !p.is_loading() && p.url().is_some(),
            None => true,
        };
        if (drawn && loaded) || start.elapsed() > limit {
            break;
        }
    }
    glib::timeout_future(Duration::from_millis(600)).await;
}

#[cfg(test)]
mod tests {
    use super::{command_line_url, restart_shell_command, sh_single_quote};

    #[test]
    fn command_line_addresses() {
        assert_eq!(
            command_line_url("data:text/html,<b>a b</b>").as_deref(),
            Some("data:text/html,<b>a b</b>")
        );
        assert_eq!(
            command_line_url("https://example.com").as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(
            command_line_url("example.com"),
            None,
            "left to the field's rules"
        );
        assert_eq!(command_line_url("rust lifetimes"), None);
        assert!(command_line_url("/").unwrap().starts_with("file:///"));
    }

    #[test]
    fn restart_command_waits_for_old_pid_then_execs() {
        assert_eq!(sh_single_quote("/opt/asx/bin"), "'/opt/asx/bin'");
        assert_eq!(
            sh_single_quote("/tmp/Alice's App/asx"),
            "'/tmp/Alice'\\''s App/asx'"
        );
        let cmd = restart_shell_command("/home/alice/bin/asx-browser", 4242);
        assert!(cmd.contains("pid=4242"));
        assert!(cmd.contains("kill -0"));
        assert!(cmd.contains("exec '/home/alice/bin/asx-browser'"));
        assert!(cmd.contains("[ \"$i\" -gt 50 ]"));
    }
}
