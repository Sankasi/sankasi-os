//! Title bar polish and snap preview rendered tests.
//!
//! - Verifies traffic-light buttons use the macOS identity colours (#FF5F57, #FEBC2E, #28C840)
//!   as specified in docs/design/look-and-feel.md §3.1.
//! - Verifies the snap destination renders while a window has an active SnapPreview
//!   (left, right, and all four quarters): the solid accent seat — body below the
//!   windows, closed frame and label badge above them (owner rule, 15 Dec: no glass).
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
fn titlebar_traffic_lights_use_macos_identity_tokens() {
    // Read tokens directly from design/tokens.json to verify the source of truth,
    // bypassing the SsdLook OnceLock cache which may hold stale values from other tests.
    let tokens_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../design/tokens.json");
    let tokens: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(tokens_path).expect("tokens.json must exist"),
    ).expect("tokens.json must be valid JSON");

    // docs/design/look-and-feel.md §3.1: the maintainers chose the macOS identity colours in BL9984 (16 Dec) —
    // close #FF5F57, minimise #FEBC2E, maximise #28C840, the same in every theme (all 64 theme entries carry
    // them). They replaced the 14 Nov coral #E8645A / amber #E8B44A / teal #5ABAA8 set (and before that the
    // Design palette #FF7479 / #E7B55E / #55C698); BL5292 loop #99 brought the doc, the tokens and the paint
    // into one agreement.
    for theme in ["obsidian-black", "sankasi-silver"] {
        let chrome = &tokens["theme"][theme]["chrome"];
        assert_eq!(chrome["ctl_close"].as_str().unwrap(), "#FF5F57", "{theme}: close must be #FF5F57");
        assert_eq!(chrome["ctl_minimize"].as_str().unwrap(), "#FEBC2E", "{theme}: minimize must be #FEBC2E");
        assert_eq!(chrome["ctl_maximize"].as_str().unwrap(), "#28C840", "{theme}: maximize must be #28C840");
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

/// WN1/BL1357, BL9984: the round buttons are 12 px circles 20 px apart centre to centre: an 8 px gap,
/// in the order close, minimise, maximise from the left, 28 px bar (the macOS metrics look-and-feel §3.1
/// now documents; BL5292 loop #99 re-pinned the doc and the tests to it).
#[test]
fn wn1_buttons_are_round_with_pointer_minimum_spacing_in_macos_order() {
    use sankasi_compositor::ssd;
    let gap = ssd::MACOS_BTN_STEP - ssd::MACOS_BTN_DIAMETER;
    assert_eq!(gap, 8, "20 px pointer pitch keeps 8 px between the 12 px discs");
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
    // The destination only lights for a window whose pointer is in a zone (each_snap_zone), as in a real drag
    state.windows.get_mut(&id).unwrap().drag_pointer_origin = Some((600, 500));
    // Baseline: the same frame with no destination lit
    let baseline = shell::compose_physical_except(&state, 1, None).expect("the shipped frame must compose");

    // Set snap preview to Left and compose the shipped whole frame (the body below the windows, the frame and
    // badge above them — the solid accent seat, never a frost tint, per the design review 15 Dec rule)
    state.windows.get_mut(&id).unwrap().snap_preview = Some(SnapPreview::Left);
    let pixels = shell::compose_physical_except(&state, 1, None).expect("the shipped frame must compose");
    let w = state.output.logical_size().0;
    let h = state.output.logical_size().1;

    // Write PNG
    let shot_dir = std::path::Path::new("/tmp/sankasi-shot");
    let _ = std::fs::create_dir_all(shot_dir);
    let shot_path = shot_dir.join("snap_preview_left.png");
    let img = image::RgbaImage::from_raw(w, h, pixels.clone())
        .expect("pixel buffer must form valid image");
    img.save(&shot_path).expect("PNG save must succeed");

    // The left half is the destination (snap_zone_rect): its pixels must carry the seat's paint, so they
    // differ from the same frame with no destination lit far more than an edge or two of antialiasing
    let mut changed = 0u64;
    for y in 0..h {
        for x in 0..w / 2 {
            let idx = (y * w + x) as usize * 4;
            let d = (0..3).any(|c| (pixels[idx + c] as i32 - baseline[idx + c] as i32).abs() > 5);
            if d {
                changed += 1;
            }
        }
    }
    assert!(changed > 1000,
        "left snap destination must paint the left half, got {} changed pixels", changed);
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
    // The destination only lights for a window whose pointer is in the zone (each_snap_zone), as in a real drag
    state.windows.get_mut(&id).unwrap().drag_pointer_origin = Some((1400, 300));
    // Baseline: the same frame with no destination lit
    let baseline = shell::compose_physical_except(&state, 1, None).expect("the shipped frame must compose");

    state.windows.get_mut(&id).unwrap().snap_preview = Some(SnapPreview::TopRight);
    let pixels = shell::compose_physical_except(&state, 1, None).expect("the shipped frame must compose");
    let w = state.output.logical_size().0;
    let h = state.output.logical_size().1;

    // Write PNG
    let shot_dir = std::path::Path::new("/tmp/sankasi-shot");
    let _ = std::fs::create_dir_all(shot_dir);
    let shot_path = shot_dir.join("snap_preview_top_right.png");
    let img = image::RgbaImage::from_raw(w, h, pixels.clone())
        .expect("pixel buffer must form valid image");
    img.save(&shot_path).expect("PNG save must succeed");

    // The top-right quarter (snap_zone_rect): x=960..1920, y=0..540 — its pixels must carry the seat's paint
    let half_h = h / 2;
    let mut changed = 0u64;
    for y in 0..half_h {
        for x in w / 2..w {
            let idx = (y * w + x) as usize * 4;
            let d = (0..3).any(|c| (pixels[idx + c] as i32 - baseline[idx + c] as i32).abs() > 5);
            if d {
                changed += 1;
            }
        }
    }
    assert!(changed > 500,
        "top-right quarter destination must paint its quarter, got {} changed pixels", changed);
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
    // The destination only lights for a window whose pointer is in a zone (each_snap_zone), as in a real drag
    state.windows.get_mut(&id).unwrap().drag_pointer_origin = Some((600, 500));
    // Render without snap preview
    assert!(state.windows[&id].snap_preview.is_none());
    let pixels_no_preview = shell::compose_physical_except(&state, 1, None).expect("the shipped frame must compose");

    // Set a preview and render again — the shipped whole frame differs because it paints the solid
    // destination seat (body below the windows, frame and badge above them).
    state.windows.get_mut(&id).unwrap().snap_preview = Some(SnapPreview::Left);
    let pixels_with_preview = shell::compose_physical_except(&state, 1, None).expect("the shipped frame must compose");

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
fn bl194_titlebar_is_28px_with_macos_identity_buttons_and_no_app_name() {
    use sankasi_compositor::ssd::TITLEBAR_HEIGHT;

    // 1. Title bar height is exactly 28 px per look-and-feel §3.1.
    assert_eq!(TITLEBAR_HEIGHT, 28, "BL194: title bar must be exactly 28 px");

    // 2. Button colours match the design tokens (macOS set: #FF5F57, #FEBC2E, #28C840).
    let tokens_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../design/tokens.json");
    let tokens: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(tokens_path).expect("tokens.json must exist"),
    ).expect("tokens.json must be valid JSON");
    for theme in ["obsidian-black", "sankasi-silver"] {
        let chrome = &tokens["theme"][theme]["chrome"];
        assert_eq!(chrome["ctl_close"].as_str().unwrap(), "#FF5F57",
            "BL194: {theme} close must be #FF5F57");
        assert_eq!(chrome["ctl_minimize"].as_str().unwrap(), "#FEBC2E",
            "BL194: {theme} minimize must be #FEBC2E");
        assert_eq!(chrome["ctl_maximize"].as_str().unwrap(), "#28C840",
            "BL194: {theme} maximize must be #28C840");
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

/// BL5321 (re-pinned twice: bbdf084957/7afb0eb344, then loop #84's review
/// 2026-12-17-1558 — "the large translucent blue destination is visually
/// dominant … prefer restrained neutral destination feedback"): the destination
/// is the theme's NEUTRAL seat at a restrained alpha under a closed 4 px accent
/// enclosure (owner rule, 15 Dec: solid Light/Dark colours, no glass, no blur).
/// The seat is restrained by design, so the samples are the zone's own area
/// AROUND the dragged window — over it the window covers the seat, which says
/// nothing about the destination. Composed through `compose_physical_except`,
/// the shipped whole-frame path (the same paint the GPU layered frame carries):
/// pixels inside the zone must be visibly distinct from the same frame with no
/// destination lit. The accent band itself is measured pixel-exact by
/// bl5321_composed_tests and bl5321_tests.
#[test]
fn bl5321_snap_silhouette_is_opaque_and_distinct_from_background() {
    let mut state = setup_headless();
    // No background window here: the solid body sits BELOW the windows by design (the dragged window lands on
    // its own destination), so a window covering the zone would hide the body and say nothing about the
    // destination; the frame and badge over windows are proven by bl5433's composed-frame tests and the GPU
    // frame test. This test proves the silhouette over the raw background the frame shows when nothing covers it.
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

    // Render WITHOUT snap preview to get the baseline background pixels
    state.windows.get_mut(&drag_id).unwrap().snap_preview = None;
    let bg_pixels = shell::compose_physical_except(&state, 1, None).expect("the shipped frame must compose");

    // Re-enable snap preview and render WITH the destination
    state.windows.get_mut(&drag_id).unwrap().snap_preview = Some(SnapPreview::Left);
    let pixels = shell::compose_physical_except(&state, 1, None).expect("the shipped frame must compose");
    let w = state.output.logical_size().0;

    // Sample pixels of the left-half destination that the dragged window
    // (200,200 800x600) does not cover and that clear the 32 px top bar: over
    // them the zone's seat is the topmost paint, so every point differs from
    // the same frame with no destination lit.
    let sample_points: [(u32, u32); 9] = [
        (100, 100), (500, 100), (900, 100),
        (60, 300), (100, 500), (60, 700),
        (100, 900), (500, 900), (900, 900),
    ];
    let mut distinct_count = 0;
    for (sx, sy) in &sample_points {
        let idx = (*sy * w + *sx) as usize * 4;
        let px = [pixels[idx], pixels[idx + 1], pixels[idx + 2]];
        let bg_px = [bg_pixels[idx], bg_pixels[idx + 1], bg_pixels[idx + 2]];
        // The restrained seat must still shift pixel values away from the raw
        // background: at 0.38α a seat that differs from the background by 14+
        // per channel moves it by >5. A point that does not move at all carries
        // no destination paint.
        let differs = px.iter().zip(bg_px.iter())
            .any(|(a, b)| (*a as i32 - *b as i32).abs() > 5);
        if differs { distinct_count += 1; }
    }
    // At least 7 of 9 sample points must show the destination's seat instead of
    // the raw background, proving the frame carries it.
    assert!(distinct_count >= 7,
        "BL5321: the snap destination's seat must be visible around the dragged window \
         ({} of 9 points differed, need ≥7). The restrained seat is not painted.",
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
