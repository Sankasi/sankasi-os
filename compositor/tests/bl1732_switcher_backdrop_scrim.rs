//! BL1732 (compositor/switcher, P2): the Alt+Tab switcher's backdrop treatment.
//!
//! BL9273 (astra46/alt-tab-scrim-remove) removed the hard rectangular scrim entirely: the single e4 switcher
//! overlay (blur 48/52, sat 1.8/1.6, tint 0.40/0.40, rim_light 0.50, radius 20 px) provides sufficient
//! visual separation without a separate dimming layer. `scrim_workspace_at` is now a no-op.
//!
//! Tests verify: (1) no workspace dimming occurs at any point (the old scrim is gone); (2) Reduce transparency
//! still skips all backdrop effects; (3) the overlay's interactive region is unchanged regardless of backdrop state.

use sankasi_compositor::shell::switcher;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use std::time::{Duration, Instant};

const W: u32 = 1920;
const H: u32 = 1080;
const SCALE: u32 = 1;
const BAR_H_LOGICAL: u32 = 44;
const FADE_MS: u128 = switcher::SCRIM_FADE_MS;
const BRIGHT_BG: [u8; 4] = [240, 240, 240, 255];

fn setup() -> CompositorState {
    let out = OutputConfig {
        name: "HEADLESS-1".to_string(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    // A bright window filling most of the screen so the scrim's dimming is measurable.
    windows::add_window(
        &mut state,
        WindowId(1),
        "Bright App".to_string(),
        Rect { x: 100, y: 60, width: 1720, height: 960 },
        "com.test.bright".to_string(),
    );
    windows::activate(&mut state, WindowId(1));
    state
}

fn open_switcher_at(state: &mut CompositorState, age: Duration) {
    windows::switcher_step(state, false, false);
    assert!(state.switcher.is_some(), "switcher must be open");
    // Backdate the opened timestamp so the scrim thinks it has been open for `age`.
    state.switcher.as_mut().unwrap().opened = Instant::now() - age;
}

/// Render the CPU frame through the same path the live compositor uses: wallpaper + windows + scrim_workspace + switcher overlay.
/// `now` is the reference time for the scrim fade, so tests can control progress deterministically.
fn render_frame(state: &CompositorState, now: Instant) -> Vec<u8> {
    let mut pixels = vec![BRIGHT_BG[0]; (W * H * 4) as usize];
    // Fill RGBA properly.
    for px in pixels.chunks_exact_mut(4) {
        px.copy_from_slice(&BRIGHT_BG);
    }
    switcher::scrim_workspace_at(&mut pixels, state, now);
    switcher::draw(&mut pixels, W, H, state, SCALE);
    pixels
}

/// Average luminance of a horizontal band of rows.
fn band_luminance(pixels: &[u8], y_start: u32, y_end: u32) -> f64 {
    let mut sum = 0.0f64;
    let mut n = 0u64;
    for y in y_start..y_end.min(H) {
        for x in (0..W).step_by(4) {
            let idx = ((y * W + x) * 4) as usize;
            if idx + 2 >= pixels.len() {
                continue;
            }
            let r = pixels[idx] as f64;
            let g = pixels[idx + 1] as f64;
            let b = pixels[idx + 2] as f64;
            sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { sum / n as f64 }
}

/// BL9273 removed the hard rectangular scrim: `scrim_workspace_at` is a no-op and the e4 overlay provides
/// separation. This test verifies that no workspace dimming occurs at any point during what was previously
/// the 140 ms fade — the workspace below the top bar stays at full brightness throughout.
#[test]
fn bl1732_no_workspace_scrim_after_bl9273_removal() {
    let bar_rows = BAR_H_LOGICAL * SCALE;
    let below_band = (bar_rows + 100, bar_rows + 200);

    // At t=0, t=70 ms and t=140 ms the workspace must remain undimmed (no scrim layer exists).
    for age_ms in [0u64, 70, FADE_MS as u64] {
        let mut state = setup();
        open_switcher_at(&mut state, Duration::from_millis(age_ms));
        let now = state.switcher.as_ref().unwrap().opened + Duration::from_millis(age_ms);
        let pixels = render_frame(&state, now);
        let below = band_luminance(&pixels, below_band.0, below_band.1);
        assert!(
            below > 230.0,
            "BL9273: no workspace scrim at t={age_ms} ms, expected >230 got {below}"
        );
    }
}

#[test]
fn bl1732_reduce_transparency_skips_the_scrim_entirely() {
    let bar_rows = BAR_H_LOGICAL * SCALE;
    let below_band = (bar_rows + 100, bar_rows + 200);

    let mut state = setup();
    state.display_modes.reduced_transparency = true;
    open_switcher_at(&mut state, Duration::from_millis(FADE_MS as u64));
    let now = state.switcher.as_ref().unwrap().opened + Duration::from_millis(FADE_MS as u64);
    let pixels = render_frame(&state, now);
    let below = band_luminance(&pixels, below_band.0, below_band.1);
    // With reduce transparency on, the workspace below the bar must remain at full brightness — no scrim at all.
    assert!(
        below > 230.0,
        "reduce transparency must skip the scrim entirely: got {below}"
    );
}

#[test]
fn bl1732_scrim_does_not_block_input_regions() {
    // The scrim is purely visual: it does not add hit targets or change the switcher's input geometry.
    // Verify that the overlay rect (the interactive region) is unchanged whether the scrim is drawn or not.
    let mut state_with = setup();
    open_switcher_at(&mut state_with, Duration::from_millis(FADE_MS as u64));
    let rect_with = switcher::overlay_rect(&state_with, W, H, SCALE);

    let mut state_without = setup();
    state_without.display_modes.reduced_transparency = true;
    open_switcher_at(&mut state_without, Duration::from_millis(FADE_MS as u64));
    let rect_without = switcher::overlay_rect(&state_without, W, H, SCALE);

    assert_eq!(
        rect_with, rect_without,
        "scrim presence must not alter the switcher's interactive region"
    );
}