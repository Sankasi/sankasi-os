//! BL4750: window switcher overflow indicators — headless pixel test.
//!
//! With more open windows than fit the switcher row, the row scrolls and the
//! scrolled-out choices were invisible with no hint. The panel now marks each
//! cut-off side with an accent chevron so every window choice is visibly part
//! of the switcher; with everything fitting, no chevrons are drawn.

use sankasi_compositor::shell::switcher;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL4750-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

fn add_files_windows(state: &mut CompositorState, n: u64) {
    for id in 1..=n {
        windows::add_window(
            state,
            WindowId(id),
            format!("Folder {id}"),
            Rect { x: 50, y: 50, width: 400, height: 300 },
            "org.sankasi.files".into(),
        );
    }
}

/// Accent-ish pixels in a region: blue channel dominating red, alpha present.
fn accent_count(frame: &[u8], fw: u32, fh: u32, rx: i32, ry: i32, rw: i32, rh: i32) -> usize {
    let mut count = 0;
    for y in ry.max(0)..(ry + rh).min(fh as i32) {
        for x in rx.max(0)..(rx + rw).min(fw as i32) {
            let i = ((y as u32 * fw + x as u32) * 4) as usize;
            if i + 3 < frame.len() {
                let (r, g, b, a) = (frame[i] as i32, frame[i + 1] as i32, frame[i + 2] as i32, frame[i + 3] as i32);
                if a > 40 && b > 110 && b - r > 50 && b - g > 30 {
                    count += 1;
                }
            }
        }
    }
    count
}

fn draw_frame(state: &CompositorState) -> Vec<u8> {
    let (fw, fh) = (1920u32, 1080u32);
    let mut frame = vec![0u8; (fw * fh * 4) as usize];
    switcher::draw(&mut frame, fw, fh, state, 1);
    frame
}

#[test]
fn bl4750_overflow_sides_show_accent_chevrons_and_a_fitting_row_shows_none() {
    // Eight windows: BL9029 made the tile width follow the window's aspect (a 4:3 window's tile is 264 px, not 328), so six no longer overflow
    // 1920x1080's panel inner width; eight do, the row scrolls and the hidden sides must be marked.
    let mut state = headless_state();
    add_files_windows(&mut state, 8);
    windows::switcher_step(&mut state, false, false);
    assert!(state.switcher.is_some(), "BL4750: switcher must open");

    let (panel, cards, first) = switcher::layout_state(&state, state.switcher.as_ref().unwrap(), 1920, 1080);
    assert!(cards.len() < 8, "BL4750: eight 264px tiles must not all fit (shown {})", cards.len());
    assert_eq!(first, 0, "BL4750: index 0 shows the first tiles");
    let frame = draw_frame(&state);

    let _cy = panel.y as i32 + panel.height as i32 / 2;
    let band_h = panel.height as i32;
    let left = accent_count(&frame, 1920, 1080, panel.x as i32, panel.y as i32 + 4, 20, band_h - 8);
    let right_edge = (panel.x + panel.width as i32) - 20;
    let right = accent_count(&frame, 1920, 1080, right_edge, panel.y as i32 + 4, 20, band_h - 8);
    assert!(right > 10, "BL4750: a hidden right side must show an accent chevron (found {right} accent px)");
    assert_eq!(left, 0, "BL4750: no tiles hidden on the left at index 0 — no chevron there (found {left})");

    // Move the selection to the last window: now the left side is cut off.
    // the opening step lands on index 1; six more reach index 7
    for _ in 0..6 {
        windows::switcher_step(&mut state, false, false);
    }
    assert_eq!(state.switcher.as_ref().unwrap().index, 7);
    // the panel of the scrolled row (the tiles shown now)
    let (panel, _, _) = switcher::layout_state(&state, state.switcher.as_ref().unwrap(), 1920, 1080);
    let frame = draw_frame(&state);
    let left = accent_count(&frame, 1920, 1080, panel.x as i32, panel.y as i32 + 4, 20, band_h - 8);
    assert!(left > 10, "BL4750: a hidden left side must show an accent chevron (found {left} accent px)");

    // Two windows fit fully: neither side may carry a chevron.
    let mut state = headless_state();
    add_files_windows(&mut state, 2);
    windows::switcher_step(&mut state, false, false);
    let (panel, cards, _) = switcher::layout_state(&state, state.switcher.as_ref().unwrap(), 1920, 1080);
    assert_eq!(cards.len(), 2, "BL4750: two tiles fit");
    let frame = draw_frame(&state);
    let band_h = panel.height as i32;
    let left = accent_count(&frame, 1920, 1080, panel.x as i32, panel.y as i32 + 4, 20, band_h - 8);
    let right_edge = (panel.x + panel.width as i32) - 20;
    let right = accent_count(&frame, 1920, 1080, right_edge, panel.y as i32 + 4, 20, band_h - 8);
    assert_eq!(left, 0, "BL4750: fitting row must show no chevrons (left {left})");
    assert_eq!(right, 0, "BL4750: fitting row must show no chevrons (right {right})");
}
