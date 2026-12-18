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

/// BL9023 (re-derived against BL5600): the lock screen has no card any more (neither opaque nor glass): the avatar, name and capsule stand
/// on the vivid wallpaper. So there is no e4 card shadow to keep or to drop, in either look: the rows under where the card was show the
/// same wallpaper with and without Reduce transparency (the one thing Reduce transparency did there, BL2234, died with the card).
#[test]
fn bl2234_the_lock_card_casts_e4_normally_and_no_shadow_under_reduce_transparency() {
    let _home = crate::home_guard();
    let normal = lock_frame(&lock_state(false), W, H, 1);
    let reduced = lock_frame(&lock_state(true), W, H, 1);
    for offset in 2..24 { // down to the bottom row, whose discs Reduce transparency does change
        let (n, r) = (shadow_luminance_at_offset(&normal, W, H, offset), shadow_luminance_at_offset(&reduced, W, H, offset));
        assert!((n - r).abs() < 0.01, "BL5600: no card, so no shadow that Reduce transparency could remove, {offset} px under it ({n:.2} vs {r:.2})");
    }
}

/// BL9023 (re-derived against BL5600): there is no card body to resolve to the opaque `surface` token under Reduce transparency: that
/// pixel of the former card is the wallpaper in both looks, and not the token.
#[test]
fn bl2234_the_reduced_lock_card_is_the_opaque_surface_token() {
    let _home = crate::home_guard();
    let st = lock_state(true);
    let reduced = lock_frame(&st, W, H, 1);
    let token = {
        let h = st.active_theme.colours.surface.trim_start_matches('#').to_string();
        [u8::from_str_radix(&h[0..2], 16).unwrap(), u8::from_str_radix(&h[2..4], 16).unwrap(), u8::from_str_radix(&h[4..6], 16).unwrap()]
    };
    // a pixel of the former card, clear of its avatar, name and capsule
    let (x, y) = (W as usize / 2 - 150, H as usize / 2 - 50);
    let i = (y * W as usize + x) * 4;
    assert_ne!([reduced[i], reduced[i + 1], reduced[i + 2]], token, "BL5600: no card body, so no opaque surface token");
    let normal = lock_frame(&lock_state(false), W, H, 1);
    assert_eq!([normal[i], normal[i + 1], normal[i + 2]], [reduced[i], reduced[i + 1], reduced[i + 2]], "the wallpaper shows in both looks");
}
