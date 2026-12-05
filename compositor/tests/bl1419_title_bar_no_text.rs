//! BL1419: Window title bar must not display app name (WN1 rule).
//! Headless render test asserts the SSD title bar region contains no text
//! glyphs by verifying that pixels in the title area are uniform (no glyph
//! edges) regardless of what app name or window title is set.

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::{shell, windows};

fn setup_headless() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL1419-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// BL1419: the title bar centre region (right of traffic-light buttons, left of
/// toolbar/tabs) must contain no text glyphs. This is verified by rendering two
/// windows with drastically different titles and app names, then asserting that
/// the title bar pixels in the text-free zone are byte-identical — proving no
/// title or app name text is rendered into the SSD chrome.
#[test]
fn bl1419_title_bar_renders_no_app_name_or_window_title_text() {
    let render_titlebar = |title: &str, app_id: &str| -> Vec<u8> {
        let mut state = setup_headless();
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            title.to_string(),
            Rect { x: 200, y: 200, width: 800, height: 600 },
            app_id.to_string(),
        );
        windows::set_focus(&mut state, Some(id));
        let pixels = shell::compose_below(&state, 1).expect("compose_below must succeed");
        let w = state.output.logical_size().0 as usize;
        let tb = sankasi_compositor::ssd::titlebar_rect(&state.windows[&id]);

        // Extract the title bar strip pixels.
        let mut rows = Vec::new();
        for y in tb.y..tb.y + tb.height as i32 {
            let from = (y as usize * w + tb.x as usize) * 4;
            rows.extend_from_slice(&pixels[from..from + tb.width as usize * 4]);
        }
        rows
    };

    // Two windows with maximally different titles and app IDs.
    let short = render_titlebar("A", "com.test.a");
    let long = render_titlebar(
        "Extremely Long Distinctive Window Title That Would Overflow",
        "com.test.totally.different.application.name",
    );

    assert_eq!(short.len(), long.len(), "BL1419: title bar strip sizes must match");
    assert_eq!(short.len(), 800 * 28 * 4, "BL1419: title bar is 800×28 px at scale 1");

    // Compare the region right of the traffic-light buttons (x > 120) where
    // title text would appear if WN1 were violated. Tabs and toolbar content
    // may differ, but the plain title area must be identical.
    let row_bytes = 800 * 4;
    let text_zone_start = 120 * 4; // past buttons + icon chip
    let mut diffs = 0usize;
    for y in 0..28u32 {
        let row_off = y as usize * row_bytes;
        let a = &short[row_off + text_zone_start..row_off + row_bytes];
        let b = &long[row_off + text_zone_start..row_off + row_bytes];
        if a != b {
            diffs += 1;
        }
    }
    assert_eq!(
        diffs, 0,
        "BL1419: {} title bar rows differ between short and long titles — \
         app name or window title text is being rendered in the SSD chrome",
        diffs
    );
}

/// BL1419: the unified_title field is None for every window, proving the SSD
/// paint code never draws title text. This is a behavioural check on the
/// compositor state that complements the pixel-level test above.
#[test]
fn bl1419_unified_title_is_none_for_all_windows() {
    let mut state = setup_headless();
    for id in 1..=5u64 {
        windows::add_window(
            &mut state,
            WindowId(id),
            format!("Test Window {id} With A Long Title"),
            Rect {
                x: 50 * id as i32,
                y: 50 * id as i32,
                width: 800,
                height: 600,
            },
            format!("com.test.app{id}"),
        );
    }
    for (wid, ws) in &state.windows {
        assert!(
            ws.unified_title.is_none(),
            "BL1419: window {:?} unified_title must be None (WN1: no title in SSD), got {:?}",
            wid,
            ws.unified_title
        );
    }
}

/// BL1419: the title bar centre region has near-zero pixel variance, proving
/// no anti-aliased text glyphs are present. Text rendering produces gradient
/// pixels at glyph edges; a blank glass title bar has uniform tint colour.
#[test]
fn bl1419_title_bar_centre_has_no_glyph_edge_pixels() {
    let mut state = setup_headless();
    let id = WindowId(1);
    windows::add_window(
        &mut state,
        id,
        "DistinctiveTitleForGlyphTest".to_string(),
        Rect { x: 200, y: 200, width: 800, height: 600 },
        "com.test.glyphcheck".to_string(),
    );
    windows::set_focus(&mut state, Some(id));
    let pixels = shell::compose_below(&state, 1).expect("compose_below must succeed");
    let w = state.output.logical_size().0 as u32;
    let tb = sankasi_compositor::ssd::titlebar_rect(&state.windows[&id]);

    // Sample the centre title zone: x in [200..600], full title bar height.
    let x_start = 200u32;
    let x_end = 600u32.min(tb.x as u32 + tb.width);
    let y_start = tb.y.max(0) as u32;
    let y_end = (tb.y + tb.height as i32).min(1080) as u32;

    // Compute mean RGB and variance in this zone.
    let mut sum_r = 0u64;
    let mut sum_g = 0u64;
    let mut sum_b = 0u64;
    let mut count = 0u64;
    for y in y_start..y_end {
        for x in x_start..x_end {
            let idx = ((y * w + x) * 4) as usize;
            if idx + 2 < pixels.len() {
                sum_r += pixels[idx] as u64;
                sum_g += pixels[idx + 1] as u64;
                sum_b += pixels[idx + 2] as u64;
                count += 1;
            }
        }
    }
    assert!(count > 0, "BL1419: must sample at least one pixel in title zone");
    let mean_r = sum_r / count;
    let mean_g = sum_g / count;
    let mean_b = sum_b / count;

    // Compute variance (sum of squared deviations).
    let mut var_sum = 0u64;
    for y in y_start..y_end {
        for x in x_start..x_end {
            let idx = ((y * w + x) * 4) as usize;
            if idx + 2 < pixels.len() {
                let dr = pixels[idx] as i64 - mean_r as i64;
                let dg = pixels[idx + 1] as i64 - mean_g as i64;
                let db = pixels[idx + 2] as i64 - mean_b as i64;
                var_sum += (dr * dr + dg * dg + db * db) as u64;
            }
        }
    }
    let variance = var_sum / count;

    // Anti-aliased text glyphs produce variance > 100 due to edge gradients.
    // A uniform glass tint has variance < 10. Allow up to 50 for compression
    // artefacts and subpixel rounding, but anything above 100 indicates text.
    assert!(
        variance < 100,
        "BL1419: title bar centre variance={} suggests text glyphs present (expected <100 for blank glass)",
        variance
    );
}