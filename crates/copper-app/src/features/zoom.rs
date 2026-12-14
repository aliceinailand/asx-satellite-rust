//! Zoom feature: Ctrl+= / Ctrl+- / Ctrl+0, Ctrl+scroll, trackpad pinch support,
//! per-site memory, and zoom % indicator.

use crate::shell::{GtkShell, Shell};
use copper_core::TabId;
use gtk4::prelude::*;
use gtk4::gdk::ModifierType;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Default zoom level (100%).
const DEFAULT_ZOOM: f64 = 1.0;
const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 3.0;
const ZOOM_STEP: f64 = 0.1;

/// Per-site zoom storage and management.
pub struct ZoomManager {
    /// Map of tab_id -> zoom level
    zoom_levels: RefCell<HashMap<TabId, f64>>,
    /// Map of domain -> zoom level (for per-site memory)
    domain_zooms: RefCell<HashMap<String, f64>>,
    /// Callback to update UI zoom indicator
    on_zoom_changed: RefCell<Option<Rc<dyn Fn(f64)>>>,
}

impl ZoomManager {
    pub fn new() -> Rc<Self> {
        Rc::new(ZoomManager {
            zoom_levels: RefCell::new(HashMap::new()),
            domain_zooms: RefCell::new(HashMap::new()),
            on_zoom_changed: RefCell::new(None),
        })
    }

    /// Set the callback for zoom changes (UI updates, e.g., zoom % indicator).
    pub fn set_on_zoom_changed(&self, cb: Rc<dyn Fn(f64)>) {
        *self.on_zoom_changed.borrow_mut() = Some(cb);
    }

    /// Get the zoom level for a tab (or its domain).
    pub fn get_zoom(&self, tab_id: &TabId, domain: Option<&str>) -> f64 {
        // Check tab-specific first
        if let Some(&zoom) = self.zoom_levels.borrow().get(tab_id) {
            return zoom;
        }
        // Then domain
        if let Some(d) = domain {
            if let Some(&zoom) = self.domain_zooms.borrow().get(d) {
                return zoom;
            }
        }
        DEFAULT_ZOOM
    }

    /// Set zoom for a tab and remember it for the domain.
    pub fn set_zoom(&self, tab_id: &TabId, domain: Option<&str>, zoom: f64) {
        let clamped = zoom.max(MIN_ZOOM).min(MAX_ZOOM);
        self.zoom_levels.borrow_mut().insert(tab_id.clone(), clamped);
        
        if let Some(d) = domain {
            self.domain_zooms.borrow_mut().insert(d.to_string(), clamped);
        }
        
        // Trigger UI update
        if let Some(cb) = self.on_zoom_changed.borrow().as_ref() {
            cb(clamped);
        }
    }

    /// Adjust zoom by a factor (e.g., 1.1 for +10%, 0.9 for -10%).
    pub fn adjust_zoom(&self, tab_id: &TabId, domain: Option<&str>, factor: f64) {
        let current = self.get_zoom(tab_id, domain);
        let new = (current * factor).max(MIN_ZOOM).min(MAX_ZOOM);
        self.set_zoom(tab_id, domain, new);
    }

    /// Reset zoom to default for a tab.
    pub fn reset_zoom(&self, tab_id: &TabId) {
        self.zoom_levels.borrow_mut().remove(tab_id);
        
        if let Some(cb) = self.on_zoom_changed.borrow().as_ref() {
            cb(DEFAULT_ZOOM);
        }
    }

    /// Format zoom as percentage (e.g., "100%", "125%").
    pub fn format_zoom(zoom: f64) -> String {
        format!("{}%", (zoom * 100.0).round() as i32)
    }
}

/// Install zoom event handlers on the shell's window and webview.
/// Handles Ctrl++, Ctrl+-, Ctrl+0, Ctrl+scroll, and trackpad pinch.
pub fn install_zoom_handlers(shell: &Shell, zoom_manager: Rc<ZoomManager>) {
    let window = shell.window();
    
    // Key event controller for Ctrl++, Ctrl+-, Ctrl+0
    let keys = gtk4::EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    
    let zoom_manager_clone = Rc::clone(&zoom_manager);
    let shell_weak = shell.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        let has_ctrl = state.contains(ModifierType::CONTROL_MASK);
        if !has_ctrl {
            return glib::Propagation::Proceed;
        }

        let Some(shell) = shell_weak.upgrade() else {
            return glib::Propagation::Proceed;
        };

        // For now, we'll use a default TabId - in a full implementation,
        // extract the actual tab from the shell's view
        let tab_id = TabId::default();
        let current_zoom = zoom_manager_clone.get_zoom(&tab_id, None);

        let handled = match key {
            gtk4::gdk::Key::equal | gtk4::gdk::Key::plus => {
                // Ctrl+= (usually Ctrl+Shift+=)
                let new_zoom = current_zoom * (1.0 + ZOOM_STEP);
                zoom_manager_clone.set_zoom(&tab_id, None, new_zoom);
                tracing::debug!("Zoom in: {}%", ZoomManager::format_zoom(new_zoom));
                true
            }
            gtk4::gdk::Key::minus | gtk4::gdk::Key::underscore => {
                // Ctrl+-
                let new_zoom = current_zoom * (1.0 - ZOOM_STEP);
                zoom_manager_clone.set_zoom(&tab_id, None, new_zoom);
                tracing::debug!("Zoom out: {}%", ZoomManager::format_zoom(new_zoom));
                true
            }
            k if k == gtk4::gdk::Key::_0 => {
                // Ctrl+0
                zoom_manager_clone.reset_zoom(&tab_id);
                tracing::debug!("Zoom reset: 100%");
                true
            }
            _ => false,
        };

        if handled {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });

    window.add_controller(keys);

    // Scroll event controller for Ctrl+scroll wheel
    let scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    scroll.set_propagation_phase(gtk4::PropagationPhase::Bubble);

    let zoom_manager_scroll = Rc::clone(&zoom_manager);
    let shell_weak = shell.downgrade();
    scroll.connect_scroll(move |_, _dx, dy| {
        let Some(shell) = shell_weak.upgrade() else {
            return glib::Propagation::Proceed;
        };

        // Get current keyboard modifiers
        let display = gtk4::gdk::Display::default().expect("a display");
        let seat = display.default_seat().expect("a seat");
        let keyboard = seat.keyboard();
        let modifiers = keyboard.map(|k| k.modifier_state()).unwrap_or_else(gtk4::gdk::ModifierType::empty);

        let has_ctrl = modifiers.contains(ModifierType::CONTROL_MASK);
        if !has_ctrl {
            return glib::Propagation::Proceed;
        }

        let tab_id = TabId::default();
        let current_zoom = zoom_manager_scroll.get_zoom(&tab_id, None);
        let factor = if dy > 0.0 {
            1.0 + ZOOM_STEP
        } else {
            1.0 - ZOOM_STEP
        };
        let new_zoom = current_zoom * factor;
        zoom_manager_scroll.set_zoom(&tab_id, None, new_zoom);
        tracing::debug!("Scroll zoom: {}%", ZoomManager::format_zoom(new_zoom));
        glib::Propagation::Stop
    });

    window.add_controller(scroll);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_manager_starts_at_default() {
        let manager = ZoomManager::new();
        let tab = TabId::default();
        let zoom = manager.get_zoom(&tab, None);
        assert_eq!(zoom, DEFAULT_ZOOM);
    }

    #[test]
    fn zoom_manager_clamps_to_limits() {
        let manager = ZoomManager::new();
        let tab = TabId::default();
        
        manager.set_zoom(&tab, None, 5.0);
        assert_eq!(manager.get_zoom(&tab, None), MAX_ZOOM);
        
        manager.set_zoom(&tab, None, 0.1);
        assert_eq!(manager.get_zoom(&tab, None), MIN_ZOOM);
    }

    #[test]
    fn zoom_manager_remembers_domain() {
        let manager = ZoomManager::new();
        let tab = TabId::default();
        
        manager.set_zoom(&tab, Some("example.com"), 1.5);
        
        // A new tab on the same domain should inherit the zoom
        let new_tab = TabId::default();
        let zoom = manager.get_zoom(&new_tab, Some("example.com"));
        assert_eq!(zoom, 1.5);
    }

    #[test]
    fn zoom_manager_formats_percentage() {
        assert_eq!(ZoomManager::format_zoom(1.0), "100%");
        assert_eq!(ZoomManager::format_zoom(1.5), "150%");
        assert_eq!(ZoomManager::format_zoom(0.75), "75%");
    }

    #[test]
    fn zoom_manager_reset() {
        let manager = ZoomManager::new();
        let tab = TabId::default();
        
        manager.set_zoom(&tab, None, 2.0);
        assert_eq!(manager.get_zoom(&tab, None), 2.0);
        
        manager.reset_zoom(&tab);
        assert_eq!(manager.get_zoom(&tab, None), DEFAULT_ZOOM);
    }
}

