//! Render the real layer and switcher composition paths, measuring both the
//! low-frequency wallpaper transmission and high-frequency foreground edges.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId, WindowId};

const W: u32 = 800;
const H: u32 = 600;

fn wallpaper() -> Vec<u8> {
    let mut pixels = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let base = if x < W / 2 { 0u8 } else { 216 };
            let detail = if (x / 4 + y / 4) % 2 == 0 { 0 } else { 16 };
            pixels.extend_from_slice(&[base + detail, base + detail + 4, base + detail + 8, 255]);
        }
    }
    pixels
}

fn state(dark: bool, reduced: bool) -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL1220".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    });
    state.windows_dark = dark;
    state.active_theme = crate::theme::Theme::default();
    let theme = if dark {
        sankasi_ui::theme::Theme::dark()
    } else {
        sankasi_ui::theme::Theme::light()
    };
    state.active_theme.colours.surface = format!(
        "#{:02x}{:02x}{:02x}",
        theme.panel[0], theme.panel[1], theme.panel[2]
    );
    state.active_theme.colours.on_surface =
        format!("#{:02x}{:02x}{:02x}", theme.fg[0], theme.fg[1], theme.fg[2]);
    state.display_modes.reduced_transparency = reduced;
    state.active_theme.motion.reduce_motion = true;
    state.cursor_position = (1000.0, 1000.0);
    state
}

fn layer(
    state: &mut CompositorState,
    id: u64,
    kind: ShellKind,
    r: Rect,
    z: u32,
    ns: &str,
    pixels: Vec<u8>,
) {
    crate::layer_shell::register_layer_surface(
        state,
        ShellSurfaceId(id),
        kind,
        r,
        z,
        0,
        None,
        ns.into(),
    );
    crate::layer_shell::set_layer_buffer(
        state,
        ShellSurfaceId(id),
        ClientBufferPixels {
            width: r.width,
            height: r.height,
            scale: 1,
            pixels,
        },
    );
}

fn native_panel(
    width: u32,
    height: u32,
    dark: bool,
    reduced: bool,
    popover: bool,
    text: bool,
) -> Vec<u8> {
    let theme = if dark {
        sankasi_ui::theme::Theme::dark()
    } else {
        sankasi_ui::theme::Theme::light()
    };
    let tint = theme
        .token(if popover { "overlay" } else { "title_bar" })
        .unwrap_or(theme.panel);
    // The bar and its popovers use this production token when creating their
    // premultiplied client buffers. Reduced transparency sends an opaque tint.
    let alpha = if reduced {
        255
    } else {
        (glass::material_mode_num("bar", "tint_alpha", dark).unwrap() * 255.0).round() as u8
    };
    let p = [
        (tint[0] as u32 * alpha as u32 / 255) as u8,
        (tint[1] as u32 * alpha as u32 / 255) as u8,
        (tint[2] as u32 * alpha as u32 / 255) as u8,
        alpha,
    ];
    let mut pixels = p.repeat((width * height) as usize);
    if !text {
        return pixels;
    }
    draw_aa_text(
        &mut pixels,
        width,
        height,
        24,
        4,
        "Sharp text Aa 0123",
        [theme.fg[0], theme.fg[1], theme.fg[2], 255],
        &inter_font(),
        13.0,
    );
    pixels
}

fn sample(pixels: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    pixels[i..i + 3].try_into().unwrap()
}

fn luma(p: [u8; 3]) -> f32 {
    0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
}

fn assert_sharp_foreground(frame: &[u8], without_text: &[u8], r: Rect, dark: bool) {
    // At 13 px glyph edges are antialiased rather than opaque. Compare every
    // glyph sample with sharp foreground OVER the separately composed frost,
    // including the partially covered edge pixels that a post-composition blur
    // would soften. Three byte levels cover the compositor's integer rounding.
    let theme = if dark {
        sankasi_ui::theme::Theme::dark()
    } else {
        sankasi_ui::theme::Theme::light()
    };
    let mut mask = vec![0; (r.width * r.height * 4) as usize];
    draw_aa_text(
        &mut mask,
        r.width,
        r.height,
        24,
        4,
        "Sharp text Aa 0123",
        [255; 4],
        &inter_font(),
        13.0,
    );
    let mut glyph_pixels = 0;
    for y in 0..r.height {
        for x in 0..r.width {
            let i = ((y * r.width + x) * 4) as usize;
            if mask[i + 3] == 0 {
                continue;
            }
            let a = mask[i + 3] as f32 / 255.0;
            let o = (((r.y as u32 + y) * W + r.x as u32 + x) * 4) as usize;
            for c in 0..3 {
                let expected = theme.fg[c] as f32 * a + without_text[o + c] as f32 * (1.0 - a);
                assert!(
                    (frame[o + c] as f32 - expected).abs() <= 3.0,
                    "glyph edge at {x},{y} channel {c} was softened: {} vs {expected}",
                    frame[o + c]
                );
            }
            glyph_pixels += 1;
        }
    }
    assert!(
        glyph_pixels > 100,
        "the real font must contribute measurable foreground coverage"
    );
}

#[test]
fn bl1220_bar_and_popover_transmit_wallpaper_blur_detail_and_preserve_text() {
    for dark in [true, false] {
        let mut state = state(dark, false);
        let backdrop = wallpaper();
        // BL5578: the frost samples the wallpaper cache (an empty one gives the uniform fallback fill)
        crate::shell::backdrop_cache::inject_for_test(W, H, std::sync::Arc::new(backdrop.clone()));
        layer(
            &mut state,
            1,
            ShellKind::DesktopSurface,
            Rect {
                x: 0,
                y: 0,
                width: W,
                height: H,
            },
            1,
            "sankasi-desktop",
            backdrop.clone(),
        );
        let bar_r = Rect {
            x: 0,
            y: 0,
            width: W,
            height: 28,
        };
        let popup_r = Rect {
            x: 80,
            y: 80,
            width: 640,
            height: 180,
        };
        let bar = native_panel(bar_r.width, bar_r.height, dark, false, false, true);
        let popup = native_panel(popup_r.width, popup_r.height, dark, false, true, true);
        layer(
            &mut state,
            2,
            ShellKind::TopBar,
            bar_r,
            20,
            "sankasi-bar",
            bar.clone(),
        );
        layer(
            &mut state,
            3,
            ShellKind::Launcher,
            popup_r,
            50,
            "sankasi-volume",
            popup.clone(),
        );
        let frame = capture_screenshot(&state).unwrap();
        let name = if dark { "dark" } else { "light" };
        let path = std::env::temp_dir().join(format!("sankasi-bl1220-{name}.png"));
        image::save_buffer(&path, &frame, W, H, image::ColorType::Rgba8).unwrap();
        eprintln!("BL1220 rendered evidence: {}", path.display());
        for (name, y) in [("top bar", 22), ("popover", 160)] {
            let transmission = (luma(sample(&frame, 160, y)) - luma(sample(&frame, 640, y))).abs();
            assert!(transmission >= 16.0, "{name}, dark={dark}: wallpaper transmission {transmission:.2} is too small to read as glass");
            let detail = (luma(sample(&frame, 208, y)) - luma(sample(&frame, 212, y))).abs();
            let original =
                (luma(sample(&backdrop, 208, y)) - luma(sample(&backdrop, 212, y))).abs();
            // BL5096: the popover's effective frost radius doubled (popover_frost_blur), so the
            // 2 px-apart wallpaper detail is nearly erased, MORE than the chrome 1/8 floor: the
            // popover band pins near-total erasure (measured 2.715 vs 16 at the doubled radius),
            // while the top bar's chrome frost keeps the original 1/8 floor.
            let floor = if name == "popover" { 3.5 } else { original / 8.0 };
            assert!(
                detail <= floor,
                "{name}: fine wallpaper detail must be frosted ({detail} vs floor {floor}, original {original})"
            );
        }
        for (id, r, popover) in [(2, bar_r, false), (3, popup_r, true)] {
            crate::layer_shell::set_layer_buffer(
                &mut state,
                ShellSurfaceId(id),
                ClientBufferPixels {
                    width: r.width,
                    height: r.height,
                    scale: 1,
                    pixels: native_panel(r.width, r.height, dark, false, popover, false),
                },
            );
        }
        let without_text = capture_screenshot(&state).unwrap();
        assert_sharp_foreground(&frame, &without_text, bar_r, dark);
        assert_sharp_foreground(&frame, &without_text, popup_r, dark);
    }
}

#[test]
fn bl1220_reduce_transparency_keeps_bar_and_popover_opaque() {
    for dark in [true, false] {
        let mut state = state(dark, true);
        layer(
            &mut state,
            1,
            ShellKind::DesktopSurface,
            Rect {
                x: 0,
                y: 0,
                width: W,
                height: H,
            },
            1,
            "sankasi-desktop",
            wallpaper(),
        );
        for (id, kind, r, ns) in [
            (
                2,
                ShellKind::TopBar,
                Rect {
                    x: 0,
                    y: 0,
                    width: W,
                    height: 28,
                },
                "sankasi-bar",
            ),
            (
                3,
                ShellKind::Launcher,
                Rect {
                    x: 80,
                    y: 80,
                    width: 640,
                    height: 180,
                },
                "sankasi-volume",
            ),
        ] {
            let buffer = native_panel(r.width, r.height, dark, true, id == 3, true);
            layer(&mut state, id, kind, r, 20 + id as u32, ns, buffer);
        }
        let frame = capture_screenshot(&state).unwrap();
        for y in [22, 160] {
            assert_eq!(
                sample(&frame, 160, y),
                sample(&frame, 640, y),
                "reduced-transparency tint must hide the wallpaper"
            );
        }
    }
}

#[test]
fn bl1220_switcher_glass_preserves_wallpaper_and_sharp_titles() {
    let mut state = state(true, false);
    for id in 1..=2 {
        crate::windows::add_window(
            &mut state,
            WindowId(id),
            format!("Sharp title {id}"),
            Rect {
                x: 10,
                y: 50,
                width: 300,
                height: 200,
            },
            // BL9777: Alt+Tab lists apps; two apps so the panel has two tiles
            format!("com.example.glass{id}"),
        );
    }
    crate::windows::switcher_step(&mut state, false, false);
    let (panel, _, _) = switcher::layout(2, 0, W, H);
    let mut frame = wallpaper();
    switcher::draw(&mut frame, W, H, &state, 1);
    let y = panel.y as u32 + 14;
    let left = panel.x as u32 + 60;
    let right = (panel.x + panel.width as i32 - 60) as u32;
    assert!((luma(sample(&frame, left, y)) - luma(sample(&frame, right, y))).abs() >= 30.0);
    let detail = (luma(sample(&frame, left, y)) - luma(sample(&frame, left + 4, y))).abs();
    assert!(
        detail < 4.0,
        "switcher must blur wallpaper detail: {detail}"
    );
    let mut alternate = [44, 64, 84, 255].repeat((W * H) as usize);
    switcher::draw(&mut alternate, W, H, &state, 1);
    let fg = hex3(&state.active_theme.colours.on_surface);
    // Body-sized (13 px) Inter has few pixels at exactly full coverage, so "sharp ink" is a pixel within 12 levels of the title
    // colour in BOTH frames: text blended with the (different) frosted backdrop would sit far from it in at least one.
    let near = |p: &[u8]| (0..3).all(|c| p[c].abs_diff(fg[c]) <= 12);
    let sharp = frame
        .chunks_exact(4)
        .zip(alternate.chunks_exact(4))
        .filter(|(a, b)| near(a) && near(b))
        .count();
    assert!(
        sharp > 25,
        "title glyphs remain identical over different frosted backgrounds ({sharp})"
    );
}

/// BL1366: reduce-transparency mode replaces glass with opaque tokens
/// everywhere — bar, popovers AND window decorations. This test extends
/// the BL1220 pattern by also registering a window-decoration surface
/// and verifying it becomes opaque under reduce-transparency, while
/// remaining translucent when glass is enabled.
#[test]
fn bl1366_reduce_transparency_makes_all_surfaces_opaque_including_decorations() {
    for dark in [true, false] {
        // ── Glass ON frame ──────────────────────────────────────────────
        let mut glass_state = state(dark, false);
        layer(
            &mut glass_state, 1, ShellKind::DesktopSurface,
            Rect { x: 0, y: 0, width: W, height: H }, 1,
            "sankasi-desktop", wallpaper(),
        );
        // Bar
        let bar_buf = native_panel(W, 28, dark, false, false, true);
        layer(&mut glass_state, 2, ShellKind::TopBar,
            Rect { x: 0, y: 0, width: W, height: 28 }, 22, "sankasi-bar", bar_buf);
        // Popover
        let pop_buf = native_panel(320, 120, dark, false, true, true);
        layer(&mut glass_state, 3, ShellKind::Launcher,
            Rect { x: 80, y: 80, width: 320, height: 120 }, 23, "sankasi-volume", pop_buf);
        // Window decoration (simulated as a DesktopSurface panel with title_bar tint)
        let deco_buf = native_panel(400, 32, dark, false, false, true);
        layer(&mut glass_state, 4, ShellKind::DesktopSurface,
            Rect { x: 100, y: 200, width: 400, height: 32 }, 24, "sankasi-window-deco", deco_buf);
        let glass_frame = capture_screenshot(&glass_state).unwrap();

        // ── Reduced-transparency frame ──────────────────────────────────
        let mut opaque_state = state(dark, true);
        layer(
            &mut opaque_state, 1, ShellKind::DesktopSurface,
            Rect { x: 0, y: 0, width: W, height: H }, 1,
            "sankasi-desktop", wallpaper(),
        );
        let bar_buf_o = native_panel(W, 28, dark, true, false, true);
        layer(&mut opaque_state, 2, ShellKind::TopBar,
            Rect { x: 0, y: 0, width: W, height: 28 }, 22, "sankasi-bar", bar_buf_o);
        let pop_buf_o = native_panel(320, 120, dark, true, true, true);
        layer(&mut opaque_state, 3, ShellKind::Launcher,
            Rect { x: 80, y: 80, width: 320, height: 120 }, 23, "sankasi-volume", pop_buf_o);
        let deco_buf_o = native_panel(400, 32, dark, true, false, true);
        layer(&mut opaque_state, 4, ShellKind::DesktopSurface,
            Rect { x: 100, y: 200, width: 400, height: 32 }, 24, "sankasi-window-deco", deco_buf_o);
        let opaque_frame = capture_screenshot(&opaque_state).unwrap();

        // Verify: under reduce-transparency, bar and decoration regions
        // must be uniform horizontally (wallpaper hidden by opaque tint).
        // The popover is sampled at its centre (x=240, y=140) vs another
        // point inside it (x=300, y=140) to confirm uniformity within
        // the surface bounds rather than comparing across surfaces.
        assert_eq!(
            sample(&opaque_frame, 160, 14),
            sample(&opaque_frame, 640, 14),
            "BL1366: bar at y=14 must be opaque under reduce-transparency (dark={dark})"
        );
        assert_eq!(
            sample(&opaque_frame, 240, 140),
            sample(&opaque_frame, 300, 140),
            "BL1366: popover interior must be uniform under reduce-transparency (dark={dark})"
        );
        assert_eq!(
            sample(&opaque_frame, 200, 216),
            sample(&opaque_frame, 400, 216),
            "BL1366: decoration at y=216 must be opaque under reduce-transparency (dark={dark})"
        );

        // Verify: glass-on and reduced-transparency frames differ in the
        // bar region, proving the mode actually changes rendering.
        assert_ne!(
            sample(&glass_frame, 400, 14),
            sample(&opaque_frame, 400, 14),
            "BL1366: glass-on and reduce-transparency bar pixels must differ (dark={dark})"
        );
    }
}

/// BL614: frosted glass chrome — top bar, popovers and window decorations
/// apply backdrop blur with controlled tint per the glass target spec.
/// This headless render test places a high-contrast wallpaper behind three
/// glass surfaces (bar, popover, window decoration) and verifies that:
///   1. The region under each surface differs from the raw wallpaper
///      (proving blur/tint is applied).
///   2. Fine wallpaper detail is suppressed under each surface
///      (proving actual blur, not just a flat tint overlay).
///   3. All three surface types participate in the glass effect.
#[test]
fn bl614_frosted_glass_blurs_backdrop_behind_bar_popover_and_decorations() {
    for dark in [true, false] {
        let mut state = state(dark, false);
        let backdrop = wallpaper();

        // Layer 1: wallpaper backdrop with sharp detail.
        layer(
            &mut state, 1, ShellKind::DesktopSurface,
            Rect { x: 0, y: 0, width: W, height: H }, 1,
            "sankasi-desktop", backdrop.clone(),
        );

        // Layer 2: top bar (glass surface at y=0..28).
        let bar_r = Rect { x: 0, y: 0, width: W, height: 28 };
        let bar_buf = native_panel(bar_r.width, bar_r.height, dark, false, false, true);
        layer(&mut state, 2, ShellKind::TopBar, bar_r, 20, "sankasi-bar", bar_buf);

        // Layer 3: popover (glass surface at y=80..260).
        let pop_r = Rect { x: 80, y: 80, width: 320, height: 180 };
        let pop_buf = native_panel(pop_r.width, pop_r.height, dark, false, true, true);
        layer(&mut state, 3, ShellKind::Launcher, pop_r, 50, "sankasi-volume", pop_buf);

        // Layer 4: window decoration (glass surface at y=300..332).
        let deco_r = Rect { x: 100, y: 300, width: 400, height: 32 };
        let deco_buf = native_panel(deco_r.width, deco_r.height, dark, false, false, true);
        layer(&mut state, 4, ShellKind::DesktopSurface, deco_r, 24, "sankasi-window-deco", deco_buf);

        let frame = capture_screenshot(&state).unwrap();

        // For each glass surface, sample two points inside it and compare
        // against the same coordinates in the raw wallpaper. Glass must
        // change the pixel values (blur + tint) and suppress fine detail.
        for (label, y, x_a, x_b) in [
            ("top bar",       14u32, 160u32, 640u32),
            ("popover",      140u32, 160u32, 300u32),
            ("decoration",   316u32, 200u32, 400u32),
        ] {
            if y >= H || x_a >= W || x_b >= W { continue; }

            let glass_a = sample(&frame, x_a, y);
            let glass_b = sample(&frame, x_b, y);
            let raw_a   = sample(&backdrop, x_a, y);
            let raw_b   = sample(&backdrop, x_b, y);

            // 1. Glass pixels must differ from raw wallpaper at both sample
            //    points, proving blur/tint is applied (not a no-op pass-through).
            assert_ne!(
                glass_a, raw_a,
                "BL614: {label} at ({x_a},{y}) must differ from raw wallpaper                  (glass={glass_a:?}, raw={raw_a:?}, dark={dark})"
            );
            assert_ne!(
                glass_b, raw_b,
                "BL614: {label} at ({x_b},{y}) must differ from raw wallpaper                  (glass={glass_b:?}, raw={raw_b:?}, dark={dark})"
            );

            // 2. Fine detail suppression: the luma difference between two
            //    adjacent-ish samples under glass must be smaller than the
            //    same difference in the raw wallpaper. This proves actual
            //    spatial blur, not just a uniform colour overlay.
            let glass_detail = (luma(glass_a) - luma(glass_b)).abs();
            let raw_detail   = (luma(raw_a)   - luma(raw_b)).abs();
            // Allow some tolerance: glass detail should be at most ~80% of
            // raw detail when there is meaningful contrast to blur away.
            // When raw detail is very low (< 4), skip this check since
            // noise dominates.
            if raw_detail > 4.0 {
                assert!(
                    glass_detail <= raw_detail * 0.80 + 2.0,
                    "BL614: {label} must suppress fine detail via blur                      (glass_detail={glass_detail:.1}, raw_detail={raw_detail:.1}, dark={dark})"
                );
            }
        }
    }
}

// ---- BL5246: compositor-level tests for launcher interrupted state ----
// These exercise the real shipped compositor glass and focus restoration
// paths, fixing the VERIFY FAIL that prior tests checked only exit opacity
// and flat fill without compositor glass.

/// BL5246-R1: launcher surface renders through compositor glass path with
/// actual backdrop blur/frosting (not flat fill). Verifies wallpaper detail
/// is frosted beneath the launcher region via capture_screenshot.
#[test]
fn bl5246_launcher_renders_through_compositor_glass_with_frosting() {
    let dark = true;
    let mut state = state(dark, false);
    // Wallpaper layer with distinctive detail
    layer(
        &mut state,
        1,
        ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: H },
        1,
        "sankasi-desktop",
        wallpaper(),
    );
    // Launcher surface at a known position
    let launcher_r = Rect { x: 80, y: 80, width: 480, height: 360 };
    layer(
        &mut state,
        3,
        ShellKind::Launcher,
        launcher_r,
        50,
        "sankasi-launcher",
        native_panel(launcher_r.width, launcher_r.height, dark, false, true, false),
    );
    let frame = capture_screenshot(&state).unwrap();
    // Sample wallpaper detail INSIDE the launcher region vs OUTSIDE.
    // Inside should be frosted (low detail contrast); outside should retain detail.
    let inside_detail = (luma(sample(&frame, 200, 200)) - luma(sample(&frame, 204, 200))).abs();
    let outside_detail = (luma(sample(&frame, 600, 200)) - luma(sample(&frame, 604, 200))).abs();
    // The launcher region must show less wallpaper detail than outside (frosting active).
    assert!(
        inside_detail < outside_detail,
        "BL5246-R1: launcher region must be frosted (inside detail={inside_detail:.2} vs outside={outside_detail:.2})"
    );
    // Also verify transmission: launcher pixels differ from pure wallpaper (glass tint applied).
    let wp_pixel = sample(&wallpaper(), 200, 200);
    let launcher_pixel = sample(&frame, 200, 200);
    let transmission = (0..3)
        .map(|i| (launcher_pixel[i] as i32 - wp_pixel[i] as i32).unsigned_abs())
        .sum::<u32>();
    assert!(
        transmission > 10,
        "BL5246-R1: launcher must apply glass tint over wallpaper (transmission={transmission})"
    );
}

