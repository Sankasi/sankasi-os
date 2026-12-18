//! Shared status-menu container geometry (look-and-feel §2 / BL1361).
/// Common logical width for Wi-Fi, volume, power, user and date popups.
/// BL5289 (loop #14): widened from 320 to 360 so interface details (IP, speed,
/// device name) and Link/Local/Internet capsule labels do not overflow horizontally.
// BL5289 (loop #18): widened from 420 to 440 px so capsule text and
// interface metadata are no longer densely packed at any scale.
pub const WIDTH: u32 = 440;
/// BL3935: notification centre panel width (≥400 log px per design defect-hunt review).
/// Wider than other status popups to fit group name + preview + count + disclosure + actions.
pub const NOTIF_PANEL_W: u32 = 400;
/// space.4, the content inset on each side of the container.
pub const PAD: f32 = 16.0;
/// Inter-section band, including its centred one-pixel hairline.
pub const SECTION_GAP: f32 = 12.0;

/// §2.4 status toggles are smaller than app/Settings switches (§7).
/// look-and-feel section 2.4 (and network-flows.md, screen-recording.md): 36 px rows, a 36 x 20 track, a 16 px thumb. BL3079's 48 x 28 broke
/// the spec (coordinator ruling 30 Nov, BL3213).
pub const TOGGLE_ROW_H: f32 = 36.0;
pub const TOGGLE_W: f32 = 38.0;
pub const TOGGLE_H: f32 = 22.0;
pub const TOGGLE_THUMB: f32 = 18.0;
pub fn toggle_rect(x: f32, y: f32, width: f32) -> (f32, f32, f32, f32) {
    (
        x + width - TOGGLE_W,
        y + (TOGGLE_ROW_H - TOGGLE_H) / 2.0,
        TOGGLE_W,
        TOGGLE_H,
    )
}

/// App-menu/network/session list rows are distinct from the 36px toggle row.
pub const LIST_ROW_H: f32 = 32.0;
/// BL3325: the pitch of a list row: its height plus a 2 px gap, so Wi-Fi network rows,
/// user session rows and battery profiles share one pitch, not per-menu literals.
pub const LIST_ROW_PITCH: f32 = LIST_ROW_H + 2.0;
