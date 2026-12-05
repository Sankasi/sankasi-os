//! BL1949 (reconciled by BL2234): the lock card's elevation. BL1949 kept the card's shadow under Reduce transparency; BL2234 supersedes it
//! (depth-text-glass.md section 1.1, 1.4 and 4.4): under Reduce transparency the lock card draws no shadow and resolves to an opaque
//! surface token, while the normal look keeps its e4 shadow over the wallpaper.

use crate::state::{CompositorState, DisplayModes, OutputConfig, SessionLockState};
use crate::output::Transform;
use super::lock_frame;

const W: u32 = 1920;
const H: u32 = 1080;

fn out() -> OutputConfig {
    OutputConfig {
        name: "TEST-1".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: Transform::Normal,
    }
}

fn lock_state(reduced_transparency: bool) -> CompositorState {
    let mut st = CompositorState::new(out());
    st.active_user = "alice".to_string();
    st.session_lock_state = SessionLockState::Locked;
    st.display_modes = DisplayModes {
        reduced_motion: false,
        reduced_transparency,
        increased_contrast: false,
    };
    st
}

/// Sample a horizontal strip of pixels at a given y offset from the card bottom edge,
/// returning the average alpha-weighted luminance across the strip width.
/// The card is centred; we sample the bottom shadow region.
fn shadow_luminance_at_offset(px: &[u8], w: u32, h: u32, offset_px: i32) -> f64 {
    let cx = w as i32 / 2;
    let cy = h as i32 / 2;
    // Card bottom edge: cy - 62 + 356 (BL2716's 96 px avatar) = cy + 294 (at scale 1)
    let card_bottom = cy + 294;
    let sample_y = (card_bottom + offset_px).clamp(0, h as i32 - 1) as u32;
    let half_w = 100i32; // sample 200px wide strip centred on card
    let x0 = (cx - half_w).max(0) as u32;
    let x1 = (cx + half_w).min(w as i32) as u32;

    let mut sum = 0.0f64;
    let mut count = 0u32;
    for x in x0..x1 {
        let idx = (sample_y as usize * w as usize + x as usize) * 4;
        if idx + 3 < px.len() {
            let r = px[idx] as f64;
            let g = px[idx + 1] as f64;
            let b = px[idx + 2] as f64;
            // Luminance weighted average
            sum += 0.299 * r + 0.587 * g + 0.114 * b;
            count += 1;
        }
    }
    if count == 0 { 0.0 } else { sum / count as f64 }
}

/// Sample interior pixels of the card (well inside the shadow region).
fn interior_luminance(px: &[u8], w: u32, h: u32) -> f64 {
    let cx = w as i32 / 2;
    let cy = h as i32 / 2;
    // Card spans cy-62..cy+262 vertically, cx-170..cx+170 horizontally (at scale 1).
    // Sample the deep interior: 80px inset from each edge to avoid shadow bleed.
    let y0 = (cy - 62 + 80).max(0) as u32;
    let y1 = (cy + 262 - 80).min(h as i32) as u32;
    let x0 = (cx - 170 + 80).max(0) as u32;
    let x1 = (cx + 170 - 80).min(w as i32) as u32;

    let mut sum = 0.0f64;
    let mut count = 0u32;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = (y as usize * w as usize + x as usize) * 4;
            if idx + 3 < px.len() {
                let r = px[idx] as f64;
                let g = px[idx + 1] as f64;
                let b = px[idx + 2] as f64;
                sum += 0.299 * r + 0.587 * g + 0.114 * b;
                count += 1;
            }
        }
    }
    if count == 0 { 0.0 } else { sum / count as f64 }
}

/// BL2234: in the normal look the lock card casts its e4 shadow (darker at 8 px than far away); under Reduce transparency there is none
/// beyond a pixel outside the card edge.
#[test]
fn bl2234_the_lock_card_casts_e4_normally_and_no_shadow_under_reduce_transparency() {
    let normal = lock_frame(&lock_state(false), W, H, 1);
    let reduced = lock_frame(&lock_state(true), W, H, 1);
    let far_n = shadow_luminance_at_offset(&normal, W, H, 150);
    let far_r = shadow_luminance_at_offset(&reduced, W, H, 150);
    for offset in [8, 24] {
        let (n, r) = (shadow_luminance_at_offset(&normal, W, H, offset), shadow_luminance_at_offset(&reduced, W, H, offset));
        assert!(far_n - n > 0.5, "normal look: e4 darkens {offset} px under the card ({n:.2} vs far {far_n:.2})");
        assert!((far_r - r).abs() < 0.01, "Reduce transparency: no shadow {offset} px under the card ({r:.2} vs far {far_r:.2})");
    }
    // zero falloff on every row from 2 px to 60 px under the card
    for offset in 2..60 {
        let r = shadow_luminance_at_offset(&reduced, W, H, offset);
        assert!((far_r - r).abs() < 0.01, "no shadow row {offset} px under the reduced card");
    }
}

/// BL2234: under Reduce transparency the card interior is one opaque surface token (the theme's `surface`), the same on every pixel.
#[test]
fn bl2234_the_reduced_lock_card_is_the_opaque_surface_token() {
    let st = lock_state(true);
    let reduced = lock_frame(&st, W, H, 1);
    let want = {
        let c = &st.active_theme.colours.surface;
        let h = c.trim_start_matches('#');
        [u8::from_str_radix(&h[0..2], 16).unwrap(), u8::from_str_radix(&h[2..4], 16).unwrap(), u8::from_str_radix(&h[4..6], 16).unwrap()]
    };
    // a pixel of the card clear of its avatar, name and field
    let (x, y) = (W as usize / 2 - 150, H as usize / 2 - 50);
    let i = (y * W as usize + x) * 4;
    assert_eq!([reduced[i], reduced[i + 1], reduced[i + 2]], want, "the card body is the opaque surface token");
    assert_eq!(reduced[i + 3], 255);
    let normal = lock_frame(&lock_state(false), W, H, 1);
    assert_ne!([normal[i], normal[i + 1], normal[i + 2]], want, "the normal look is the glass, not the token");
}
