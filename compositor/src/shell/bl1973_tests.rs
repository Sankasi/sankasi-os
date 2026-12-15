//! BL1973 (review 2026-11-28-0017, 24-switcher, top fix 6): the switcher's blurred backdrop is sampled from the composed scene, so
//! the vertical seam between two tiled windows is smoothed under the panel instead of showing a hard line.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, Rect, WindowId};

const W: u32 = 1280;
const H: u32 = 720;

fn luma(f: &[u8], x: u32, y: u32) -> f64 {
    let i = ((y * W + x) * 4) as usize;
    0.2126 * f[i] as f64 + 0.7152 * f[i + 1] as f64 + 0.0722 * f[i + 2] as f64
}

/// Two windows tiled side by side (left and right halves) with flat client pixels of the given grey, and the switcher open over them.
fn scene(left: u8, right: u8, switcher: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL1973".into(), physical_size: (W, H), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (W as f64 - 4.0, H as f64 - 4.0);
    for (id, x, grey) in [(1u64, 0i32, left), (2, (W / 2) as i32, right)] {
        crate::windows::add_window(&mut s, WindowId(id), format!("Tile {id}"), Rect { x, y: 40, width: W / 2, height: 640 }, "org.sankasi.files".into());
        let w = s.windows.get_mut(&WindowId(id)).unwrap();
        w.map_anim_start = None;
        w.map_anim_ms = 0;
        w.client_pixels = Some(ClientBufferPixels { width: W / 2, height: 640, scale: 1, pixels: [grey, grey, grey, 255].repeat((W / 2 * 640) as usize) });
        w.tiled = true;
        crate::windows::set_focus(&mut s, Some(WindowId(id)));
    }
    if switcher {
        crate::windows::switcher_step(&mut s, false, false);
    }
    s
}

/// |luma(x0 + d) - luma(x0 - d)| on row `y`.
fn step(f: &[u8], x0: u32, d: u32, y: u32) -> f64 {
    (luma(f, x0 + d, y) - luma(f, x0 - d, y)).abs()
}

#[test]
fn bl1973_the_seam_between_two_tiled_windows_is_smoothed_under_the_switcher_panel() {
    let st = scene(40, 200, true);
    let with = capture_without_remote_bar(&st).unwrap();
    // BL5613: the panel comes from the ACTUAL switcher layout (same-app windows group
    // into one tile, whose single-item padding is tighter), not a hypothetical 2-tile row.
    let sw = st.switcher.as_ref().expect("switcher open");
    let (panel, _, _) = switcher::layout_state(&st, sw, W, H);
    let seam = W / 2;
    assert!(panel.x < seam as i32 - 80 && panel.x + panel.width as i32 > seam as i32 + 80, "the panel crosses the seam: {panel:?}");
    // a row in the panel's top band, above the cards, and a row above the panel at the same height in the windows
    let (y_in, y_out) = (panel.y as u32 + 6, 120);
    assert!(y_out + 40 < panel.y as u32, "the outside row is clear of the panel and its shadow: {panel:?}");
    let d = 24;
    let outside = step(&with, seam, d, y_out);
    assert!(outside > 100.0, "outside the panel the seam is the windows' own step ({outside:.1})");
    let inside = step(&with, seam, d, y_in);
    // the stated fraction: the step across the seam inside the panel is at most 60 percent of the step outside it
    assert!(inside <= 0.6 * outside, "the seam is smoothed under the panel: step {inside:.1} inside vs {outside:.1} outside");
    // and the smoothing is a gradient, not a line: the pixels beside the seam change by at most a quarter of the step each pixel
    let max_adjacent = (seam - d..seam + d).map(|x| (luma(&with, x + 1, y_in) - luma(&with, x, y_in)).abs()).fold(0.0, f64::max);
    assert!(max_adjacent <= 0.25 * outside, "no hard line inside the panel: largest pixel-to-pixel change {max_adjacent:.1}");
}

#[test]
fn bl1973_the_panels_text_is_the_same_over_a_seam_as_over_a_plain_backdrop() {
    let st = scene(40, 200, true);
    let seam = capture_without_remote_bar(&st).unwrap();
    let plain = capture_without_remote_bar(&scene(40, 40, true)).unwrap();
    // BL5613: the panel comes from the ACTUAL switcher layout (same-app windows group
    // into one tile, whose single-item padding is tighter), not a hypothetical 2-tile row.
    let sw = st.switcher.as_ref().expect("switcher open");
    let (panel, _, _) = switcher::layout_state(&st, sw, W, H);
    // the title and captions are light ink on the dark glass: count the pixels near the ink in the panel
    let ink = |f: &[u8]| {
        (panel.y as u32..(panel.y + panel.height as i32) as u32)
            .flat_map(|y| (panel.x as u32..panel.x as u32 + panel.width).map(move |x| (x, y)))
            .filter(|&(x, y)| luma(f, x, y) > 228.0)
            .count() as f64
    };
    let (a, b) = (ink(&seam), ink(&plain));
    assert!(b > 0.0, "the panel has text ink");
    assert!((a - b).abs() / b < 0.02, "text pixels unchanged by the backdrop: {a} vs {b}");
}
