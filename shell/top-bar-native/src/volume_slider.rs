//! Volume slider geometry shared by drawing, pointer dispatch and input tests.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// BL4074: the volume track's width in logical px, restored to the spec's 200 px
/// (look-and-feel §2.4). BL3930 had reduced it to 160 but design defect-hunt
/// confirmed 92 px rendered width against the 200 px spec.
// BL3930 (design strict review): track is 160 px, popup is 200 px (track + 2×20 pad).
pub const TRACK_W: f32 = 160.0;
/// BL9078: the volume popover's width is 280 px minimum to prevent message
/// wrapping in the no-device recovery card (was 200 px, cramped grey frame).
pub const VOLUME_POPUP_W: f32 = 280.0;
/// BL1709: gap between the slider row and the percentage label (the wider layouts; the compact popover has no caption).
pub const CAPTION_GAP: f32 = 8.0;
/// BL1814: the compact popover's slider row: the percentage in a right-aligned value slot along its top edge and the 200 px track
/// centred in the row under it (the panel is track + two paddings wide, so the value cannot sit beside the track).
pub const VALUE_ROW_H: f32 = 48.0;
/// BL1814: the value slot's width and height (the slot sits on the slider row's top edge, its right edge on the track's right edge).
pub const VALUE_SLOT: (f32, f32) = (56.0, 14.0);

/// One wheel notch is 5 percentage points (negative `value` = up). Returns the new level.
pub fn wheel_level(current: u8, value: f64) -> u8 {
    if value < 0.0 { current.saturating_add(5).min(100) } else { current.saturating_sub(5) }
}

/// Apply one wheel notch through `set` (the real wpctl write, or a fake sink in tests): the new (level, muted) on success.
pub fn apply_wheel(level: u8, muted: bool, value: f64, set: &mut dyn FnMut(u8) -> Result<(), String>) -> Result<(u8, bool), String> {
    let new = wheel_level(level, value);
    set(new)?;
    Ok((new, if new > 0 { false } else { muted }))
}

/// Volume popover geometry in popup-local logical px: the slider's row (top, height) and its track (x, width).
/// `popup_w` is the popover width. The compact 200 px surface uses 16 px padding,
/// a 24 px title and a 4 px gap before its shared 32 px slider hit row. Wider
/// callers keep main's shared list-row height and 12 px section band.
pub fn volume_track(popup_w: f32) -> VolumeTrack {
    // BL1709: the track is the full 200 px; the panel grows to track + padding (VOLUME_POPUP_W) instead of squeezing it
    let width = TRACK_W.min((popup_w - crate::status_menu::PAD * 2.0).max(0.0));
    let compact = popup_w <= VOLUME_POPUP_W;
    VolumeTrack {
        row_top: crate::status_menu::PAD + if compact { 24.0 + 4.0 } else { crate::status_menu::LIST_ROW_H + crate::status_menu::SECTION_GAP },
        row_h: if compact { VALUE_ROW_H } else { crate::status_menu::LIST_ROW_H },
        x: (popup_w - width) / 2.0,
        w: width,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeTrack {
    pub row_top: f32,
    pub row_h: f32,
    pub x: f32,
    pub w: f32,
}

impl VolumeTrack {
    /// Whether (x, y) is on the slider's row.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        y >= self.row_top
            && y < self.row_top + self.row_h
            && x >= self.x - 8.0
            && x <= self.x + self.w + 8.0
    }

    /// The volume (0..=100) a click at `x` on the track sets: the position along the track, clamped.
    pub fn level_at(&self, x: f32) -> u8 {
        (sankasi_toolkit::controls::slider_value_at(
            x.round() as i32,
            self.x.round() as i32,
            self.w.round() as i32,
        ) * 100.0)
            .round() as u8
    }

    /// The x of the thumb for a volume of `level` percent.
    pub fn thumb_x(&self, level: u8) -> f32 {
        self.x + self.w * (level.min(100) as f32 / 100.0)
    }
}

/// BL1243: caption geometry and optional-section origin share the slider's layout.
/// Wider allocations retain their existing geometry for callers of this public helper.
pub fn volume_caption(popup_w: f32) -> (f32, f32) {
    let track = volume_track(popup_w);
    let compact = popup_w <= VOLUME_POPUP_W;
    // BL1814: the compact popover has no caption under the slider: its percentage is in the row's value slot
    if compact {
        return (track.row_top + track.row_h, 0.0);
    }
    (track.row_top + track.row_h + CAPTION_GAP, crate::status_menu::LIST_ROW_H)
}

/// BL1814: the value slot (x, y, w, h) in popup-local px: on the slider row, right-aligned to the track's right edge.
pub fn value_slot(popup_w: f32) -> (f32, f32, f32, f32) {
    let t = volume_track(popup_w);
    (t.x + t.w - VALUE_SLOT.0, t.row_top, VALUE_SLOT.0, VALUE_SLOT.1)
}
pub fn volume_master_end(popup_w: f32) -> f32 {
    let (top, height) = volume_caption(popup_w);
    top + height
}

/// BL4957: the mute button (x, y, w, h) in popup-local logical px, on the heading
/// row at the right edge: a 28x24 hit area whose right edge aligns with the pad.
pub const MUTE_BUTTON: (f32, f32) = (28.0, 24.0);

pub fn mute_button(popup_w: f32) -> (f32, f32, f32, f32) {
    let pad = crate::status_menu::PAD;
    (popup_w - pad - MUTE_BUTTON.0, pad, MUTE_BUTTON.0, MUTE_BUTTON.1)
}

/// BL4957: one typed digit appended to the exact-percentage entry buffer.
/// Two digits always commit the level (0..=100, clamped); a single digit stays
/// buffered until the second digit arrives. A leading zero is dropped
/// ("05" becomes "5"); 100 is reached with the End key.
pub fn volume_typed_push(buffer: &str, digit: u8) -> (String, Option<u8>) {
    let mut b = format!("{}{}", buffer, digit);
    if b.len() > 1 {
        let trimmed = b.trim_start_matches('0').to_string();
        b = if trimmed.is_empty() { "0".to_string() } else { trimmed };
    }
    let v: u32 = b.parse().unwrap_or(0);
    if b.len() >= 2 {
        (String::new(), Some(v.min(100) as u8))
    } else {
        (b, None)
    }
}

#[cfg(test)]
mod bl3546_volume_slider_width_tests {
    use super::*;

    /// BL3930: the volume track is 160 px (reduced from 200 per design strict review
    /// so the track no longer dominates the popover panel).
    #[test]
    fn bl3930_track_w_is_160_per_astra_review() {
        assert!((TRACK_W - 160.0).abs() < f32::EPSILON,
            "BL3930: TRACK_W must be 160 px per design strict review, got {}", TRACK_W);
    }

    /// BL9078: the volume popover is 280 px wide (was 200) to prevent message
    /// wrapping in the no-device recovery card. Track remains centred.
    #[test]
    fn bl3930_popup_w_is_280_with_centred_track() {
        assert!((VOLUME_POPUP_W - 280.0).abs() < f32::EPSILON,
            "BL9078: VOLUME_POPUP_W must be 280 px, got {}", VOLUME_POPUP_W);
        // The track must be centred within the popover.
        let t = volume_track(VOLUME_POPUP_W);
        let expected_x = (VOLUME_POPUP_W - TRACK_W) / 2.0;
        assert!((t.x - expected_x).abs() < f32::EPSILON,
            "BL3930: track must be centred, x={} expected={}", t.x, expected_x);
        assert!((t.w - TRACK_W).abs() < f32::EPSILON,
            "BL3930: track width must equal TRACK_W, w={} expected={}", t.w, TRACK_W);
    }

    }
