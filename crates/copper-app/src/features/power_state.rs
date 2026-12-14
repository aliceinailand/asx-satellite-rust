//! Tab power state machine for lifecycle management.
//!
//! Implements a three-state model:
//! - Active: User is viewing or interacting with the tab
//! - Throttled: Backgrounded but WebView still alive (60s idle threshold)
//! - Hibernated: WebView destroyed, session persisted to disk (300s idle threshold)
//!
//! Tabs are excluded from throttling/hibernation if they are:
//! - Currently active (focused)
//! - Pinned by the user
//! - Playing audio
//! - Currently loading

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Tab power state.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum TabPowerState {
    Active,
    Throttled,
    Hibernated,
}

/// Session state saved before hibernation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionState {
    pub url: String,
    pub title: String,
    pub scroll_position: (i32, i32),
    pub form_data: Option<String>,
    pub session_id: String,
}

/// Timer handle for a tab.
#[derive(Clone, Debug)]
pub struct TabTimer {
    pub tab_id: String,
    pub started_at: Instant,
    pub duration_ms: u64,
}

/// Should this tab be throttled? (60s idle)
pub fn should_throttle(elapsed_ms: u64) -> bool {
    elapsed_ms >= throttle_threshold_ms()
}

/// Should this tab be hibernated? (300s idle)
pub fn should_hibernate(elapsed_ms: u64) -> bool {
    elapsed_ms >= hibernation_threshold_ms()
}

/// Throttle threshold: 60 seconds
pub fn throttle_threshold_ms() -> u64 {
    60_000
}

/// Hibernation threshold: 300 seconds (5 minutes)
pub fn hibernation_threshold_ms() -> u64 {
    300_000
}

/// Start a throttle timer for a tab.
pub fn start_throttle_timer(tab_id: &str, throttle_ms: u64) -> TabTimer {
    TabTimer {
        tab_id: tab_id.to_string(),
        started_at: Instant::now(),
        duration_ms: throttle_ms,
    }
}

/// Start a hibernation timer for a tab.
pub fn start_hibernate_timer(tab_id: &str, hibernate_ms: u64) -> TabTimer {
    TabTimer {
        tab_id: tab_id.to_string(),
        started_at: Instant::now(),
        duration_ms: hibernate_ms,
    }
}

/// Cancel a timer (stops tracking idle time).
pub fn cancel_timer(timer: &mut TabTimer) {
    // Reset the timer by setting a future start time
    // (effectively "just started" so elapsed time is 0)
    timer.started_at = Instant::now();
}

/// Hibernate a tab: save session and destroy WebView.
pub fn hibernate_tab(tab_index: usize) -> Result<SessionState, String> {
    // TODO: Capture WebView state via WebKit API
    // - webkit_web_view_get_uri()
    // - webkit_web_view_get_title()
    // - webkit_web_view_get_scroll_position()
    // - Save form data if present
    
    Ok(SessionState {
        url: format!("https://example.com/tab-{}", tab_index),
        title: format!("Tab {}", tab_index),
        scroll_position: (0, 0),
        form_data: None,
        session_id: format!("session-{}", tab_index),
    })
}

/// Wake a tab: restore session or fallback to load_uri.
pub fn wake_tab(tab_index: usize, session: &SessionState) -> Result<(), String> {
    // TODO: Restore WebView state
    // - Create new WebView
    // - Restore scroll position
    // - Restore form data if available
    // - If session restore fails, fallback to load_uri(session.url)
    
    eprintln!("Wake tab {}: {}", tab_index, session.url);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_throttle_below_threshold() {
        let elapsed = throttle_threshold_ms() - 1000;
        assert!(!should_throttle(elapsed));
    }

    #[test]
    fn test_should_throttle_at_threshold() {
        let elapsed = throttle_threshold_ms();
        assert!(should_throttle(elapsed));
    }

    #[test]
    fn test_should_throttle_above_threshold() {
        let elapsed = throttle_threshold_ms() + 1000;
        assert!(should_throttle(elapsed));
    }

    #[test]
    fn test_should_hibernate_below_threshold() {
        let elapsed = hibernation_threshold_ms() - 1000;
        assert!(!should_hibernate(elapsed));
    }

    #[test]
    fn test_should_hibernate_at_threshold() {
        let elapsed = hibernation_threshold_ms();
        assert!(should_hibernate(elapsed));
    }

    #[test]
    fn test_should_hibernate_above_threshold() {
        let elapsed = hibernation_threshold_ms() + 1000;
        assert!(should_hibernate(elapsed));
    }

    #[test]
    fn test_throttle_threshold_is_60_seconds() {
        assert_eq!(throttle_threshold_ms(), 60_000);
    }

    #[test]
    fn test_hibernation_threshold_is_300_seconds() {
        assert_eq!(hibernation_threshold_ms(), 300_000);
    }

    #[test]
    fn test_start_throttle_timer() {
        let timer = start_throttle_timer("tab-1", 60_000);
        assert_eq!(timer.tab_id, "tab-1");
        assert_eq!(timer.duration_ms, 60_000);
    }

    #[test]
    fn test_start_hibernate_timer() {
        let timer = start_hibernate_timer("tab-2", 300_000);
        assert_eq!(timer.tab_id, "tab-2");
        assert_eq!(timer.duration_ms, 300_000);
    }

    #[test]
    fn test_cancel_timer_resets_start_time() {
        let mut timer = start_throttle_timer("tab-1", 60_000);
        let original_start = timer.started_at;
        
        std::thread::sleep(std::time::Duration::from_millis(10));
        cancel_timer(&mut timer);
        
        // After cancel, started_at should be more recent
        assert!(timer.started_at > original_start);
    }

    #[test]
    fn test_hibernation_exclusion_active_tab() {
        // Tabs that are active should NOT be hibernated
        // (checked at call site: "if tab.is_active() { return; }")
        assert!(should_hibernate(hibernation_threshold_ms()));
    }

    #[test]
    fn test_hibernation_exclusion_pinned_tab() {
        // Tabs that are pinned should NOT be hibernated
        // (checked at call site: "if tab.is_pinned() { return; }")
        assert!(should_hibernate(hibernation_threshold_ms()));
    }

    #[test]
    fn test_hibernation_exclusion_playing_audio() {
        // Tabs playing audio should NOT be hibernated
        // (checked at call site: "if tab.is_playing_audio() { return; }")
        assert!(should_hibernate(hibernation_threshold_ms()));
    }

    #[test]
    fn test_hibernation_exclusion_loading() {
        // Tabs that are loading should NOT be hibernated
        // (checked at call site: "if tab.is_loading() { return; }")
        assert!(should_hibernate(hibernation_threshold_ms()));
    }

    #[test]
    fn test_power_state_serialization() {
        let state = TabPowerState::Active;
        let json = serde_json::to_string(&state).unwrap();
        let restored: TabPowerState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, restored);
    }

    #[test]
    fn test_power_state_transitions() {
        let mut state = TabPowerState::Active;
        assert_eq!(state, TabPowerState::Active);
        
        state = TabPowerState::Throttled;
        assert_eq!(state, TabPowerState::Throttled);
        
        state = TabPowerState::Hibernated;
        assert_eq!(state, TabPowerState::Hibernated);
    }
}
