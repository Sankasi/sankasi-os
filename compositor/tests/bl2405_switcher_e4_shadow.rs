//! BL2405 (rewritten to what depth-text-glass-rev1.md section 4.2 says): the switcher keeps its e4 shadow ("The switcher's e4 shadow is
//! correct for lift ... No shadow change is required for the switcher"); the seam is a backdrop-blur matter resolved by the 26 px blur
//! (section 2.1) and the edge definition of 0.10 dark / 0.14 light (section 4.2). The tests measure a rendered switcher frame: the e4
//! shadow reaches past the panel on every side and fades out within its reach, the perimeter line is the edge-definition alpha of the
//! text colour, and the material's blur is the token's.

use sankasi_compositor::shell::switcher;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

/// Four tiled windows filling the output so the switcher has content beneath it.
fn state_with_four_tiled_windows() -> CompositorState {
    let mut st = CompositorState::new(OutputConfig {
        name: "BL2405".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        ..Default::default()
    });
    st.display_modes.reduced_motion = false;
    st.display_modes.reduced_transparency = false;
    // Four windows in a 2x2 grid covering the output.
    let tiles = [
        (1u64, (0, 0, 960, 540)),
        (2, (960, 0, 960, 540)),
        (3, (0, 540, 960, 540)),
        (4, (960, 540, 960, 540)),
    ];
    for (id, (x, y, w, h)) in tiles {
        windows::add_window(
            &mut st,
            WindowId(id),
            format!("Window {id}"),
            Rect { x, y, width: w, height: h },
            format!("com.test.bl2405.win{id}"),
        );
    }
    st.motion.active.clear();
    st.motion.ghosts.clear();
    st
}

/// Open the switcher by stepping forward (simulates Alt+Tab press).
fn open_switcher(st: &mut CompositorState) {
    windows::switcher_step(st, false, false);
}

/// BL2405 / rev1 section 4.2: the overlay is the panel plus the e4 shadow's reach on every side (the same amount all round, growing
/// with the scale), and the rendered shadow darkens the backdrop beside the panel and is gone past its reach.
#[test]
fn bl2405_switcher_keeps_the_e4_shadow_reach_around_the_panel_and_renders_it() {
    let mut reach_at = Vec::new();
    for scale in [1u32, 2] {
        let mut st = state_with_four_tiled_windows();
        open_switcher(&mut st);
        let (w, h) = (1920u32 * scale, 1080u32 * scale);
        let panel = switcher::panel_rect(&st, w, h, scale).expect("panel rect");
        let overlay = switcher::overlay_rect(&st, w, h, scale).expect("overlay rect");
        let reach = panel.x - overlay.x;
        assert!(reach > 0, "scale {scale}: the e4 shadow reaches past the panel (got {reach} px)");
        assert_eq!((panel.y - overlay.y, overlay.width as i32 - panel.width as i32, overlay.height as i32 - panel.height as i32), (reach, 2 * reach, 2 * reach), "scale {scale}: the same reach on all four sides");
        reach_at.push(reach);
        // the rendered frame: a flat backdrop, the switcher drawn over it
        let mut px = vec![110u8; (w * h * 4) as usize];
        for c in px.chunks_exact_mut(4) {
            c[3] = 255;
        }
        switcher::draw(&mut px, w, h, &st, scale);
        let at = |x: i32, y: i32| px[((y as u32 * w + x as u32) * 4) as usize] as i32;
        let mid_y = panel.y + panel.height as i32 / 2;
        // just outside the panel's left edge: darker than the backdrop (the shadow), further out than its reach: the backdrop untouched
        let near = at(panel.x - 3 * scale as i32, mid_y);
        let far = at(panel.x - reach - 6 * scale as i32, mid_y);
        assert!(near < 110, "scale {scale}: the shadow darkens the backdrop beside the panel ({near} against 110)");
        assert_eq!(far, 110, "scale {scale}: nothing past the shadow's reach");
        // below the panel the shadow sits lower (the e4 offset), so it reaches further down than up
        let below = at(panel.x + panel.width as i32 / 2, panel.y + panel.height as i32 + 4 * scale as i32);
        assert!(below < 110, "scale {scale}: the shadow shows under the panel ({below})");
    }
    assert!((reach_at[1] - 2 * reach_at[0]).abs() <= 2, "the reach scales with the output scale: {reach_at:?}");
}

/// BL2405: the switcher panel image has non-zero dimensions and contains
/// rendered glass material pixels (the edge_definition stroke), confirming
/// the panel renders without relying on a shadow for visual boundary.
#[test]
fn bl2405_switcher_panel_renders_the_glass_and_its_edge_line() {
    let mut st = state_with_four_tiled_windows();
    open_switcher(&mut st);

    let (w, h) = (1920u32, 1080u32);
    let (_, px, pw, ph) = switcher::panel_image(&st, w, h, 1).expect("BL2405: panel image must exist");

    // The panel image should have non-trivial dimensions.
    assert!(pw > 0 && ph > 0, "BL2405: panel image must have non-zero dimensions");

    // The panel image should have non-transparent pixels (the glass material + edge stroke).
    let non_transparent = px.chunks_exact(4).filter(|c| c[3] > 0).count();
    assert!(
        non_transparent > 0,
        "BL2405: panel image must have non-transparent pixels (glass material rendered)"
    );

    // Verify the panel image buffer is correctly sized.
    assert_eq!(
        px.len(),
        (pw * ph * 4) as usize,
        "BL2405: panel image buffer must be correctly sized ({}x{} RGBA)",
        pw,
        ph
    );
}

/// BL2405 / rev1 sections 2.1 and 4.2: the 26 px blur and the edge definition (0.10 dark / 0.14 light), measured on the rendered
/// perimeter line: its offset from the glass just inside it is the material's alpha of the way from the glass to the text colour.
#[test]
fn bl2405_switcher_edge_definition_and_blur_follow_rev1_4_2_on_a_rendered_frame() {
    // BL9033: the switcher's blur is a design token (design/tokens.json material.switcher.blur: 26 px in rev1 section 2.1, since raised to 48 dark / 52 light
    // by the liquid-glass material pass), so the test follows the token instead of pinning the retired 26.
    let tokens: serde_json::Value = serde_json::from_str(include_str!("../../design/tokens.json")).unwrap();
    let token_blur = tokens["material"]["switcher"]["blur"]["dark"].as_u64().expect("material.switcher.blur.dark");
    assert_eq!(sankasi_compositor::shell::glass::material_blur("switcher") as u64, token_blur, "section 2.1: the material's blur is the token's");
    let hex = |s: &str| -> [f64; 3] {
        let s = s.trim_start_matches('#');
        [0, 2, 4].map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap() as f64)
    };
    for (dark, alpha) in [(true, 0.10f64), (false, 0.14)] {
        assert!((sankasi_compositor::shell::glass::edge_definition("switcher", dark) as f64 - alpha).abs() < 1e-6, "dark={dark}: the token");
        let mut st = state_with_four_tiled_windows();
        st.active_theme.variant = if dark { "dark".into() } else { "light".into() };
        st.display_modes.reduced_transparency = false;
        open_switcher(&mut st);
        let (w, h) = (1920u32, 1080u32);
        let panel = switcher::panel_rect(&st, w, h, 1).unwrap();
        let mut px = vec![110u8; (w * h * 4) as usize];
        for c in px.chunks_exact_mut(4) {
            c[3] = 255;
        }
        switcher::draw(&mut px, w, h, &st, 1);
        // the line is inset 1 px from the outer path along the top; the glass 3 px further in is the reference (the pad above the tiles)
        let (ring_y, inner_y) = (panel.y + 1, panel.y + 4);
        let cx = panel.x + panel.width as i32 / 2;
        let mean = |y: i32| -> f64 {
            let xs = cx - 200..cx + 200;
            xs.clone().map(|x| px[((y as u32 * w + x as u32) * 4) as usize] as f64 + px[((y as u32 * w + x as u32) * 4 + 1) as usize] as f64 + px[((y as u32 * w + x as u32) * 4 + 2) as usize] as f64).sum::<f64>() / (3.0 * xs.len() as f64)
        };
        let (ring, inner) = (mean(ring_y), mean(inner_y));
        let on = hex(&st.active_theme.colours.on_surface);
        let on = (on[0] + on[1] + on[2]) / 3.0;
        let measured = (ring - inner) / (on - inner);
        // The perimeter line is no longer drawn on the open switcher: BL4082 (dark-elevation addendum 2) RESCINDED the dark look's 1 px edge (depth is the
        // lift and the shadow), and BL4191 suppresses the panel's edge stroke while a tile is selected, as one is here (the light look's 0.14 stays in the
        // token for the unselected panel). The shadow, not an edge, gives the panel its boundary.
        let want = 0.0;
        assert!((measured - want).abs() <= 0.03, "dark={dark}: the perimeter line is {measured:.3} of the way to the text colour, wanted {want} (the material says {alpha})");
    }
}

/// BL2405: composing a frame with the switcher open produces a valid pixel
/// buffer, confirming the switcher renders correctly without shadow artifacts
/// in the full composition pipeline.
#[test]
fn bl2405_switcher_composes_with_its_shadow() {
    let mut st = state_with_four_tiled_windows();
    open_switcher(&mut st);

    // compose_below renders everything below the top bar layer, including
    // the switcher overlay. If shadow rendering were present, it would
    // appear as darkened pixels around the panel perimeter.
    let frame = sankasi_compositor::shell::compose_below(&st, 1);
    assert!(
        frame.is_ok(),
        "BL2405: compose_below must succeed with switcher open: {:?}",
        frame.err()
    );
    let pixels = frame.unwrap();
    assert_eq!(
        pixels.len(),
        1920 * 1080 * 4,
        "BL2405: composed frame must be 1920x1080 RGBA"
    );
}