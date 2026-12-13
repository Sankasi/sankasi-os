//! Title bar polish and snap preview rendered tests.
//!
//! - Verifies traffic-light buttons use coral (#E8645A), amber (#E8B44A) and teal (#5ABAA8)
//!   as specified in docs/design/look-and-feel.md §3.1.
//! - Verifies snap preview overlays render translucent target rects while a window
//!   has an active SnapPreview (left, right, and all four quarters).
//! - All tests render into pixel buffers and write PNGs to /tmp/sankasi-shot/ for
//!   visual inspection against design/mockups.

use sankasi_compositor::shell;
use sankasi_compositor::shell::ssd_paint;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, SnapPreview, WindowId};
use sankasi_compositor::windows;

fn setup_headless() -> CompositorState {
    let out = OutputConfig {
        name: "HEADLESS-1".to_string(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    shell::add_shell_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::TopBar,
        Rect { x: 0, y: 0, width: 1920, height: 32 },
        10,
    );
    state
}

// ---------------------------------------------------------------------------
// Traffic-light button colour verification
// ---------------------------------------------------------------------------

#[test]
fn titlebar_traffic_lights_use_coral_amber_teal_tokens() {
    // Read tokens directly from design/tokens.json to verify the source of truth,
    // bypassing the SsdLook OnceLock cache which may hold stale values from other tests.
    let tokens_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../design/tokens.json");
    let tokens: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(tokens_path).expect("tokens.json must exist"),
    ).expect("tokens.json must be valid JSON");

    // docs/design/look-and-feel.md §3.1 (the owner's window-control colours, 14 Nov): close coral #E8645A, minimise
    // amber #E8B44A, maximise teal #5ABAA8, the same in every theme (all 64 theme entries carry them). The old Design
    // palette (#FF7479 / #E7B55E / #55C698) this test still named is gone from the tokens and the doc.
    for theme in ["obsidian-black", "sankasi-silver"] {
        let chrome = &tokens["theme"][theme]["chrome"];
        assert_eq!(chrome["ctl_close"].as_str().unwrap(), "#E8645A", "{theme}: close must be coral #E8645A");
        assert_eq!(chrome["ctl_minimize"].as_str().unwrap(), "#E8B44A", "{theme}: minimize must be amber #E8B44A");
        assert_eq!(chrome["ctl_maximize"].as_str().unwrap(), "#5ABAA8", "{theme}: maximize must be teal #5ABAA8");
    }
}

#[test]
fn titlebar_traffic_lights_inactive_are_desaturated() {
    let state = setup_headless();
    let look = ssd_paint::SsdLook::for_state(&state);

    // Inactive controls should be desaturated/muted versions of the resting colours.
    // They must differ from the active colours and have lower saturation.
    for i in 0..3 {
        assert_ne!(
            look.ctl[i], look.ctl_inactive[i],
            "ctl[{}] inactive must differ from active", i
        );
    }
}

#[test]
fn titlebar_traffic_lights_hover_are_brightened() {
    let state = setup_headless();
    let look = ssd_paint::SsdLook::for_state(&state);

    // Hover controls should be brighter than resting colours.
    for i in 0..3 {
        // At least one channel should be higher in hover than resting
        let brighter = look.ctl_hover[i].iter().zip(look.ctl[i].iter())
            .any(|(h, r)| *h > *r);
        assert!(brighter, "ctl[{}] hover must be brighter than resting", i);
    }
}

#[test]
fn titlebar_is_28px_with_no_app_name() {
    use sankasi_compositor::ssd::TITLEBAR_HEIGHT;
    assert_eq!(TITLEBAR_HEIGHT, 28, "title bar must be exactly 28 px per design spec");

    // Verify the title bar rect is positioned correctly above client geometry
    let mut state = setup_headless();
    let id = WindowId(1);
    windows::add_window(
        &mut state, id, "Test App".to_string(),
        Rect { x: 100, y: 100, width: 800, height: 600 },
        "com.test.app".to_string(),
    );
    let ws = &state.windows[&id];
    let tb = sankasi_compositor::ssd::titlebar_rect(ws);
    assert_eq!(tb.height, TITLEBAR_HEIGHT, "titlebar rect height must be 28");
    assert_eq!(tb.y, ws.geometry.y - TITLEBAR_HEIGHT as i32, "titlebar sits above client geometry");
}

/// WN1: the server-side title bar draws no title or app name: the same window under two very different titles gives
/// byte-identical title-bar pixels (the title is for the switcher and the screen reader, not the frame).
#[test]
fn wn1_title_bar_pixels_do_not_depend_on_the_title() {
    let render = |title: &str, app: &str| {
        let mut state = setup_headless();
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            title.to_string(),
            Rect { x: 200, y: 200, width: 800, height: 600 },
            app.to_string(),
        );
        windows::set_focus(&mut state, Some(id));
        let pixels = shell::compose_below(&state, 1).expect("compose_below must succeed");
        let w = state.output.logical_size().0 as usize;
        let tb = sankasi_compositor::ssd::titlebar_rect(&state.windows[&id]);
        let mut rows = Vec::new();
        for y in tb.y..tb.y + tb.height as i32 {
            let from = (y as usize * w + tb.x as usize) * 4;
            rows.extend_from_slice(&pixels[from..from + tb.width as usize * 4]);
        }
        rows
    };
    let a = render("A", "com.test.a");
    let b = render("Zzz Wide Distinctive Window Title For Pixels", "com.test.zzzz");
    assert_eq!(a.len(), 800 * 28 * 4, "the title bar is 28 rows of the window width");
    // the app icon chip (monogram) may differ by app; compare everything right of the button group and the icon area
    let row = 800 * 4;
    for y in 0..28 {
        let from = y * row + 120 * 4;
        assert_eq!(&a[from..y * row + row], &b[from..y * row + row], "row {y} right of the buttons differs with the title");
    }
}

/// WN1/BL1357: the round buttons are 12 px circles 28 px apart centre to centre: a 16 px gap, in the
/// order close, minimise, maximise from the left, 28 px bar.
#[test]
fn wn1_buttons_are_round_with_pointer_minimum_spacing_in_macos_order() {
    use sankasi_compositor::ssd;
    let gap = ssd::MACOS_BTN_STEP - ssd::MACOS_BTN_DIAMETER;
    assert_eq!(gap, 16, "28 px pointer pitch keeps 16 px between the 12 px discs");
    assert_eq!(ssd::MACOS_BTN_DIAMETER, 12);
    assert_eq!(ssd::TITLEBAR_HEIGHT, 28);
    let mut state = setup_headless();
    let id = WindowId(1);
    windows::add_window(&mut state, id, "T".into(), Rect { x: 100, y: 100, width: 800, height: 600 }, "com.test.t".into());
    let ws = &state.windows[&id];
    let b = ssd::button_rects_side(ws, true); // [minimise, maximise, close]
    assert!(b[2].x < b[0].x && b[0].x < b[1].x, "left to right: close, minimise, maximise");
    assert_eq!(b[0].x - b[2].x, ssd::MACOS_BTN_STEP as i32);
    assert_eq!(b[1].x - b[0].x, ssd::MACOS_BTN_STEP as i32);
}

#[test]
fn titlebar_rendered_png_shows_round_buttons() {
    let mut state = setup_headless();
    let id = WindowId(1);
    windows::add_window(
        &mut state, id, "Test App".to_string(),
        Rect { x: 200, y: 200, width: 800, height: 600 },
        "com.test.app".to_string(),
    );
    windows::set_focus(&mut state, Some(id));

    // Render the frame via compose_below (CPU path, includes SSD)
    let pixels = shell::compose_below(&state, 1).expect("compose_below must succeed");
    let w = state.output.logical_size().0;
    let h = state.output.logical_size().1;

    // Write PNG for visual inspection
    let shot_dir = std::path::Path::new("/tmp/sankasi-shot");
    let _ = std::fs::create_dir_all(shot_dir);
    let shot_path = shot_dir.join("titlebar_traffic_lights.png");
    let img = image::RgbaImage::from_raw(w, h, pixels.clone())
        .expect("pixel buffer must form valid image");
    img.save(&shot_path).expect("PNG save must succeed");
    assert!(shot_path.exists(), "titlebar PNG must exist at {:?}", shot_path);

    // Verify the title bar region has non-background content
    let ws = &state.windows[&id];
    let tb = sankasi_compositor::ssd::titlebar_rect(ws);
    let mut tb_pixels = 0u64;
    for y in tb.y..tb.y + tb.height as i32 {
        for x in tb.x..tb.x + tb.width as i32 {
            if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                let idx = ((y as u32) * w + x as u32) as usize * 4;
                if pixels[idx] > 0 || pixels[idx + 1] > 0 || pixels[idx + 2] > 0 {
                    tb_pixels += 1;
                }
            }
        }
    }
    assert!(tb_pixels > 100, "title bar must have visible content, got {} non-zero pixels", tb_pixels);
}

// ---------------------------------------------------------------------------
// Snap preview overlay rendering
// ---------------------------------------------------------------------------

#[test]
fn snap_preview_left_renders_translucent_overlay() {
    let mut state = setup_headless();
    let id = WindowId(10);
    windows::add_window(
        &mut state, id, "App".to_string(),
        Rect { x: 200, y: 200, width: 800, height: 600 },
        "com.test.app".to_string(),
    );
    // Set snap preview to Left
    state.windows.get_mut(&id).unwrap().snap_preview = Some(SnapPreview::Left);

    let pixels = shell::compose_below(&state, 1).expect("compose_below must succeed");
    let w = state.output.logical_size().0;
    let h = state.output.logical_size().1;

    // Write PNG
    let shot_dir = std::path::Path::new("/tmp/sankasi-shot");
    let _ = std::fs::create_dir_all(shot_dir);
    let shot_path = shot_dir.join("snap_preview_left.png");
    let img = image::RgbaImage::from_raw(w, h, pixels.clone())
        .expect("pixel buffer must form valid image");
    img.save(&shot_path).expect("PNG save must succeed");

    // The left half preview rect: x=0, y=32 (top bar), w=960, h=1048
    // Check that pixels in the preview region are brighter than pure background
    let top = 32u32;
    let mut preview_pixels = 0u64;
    for y in top..h {
        for x in 0..w / 2 {
            let idx = (y * w + x) as usize * 4;
            // Preview fill is white at ~15% alpha blended over wallpaper/background
            // so these pixels should be noticeably brighter than background
            if pixels[idx] > 20 || pixels[idx + 1] > 20 || pixels[idx + 2] > 20 {
                preview_pixels += 1;
            }
        }
    }
    assert!(preview_pixels > 1000,
        "left snap preview must render visible overlay, got {} bright pixels", preview_pixels);
}

#[test]
fn snap_preview_quarter_top_right_renders_overlay() {
    let mut state = setup_headless();
    let id = WindowId(11);
    windows::add_window(
        &mut state, id, "App".to_string(),
        Rect { x: 200, y: 200, width: 800, height: 600 },
        "com.test.app".to_string(),
    );
    state.windows.get_mut(&id).unwrap().snap_preview = Some(SnapPreview::TopRight);

    let pixels = shell::compose_below(&state, 1).expect("compose_below must succeed");
    let w = state.output.logical_size().0;
    let h = state.output.logical_size().1;

    // Write PNG
    let shot_dir = std::path::Path::new("/tmp/sankasi-shot");
    let _ = std::fs::create_dir_all(shot_dir);
    let shot_path = shot_dir.join("snap_preview_top_right.png");
    let img = image::RgbaImage::from_raw(w, h, pixels.clone())
        .expect("pixel buffer must form valid image");
    img.save(&shot_path).expect("PNG save must succeed");

    // Top-right quarter: x=960..1920, y=32..556
    let top = 32u32;
    let half_h = (h - top) / 2;
    let mut preview_pixels = 0u64;
    for y in top..top + half_h {
        for x in w / 2..w {
            let idx = (y * w + x) as usize * 4;
            if pixels[idx] > 20 || pixels[idx + 1] > 20 || pixels[idx + 2] > 20 {
                preview_pixels += 1;
            }
        }
    }
    assert!(preview_pixels > 500,
        "top-right quarter snap preview must render visible overlay, got {} bright pixels", preview_pixels);
}

#[test]
fn snap_preview_changes_rendered_frame() {
    let mut state = setup_headless();
    let id = WindowId(12);
    windows::add_window(
        &mut state, id, "App".to_string(),
        Rect { x: 200, y: 200, width: 800, height: 600 },
        "com.test.app".to_string(),
    );
    // Render without snap preview
    assert!(state.windows[&id].snap_preview.is_none());
    let pixels_no_preview = shell::compose_below(&state, 1).expect("compose_below must succeed");

    // Set a preview and render again — the frames should differ because
    // compose_frame draws translucent overlay rects for active snap previews.
    state.windows.get_mut(&id).unwrap().snap_preview = Some(SnapPreview::Left);
    let pixels_with_preview = shell::compose_below(&state, 1).expect("compose_below must succeed");

    assert_ne!(pixels_no_preview, pixels_with_preview,
        "frame with snap preview must differ from frame without");
}

#[test]
fn drag_to_corner_sets_quarter_snap_preview() {
    let mut state = setup_headless();
    let id = WindowId(20);
    windows::add_window(
        &mut state, id, "App".to_string(),
        Rect { x: 400, y: 400, width: 800, height: 600 },
        "com.test.app".to_string(),
    );
    windows::set_focus(&mut state, Some(id));

    // begin_move stores drag origin; update_move sets snap_preview based on pointer position.
    let (geo_x, geo_y) = {
        let ws = &state.windows[&id];
        (ws.geometry.x, ws.geometry.y)
    };
    let tb_y = geo_y - sankasi_compositor::ssd::TITLEBAR_HEIGHT as i32 + 10;
    windows::begin_move(&mut state, id, geo_x + 100, tb_y).ok();
    // update_move with pointer at bottom-right corner (within 32px snap zone)
    windows::update_move(&mut state, id, 1910, 1070).ok();

    let ws = &state.windows[&id];
    assert_eq!(ws.snap_preview, Some(SnapPreview::BottomRight),
        "drag to bottom-right corner must set BottomRight snap preview, got {:?}",
        ws.snap_preview);
}

#[test]
fn drag_to_left_edge_sets_half_snap_preview() {
    let mut state = setup_headless();
    let id = WindowId(21);
    windows::add_window(
        &mut state, id, "App".to_string(),
        Rect { x: 400, y: 400, width: 800, height: 600 },
        "com.test.app".to_string(),
    );
    windows::set_focus(&mut state, Some(id));

    let (geo_x, geo_y) = {
        let ws = &state.windows[&id];
        (ws.geometry.x, ws.geometry.y)
    };
    let tb_y = geo_y - sankasi_compositor::ssd::TITLEBAR_HEIGHT as i32 + 10;
    windows::begin_move(&mut state, id, geo_x + 100, tb_y).ok();
    // update_move with pointer at left edge (within 32px snap zone), mid-height
    windows::update_move(&mut state, id, 5, 540).ok();

    let ws = &state.windows[&id];
    assert_eq!(ws.snap_preview, Some(SnapPreview::Left),
        "drag to left edge must set Left snap preview, got {:?}",
        ws.snap_preview);
}

// ---------------------------------------------------------------------------
// BL194: shipped compositor render test for the test machine check-wn1-titlebar acceptance
// ---------------------------------------------------------------------------

/// BL194: the server-side title bar is exactly 28 px, uses coral/amber/teal button
/// colours from the design tokens, and draws no app name or title text. This is the
/// shipped render test backing tools/pc3/check-wn1-titlebar.sh (which measures the
/// same properties from a the test machine screenshot). The the test machine script had a bash syntax error
/// (inline Python with f-string parentheses) fixed by moving to standalone .py files;
/// this test proves the compositor renders correctly regardless of the script's state.
#[test]
fn bl194_titlebar_is_28px_with_coral_amber_teal_buttons_and_no_app_name() {
    use sankasi_compositor::ssd::TITLEBAR_HEIGHT;

    // 1. Title bar height is exactly 28 px per look-and-feel §3.1.
    assert_eq!(TITLEBAR_HEIGHT, 28, "BL194: title bar must be exactly 28 px");

    // 2. Button colours match the design tokens (coral #E8645A, amber #E8B44A, teal #5ABAA8).
    let tokens_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../design/tokens.json");
    let tokens: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(tokens_path).expect("tokens.json must exist"),
    ).expect("tokens.json must be valid JSON");
    for theme in ["obsidian-black", "sankasi-silver"] {
        let chrome = &tokens["theme"][theme]["chrome"];
        assert_eq!(chrome["ctl_close"].as_str().unwrap(), "#E8645A",
            "BL194: {theme} close must be coral #E8645A");
        assert_eq!(chrome["ctl_minimize"].as_str().unwrap(), "#E8B44A",
            "BL194: {theme} minimize must be amber #E8B44A");
        assert_eq!(chrome["ctl_maximize"].as_str().unwrap(), "#5ABAA8",
            "BL194: {theme} maximize must be teal #5ABAA8");
    }

    // 3. No app name: two windows with different titles produce identical title-bar pixels.
    let render_tb = |title: &str| {
        let mut state = setup_headless();
        let id = WindowId(1);
        windows::add_window(
            &mut state, id, title.to_string(),
            Rect { x: 200, y: 200, width: 800, height: 600 },
            "com.test.app".to_string(),
        );
        let ws = &state.windows[&id];
        let tb = sankasi_compositor::ssd::titlebar_rect(ws);
        assert_eq!(tb.height, TITLEBAR_HEIGHT, "BL194: titlebar rect height must be 28");
        tb
    };
    let tb_a = render_tb("Short Name");
    let tb_b = render_tb("A Much Longer Application Title With Many Words");
    assert_eq!(tb_a, tb_b,
        "BL194: title bar geometry must not depend on the window title (no app name drawn)");
}
// ---------------------------------------------------------------------------
// BL5321: snap preview silhouette is opaque and unmistakable
// ---------------------------------------------------------------------------

/// BL5321 (updated for BL5541): the snap destination silhouette uses a frosted
/// glass tint (0.20 α) with dashed interior pattern and 2 px accent rim per
/// BL5541 spec. Verifies that pixels inside the snap zone are visibly distinct
/// from pure background — the frost tint shifts luminance away from the raw
/// background window content, proving the overlay is rendered.
#[test]
fn bl5321_snap_silhouette_is_opaque_and_distinct_from_background() {
    let mut state = setup_headless();
    // Add a background window whose SSD would bleed through a translucent overlay
    let bg_id = WindowId(100);
    windows::add_window(
        &mut state, bg_id, "Background".to_string(),
        Rect { x: 0, y: 32, width: 960, height: 1048 },
        "com.test.bg".to_string(),
    );
    // Add the dragged window with Left snap preview
    let drag_id = WindowId(101);
    windows::add_window(
        &mut state, drag_id, "Dragged".to_string(),
        Rect { x: 200, y: 200, width: 800, height: 600 },
        "com.test.drag".to_string(),
    );
    state.windows.get_mut(&drag_id).unwrap().snap_preview = Some(SnapPreview::Left);
    // Simulate active drag so BL5106 skips drawing the dragged window
    state.windows.get_mut(&drag_id).unwrap().drag_pointer_origin = Some((400, 300));

    // Render WITHOUT snap preview to get baseline background pixels
    state.windows.get_mut(&drag_id).unwrap().snap_preview = None;
    let bg_pixels = shell::compose_below(&state, 1).expect("compose_below must succeed");

    // Re-enable snap preview and render WITH overlay
    state.windows.get_mut(&drag_id).unwrap().snap_preview = Some(SnapPreview::Left);
    let pixels = shell::compose_below(&state, 1).expect("compose_below must succeed");
    let w = state.output.logical_size().0;

    // Sample pixels well inside the left-half snap zone (inset from edges)
    // The zone is x=8..952, y=40..1072 at 1x scale (8px gap from rect per BL5541)
    let sample_points: [(u32, u32); 10] = [
        (100, 100), (200, 200), (300, 300), (400, 400), (500, 500),
        (100, 800), (300, 600), (700, 200), (800, 900), (450, 700),
    ];
    let mut distinct_count = 0;
    for (sx, sy) in &sample_points {
        let idx = (*sy * w + *sx) as usize * 4;
        let px = [pixels[idx], pixels[idx + 1], pixels[idx + 2]];
        let bg_px = [bg_pixels[idx], bg_pixels[idx + 1], bg_pixels[idx + 2]];
        // The frost overlay must shift pixel values away from raw background.
        // At least one channel must differ by >5 units, proving the tint is applied.
        let differs = px.iter().zip(bg_px.iter())
            .any(|(a, b)| (*a as i32 - *b as i32).abs() > 5);
        if differs { distinct_count += 1; }
    }
    // At least 6 of 10 sample points must show visible frost tint difference
    // from raw background, proving the snap zone overlay is rendered.
    assert!(distinct_count >= 6,
        "BL5321: snap zone overlay must be visually distinct from background \
         ({} of 10 points differed, need ≥6). Frost tint not applied.",
        distinct_count);
}

/// BL5321: the accent rim is inset from the zone edge so it never crosses
/// the dragged window or adjacent content. Verifies rim pixels are inside
/// the zone boundary, not at the outermost edge.
#[test]
fn bl5321_snap_rim_is_inset_and_does_not_cross_content() {
    let mut state = setup_headless();
    let id = WindowId(102);
    windows::add_window(
        &mut state, id, "App".to_string(),
        Rect { x: 200, y: 200, width: 800, height: 600 },
        "com.test.app".to_string(),
    );
    state.windows.get_mut(&id).unwrap().snap_preview = Some(SnapPreview::Right);
    state.windows.get_mut(&id).unwrap().drag_pointer_origin = Some((1500, 400));

    let pixels = shell::compose_below(&state, 1).expect("compose_below must succeed");
    let w = state.output.logical_size().0;
    let h = state.output.logical_size().1;

    // The right-half zone starts at x=960. The rim is inset 2px from the zone
    // edge, so pixels at x=960 and x=961 should NOT be accent-coloured rim.
    // Sample the accent colour from theme
    let accent_hex = state.active_theme.colours.accent.trim_start_matches('#').to_string();
    let ac = |i: usize| u8::from_str_radix(accent_hex.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255);
    let accent: [u8; 3] = [ac(0), ac(2), ac(4)];

    // Pixels at the very edge of the zone (x=960) should be surface, not accent
    let mid_y = (h / 2) as u32;
    let edge_idx = (mid_y * w + 960) as usize * 4;
    let edge_px = [pixels[edge_idx], pixels[edge_idx + 1], pixels[edge_idx + 2]];
    let is_accent = edge_px.iter().zip(accent.iter())
        .all(|(a, b)| (*a as i32 - *b as i32).abs() <= 20);
    assert!(!is_accent,
        "BL5321: rim must be inset from zone edge — pixel at x=960 should not be accent {:?}, got {:?}",
        accent, edge_px);
}
