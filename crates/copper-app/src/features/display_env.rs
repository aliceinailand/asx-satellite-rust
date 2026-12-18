//! Display backend hints before GTK initializes (ChromeOS Crostini vs desktop).

/// If `GDK_BACKEND` is unset, prefer X11 on ChromeOS Linux (Crostini) where
/// Xwayland is the supported path; elsewhere leave GDK auto (typically Wayland).
pub fn prefer_display_backend_before_gtk() {
    if std::env::var_os("GDK_BACKEND").is_some() {
        return;
    }
    if std::env::var_os("CROS_CONTAINER").is_some() {
        unsafe {
            std::env::set_var("GDK_BACKEND", "x11");
        }
        tracing::info!("ChromeOS container: GDK_BACKEND=x11 (Xwayland)");
    }
}