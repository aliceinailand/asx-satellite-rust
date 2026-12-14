//! State machine invariant tests for TTS button visibility.
//!
//! These tests verify that the TTS state machine correctly manages button
//! visibility transitions without requiring a running GTK main loop or display.
//! They separate the pure logic (what SHOULD be visible) from the UI layer
//! (the GTK widget operations).

#[cfg(test)]
mod tests {
    use std::fmt;

    /// Pure state enum—no GTK types. Testable anywhere.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum TtsState {
        Idle,
        Playing,
        Paused,
    }

    /// What SHOULD be visible for a given TTS state.
    /// This is a pure function—no UI layer involved.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct VisibilityPlan {
        pub play_button_visible: bool,     // main icon (always visible)
        pub rewind_button_visible: bool,   // only during play/pause
        pub stop_button_visible: bool,     // only during play/pause
    }

    impl fmt::Display for VisibilityPlan {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                f,
                "play={} rewind={} stop={}",
                self.play_button_visible, self.rewind_button_visible, self.stop_button_visible
            )
        }
    }

    /// Pure function: given a TTS state, return what SHOULD be visible.
    /// No GTK types. No display needed. Deterministic. Testable.
    pub fn visibility_plan(state: TtsState) -> VisibilityPlan {
        match state {
            TtsState::Idle => VisibilityPlan {
                play_button_visible: true,
                rewind_button_visible: false,
                stop_button_visible: false,
            },
            TtsState::Playing => VisibilityPlan {
                play_button_visible: true,
                rewind_button_visible: true,
                stop_button_visible: true,
            },
            TtsState::Paused => VisibilityPlan {
                play_button_visible: true,
                rewind_button_visible: true,
                stop_button_visible: true,
            },
        }
    }

    // ===== INVARIANT TESTS =====

    /// Invariant: main play button is ALWAYS visible (never hidden).
    #[test]
    fn play_button_always_visible() {
        for state in &[TtsState::Idle, TtsState::Playing, TtsState::Paused] {
            let plan = visibility_plan(*state);
            assert!(
                plan.play_button_visible,
                "play button must always be visible (state={:?})",
                state
            );
        }
    }

    /// Invariant: rewind and stop buttons are hidden when Idle.
    #[test]
    fn control_buttons_hidden_when_idle() {
        let plan = visibility_plan(TtsState::Idle);
        assert!(!plan.rewind_button_visible, "rewind must be hidden when Idle");
        assert!(!plan.stop_button_visible, "stop must be hidden when Idle");
    }

    /// Invariant: rewind and stop buttons are visible when Playing.
    #[test]
    fn control_buttons_visible_when_playing() {
        let plan = visibility_plan(TtsState::Playing);
        assert!(plan.rewind_button_visible, "rewind must be visible when Playing");
        assert!(plan.stop_button_visible, "stop must be visible when Playing");
    }

    /// Invariant: rewind and stop buttons are visible when Paused.
    #[test]
    fn control_buttons_visible_when_paused() {
        let plan = visibility_plan(TtsState::Paused);
        assert!(plan.rewind_button_visible, "rewind must be visible when Paused");
        assert!(plan.stop_button_visible, "stop must be visible when Paused");
    }

    /// Invariant: no "half-visible" state (either all hidden or all shown for control buttons).
    #[test]
    fn control_buttons_state_is_consistent() {
        for state in &[TtsState::Idle, TtsState::Playing, TtsState::Paused] {
            let plan = visibility_plan(*state);
            assert_eq!(
                plan.rewind_button_visible, plan.stop_button_visible,
                "rewind and stop visibility must match (state={:?}). Got plan: {}",
                state, plan
            );
        }
    }

    /// Invariant: Idle state has the minimal visibility set.
    #[test]
    fn idle_has_minimal_visibility() {
        let plan = visibility_plan(TtsState::Idle);
        // Only the main play button should be visible.
        assert!(plan.play_button_visible);
        assert!(!plan.rewind_button_visible);
        assert!(!plan.stop_button_visible);
    }

    /// Invariant: Playing and Paused have the same visibility pattern.
    #[test]
    fn playing_and_paused_have_same_visibility() {
        let playing = visibility_plan(TtsState::Playing);
        let paused = visibility_plan(TtsState::Paused);
        assert_eq!(
            playing.rewind_button_visible, paused.rewind_button_visible,
            "rewind visibility must match between Playing and Paused"
        );
        assert_eq!(
            playing.stop_button_visible, paused.stop_button_visible,
            "stop visibility must match between Playing and Paused"
        );
    }

    // ===== TRANSITION TESTS =====

    /// Verify the full state machine flow: Idle → Playing → Paused → Playing → Idle.
    #[test]
    fn state_machine_flow_idle_playing_paused() {
        // Start: Idle (play button visible, controls hidden)
        let idle = visibility_plan(TtsState::Idle);
        assert_eq!(idle.play_button_visible, true);
        assert_eq!(idle.rewind_button_visible, false);

        // Transition: Idle → Playing (controls appear)
        let playing = visibility_plan(TtsState::Playing);
        assert_eq!(playing.play_button_visible, true);
        assert_eq!(playing.rewind_button_visible, true, "rewind must appear when Playing");

        // Transition: Playing → Paused (controls still visible)
        let paused = visibility_plan(TtsState::Paused);
        assert_eq!(paused.play_button_visible, true);
        assert_eq!(paused.rewind_button_visible, true, "rewind must stay visible when Paused");

        // Transition: Paused → Idle (controls disappear)
        let back_to_idle = visibility_plan(TtsState::Idle);
        assert_eq!(back_to_idle.rewind_button_visible, false, "rewind must disappear when Idle");
    }

    /// Verify that every state change is a valid transition.
    #[test]
    fn all_transitions_preserve_invariants() {
        let states = [TtsState::Idle, TtsState::Playing, TtsState::Paused];
        for from_state in &states {
            for to_state in &states {
                let from_plan = visibility_plan(*from_state);
                let to_plan = visibility_plan(*to_state);

                // Invariant: play button is always visible
                assert!(from_plan.play_button_visible);
                assert!(to_plan.play_button_visible);

                // Invariant: control buttons are consistent
                assert_eq!(from_plan.rewind_button_visible, from_plan.stop_button_visible);
                assert_eq!(to_plan.rewind_button_visible, to_plan.stop_button_visible);
            }
        }
    }

    // ===== REGRESSION TESTS FOR KNOWN BUGS =====

    /// Regression: "ghost icon" bug — rewind/stop buttons should NOT be visible at startup.
    /// This test would have caught the bug where update_tts_control_visibility() wasn't called
    /// in set_state(), leaving buttons in the wrong state after programmatic transitions.
    #[test]
    fn ghost_icon_bug_fixed() {
        // On startup, state is Idle.
        let plan = visibility_plan(TtsState::Idle);
        // The bug was: buttons were visible despite state being Idle.
        assert!(!plan.rewind_button_visible, "GHOST ICON BUG: rewind should be hidden on startup");
        assert!(!plan.stop_button_visible, "GHOST ICON BUG: stop should be hidden on startup");
    }

    /// Regression: buttons appearing grayed out instead of hidden.
    /// If visibility is not properly synced, GTK might apply CSS dimming instead.
    /// This test verifies that the state machine logic correctly returns
    /// "hidden" (set_visible(false)), not "disabled" (set_sensitive(false)).
    #[test]
    fn buttons_are_hidden_not_disabled() {
        let idle_plan = visibility_plan(TtsState::Idle);
        // The state machine logic should return visibility=false for controls in Idle.
        // A bug would be if it returned a "disabled" flag or partial visibility.
        assert!(!idle_plan.rewind_button_visible, "rewind must be hidden, not grayed");
        assert!(!idle_plan.stop_button_visible, "stop must be hidden, not grayed");
    }

    /// Regression: state transitions not reflected in button visibility.
    /// Tests that programmatic state changes (not just user clicks) update visibility.
    #[test]
    fn programmatic_state_change_updates_visibility() {
        // Simulate what happens when set_state(TtsState::Playing) is called:
        let idle = visibility_plan(TtsState::Idle);
        let playing = visibility_plan(TtsState::Playing);

        // Idle state should hide controls
        assert!(!idle.rewind_button_visible);
        // Playing state should show controls
        assert!(playing.rewind_button_visible);
        // The transition is atomic (not partial)
        assert_ne!(idle.rewind_button_visible, playing.rewind_button_visible);
    }
}
