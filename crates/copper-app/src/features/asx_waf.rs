//! WAF / bot-manager hooks.
//!
//! WebKitGTK often fails Akamai / Cloudflare bot challenges. Automatic
//! "Open in system browser?" toasts were removed earlier (Satellite-as-default
//! loop). The manual **Open in System Browser** Tools/palette escape is also
//! removed: on this host the desktop default is Satellite, so it behaved like
//! **Restart**. Keep **Restart** (`win.restart`) for that job.

use crate::shell::Shell;
use copper_core::TabId;
use copper_engine_webkitgtk::WebKitPage;

/// Navigation started/committed. Auto-offer toast removed.
pub fn on_navigated(_shell: &Shell, _id: &TabId) {}

/// Load finished. No system-browser escape UI.
pub fn on_load_finished(_shell: &Shell, _id: &TabId, _page: &WebKitPage) {}

/// No user-facing actions (Open in System Browser removed).
pub fn register(_shell: &Shell) {}
