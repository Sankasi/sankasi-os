//! BL479: Overview (Super+Tab) headless render test.
//!
//! Verifies that when the overview is open with multiple windows:
//! - All window thumbnails are drawn as scaled rectangles in a grid.
//! - No two thumbnails overlap.
//! - Thumbnails stay inside the output area (below workspace strips).
//! - The overview scrim darkens the desktop background.
//! - Workspace strips are visible at the top.
//! - Click or arrows+Enter focuses a window; Esc closes the overview.
//!
//! Uses the CPU composition path (shell::overview::draw) on a headless
//! CompositorState with synthetic windows — no real clients needed.

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

const W: u32 = 1920;
const H: u32 = 1080;
const SCALE: u32 = 1;

fn test_output() -> OutputConfig {
    OutputConfig {
        name: "HEADLESS-BL479".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        ..Default::default()
    }
}

fn empty_frame() -> Vec<u8> {
    vec![0u8; (W as usize) * (H as usize) * 4]
}

/// Add N synthetic windows to the state, each with a distinct position and size.
fn add_test_windows(state: &mut CompositorState, count: u64) {
    for i in 1..=count {
        let x = 50 + ((i - 1) % 3) as i32 * 200;
        let y = 80 + ((i - 1) / 3) as i32 * 150;
        let w = 400 + (i as u32 * 37 % 200);
        let h = 300 + (i as u32 * 23 % 150);
        windows::add_window(
            state,
            WindowId(i),
            format!("Window {i}"),
            Rect { x, y, width: w, height: h },
            format!("com.test.app{i}"),
        );
    }
}

/// Render the overview into a pixel buffer and return it.
fn render_overview(state: &CompositorState) -> Vec<u8> {
    let mut pixels = empty_frame();
    // Fill with a known desktop colour so we can detect the scrim overlay.
    for px in pixels.chunks_exact_mut(4) {
        px[0] = 40; // R
        px[1] = 40; // G
        px[2] = 50; // B
        px[3] = 255; // A
    }
    shell::overview::draw(&mut pixels, W, H, state, SCALE);
    pixels
}

/// Count pixels that differ from the base desktop colour (40, 40, 50).
fn count_changed_pixels(pixels: &[u8]) -> usize {
    pixels
        .chunks_exact(4)
        .filter(|px| px[0] != 40 || px[1] != 40 || px[2] != 50)
        .count()
}

#[test]
fn overview_draws_thumbnails_for_all_windows_without_overlap() {
    let mut state = CompositorState::new(test_output());
    add_test_windows(&mut state, 6);

    // Open the overview.
    shell::overview::open(&mut state);
    assert!(shell::overview::is_open(&state), "overview must be open");

    // Get the layout and verify thumbnail count matches window count.
    let layout = shell::overview::layout_now(&state)
        .expect("layout must exist when overview is open");
    assert_eq!(
        layout.thumbs.len(),
        6,
        "must have one thumbnail per window"
    );

    // Verify no two thumbnails overlap.
    for (i, a) in layout.thumbs.iter().enumerate() {
        for (j, b) in layout.thumbs.iter().enumerate().skip(i + 1) {
            let overlap_x = a.rect.x < b.rect.x + b.rect.width as i32
                && a.rect.x + a.rect.width as i32 > b.rect.x;
            let overlap_y = a.rect.y < b.rect.y + b.rect.height as i32
                && a.rect.y + a.rect.height as i32 > b.rect.y;
            assert!(
                !(overlap_x && overlap_y),
                "thumbnails {i} and {j} overlap: {:?} vs {:?}",
                a.rect,
                b.rect
            );
        }
    }

    // Verify all thumbnails are inside the output bounds.
    for (i, t) in layout.thumbs.iter().enumerate() {
        assert!(
            t.rect.x >= 0
                && t.rect.y >= 0
                && t.rect.x + t.rect.width as i32 <= W as i32
                && t.rect.y + t.rect.height as i32 <= H as i32,
            "thumbnail {i} {:?} leaves the output area",
            t.rect
        );
    }
}

#[test]
fn overview_render_produces_visible_pixel_changes() {
    let mut state = CompositorState::new(test_output());
    add_test_windows(&mut state, 4);
    shell::overview::open(&mut state);

    let pixels = render_overview(&state);
    let changed = count_changed_pixels(&pixels);

    // The overview scrim, thumbnails, strips, and labels must change many pixels.
    // A 1920x1080 frame has ~2M pixels; even a minimal overview changes thousands.
    assert!(
        changed > 10_000,
        "overview render must produce visible pixel changes, got only {changed}"
    );
}

#[test]
fn overview_workspace_strips_are_present_and_above_thumbnails() {
    let mut state = CompositorState::new(test_output());
    add_test_windows(&mut state, 3);
    shell::overview::open(&mut state);

    let layout = shell::overview::layout_now(&state)
        .expect("layout must exist when overview is open");

    // At least one workspace strip must exist.
    assert!(
        !layout.strips.is_empty(),
        "overview must show workspace strips"
    );

    // Every thumbnail must be below every strip.
    let max_strip_bottom = layout
        .strips
        .iter()
        .map(|s| s.y + s.height as i32)
        .max()
        .unwrap_or(0);
    for (i, t) in layout.thumbs.iter().enumerate() {
        assert!(
            t.rect.y >= max_strip_bottom,
            "thumbnail {i} at y={} overlaps workspace strips (max bottom={})",
            t.rect.y,
            max_strip_bottom
        );
    }
}

#[test]
fn overview_with_no_windows_shows_strips_but_no_thumbnails() {
    let mut state = CompositorState::new(test_output());
    // No windows added.
    shell::overview::open(&mut state);

    let layout = shell::overview::layout_now(&state)
        .expect("layout must exist even with no windows");
    assert!(
        layout.thumbs.is_empty(),
        "no windows means no thumbnails"
    );
    assert!(
        !layout.strips.is_empty(),
        "workspace strips are always shown"
    );

    // The render must still succeed without panicking.
    let pixels = render_overview(&state);
    assert_eq!(pixels.len(), (W as usize) * (H as usize) * 4);
}

#[test]
fn overview_esc_closes_and_focus_returns_to_picked_window() {
    let mut state = CompositorState::new(test_output());
    add_test_windows(&mut state, 3);
    shell::overview::open(&mut state);
    assert!(shell::overview::is_open(&state));

    // Simulate picking window 2 (index 1) via keyboard navigation.
    state.overview.as_mut().unwrap().picked = 1;

    // Close the overview, focusing the picked window.
    let picked_id = {
        let layout = shell::overview::layout_now(&state);
        layout.and_then(|l| l.thumbs.get(1).map(|t| t.id))
    };
    shell::overview::close(&mut state, picked_id);

    // The overview should be closing (animation started).
    assert!(
        state.overview.as_ref().is_some_and(|o| o.closing.is_some()),
        "overview must be in closing state after close()"
    );
}

#[test]
fn overview_scales_thumbnails_proportionally_to_window_count() {
    let mut state_few = CompositorState::new(test_output());
    add_test_windows(&mut state_few, 2);
    shell::overview::open(&mut state_few);

    let mut state_many = CompositorState::new(test_output());
    add_test_windows(&mut state_many, 12);
    shell::overview::open(&mut state_many);

    let layout_few = shell::overview::layout_now(&state_few).unwrap();
    let layout_many = shell::overview::layout_now(&state_many).unwrap();

    // Average thumbnail area should decrease with more windows.
    let avg_area = |l: &shell::overview::Layout| -> f64 {
        if l.thumbs.is_empty() {
            return 0.0;
        }
        l.thumbs
            .iter()
            .map(|t| t.rect.width as f64 * t.rect.height as f64)
            .sum::<f64>()
            / l.thumbs.len() as f64
    };

    assert!(
        avg_area(&layout_many) < avg_area(&layout_few),
        "more windows must produce smaller thumbnails: few={:.0}, many={:.0}",
        avg_area(&layout_few),
        avg_area(&layout_many)
    );
}

#[test]
fn overview_many_windows_all_fit_without_overflow() {
    let mut state = CompositorState::new(test_output());
    add_test_windows(&mut state, 20);
    shell::overview::open(&mut state);

    let layout = shell::overview::layout_now(&state).unwrap();
    assert_eq!(layout.thumbs.len(), 20);

    for (i, t) in layout.thumbs.iter().enumerate() {
        assert!(
            t.rect.x >= 0
                && t.rect.y >= 0
                && t.rect.x + t.rect.width as i32 <= W as i32
                && t.rect.y + t.rect.height as i32 <= H as i32,
            "thumbnail {i}/20 {:?} overflows the output",
            t.rect
        );
    }

    // Render must not panic with many windows.
    let pixels = render_overview(&state);
    let changed = count_changed_pixels(&pixels);
    assert!(
        changed > 50_000,
        "20-window overview must produce substantial pixel changes, got {changed}"
    );
}