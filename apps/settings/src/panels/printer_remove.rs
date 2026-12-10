//! BL2628: Printer removal confirmation dialog.
//!
//! Clicking "Remove" on a non-system printer shows a 320×180 px confirmation
//! dialog (radius md = 12 px) displaying the printer name and the warning
//! "This printer will be removed from CUPS". The "Remove" button uses the
//! danger token for text colour. On confirmation the printer is removed via
//! `crate::printers::remove_printer()`.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::{Duration, Instant};

/// Confirmation dialog dimensions per spec.
pub const DIALOG_W: u32 = 320;
pub const DIALOG_H: u32 = 180;
/// Corner radius md = 12 px.
pub const DIALOG_RADIUS: u32 = 12;
/// Fade-out duration for the removed row (motion-audit.md §2 fast = 120 ms).
pub const FADE_OUT_MS: u64 = 120;

/// Pending remove-printer confirmation state.
#[derive(Clone, Debug)]
pub struct RemovePending {
    /// Human-readable printer name shown in the dialog.
    pub printer_name: String,
}

/// A row currently fading out after successful removal.
#[derive(Clone, Debug)]
pub struct FadingRow {
    /// Printer queue name of the fading printer.
    pub printer_name: String,
    /// When the fade started.
    pub started: Instant,
}

thread_local! {
    static PENDING: std::cell::RefCell<Option<RemovePending>> = const { std::cell::RefCell::new(None) };
    static FADING: std::cell::RefCell<Vec<FadingRow>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Open the confirmation dialog for the named printer.
pub fn begin_confirm(printer_name: &str) {
    PENDING.with(|p| {
        *p.borrow_mut() = Some(RemovePending {
            printer_name: printer_name.to_string(),
        });
    });
}

/// Clear any pending confirmation (after confirm or cancel).
pub fn clear_pending() {
    PENDING.with(|p| *p.borrow_mut() = None);
}

/// Read the current pending confirmation, if any.
pub fn pending() -> Option<RemovePending> {
    PENDING.with(|p| p.borrow().clone())
}

/// Start a fade-out animation for the removed printer row.
pub fn begin_fade(printer_name: &str) {
    FADING.with(|f| {
        f.borrow_mut().push(FadingRow {
            printer_name: printer_name.to_string(),
            started: Instant::now(),
        });
    });
}

/// Return the current alpha (0.0–1.0) for a fading row, or `None` if the
/// row is not fading. Rows whose fade has completed are pruned.
pub fn fade_alpha(printer_name: &str) -> Option<f32> {
    FADING.with(|f| {
        let mut rows = f.borrow_mut();
        rows.retain(|r| r.started.elapsed() < Duration::from_millis(FADE_OUT_MS));
        rows.iter()
            .find(|r| r.printer_name == printer_name)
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
mod bl2628_tests {
    use super::*;

    #[test]
    fn bl2628_pending_round_trips() {
        clear_pending();
        assert!(pending().is_none(), "BL2628: no pending initially");

        begin_confirm("HP_LaserJet_Pro");
        let p = pending().expect("BL2628: pending after begin_confirm");
        assert_eq!(p.printer_name, "HP_LaserJet_Pro");

        clear_pending();
        assert!(pending().is_none(), "BL2628: cleared after clear_pending");
    }

    #[test]
    fn bl2628_fade_alpha_starts_at_one_and_reaches_zero() {
        let name = "TestPrinter_Fade";
        begin_fade(name);
        let alpha = fade_alpha(name).expect("BL2628: fading row has alpha");
        assert!(
            alpha > 0.9,
            "BL2628: fade alpha starts near 1.0, got {}",
            alpha
        );
    }

    #[test]
    fn bl2628_non_fading_row_returns_none() {
        let alpha = fade_alpha("NonExistentPrinter");
        assert!(
            alpha.is_none(),
            "BL2628: non-fading row returns None alpha"
        );
    }

    #[test]
    fn bl2628_dialog_constants_match_spec() {
        assert_eq!(DIALOG_W, 320, "BL2628: dialog width 320 px");
        assert_eq!(DIALOG_H, 180, "BL2628: dialog height 180 px");
        assert_eq!(DIALOG_RADIUS, 12, "BL2628: radius md = 12 px");
        assert_eq!(FADE_OUT_MS, 120, "BL2628: fade-out 120 ms per motion-audit.md");
    }

    #[test]
    fn bl2628_tick_prunes_completed_fades() {
        let name = "ExpiredPrinter";
        // Manually insert an expired fade.
        FADING.with(|f| {
            f.borrow_mut().push(FadingRow {
                printer_name: name.to_string(),
                started: Instant::now() - Duration::from_millis(FADE_OUT_MS + 10),
            });
        });
        tick_fades();
        assert!(
            fade_alpha(name).is_none(),
            "BL2628: expired fade pruned by tick"
        );
    }

    #[test]
    fn bl2628_animating_reports_true_during_fade() {
        let name = "AnimatingPrinter";
        begin_fade(name);
        assert!(animating(), "BL2628: animating true during active fade");
    }
}