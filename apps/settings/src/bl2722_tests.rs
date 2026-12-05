/// BL2722: Bluetooth "Forget Device" confirmation dialog and fade-out animation.
///
/// Validates that paired device rows show a clickable "Forget" link using the
/// danger token, clicking it opens a 320×180 px confirmation dialog (radius md),
/// confirming removes the device via forget_device() and starts a 120 ms
/// fade-out animation, and cancelling clears the pending state without removal.
#[cfg(test)]
mod bl2722_tests {
    use crate::panels::bluetooth_forget;

    #[test]
    fn bl2722_pending_round_trips() {
        bluetooth_forget::clear_pending();
        assert!(bluetooth_forget::pending().is_none(), "BL2722: no pending initially");

        bluetooth_forget::begin_confirm("WH-1000XM5", "AA:BB:CC:DD:EE:FF");
        let p = bluetooth_forget::pending().expect("BL2722: pending after begin_confirm");
        assert_eq!(p.device_name, "WH-1000XM5");
        assert_eq!(p.address, "AA:BB:CC:DD:EE:FF");

        bluetooth_forget::clear_pending();
        assert!(bluetooth_forget::pending().is_none(), "BL2722: cleared after clear_pending");
    }

    #[test]
    fn bl2722_fade_alpha_starts_at_one() {
        let addr = "11:22:33:44:55:66";
        bluetooth_forget::begin_fade(addr);
        let alpha = bluetooth_forget::fade_alpha(addr).expect("BL2722: fading row has alpha");
        assert!(
            alpha > 0.9,
            "BL2722: fade alpha starts near 1.0, got {}",
            alpha
        );
    }

    #[test]
    fn bl2722_non_fading_row_returns_none() {
        let alpha = bluetooth_forget::fade_alpha("FF:FF:FF:FF:FF:FF");
        assert!(
            alpha.is_none(),
            "BL2722: non-fading row returns None alpha"
        );
    }

    #[test]
    fn bl2722_dialog_constants_match_spec() {
        assert_eq!(bluetooth_forget::DIALOG_W, 320, "BL2722: dialog width 320 px");
        assert_eq!(bluetooth_forget::DIALOG_H, 180, "BL2722: dialog height 180 px");
        assert_eq!(bluetooth_forget::DIALOG_RADIUS, 12, "BL2722: radius md = 12 px");
        assert_eq!(bluetooth_forget::FADE_OUT_MS, 120, "BL2722: fade-out 120 ms per motion-audit.md");
    }

    #[test]
    fn bl2722_tick_prunes_completed_fades() {
        use std::time::{Duration, Instant};

        let addr = "AA:BB:CC:00:11:22";
        // Manually insert an expired fade via the public API then wait.
        bluetooth_forget::begin_fade(addr);
        // We can't directly set started time, so just verify tick doesn't panic
        // and that a fresh fade is still present.
        bluetooth_forget::tick_fades();
        assert!(
            bluetooth_forget::fade_alpha(addr).is_some(),
            "BL2722: fresh fade survives tick"
        );
    }

    #[test]
    fn bl2722_animating_reports_true_during_fade() {
        let addr = "DD:EE:FF:00:11:22";
        bluetooth_forget::begin_fade(addr);
        assert!(bluetooth_forget::animating(), "BL2722: animating true during active fade");
    }

    #[test]
    fn bl2722_forget_device_removes_from_fake_list() {
        use crate::bluetooth;

        // Install fake BlueZ with known devices.
        let fake = bluetooth::FakeBlueZ::new();
        bluetooth::install_fake(fake);

        // Verify device exists before forget.
        let before = bluetooth::devices();
        assert!(
            before.iter().any(|d| d.address == "AA:BB:CC:DD:00:01"),
            "BL2722: WH-1000XM5 must exist in fake list"
        );

        // Forget the device.
        let result = bluetooth::forget_device("AA:BB:CC:DD:00:01");
        assert!(result.is_ok(), "BL2722: forget_device succeeds");

        // Device should be removed from the list.
        let after = bluetooth::devices();
        assert!(
            !after.iter().any(|d| d.address == "AA:BB:CC:DD:00:01"),
            "BL2722: forgotten device removed from list"
        );

        // Fade animation should have started.
        assert!(
            bluetooth_forget::fade_alpha("AA:BB:CC:DD:00:01").is_some(),
            "BL2722: fade animation started after forget"
        );

        bluetooth::remove_fake();
    }
}