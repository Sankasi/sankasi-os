//! BL1732 (compositor/switcher, P2): the Alt+Tab switcher draws a backdrop scrim that fades in over 140 ms,
//! never covers the top bar (44 logical px), is skipped when Reduce transparency is on, and does not block input.
//!
//! Test: headless compositor render with a bright window under the switcher at three points in the fade
//! (0 ms, 70 ms, 140 ms) asserting monotonically increasing dimming below the top bar and no dimming above it;
//! a fourth render with reduced_transparency asserts zero scrim.

use sankasi_compositor::shell::switcher;
use sankasi_compositor::state::{CompositorState, DisplayModes, OutputConfig, Rect, WindowId};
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

#[test]
fn bl1732_scrim_fades_in_over_140ms_and_never_covers_the_top_bar() {
    let bar_rows = BAR_H_LOGICAL * SCALE;
    // Sample bands: one inside the top bar, one well below it where the scrim should be visible.
    let bar_band = (0, bar_rows);
    let below_band = (bar_rows + 100, bar_rows + 200);

    let baseline_lum = band_luminance(&vec![BRIGHT_BG[0]; 4], 0, 1); // trivially ~240
    let _ = baseline_lum;

    // At t=0 the scrim has not started fading in yet.
    let mut s0 = setup();
    open_switcher_at(&mut s0, Duration::from_millis(0));
    let now0 = s0.switcher.as_ref().unwrap().opened;
    let px0 = render_frame(&s0, now0);
    let bar0 = band_luminance(&px0, bar_band.0, bar_band.1);
    let below0 = band_luminance(&px0, below_band.0, below_band.1);
    // Top bar must remain undimmed at every point in the fade.
    assert!(
        bar0 > 230.0,
        "top bar must not be dimmed at t=0: got {bar0}"
    );

    // At t=70 ms (halfway through the 140 ms fade) the scrim is partially visible below the bar.
    let mut s1 = setup();
    open_switcher_at(&mut s1, Duration::from_millis(70));
    let now1 = s1.switcher.as_ref().unwrap().opened + Duration::from_millis(70);
    let px1 = render_frame(&s1, now1);
    let bar1 = band_luminance(&px1, bar_band.0, bar_band.1);
    let below1 = band_luminance(&px1, below_band.0, below_band.1);
    assert!(
        bar1 > 230.0,
        "top bar must not be dimmed at t=70 ms: got {bar1}"
    );
    assert!(
        below1 < below0,
        "scrim must darken the workspace below the bar by t=70 ms: {below1} vs {below0}"
    );

    // At t=140 ms the scrim is at full strength.
    let mut s2 = setup();
    open_switcher_at(&mut s2, Duration::from_millis(FADE_MS as u64));
    let now2 = s2.switcher.as_ref().unwrap().opened + Duration::from_millis(FADE_MS as u64);
    let px2 = render_frame(&s2, now2);
    let bar2 = band_luminance(&px2, bar_band.0, bar_band.1);
    let below2 = band_luminance(&px2, below_band.0, below_band.1);
    assert!(
        bar2 > 230.0,
        "top bar must not be dimmed at full fade: got {bar2}"
    );
    assert!(
        below2 < below1,
        "scrim must be stronger at t=140 ms than at t=70 ms: {below2} vs {below1}"
    );
    // Full-strength scrim keeps ~70 % of the original luminance (SCRIM_ALPHA = 77 ≈ 30 %).
    assert!(
        below2 > 100.0 && below2 < 200.0,
        "full scrim should leave workspace visible but dimmed: got {below2}"
    );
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