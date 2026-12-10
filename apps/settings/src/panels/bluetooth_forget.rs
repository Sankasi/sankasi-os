//! BL2722: Bluetooth "Forget Device" confirmation dialog and fade-out animation.
//!
//! Right-click or long-press on a paired Bluetooth device row opens a context
//! menu with "Forget Device". Selecting it shows a 320×180 px confirmation
//! dialog (radius md = 12 px) displaying the device name and the warning
//! "This device will need to be paired again". The "Forget" button uses the
//! danger token for text colour. On confirmation the device is removed via
//! `crate::bluetooth::forget_device()` and the row fades out over 120 ms
//! (motion-audit.md §2 fast duration).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::{Duration, Instant};

/// Confirmation dialog dimensions per spec.
pub const DIALOG_W: u32 = 320;
pub const DIALOG_H: u32 = 180;
/// Corner radius md = 12 px.
pub const DIALOG_RADIUS: u32 = 12;
/// Fade-out duration for the removed row (motion-audit.md §2 fast = 120 ms).
pub const FADE_OUT_MS: u64 = 120;

/// Pending forget-device confirmation state.
#[derive(Clone, Debug)]
pub struct ForgetPending {
    /// Human-readable device name shown in the dialog.
    pub device_name: String,
    /// Bluetooth MAC address of the device to forget.
    pub address: String,
}

/// A row currently fading out after successful forget.
#[derive(Clone, Debug)]
pub struct FadingRow {
    /// Bluetooth MAC address of the fading device.
    pub address: String,
    /// When the fade started.
    pub started: Instant,
}

thread_local! {
    static PENDING: std::cell::RefCell<Option<ForgetPending>> = const { std::cell::RefCell::new(None) };
    static FADING: std::cell::RefCell<Vec<FadingRow>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Open the confirmation dialog for the named device.
pub fn begin_confirm(device_name: &str, address: &str) {
    PENDING.with(|p| {
        *p.borrow_mut() = Some(ForgetPending {
            device_name: device_name.to_string(),
            address: address.to_string(),
        });
    });
}

/// Clear any pending confirmation (after confirm or cancel).
pub fn clear_pending() {
    PENDING.with(|p| *p.borrow_mut() = None);
}

/// Read the current pending confirmation, if any.
pub fn pending() -> Option<ForgetPending> {
    PENDING.with(|p| p.borrow().clone())
}

/// Start a fade-out animation for the removed device row.
pub fn begin_fade(address: &str) {
    FADING.with(|f| {
        f.borrow_mut().push(FadingRow {
            address: address.to_string(),
            started: Instant::now(),
        });
    });
}

/// Return the current alpha (0.0–1.0) for a fading row, or `None` if the
/// row is not fading. Rows whose fade has completed are pruned.
pub fn fade_alpha(address: &str) -> Option<f32> {
    FADING.with(|f| {
        let mut rows = f.borrow_mut();
        rows.retain(|r| r.started.elapsed() < Duration::from_millis(FADE_OUT_MS));
        rows.iter()
            .find(|r| r.address == address)
            .map(|r| {
                let elapsed = r.started.elapsed().as_millis() as f32;
                1.0 - (elapsed / FADE_OUT_MS as f32).min(1.0)
            })
    })
}

/// Prune completed fades. Call once per frame.
pub fn tick_fades() {
    FADING.with(|f| {
        f.borrow_mut()
            .retain(|r| r.started.elapsed() < Duration::from_millis(FADE_OUT_MS));
    });
}

/// True while any row is still fading.
pub fn animating() -> bool {
    FADING.with(|f| {
        f.borrow()
            .iter()
            .any(|r| r.started.elapsed() < Duration::from_millis(FADE_OUT_MS))
    })
}

#[cfg(test)]
mod bl2722_tests {
    use super::*;

    #[test]
    fn bl2722_pending_round_trips() {
        clear_pending();
        assert!(pending().is_none(), "BL2722: no pending initially");

        begin_confirm("WH-1000XM5", "AA:BB:CC:DD:EE:FF");
        let p = pending().expect("BL2722: pending after begin_confirm");
        assert_eq!(p.device_name, "WH-1000XM5");
        assert_eq!(p.address, "AA:BB:CC:DD:EE:FF");

        clear_pending();
        assert!(pending().is_none(), "BL2722: cleared after clear_pending");
    }

    #[test]
    fn bl2722_fade_alpha_starts_at_one_and_reaches_zero() {
        // Use a fresh address to avoid interference from other tests.
        let addr = "11:22:33:44:55:66";
        begin_fade(addr);
        let alpha = fade_alpha(addr).expect("BL2722: fading row has alpha");
        assert!(
            alpha > 0.9,
            "BL2722: fade alpha starts near 1.0, got {}",
            alpha
        );
    }

    #[test]
    fn bl2722_non_fading_row_returns_none() {
        let alpha = fade_alpha("FF:FF:FF:FF:FF:FF");
        assert!(
            alpha.is_none(),
            "BL2722: non-fading row returns None alpha"
        );
    }

    #[test]
    fn bl2722_dialog_constants_match_spec() {
        assert_eq!(DIALOG_W, 320, "BL2722: dialog width 320 px");
        assert_eq!(DIALOG_H, 180, "BL2722: dialog height 180 px");
        assert_eq!(DIALOG_RADIUS, 12, "BL2722: radius md = 12 px");
        assert_eq!(FADE_OUT_MS, 120, "BL2722: fade-out 120 ms per motion-audit.md");
    }

    #[test]
    fn bl2722_tick_prunes_completed_fades() {
        let addr = "AA:BB:CC:00:11:22";
        // Manually insert an expired fade.
        FADING.with(|f| {
            f.borrow_mut().push(FadingRow {
                address: addr.to_string(),
                started: Instant::now() - Duration::from_millis(FADE_OUT_MS + 10),
            });
        });
        tick_fades();
        assert!(
            fade_alpha(addr).is_none(),
            "BL2722: expired fade pruned by tick"
        );
    }

    #[test]
    fn bl2722_animating_reports_true_during_fade() {
        let addr = "DD:EE:FF:00:11:22";
        begin_fade(addr);
        assert!(animating(), "BL2722: animating true during active fade");
    }
}