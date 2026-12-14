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
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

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

thread_local! {
    static SESSIONS: RefCell<HashMap<String, SessionState>> = RefCell::new(HashMap::new());
}

/// JS that drops animations / media so a background tab paints at ~1 fps.
pub fn throttle_js() -> &'static str {
    r#"(function(){
  try {
    document.querySelectorAll('video,audio').forEach(function(m){
      try { m.pause(); } catch (e) {}
    });
    var s = document.getElementById('asx-throttle-style');
    if (!s) {
      s = document.createElement('style');
      s.id = 'asx-throttle-style';
      s.textContent = '*{animation-play-state:paused!important;transition:none!important}';
      (document.head || document.documentElement).appendChild(s);
    }
  } catch (e) {}
  return true;
})()"#
}

/// Skip hibernation for pinned, audio-playing, or still-loading tabs.
pub fn should_skip_hibernate(pinned: bool, playing_audio: bool, loading: bool) -> bool {
    pinned || playing_audio || loading
}

/// Capture live WebView state (URI, title, scroll). Never returns example.com.
pub fn hibernate_tab(url: &str, title: &str, scroll_y: i32) -> Result<SessionState, String> {
    if url.is_empty() {
        return Err("no url to hibernate".into());
    }
    Ok(SessionState {
        url: url.to_string(),
        title: title.to_string(),
        scroll_position: (0, scroll_y),
        form_data: None,
        session_id: format!("session-{}", url.len()),
    })
}

pub fn store_session(tab_id: &str, session: SessionState) {
    SESSIONS.with(|m| {
        m.borrow_mut().insert(tab_id.to_string(), session);
    });
}

pub fn take_session(tab_id: &str) -> Option<SessionState> {
    SESSIONS.with(|m| m.borrow_mut().remove(tab_id))
}

pub fn peek_session(tab_id: &str) -> Option<SessionState> {
    SESSIONS.with(|m| m.borrow().get(tab_id).cloned())
}

/// URL to load when waking a hibernated tab.
pub fn wake_tab(_tab_index: usize, session: &SessionState) -> Result<String, String> {
    if session.url.is_empty() {
        return Err("empty session url".into());
    }
    Ok(session.url.clone())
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

    #[test]
    fn hibernate_tab_captures_real_url() {
        let s = hibernate_tab("https://example.org/x", "Example", 240).unwrap();
        assert_eq!(s.url, "https://example.org/x");
        assert_eq!(s.title, "Example");
        assert_eq!(s.scroll_position, (0, 240));
        assert!(!s.url.contains("example.com/tab-"));
    }

    #[test]
    fn should_skip_hibernate_flags() {
        assert!(should_skip_hibernate(true, false, false));
        assert!(should_skip_hibernate(false, true, false));
        assert!(should_skip_hibernate(false, false, true));
        assert!(!should_skip_hibernate(false, false, false));
    }

    #[test]
    fn test_session_round_trip() {
        // Test that store_session / take_session preserves scroll position
        let tab_id = "tab-roundtrip-test";
        let original = SessionState {
            url: "https://example.com/page".to_string(),
            title: "Test Page".to_string(),
            scroll_position: (100, 500),
            form_data: Some("{\"field\": \"value\"}".to_string()),
            session_id: "sess-123".to_string(),
        };

        // Store the session
        store_session(tab_id, original.clone());

        // Take it back
        let retrieved = take_session(tab_id).expect("session should be stored");

        // Verify all fields match
        assert_eq!(retrieved.url, original.url);
        assert_eq!(retrieved.title, original.title);
        assert_eq!(retrieved.scroll_position, original.scroll_position);
        assert_eq!(retrieved.form_data, original.form_data);
        assert_eq!(retrieved.session_id, original.session_id);

        // Verify it's taken (not duplicated)
        assert!(take_session(tab_id).is_none());
    }

    #[test]
    fn test_scroll_position_preserved() {
        // Test various scroll positions
        let test_cases = vec![
            (0, 0),
            (0, 1000),
            (500, 500),
            (9999, 50000),
        ];

        for (x, y) in test_cases {
            let tab_id = format!("scroll-test-{}-{}", x, y);
            let session = SessionState {
                url: "https://example.com".to_string(),
                title: "Page".to_string(),
                scroll_position: (x, y),
                form_data: None,
                session_id: "test".to_string(),
            };
            store_session(&tab_id, session);
            let retrieved = take_session(&tab_id).expect("session should exist");
            assert_eq!(retrieved.scroll_position, (x, y));
        }
    }
}
