//! ViewportSplitter: Manage split-view state, persistence, and divider handling.
//!
//! This module implements the split-view architecture for copper-app,
//! allowing horizontal and vertical paned layouts with persistent state.
//!
//! **Features:**
//! - Track split position, orientation, and visibility
//! - Serialize/deserialize split state to settings
//! - Handle divider drag events
//! - Support multiple split configurations (outer/inner panes)

use gtk4 as gtk;
use gtk4::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Settings keys for split positions and state.
pub mod settings_keys {
    pub const SPLIT_OUTER_POSITION: &str = "split.outer.position";
    pub const SPLIT_INNER_POSITION: &str = "split.inner.position";
    pub const SPLIT_OUTER_ORIENTATION: &str = "split.outer.orientation";
    pub const SPLIT_INNER_ORIENTATION: &str = "split.inner.orientation";
    pub const SPLIT_OUTER_VISIBLE: &str = "split.outer.visible";
    pub const SPLIT_INNER_VISIBLE: &str = "split.inner.visible";
}

/// Serializable split state for persistence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitState {
    /// Divider position in pixels (or percentage for relative positions).
    pub position: i32,
    /// True for horizontal, false for vertical orientation.
    pub is_horizontal: bool,
    /// Whether the split is visible/expanded.
    pub visible: bool,
    /// User-specified minimum width for start child.
    pub min_start_width: i32,
    /// User-specified minimum width for end child.
    pub min_end_width: i32,
}

impl Default for SplitState {
    fn default() -> Self {
        Self {
            position: 300,
            is_horizontal: true,
            visible: true,
            min_start_width: 80,
            min_end_width: 80,
        }
    }
}

/// Configuration for a split pane instance.
#[derive(Debug, Clone)]
pub struct SplitConfig {
    /// Unique identifier for this split (e.g., "outer", "inner").
    pub id: String,
    /// Whether the split should track divider position changes.
    pub track_position: bool,
    /// Whether to persist state across sessions.
    pub persist: bool,
    /// Initial state if no persisted state exists.
    pub default_state: SplitState,
}

impl Default for SplitConfig {
    fn default() -> Self {
        Self {
            id: "split".to_string(),
            track_position: true,
            persist: true,
            default_state: SplitState::default(),
        }
    }
}

/// Manages split state and divider interactions for a single Paned widget.
pub struct ViewportSplitter {
    config: SplitConfig,
    state: RefCell<SplitState>,
    paned: RefCell<Option<gtk::Paned>>,
    /// Callback triggered when position changes.
    on_position_changed: RefCell<Option<Rc<dyn Fn(i32)>>>,
}

impl ViewportSplitter {
    /// Create a new ViewportSplitter with the given configuration.
    pub fn new(config: SplitConfig) -> Rc<Self> {
        Rc::new(Self {
            config,
            state: RefCell::new(SplitState::default()),
            paned: RefCell::new(None),
            on_position_changed: RefCell::new(None),
        })
    }

    /// Load saved state from settings (via JSON string).
    pub fn load_state(&self, json: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(json_str) = json {
            let loaded: SplitState = serde_json::from_str(json_str)?;
            *self.state.borrow_mut() = loaded;
        } else {
            *self.state.borrow_mut() = self.config.default_state.clone();
        }
        Ok(())
    }

    /// Save current state to JSON string.
    pub fn save_state(&self) -> Result<String, Box<dyn std::error::Error>> {
        let state = self.state.borrow();
        Ok(serde_json::to_string(&*state)?)
    }

    /// Wire up a Paned widget to this splitter.
    /// Loads state, connects signals, and applies initial position.
    pub fn wire_paned(
        self: &Rc<Self>,
        paned: &gtk::Paned,
        saved_state: Option<&str>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Load persisted state or use defaults.
        self.load_state(saved_state)?;

        // Store the paned widget reference.
        *self.paned.borrow_mut() = Some(paned.clone());

        // Set initial state on the widget.
        self.apply_state_to_paned(paned);

        // Track position changes if configured.
        if self.config.track_position {
            self.connect_position_tracking(paned);
        }

        Ok(())
    }

    /// Apply current state to a Paned widget.
    fn apply_state_to_paned(&self, paned: &gtk::Paned) {
        let state = self.state.borrow();
        
        // Set the divider position.
        paned.set_position(state.position);

        // Optionally configure child resizing based on state.
        // These are hints to the layout manager.
        paned.set_resize_start_child(true);
        paned.set_resize_end_child(true);
        paned.set_shrink_start_child(false);
        paned.set_shrink_end_child(false);
    }

    /// Connect position tracking to a Paned widget.
    fn connect_position_tracking(&self, paned: &gtk::Paned) {
        // Create a weak reference to self for the closure. We need to use Rc::downgrade
        // on a reference to the containing Rc. Since we only have &self here, we can't
        // directly create a weak reference. Instead, we'll use a simple clone-based approach
        // that relies on GTK keeping the signal handler alive as long as paned exists.
        let paned = paned.clone();
        let state = self.state.clone();
        let on_changed = self.on_position_changed.clone();
        
        paned.connect_notify_local(Some("position"), move |p, _| {
            let pos = p.position();
            // Update state with new position.
            state.borrow_mut().position = pos;
            // Trigger callback if set.
            if let Some(callback) = on_changed.borrow().as_ref() {
                callback(pos);
            }
        });
    }

    /// Get the current split position.
    pub fn position(&self) -> i32 {
        self.state.borrow().position
    }

    /// Set the split position and update the paned widget if wired.
    pub fn set_position(&self, pos: i32) {
        {
            let mut state = self.state.borrow_mut();
            state.position = pos;
        }
        if let Some(paned) = self.paned.borrow().as_ref() {
            paned.set_position(pos);
        }
    }

    /// Get the current orientation.
    pub fn is_horizontal(&self) -> bool {
        self.state.borrow().is_horizontal
    }

    /// Set the orientation.
    pub fn set_horizontal(&self, is_horizontal: bool) {
        self.state.borrow_mut().is_horizontal = is_horizontal;
    }

    /// Get visibility state.
    pub fn is_visible(&self) -> bool {
        self.state.borrow().visible
    }

    /// Set visibility.
    pub fn set_visible(&self, visible: bool) {
        self.state.borrow_mut().visible = visible;
    }

    /// Register a callback for position changes.
    pub fn on_position_changed(&self, callback: Rc<dyn Fn(i32)>) {
        *self.on_position_changed.borrow_mut() = Some(callback);
    }

    /// Get a reference to the managed paned widget.
    pub fn paned(&self) -> Option<gtk::Paned> {
        self.paned.borrow().clone()
    }

    /// Get the configuration ID.
    pub fn id(&self) -> &str {
        &self.config.id
    }
}


/// Manager for multiple ViewportSplitters (outer/inner panes, etc.)
pub struct ViewportSplitterManager {
    splitters: RefCell<HashMap<String, Rc<ViewportSplitter>>>,
}

impl ViewportSplitterManager {
    /// Create a new manager.
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            splitters: RefCell::new(HashMap::new()),
        })
    }

    /// Register a splitter.
    pub fn register(&self, splitter: Rc<ViewportSplitter>) {
        self.splitters
            .borrow_mut()
            .insert(splitter.id().to_string(), splitter);
    }

    /// Get a registered splitter by ID.
    pub fn get(&self, id: &str) -> Option<Rc<ViewportSplitter>> {
        self.splitters.borrow().get(id).cloned()
    }

    /// Save all registered splitters' state (returns map of id -> JSON).
    pub fn save_all_state(
        &self,
    ) -> Result<HashMap<String, String>, Box<dyn std::error::Error>> {
        let mut result = HashMap::new();
        for (id, splitter) in self.splitters.borrow().iter() {
            result.insert(id.clone(), splitter.save_state()?);
        }
        Ok(result)
    }
}

impl Default for ViewportSplitterManager {
    fn default() -> Self {
        Self {
            splitters: RefCell::new(HashMap::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_state_default() {
        let state = SplitState::default();
        assert_eq!(state.position, 300);
        assert!(state.is_horizontal);
        assert!(state.visible);
    }

    #[test]
    fn test_split_config_default() {
        let config = SplitConfig::default();
        assert_eq!(config.id, "split");
        assert!(config.track_position);
        assert!(config.persist);
    }

    #[test]
    fn test_viewport_splitter_creation() {
        let config = SplitConfig::default();
        let splitter = ViewportSplitter::new(config);
        assert_eq!(splitter.position(), 300);
        assert!(splitter.is_horizontal());
        assert!(splitter.is_visible());
    }

    #[test]
    fn test_viewport_splitter_set_position() {
        let config = SplitConfig::default();
        let splitter = ViewportSplitter::new(config);
        splitter.set_position(400);
        assert_eq!(splitter.position(), 400);
    }

    #[test]
    fn test_split_state_serialization() {
        let state = SplitState {
            position: 250,
            is_horizontal: false,
            visible: false,
            min_start_width: 100,
            min_end_width: 100,
        };
        let json = serde_json::to_string(&state).unwrap();
        let restored: SplitState = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.position, 250);
        assert!(!restored.is_horizontal);
        assert!(!restored.visible);
    }

    #[test]
    fn test_viewport_splitter_load_save_state() {
        let config = SplitConfig::default();
        let splitter = ViewportSplitter::new(config);
        
        // Set a custom position.
        splitter.set_position(500);
        
        // Save state.
        let json = splitter.save_state().unwrap();
        
        // Create a new splitter and load the saved state.
        let config2 = SplitConfig::default();
        let splitter2 = ViewportSplitter::new(config2);
        splitter2.load_state(Some(&json)).unwrap();
        
        // Verify state was restored.
        assert_eq!(splitter2.position(), 500);
    }

    #[test]
    fn test_viewport_splitter_manager() {
        let manager = ViewportSplitterManager::new();
        
        let config1 = SplitConfig {
            id: "outer".to_string(),
            ..Default::default()
        };
        let splitter1 = ViewportSplitter::new(config1);
        manager.register(splitter1.clone());
        
        let retrieved = manager.get("outer");
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().id(), "outer");
    }
}
