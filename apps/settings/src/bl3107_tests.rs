/// BL3107: Keyboard pane Repeat Keys section — toggle, delay slider, rate slider. BL3380 (later) set the ranges: delay 100–1000 ms (step 50,
/// default 500 ms), rate 1–40 chars/s (default 30); the tests below follow it.
/// Sliders show numeric readout in caption role right-aligned. Slider thumb uses
/// direct.track per fluid.md Appendix B.
#[cfg(test)]
mod bl3107_tests {
    use crate::desktop_config::{self as dc, DesktopConfig};
    use crate::panels::hits::{self, Act};
    use std::sync::Mutex;

    // Tests mutate HOME/XDG_CONFIG_HOME env vars; serialize to prevent races.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn with_temp_config<F: FnOnce()>(f: F) {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl3107-test-{}", unique));
        let _ = std::fs::create_dir_all(&tmp);
        let home_str = tmp.to_string_lossy().to_string();
        crate::tenv::set_var("HOME", &home_str);
        crate::tenv::set_var("XDG_CONFIG_HOME", &home_str);
        f();
        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// BL3107: default values match spec — delay 500 ms, rate 30 chars/s, enabled.
    #[test]
    fn bl3107_default_repeat_values_match_spec() {
        with_temp_config(|| {
            let cfg = DesktopConfig::default();
            assert_eq!(
                cfg.keyboard_repeat_delay, 500,
                "BL3107: default repeat delay must be 500 ms"
            );
            assert_eq!(
                cfg.keyboard_repeat_rate, 30,
                "BL3107: default repeat rate must be 30 chars/s"
            );
            assert!(
                cfg.keyboard_repeat_enabled,
                "BL3107: repeat keys must be enabled by default"
            );
        });
    }

    /// BL4376: the standard-function-keys toggle is off by default (media action
    /// first) and persists through set_fn_keys_standard.
    #[test]
    fn bl4376_fn_keys_standard_default_off_and_persists() {
        with_temp_config(|| {
            assert!(!dc::load().fn_keys_standard, "BL4376: media action must be the default (toggle off)");
            dc::set_fn_keys_standard(true).unwrap();
            assert!(dc::load().fn_keys_standard, "BL4376: toggle on must persist");
            dc::set_fn_keys_standard(false).unwrap();
            assert!(!dc::load().fn_keys_standard, "BL4376: toggle off must persist");
        });
    }

    /// BL4376: the FnKeysStandardToggle action flips the setting.
    #[test]
    fn bl4376_fn_keys_standard_toggle_action_flips() {
        with_temp_config(|| {
            dc::set_fn_keys_standard(false).unwrap();
            let result = hits::perform(&Act::FnKeysStandardToggle);
            assert!(result.is_ok(), "BL4376: toggle action must succeed");
            assert!(dc::load().fn_keys_standard, "BL4376: first flip turns standard function keys on");
            let result = hits::perform(&Act::FnKeysStandardToggle);
            assert!(result.is_ok(), "BL4376: second toggle action must succeed");
            assert!(!dc::load().fn_keys_standard, "BL4376: second flip turns it back off");
        });
    }

    /// BL3107: set_keyboard_repeat_enabled persists the toggle state.
    #[test]
    fn bl3107_repeat_toggle_persists() {
        with_temp_config(|| {
            dc::set_keyboard_repeat_enabled(false).unwrap();
            assert!(!dc::load().keyboard_repeat_enabled, "BL3107: toggle off must persist");
            dc::set_keyboard_repeat_enabled(true).unwrap();
            assert!(dc::load().keyboard_repeat_enabled, "BL3107: toggle on must persist");
        });
    }

    /// BL3107: delay setter clamps to valid range.
    #[test]
    fn bl3107_delay_setter_clamps() {
        with_temp_config(|| {
            dc::set_keyboard_repeat_delay(50).unwrap();
            assert_eq!(dc::load().keyboard_repeat_delay, 100, "BL3380: delay below 100 ms must clamp to 100");
            dc::set_keyboard_repeat_delay(2000).unwrap();
            assert_eq!(dc::load().keyboard_repeat_delay, 1000, "BL3380: delay above 1000 ms must clamp to 1000");
            dc::set_keyboard_repeat_delay(300).unwrap();
            assert_eq!(dc::load().keyboard_repeat_delay, 300, "BL3107: delay 300 ms must persist");
        });
    }

    /// BL3107: rate setter clamps to valid range.
    #[test]
    fn bl3107_rate_setter_clamps() {
        with_temp_config(|| {
            dc::set_keyboard_repeat_rate(0).unwrap();
            assert_eq!(dc::load().keyboard_repeat_rate, 1, "BL3380: rate below 1 must clamp");
            dc::set_keyboard_repeat_rate(200).unwrap();
            assert_eq!(dc::load().keyboard_repeat_rate, 40, "BL3380: rate above 40 must clamp");
            dc::set_keyboard_repeat_rate(25).unwrap();
            assert_eq!(dc::load().keyboard_repeat_rate, 25, "BL3380: rate 25 chars/s must persist");
        });
    }

    /// BL3107: RepeatDelaySlider action computes correct stepped value from track position.
    #[test]
    fn bl3107_repeat_delay_slider_action_computes_stepped_value() {
        with_temp_config(|| {
            dc::set_keyboard_repeat_delay(500).unwrap();
            // BL9899: the capture's slider runs Long → Short, so the start of the track is the long end.
            // Simulate drag at start of track (track_x=400, track_w=200) → 1000 ms.
            let result = hits::perform_slider(&Act::RepeatDelaySlider { track_x: 400, track_w: 200 }, 400);
            assert!(result.is_ok(), "BL3107: delay slider at start must succeed: {:?}", result);
            assert_eq!(dc::load().keyboard_repeat_delay, 1000, "BL9899: slider at start (Long) must give 1000 ms");

            // Simulate drag at end of track → 100 ms.
            let result = hits::perform_slider(&Act::RepeatDelaySlider { track_x: 400, track_w: 200 }, 600);
            assert!(result.is_ok(), "BL3107: delay slider at end must succeed: {:?}", result);
            assert_eq!(dc::load().keyboard_repeat_delay, 100, "BL9899: slider at end (Short) must give 100 ms");

            // Simulate drag at 22.2%: 400 + 0.2222 * 200 = 444 → raw = 1000 - 0.2222*900 = 800.
            let result = hits::perform_slider(&Act::RepeatDelaySlider { track_x: 400, track_w: 200 }, 444);
            assert!(result.is_ok(), "BL3107: delay slider at 800 ms position must succeed");
            assert_eq!(dc::load().keyboard_repeat_delay, 800, "BL9899: slider at 22% must give 800 ms");
        });
    }

    /// BL3107: RepeatRateSlider action computes correct stepped value from track position.
    #[test]
    fn bl3107_repeat_rate_slider_action_computes_stepped_value() {
        with_temp_config(|| {
            dc::set_keyboard_repeat_rate(30).unwrap();
            // Simulate drag at start of track → should give 1 char/s (BL3380).
            let result = hits::perform_slider(&Act::RepeatRateSlider { track_x: 400, track_w: 200 }, 400);
            assert!(result.is_ok(), "BL3107: rate slider at start must succeed: {:?}", result);
            assert_eq!(dc::load().keyboard_repeat_rate, 1, "BL3380: slider at start must give 1 char/s");

            // Simulate drag at end of track → should give 40 chars/s.
            let result = hits::perform_slider(&Act::RepeatRateSlider { track_x: 400, track_w: 200 }, 600);
            assert!(result.is_ok(), "BL3107: rate slider at end must succeed: {:?}", result);
            assert_eq!(dc::load().keyboard_repeat_rate, 40, "BL3380: slider at end must give 40 chars/s");

            // The middle of the track: raw = 1 + 0.5*39 = 20.5 → 21 (rounded), and the slider and the pane's drawn position agree: (21 - 1) / 39 = 51 %.
            let result = hits::perform_slider(&Act::RepeatRateSlider { track_x: 400, track_w: 200 }, 500);
            assert!(result.is_ok(), "BL3107: rate slider in the middle must succeed");
            let r = dc::load().keyboard_repeat_rate;
            assert!((20..=21).contains(&r), "BL3380: the middle of the track is about 20 chars/s: {r}");
        });
    }

    /// BL3107: RepeatToggle action flips the enabled state.
    #[test]
    fn bl3107_repeat_toggle_action_flips_state() {
        with_temp_config(|| {
            dc::set_keyboard_repeat_enabled(true).unwrap();
            let result = hits::perform(&Act::RepeatToggle);
            assert!(result.is_ok(), "BL3107: toggle action must succeed: {:?}", result);
            assert!(!dc::load().keyboard_repeat_enabled, "BL3107: toggle must flip from on to off");

            let result = hits::perform(&Act::RepeatToggle);
            assert!(result.is_ok(), "BL3107: second toggle must succeed");
            assert!(dc::load().keyboard_repeat_enabled, "BL3107: toggle must flip back to on");
        });
    }
}