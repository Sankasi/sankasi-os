/// BL2620: Accessibility setup step in the Welcome tour — headless tests.
///
/// Validates that the optional accessibility step appears between Wallpaper and
/// Privacy, offers four toggle rows (screen reader, large cursor, high contrast,
/// reduce motion), selections persist to desktop.json under `a11y.*` keys, and
/// the step is skipped when a11y settings were pre-configured during install.
#[cfg(test)]
mod bl2620_tests {
    use crate::{WelcomeState, WelcomeStep, A11Y_SWITCHES};

    /// Advance state to the Accessibility step.
    fn advance_to_accessibility(state: &mut WelcomeState) {
        state.language_touched = true; // BL3341: the Language step needs a choice (BL3035) or the walk never ends
        while state.step != WelcomeStep::Accessibility {
            assert!(state.next_step(), "BL2620: must reach Accessibility step");
        }
    }

    #[test]
    fn bl2620_accessibility_step_exists_between_wallpaper_and_privacy() {
        let mut state = WelcomeState::new();
        // Navigate forward from Language through Keyboard, Appearance, Wallpaper.
        advance_to_accessibility(&mut state);
        assert_eq!(
            state.step,
            WelcomeStep::Accessibility,
            "BL2620: Accessibility step must be reachable"
        );
        // Next step after Accessibility must be Privacy.
        assert!(state.next_step());
        assert_eq!(
            state.step,
            WelcomeStep::Privacy,
            "BL2620: step after Accessibility must be Privacy"
        );
    }

    #[test]
    fn bl2620_screen_reader_toggle_enables_and_persists() {
        let mut state = WelcomeState::new();
        advance_to_accessibility(&mut state);

        // Screen reader is index 0 in A11Y_SWITCHES; initially off.
        assert!(!state.a11y[0], "BL2620: screen reader starts off");

        // Toggle it on via Action::A11yToggle(0).
        state.apply(crate::Action::A11yToggle(0));
        assert!(state.a11y[0], "BL2620: screen reader enabled after toggle");

        // Toggle again to verify it flips back.
        state.apply(crate::Action::A11yToggle(0));
        assert!(!state.a11y[0], "BL2620: screen reader disabled after second toggle");

        // Re-enable for persistence check.
        state.apply(crate::Action::A11yToggle(0));
        assert!(state.a11y[0]);

        // Verify config_values includes a11y.screen_reader = true.
        let cfg = state.config_values();
        let obj = cfg.as_object().expect("BL2620: config_values must be an object");
        assert_eq!(
            obj.get("a11y.screen_reader"),
            Some(&serde_json::Value::Bool(true)),
            "BL2620: screen reader must persist as a11y.screen_reader=true"
        );
    }

    #[test]
    fn bl2620_all_four_a11y_switches_persist_with_correct_keys() {
        let mut state = WelcomeState::new();
        advance_to_accessibility(&mut state);

        // Enable all four switches.
        for i in 0..A11Y_SWITCHES.len() {
            state.apply(crate::Action::A11yToggle(i));
        }

        let cfg = state.config_values();
        let obj = cfg.as_object().expect("BL2620: config_values must be an object");

        for (_i, switch) in A11Y_SWITCHES.iter().enumerate() {
            let key = format!("a11y.{}", switch.0);
            assert_eq!(
                obj.get(&key),
                Some(&serde_json::Value::Bool(true)),
                "BL2620: {} must persist as {}=true",
                switch.1,
                key
            );
        }
    }

    #[test]
    fn bl2620_step_skipped_when_a11y_preconfigured() {
        let mut state = WelcomeState::new();
        state.a11y_preconfigured = true;

        // Navigate to Wallpaper (step before Accessibility).
        state.language_touched = true; // BL3341: the Language step needs a choice (BL3035) or the walk never ends
        while state.step != WelcomeStep::Wallpaper {
            assert!(state.next_step());
        }
        assert_eq!(state.step, WelcomeStep::Wallpaper);

        // next_step should skip Accessibility and land on Privacy.
        assert!(state.next_step());
        assert_eq!(
            state.step,
            WelcomeStep::Privacy,
            "BL2620: Accessibility must be skipped when a11y_preconfigured=true"
        );
    }

    #[test]
    fn bl2620_step_not_skipped_when_a11y_not_preconfigured() {
        let mut state = WelcomeState::new();
        assert!(!state.a11y_preconfigured, "BL2620: default is not preconfigured");

        advance_to_accessibility(&mut state);
        assert_eq!(
            state.step,
            WelcomeStep::Accessibility,
            "BL2620: step must appear when not preconfigured"
        );
    }

    #[test]
    fn bl2620_accessibility_step_has_four_toggle_items() {
        let mut state = WelcomeState::new();
        advance_to_accessibility(&mut state);

        let items = state.items(WelcomeStep::Accessibility, 700);
        assert_eq!(
            items.len(),
            4,
            "BL2620: Accessibility step must have exactly 4 toggle items"
        );

        // Each item's action must be A11yToggle with the correct index.
        for (i, item) in items.iter().enumerate() {
            assert_eq!(
                item.action,
                crate::Action::A11yToggle(i),
                "BL2620: item {} must have A11yToggle({}) action",
                i,
                i
            );
        }
    }

    #[test]
    fn bl2620_a11y_switches_constant_has_expected_entries() {
        assert_eq!(
            A11Y_SWITCHES.len(),
            4,
            "BL2620: must have exactly 4 accessibility switches"
        );
        assert_eq!(A11Y_SWITCHES[0].0, "screen_reader");
        assert_eq!(A11Y_SWITCHES[1].0, "large_cursor");
        assert_eq!(A11Y_SWITCHES[2].0, "high_contrast");
        assert_eq!(A11Y_SWITCHES[3].0, "reduce_motion");

        // All defaults are false.
        for s in A11Y_SWITCHES {
            assert!(!s.3, "BL2620: default for {} must be false", s.1);
        }
    }

    #[test]
    fn bl2620_done_summary_includes_accessibility_row() {
        let mut state = WelcomeState::new();
        state.a11y[0] = true; // screen reader on
        state.a11y[3] = true; // reduce motion on

        // Navigate to Done.
        state.language_touched = true; // BL3341: the Language step needs a choice (BL3035) or the walk never ends
        while state.step != WelcomeStep::Done {
            state.open_gates();
            state.next_step();
        }

        // The Done step renders a summary; verify config_values still has a11y keys.
        let cfg = state.config_values();
        let obj = cfg.as_object().unwrap();
        assert_eq!(obj.get("a11y.screen_reader"), Some(&serde_json::Value::Bool(true)));
        assert_eq!(obj.get("a11y.reduce_motion"), Some(&serde_json::Value::Bool(true)));
        assert_eq!(obj.get("a11y.large_cursor"), Some(&serde_json::Value::Bool(false)));
        assert_eq!(obj.get("a11y.high_contrast"), Some(&serde_json::Value::Bool(false)));
    }

    #[test]
    fn bl2620_back_from_privacy_returns_to_accessibility() {
        let mut state = WelcomeState::new();
        advance_to_accessibility(&mut state);
        assert!(state.next_step()); // → Privacy
        assert_eq!(state.step, WelcomeStep::Privacy);

        assert!(state.prev_step());
        assert_eq!(
            state.step,
            WelcomeStep::Accessibility,
            "BL2620: Back from Privacy must return to Accessibility"
        );
    }
}