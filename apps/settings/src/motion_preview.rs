//! BL3474 (docs/design/settings-search-links-reset.md section 5): the Accessibility pane's live motion preview. A 120 x 120 square holds a
//! 64 x 48 miniature window that shows the shell window-open token (220 ms) window-open transition: it comes from scale 0.96 and opacity 0 to 1 and 1
//! over `base` on the `standard` curve, holds 600 ms, goes back over `base`, and pauses 360 ms (a 1.4 s cycle). With Reduce Motion on it
//! stands still at its end state with a "Reduced" label. The setting is an argument of every frame, so a toggle changes the very next
//! frame (inside the `instant` token, 80 ms). The duration and the curve are the motion registry's, not copies.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// BL9486 (astra54/appearance-motion-demonstrator): the preview is now a
/// 240 x 120 px landscape miniature (was 120 x 120 square) so the window-open
/// transition has room to show spatial travel in normal mode and its absence
/// in reduced mode. 16 px padding inside, `md` corner radius.
pub const WIDTH: i32 = 240;
pub const HEIGHT: i32 = 120;
/// Legacy alias kept for callers that used the old square SIZE constant.
pub const SIZE: i32 = HEIGHT;
pub const RADIUS_ROLE: &str = "md";
pub const PADDING: i32 = 16;
/// The miniature window, and its corner radius role. Scaled proportionally
/// from the old 64x48 to fit the wider 240x120 canvas (128x96).
pub const WINDOW_W: i32 = 128;
pub const WINDOW_H: i32 = 96;
pub const WINDOW_RADIUS_ROLE: &str = "sm";
/// It starts at this scale.
pub const START_SCALE: f32 = 0.96;
/// The hold at the far end and the pause at the start, ms.
pub const HOLD_MS: f64 = 600.0;
pub const PAUSE_MS: f64 = 360.0;
/// The label shown while Reduce Motion is on.
pub const REDUCED_LABEL: &str = "Reduced";

/// The `base` token: the window-open duration of the shell (220 ms).
pub fn base_ms() -> f64 {
    sankasi_motion::token_ms("window")
}

/// One whole cycle: in, hold, out, pause (1400 ms).
pub fn cycle_ms() -> f64 {
    2.0 * base_ms() + HOLD_MS + PAUSE_MS
}

/// What the miniature window looks like at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub scale: f32,
    pub opacity: f32,
    /// The "Reduced" label shows (Reduce Motion is on).
    pub reduced_label: bool,
}

fn standard(u: f64) -> f32 {
    sankasi_motion::registry().curve("standard").eval(u.clamp(0.0, 1.0)) as f32
}

/// The frame `t_ms` into the cycle under the `reduced` setting.
pub fn frame(t_ms: f64, reduced: bool) -> Frame {
    if reduced {
        // static at its final position: scale 1, opacity 1, and the label
        return Frame { scale: 1.0, opacity: 1.0, reduced_label: true };
    }
    let base = base_ms();
    let t = t_ms.rem_euclid(cycle_ms());
    let u = if t < base {
        standard(t / base)
    } else if t < base + HOLD_MS {
        1.0
    } else if t < 2.0 * base + HOLD_MS {
        1.0 - standard((t - base - HOLD_MS) / base)
    } else {
        0.0
    };
    Frame { scale: START_SCALE + (1.0 - START_SCALE) * u, opacity: u, reduced_label: false }
}

/// Whether the preview keeps the window drawing frames.
pub fn animating(reduced: bool) -> bool {
    !reduced
}

#[cfg(test)]
#[path = "bl3474_tests.rs"]
mod bl3474_tests;
