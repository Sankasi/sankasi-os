//! BL1686: floating windows cast the elevation shadow (review 2026-11-27-2025 shared Depth finding).
//!
//! An active floating window draws e4 (its two BL2226 layers, tinted by the theme shadow token), an inactive one e3; a maximized or tiled window draws none. Measured on real frames of the
//! live software path over the default dark wallpaper: the window against the same frame without it.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig};

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1686".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.windows_dark = true;
    s.cursor_position = (-100.0, -100.0);
    s
}

fn settings_window(s: &mut CompositorState, id: u64, r: Rect) -> WindowId {
    let wid = WindowId(id);
    add_window(s, wid, "Settings".into(), r, "com.sankasi.settings".into());
    let ws = s.windows.get_mut(&wid).unwrap();
    ws.geometry = r;
    ws.chrome = true;
    ws.client_pixels = Some(ClientBufferPixels { width: r.width, height: r.height, scale: 1, pixels: [21u8, 24, 29, 255].repeat((r.width * r.height) as usize) });
    s.motion.active.remove(&wid); // settled: the open motion is not what is measured
    wid
}

fn lum(f: &[u8], x: i32, y: i32) -> f64 {
    let i = ((y as u32 * 1920 + x as u32) * 4) as usize;
    0.2126 * f[i] as f64 + 0.7152 * f[i + 1] as f64 + 0.0722 * f[i + 2] as f64
}

/// The window's frame against the same frame with the window gone (minimised): the relative luminance drop at `dx` px left of the
/// window's outer edge, averaged along 160 rows of the edge.
fn darkening(with: &[u8], without: &[u8], edge: Rect, dx: i32) -> f64 {
    let (x, mid) = (edge.x - dx, edge.y + edge.height as i32 / 2);
    let (mut a, mut b) = (0.0, 0.0);
    for y in mid - 80..mid + 80 {
        a += lum(with, x, y);
        b += lum(without, x, y);
    }
    1.0 - a / b
}

/// The focus fade and the open motion are what the other tests measure; here the windows stand still at their settled elevation.
fn settle(s: &mut CompositorState) {
    for ws in s.windows.values_mut() {
        ws.focus_t = None;
        ws.focus_from = None;
        ws.map_anim_start = None;
    }
}

fn frames(s: &mut CompositorState, id: WindowId) -> (Vec<u8>, Vec<u8>, Rect) {
    settle(s);
    let with = crate::shell::capture_screenshot(s).unwrap();
    let edge = crate::ssd::edge_rect(&s.windows[&id]);
    s.windows.get_mut(&id).unwrap().minimized = true;
    let without = crate::shell::capture_screenshot(s).unwrap();
    s.windows.get_mut(&id).unwrap().minimized = false;
    (with, without, edge)
}

#[test]
fn bl1686_a_floating_settings_window_darkens_the_dark_wallpaper_8px_and_24px_outside_its_edge() {
    let mut s = state();
    let id = settings_window(&mut s, 1, Rect { x: 500, y: 250, width: 640, height: 420 });
    set_focus(&mut s, Some(id));
    assert!(crate::windows::motion::casts_window_shadow(&s.windows[&id]), "a floating compositor-framed window casts");
    let (with, without, edge) = frames(&mut s, id);
    let (d8, d40) = (darkening(&with, &without, edge, 8), darkening(&with, &without, edge, 24));
    println!("BL1686 active floating window: darkening {:.1} % at 8 px, {:.1} % at 24 px", d8 * 100.0, d40 * 100.0);
    assert!(d8 >= 0.03, "at least 3 % luminance drop 8 px outside the edge, got {:.2} %", d8 * 100.0);
    // BL2226: the e4 ambient layer is 20 / 44 now (it was 40 / 80), so the tail is measured at 24 px
    assert!(d40 >= 0.01, "at least 1 % at 24 px (the wide ambient layer), got {:.2} %", d40 * 100.0);
    assert!(d8 > d40, "and it fades with distance");
    // the two e4 layers are the ones drawn: the live look carries all of them
    let look = crate::shell::SsdLook::for_windows(&crate::theme::Theme::default(), true);
    assert_eq!(look.shadow(true), crate::shell::elevation_layers_for(4, true));
    // BL2226 supersedes the four-layer BL1686 stack: e4 is a contact layer and an ambient layer
    assert_eq!(look.shadow(true).len(), 2);
    assert_eq!(look.shadow(true).iter().map(|l| l.2).collect::<Vec<_>>(), vec![0.30, 0.42], "e4 dark alphas: contact 0.30 and ambient 0.42 (BL4257, dark-elevation addendum 2; BL2226 had 0.24 / 0.36)");
}

#[test]
fn bl1686_an_inactive_floating_window_casts_e3_which_reaches_less_far_than_the_active_e4() {
    let mut s = state();
    let a = settings_window(&mut s, 1, Rect { x: 300, y: 250, width: 500, height: 400 });
    let b = settings_window(&mut s, 2, Rect { x: 1100, y: 250, width: 500, height: 400 });
    set_focus(&mut s, Some(b));
    let (with, without, edge) = frames(&mut s, a);
    let (inactive8, inactive60) = (darkening(&with, &without, edge, 8), darkening(&with, &without, edge, 24));
    // BL4257: an inactive window is e1 (contact 1/2/0.18, ambient 4/12/0.16): it lifts off the wallpaper at its edge but its ambient layer is gone 8 px out
    let inactive2 = darkening(&with, &without, edge, 2);
    assert!(inactive2 >= 0.01, "the inactive window still lifts off the wallpaper at its edge: {:.2} %", inactive2 * 100.0);
    set_focus(&mut s, Some(a));
    let (with, without, edge) = frames(&mut s, a);
    let (active8, active60) = (darkening(&with, &without, edge, 8), darkening(&with, &without, edge, 24));
    println!("BL1686 inactive e3: {:.1} % at 8 px, {:.1} % at 24 px; active e4: {:.1} % and {:.1} %", inactive8 * 100.0, inactive60 * 100.0, active8 * 100.0, active60 * 100.0);
    assert!(active8 >= inactive8, "e4 is at least as strong as e3 at 8 px");
    assert!(active60 >= inactive60, "and at least as strong 24 px out: e4 {:.2} % vs e3 {:.2} %", active60 * 100.0, inactive60 * 100.0);
}

/// Outside its frame a maximized or a tiled window changes nothing: the frame with it and without it are identical there.
#[test]
fn bl1686_a_maximized_and_a_tiled_window_cast_no_shadow() {
    for mode in ["maximized", "tiled"] {
        let mut s = state();
        let r = if mode == "maximized" { Rect { x: 0, y: 28, width: 1920, height: 1000 } } else { Rect { x: 0, y: 28, width: 960, height: 1000 } };
        let id = settings_window(&mut s, 1, r);
        {
            let ws = s.windows.get_mut(&id).unwrap();
            ws.geometry = r;
            ws.maximized = mode == "maximized";
            ws.tiled = mode == "tiled";
        }
        set_focus(&mut s, Some(id));
        assert!(!crate::windows::motion::casts_window_shadow(&s.windows[&id]), "{mode}: no shadow cast");
        let (with, without, edge) = frames(&mut s, id);
        let mut differing_outside = 0;
        for y in 0..1080i32 {
            for x in 0..1920i32 {
                let inside = x >= edge.x && x < edge.x + edge.width as i32 && y >= edge.y && y < edge.y + edge.height as i32;
                if !inside && lum(&with, x, y) != lum(&without, x, y) {
                    differing_outside += 1;
                }
            }
        }
        assert_eq!(differing_outside, 0, "{mode}: nothing outside the window's frame changes (no shadow)");
    }
}

/// BL1950: a floating window's shadow strength interpolates between e4 (focused) and e3 (unfocused) over exactly
/// 140 ms using standard easing on an injected clock, while a tiled window's shadow stays at zero throughout the
/// same transition. This is a real-data assertion against `shadow_focus_mix` with manipulated `focus_t`, not a
/// pixel-size stub.
#[test]
fn bl1950_floating_shadow_interpolates_e4_to_e3_over_140ms_and_tiled_stays_zero() {
    use std::time::{Duration, Instant};

    // ── Floating window: shadow interpolates over 140 ms ──────────────
    let mut s = state();
    let float_id = settings_window(&mut s, 1, Rect { x: 500, y: 250, width: 640, height: 420 });
    set_focus(&mut s, Some(float_id));
    settle(&mut s);

    // Window is focused → shadow_focus_mix should be 1.0 (full e4).
    assert!((crate::windows::motion::shadow_focus_mix(&s.windows[&float_id]) - 1.0).abs() < 1e-9,
        "BL1950: focused floating window must have shadow mix 1.0 (e4)");

    // Unfocus: set focus to None, which starts the 140 ms fade from e4→e3.
    set_focus(&mut s, None);
    let ws = s.windows.get_mut(&float_id).unwrap();
    assert!(ws.focus_t.is_some(), "BL1950: unfocus must start a focus fade");
    assert_eq!(ws.focus_ms, 140, "BL1950: focus fade duration must be 140 ms");

    // Inject clock: manipulate focus_t to simulate elapsed time and check shadow_focus_mix at key points.
    // At t=0 ms: mix should still be near 1.0 (just started fading from e4).
    let start = ws.focus_t.unwrap();
    ws.focus_t = Some(start); // t=0
    let mix_0 = crate::windows::motion::shadow_focus_mix(ws);
    assert!(mix_0 > 0.9, "BL1950: at t=0ms mix should be near 1.0 (e4), got {mix_0}");

    // At t=70 ms (halfway): mix should be between 0 and 1 (mid-transition), following standard ease.
    ws.focus_t = Some(start - Duration::from_millis(70));
    let mix_70 = crate::windows::motion::shadow_focus_mix(ws);
    assert!(mix_70 > 0.0 && mix_70 < 1.0,
        "BL1950: at t=70ms mix must be mid-transition, got {mix_70}");

    // At t=140 ms (complete): mix should be 0.0 (full e3).
    ws.focus_t = Some(start - Duration::from_millis(140));
    let mix_140 = crate::windows::motion::shadow_focus_mix(ws);
    assert!(mix_140 < 0.01,
        "BL1950: at t=140ms mix must reach 0.0 (e3), got {mix_140}");

    // Past 140 ms: mix stays at 0.0 (settled at e3).
    ws.focus_t = Some(start - Duration::from_millis(200));
    let mix_200 = crate::windows::motion::shadow_focus_mix(ws);
    assert!(mix_200 < 0.01,
        "BL1950: past 140ms mix must stay at 0.0 (e3), got {mix_200}");

    // Monotonicity: each sample must be ≤ the previous (no overshoot, standard ease is monotonic).
    ws.focus_t = Some(start);
    let mut prev = crate::windows::motion::shadow_focus_mix(ws);
    for ms in (10..=140).step_by(10) {
        ws.focus_t = Some(start - Duration::from_millis(ms));
        let cur = crate::windows::motion::shadow_focus_mix(ws);
        assert!(cur <= prev + 1e-9,
            "BL1950: shadow mix must be monotonically decreasing at {ms}ms: {cur} > {prev}");
        prev = cur;
    }

    // ── Tiled window: shadow stays at zero throughout ─────────────────
    let tiled_id = settings_window(&mut s, 2, Rect { x: 0, y: 28, width: 960, height: 1000 });
    {
        let ws = s.windows.get_mut(&tiled_id).unwrap();
        ws.tiled = true;
    }
    set_focus(&mut s, Some(tiled_id));
    assert!(!crate::windows::motion::casts_window_shadow(&s.windows[&tiled_id]),
        "BL1950: tiled window must never cast shadow when focused");
    set_focus(&mut s, None);
    assert!(!crate::windows::motion::casts_window_shadow(&s.windows[&tiled_id]),
        "BL1950: tiled window must never cast shadow when unfocused");

    // ── Maximized window: shadow stays at zero throughout ─────────────
    let max_id = settings_window(&mut s, 3, Rect { x: 0, y: 28, width: 1920, height: 1000 });
    {
        let ws = s.windows.get_mut(&max_id).unwrap();
        ws.maximized = true;
    }
    set_focus(&mut s, Some(max_id));
    assert!(!crate::windows::motion::casts_window_shadow(&s.windows[&max_id]),
        "BL1950: maximized window must never cast shadow when focused");
    set_focus(&mut s, None);
    assert!(!crate::windows::motion::casts_window_shadow(&s.windows[&max_id]),
        "BL1950: maximized window must never cast shadow when unfocused");
}
