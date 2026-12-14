//! BL5591: the Liquid Glass edge on the bar capsule, the status circles, the clock capsule, the context menus and the system dialogs, measured on
//! the CPU frame and the GPU frame. The bar and its circles are rendered by the real production painters and composited by the real compositor
//! (which adds the bar's own edge once at commit); the compositor-drawn menu and dialog panels are measured through the shared
//! `liquid_edge_rrect` the compositor draws them with (one raster, uploaded as it is, so both paths show the same pixels).
//! Every test prints one `TABLE` line per material and path: the rim and body luminance the maintainers asked for.
use crate::draw::{bar_capsule_edge, draw_bar_material_for_test, fill_rounded_rect, liquid_capsule_edge, paint_network_button};
use sankasi_compositor::state::ShellKind;
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

const FW: u32 = 1280;
const FH: u32 = 720;
const WALL: [u8; 3] = [120, 150, 190];
const BAR_AT: (u32, u32) = (200, 100);

fn luma3(p: &[u8]) -> f64 { 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64 }

fn composite_bar(pm: &Pixmap, dark: bool) -> (Vec<u8>, Option<Vec<u8>>) {
    composite_layer(Some(pm), ShellKind::TopBar, "sankasi-top-bar", true, dark)
}

/// A layer surface of `kind` / `ns` holding `pm` (none: no surface at all, the wallpaper alone), `visible` or hidden, over the flat wallpaper.
fn composite_layer(pm: Option<&Pixmap>, kind: ShellKind, ns: &str, visible: bool, dark: bool) -> (Vec<u8>, Option<Vec<u8>>) {
    use sankasi_compositor::{
        shell::capture_screenshot,
        state::{ClientBufferPixels, CompositorState, OutputConfig, Rect as CRect, ShellSurfaceId},
    };
    let cfg = OutputConfig { name: "BL5591".into(), physical_size: (FW, FH), scale: 1.0, ..Default::default() };
    let mut state = CompositorState::new(cfg);
    state.windows_dark = dark;
    state.active_theme.variant = if dark { "dark" } else { "light" }.into();
    state.display_modes.reduced_motion = true;
    state.cursor_position = (FW as f64 - 5.0, FH as f64 - 5.0);
    let wall: Vec<u8> = (0..FW * FH).flat_map(|_| [WALL[0], WALL[1], WALL[2], 255]).collect();
    sankasi_compositor::layer_shell::register_layer_surface(&mut state, ShellSurfaceId(1), ShellKind::Wallpaper, CRect { x: 0, y: 0, width: FW, height: FH }, 0, 0, None, String::new());
    sankasi_compositor::layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(1), ClientBufferPixels { width: FW, height: FH, scale: 1, pixels: wall });
    if let Some(pm) = pm {
        let (pw, ph) = (pm.width(), pm.height());
        sankasi_compositor::layer_shell::register_layer_surface(&mut state, ShellSurfaceId(2), kind, CRect { x: BAR_AT.0 as i32, y: BAR_AT.1 as i32, width: pw, height: ph }, 50, 0, None, ns.into());
        if let Some(ss) = state.shell_surfaces.get_mut(&ShellSurfaceId(2)) { ss.visible = visible; }
        sankasi_compositor::layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(2), ClientBufferPixels { width: pw, height: ph, scale: 1, pixels: pm.data().to_vec() });
    }
    let cpu = capture_screenshot(&state).unwrap();
    let gpu = (|| {
        use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
        let ctx = GlContext::new(None).ok()?;
        let target = OffscreenTarget::new(&ctx.gl, FW, FH).ok()?;
        let mut gpu = GpuCompositor::new(ctx, Target::Offscreen(target), (FW, FH), true).ok()?;
        gpu.frame(&state, true, 0).ok()?;
        gpu.read_offscreen()
    })();
    (cpu, gpu)
}

/// The bar pixmap with `paint` drawn on it, composited: CPU and GPU frames.
fn bar_with(dark: bool, paint: impl Fn(&mut Pixmap, &Theme)) -> (Vec<u8>, Option<Vec<u8>>) {
    let theme = if dark { Theme::dark() } else { Theme::light() };
    // BL9365: BAR_HEIGHT changed from 36 to 28.
    let mut pm = Pixmap::new(800, 28).unwrap();
    draw_bar_material_for_test(&theme, false, &mut pm, 800.0, 28.0, 1.0);
    paint(&mut pm, &theme);
    composite_bar(&pm, dark)
}

fn at(f: &[u8], x: u32, y: u32) -> f64 { luma3(&f[((y * FW + x) * 4) as usize..]) }

fn mode(dark: bool) -> &'static str { if dark { "dark" } else { "light" } }

#[test]
fn bl5591_the_bar_and_its_circles_and_clock_capsule_wear_the_liquid_edge_on_both_paths() {
    for dark in [true, false] {
        // BL9365: BAR_BTN_Y changed from 4 to 2; BAR_BTN_H and clock capsule height now 24.
        // a 24 px glass circle at (100, 2), the white active circle at (200, 2), a clock capsule 96 x 24 at (320, 2), all on the bar
        let (cpu, gpu) = bar_with(dark, |pm, theme| {
            paint_network_button(theme, false, pm, 100.0, 2.0, 24.0, 24.0, "network-wireless-signal-good-symbolic", "network-wireless-signal-good-symbolic", None, 1.0, 0.0, false);
            paint_network_button(theme, false, pm, 200.0, 2.0, 24.0, 24.0, "network-wireless-signal-good-symbolic", "network-wireless-signal-good-symbolic", None, 1.0, 0.0, true);
            // BL9143: clock capsule uses material.bar glass treatment (0.32 α
            // fill + bar_capsule_edge rim) matching the production painter.
            let base = theme.token("surface_elevated").unwrap_or([40, 40, 48]);
            fill_rounded_rect(pm, 320.0, 2.0, 96.0, 24.0, 12.0, base, 0.32, 1.0);
            bar_capsule_edge(pm, theme.dark, 320.0, 2.0, 96.0, 24.0, 12.0, 1.0);
        });
        let mut frames = vec![("CPU", cpu)];
        if let Some(g) = gpu { frames.push(("GPU", g)); }
        let mut bar_rim = Vec::new();
        for (path, f) in &frames {
            let (bx, by) = BAR_AT;
            // the bar: the upper rim row against the body (the bar centre row at an empty x)
            // BL9365: BAR_HEIGHT changed from 36 to 28; body centre moves from 18 to 14, bottom scan from 30..35 to 22..27.
            let (row0, body) = ((0..4).map(|y| at(f, bx + 600, by + y)).fold(0.0, f64::max), at(f, bx + 600, by + 14));
            let bottom = (22..27).map(|y| at(f, bx + 600, by + y)).fold(f64::MAX, f64::min);
            eprintln!("TABLE|{}|bar|{path}|rim {row0:.1}|body {body:.1}|lower shadow {bottom:.1}", mode(dark));
            if dark {
                assert!(row0 >= body + 8.0, "bar {path}: the upper rim ({row0:.1}) is brighter than the body ({body:.1})");
            }
            assert!(bottom <= body - 1.0, "bar {path}: the lower inner shadow ({bottom:.1}) is darker than the body ({body:.1})");
            bar_rim.push(row0);
            // the glass circle: rim at the top of the circle, body beside the glyph, lower inner shadow near the bottom
            // BL9365: BAR_BTN_Y changed from 4 to 2; BAR_BTN_H from 28 to 24.
            for (name, cx, active) in [("circle", 100u32, false), ("circle-active", 200, true), ("clock-capsule", 320, false)] {
                let (cw, ch) = if name == "clock-capsule" { (96u32, 24u32) } else { (24, 24) };
                let mid = cx + cw / 2;
                let rim = (mid - 4..=mid + 4).flat_map(|x| (0..3).map(move |y| (x, y))).map(|(x, y)| at(f, bx + x, by + 2 + y)).fold(0.0, f64::max);
                // body: left of the glyph for a circle (6 px in from the edge), the left third for the clock capsule
                let body = at(f, bx + cx + if name == "clock-capsule" { 16 } else { 6 }, by + 2 + ch / 2);
                let shadow = (ch - 5..ch - 1).map(|y| at(f, bx + mid, by + 2 + y)).fold(f64::MAX, f64::min);
                let outside = at(f, bx + mid, by + 2 + ch + 2);
                eprintln!("TABLE|{}|{name}|{path}|rim {rim:.1}|body {body:.1}|lower shadow {shadow:.1}|outside below {outside:.1}", mode(dark));
                // BL9143: bar capsules (circles, clock) use material.bar which
                // has no bottom_shadow — they sit flat on the bar glass. Only
                // non-bar capsules (popovers, control centre tiles) carry the
                // lower inner shadow from control_centre tokens.
                // The bar itself still has its own bottom shadow from draw_bar_material.
                if name != "circle" && name != "circle-active" && name != "clock-capsule" {
                    assert!(shadow <= body - 3.0, "{name} {path}: the lower inner shadow ({shadow:.1}) is darker than the body ({body:.1})");
                }
                if !active && dark {
                    // BL9143: bar capsule rim is uniform α 0.10 (material.bar),
                    // not the directional 0.5 specular from control_centre.
                    // The rim is still measurably brighter than the body.
                    assert!(rim >= body + 2.0, "{name} {path}: the rim highlight ({rim:.1}) is brighter than the body ({body:.1})");
                }
            }
        }
        if bar_rim.len() == 2 {
            assert!((bar_rim[0] - bar_rim[1]).abs() <= 12.0, "bar: CPU rim {:.1} against GPU rim {:.1}", bar_rim[0], bar_rim[1]);
        }
    }
}

/// An opaque panel of `fill` with the shared edge, drawn the way the compositor draws a menu or a dialog (liquid_edge_rrect on the frame).
fn drawn_panel(fill: [u8; 3], radius: f32, dark: bool) -> (Vec<u8>, u32, u32) {
    let (w, h) = (400u32, 300u32);
    let mut px: Vec<u8> = (0..w * h).flat_map(|_| [fill[0], fill[1], fill[2], 255]).collect();
    sankasi_compositor::shell::glass::liquid_edge_rrect(&mut px, w, h, (0, 0, w, h), radius, "popover", dark, 1.0);
    (px, w, h)
}

#[test]
fn bl5591_context_menus_and_system_dialogs_wear_the_liquid_edge() {
    for dark in [true, false] {
        let fill = if dark { [30u8, 34, 42] } else { [238u8, 240, 245] };
        for (name, radius) in [("menu", 10.0f32), ("dialog", 16.0)] {
            let (px, w, h) = drawn_panel(fill, radius, dark);
            let l = |x: u32, y: u32| luma3(&px[((y * w + x) * 4) as usize..]);
            let rim = (w / 8..w / 2).flat_map(|x| (0..3).map(move |y| (x, y))).map(|(x, y)| l(x, y)).fold(0.0, f64::max);
            let body = l(w / 2, h / 2);
            let shadow = (h - 6..h - 1).map(|y| l(w / 2, y)).fold(f64::MAX, f64::min);
            eprintln!("TABLE|{}|{name}|CPU/GPU (one raster)|rim {rim:.1}|body {body:.1}|lower shadow {shadow:.1}", mode(dark));
            if dark {
                assert!(rim >= body + 12.0, "{name}: the upper rim ({rim:.1}) is brighter than the body ({body:.1})");
            }
            assert!(shadow <= body - 3.0, "{name}: the lower inner shadow ({shadow:.1}) is darker than the body ({body:.1})");
        }
    }
}

/// BL5592 (loop 59): a hidden, empty or body-less glass layer adds zero pixels, on the CPU frame and the GPU frame. The ghost was a large white rounded
/// outline with no glass body on the empty desktop: the edge of a layer that is not showing a glass body.
#[test]
fn bl5592_a_hidden_or_clear_glass_layer_adds_zero_pixels_on_cpu_and_gpu() {
    for dark in [true, false] {
        let (wall_cpu, wall_gpu) = composite_layer(None, ShellKind::Launcher, "sankasi-wifi-menu", true, dark);
        let rect = |f: &[u8], x0: u32, y0: u32, w: u32, h: u32| -> Vec<u8> { (y0..y0 + h).flat_map(|y| f[((y * FW + x0) * 4) as usize..((y * FW + x0 + w) * 4) as usize].to_vec()).collect() };
        let (x0, y0, w, h) = (BAR_AT.0 - 8, BAR_AT.1 - 8, 420u32, 320u32);
        // (a) a fully clear buffer, (b) an opaque panel on a HIDDEN surface, (c) a clear body that only carries a 1 px outline
        let clear = Pixmap::new(400, 300).unwrap();
        let mut panel = Pixmap::new(400, 300).unwrap();
        panel.fill(tiny_skia::Color::from_rgba8(40, 44, 54, 255));
        let mut ring = Pixmap::new(400, 300).unwrap();
        for x in 0..400u32 { for y in [0u32, 299] { ring.pixels_mut()[(y * 400 + x) as usize] = tiny_skia::PremultipliedColorU8::from_rgba(30, 30, 30, 255).unwrap(); } }
        for y in 0..300u32 { for x in [0u32, 399] { ring.pixels_mut()[(y * 400 + x) as usize] = tiny_skia::PremultipliedColorU8::from_rgba(30, 30, 30, 255).unwrap(); } }
        for (case, pm, visible) in [("clear buffer", &clear, true), ("hidden panel", &panel, false)] {
            let (cpu, gpu) = composite_layer(Some(pm), ShellKind::Launcher, "sankasi-wifi-menu", visible, dark);
            assert_eq!(rect(&cpu, x0, y0, w, h), rect(&wall_cpu, x0, y0, w, h), "{case}: a hidden or clear glass layer must add zero pixels on the CPU frame (dark={dark})");
            if let (Some(g), Some(wg)) = (gpu, wall_gpu.as_ref()) {
                assert_eq!(rect(&g, x0, y0, w, h), rect(wg, x0, y0, w, h), "{case}: a hidden or clear glass layer must add zero pixels on the GPU frame (dark={dark})");
            }
        }
        // the outline-only layer: the outline keeps its own pixels (no rim added to it) and the empty body shows the wallpaper
        let (cpu, gpu) = composite_layer(Some(&ring), ShellKind::Launcher, "sankasi-wifi-menu", true, dark);
        for (path, f, wall) in [("CPU", Some(cpu), Some(wall_cpu.clone())), ("GPU", gpu, wall_gpu.clone())] {
            let (Some(f), Some(wall)) = (f, wall) else { continue };
            let at4 = |f: &[u8], x: u32, y: u32| [f[((y * FW + x) * 4) as usize], f[((y * FW + x) * 4 + 1) as usize], f[((y * FW + x) * 4 + 2) as usize]];
            assert_eq!(at4(&f, BAR_AT.0 + 200, BAR_AT.1), [30, 30, 30], "{path}: the outline keeps its own colour, no edge added (dark={dark})");
            assert_eq!(rect(&f, BAR_AT.0 + 5, BAR_AT.1 + 5, 390, 290), rect(&wall, BAR_AT.0 + 5, BAR_AT.1 + 5, 390, 290), "{path}: the clear body shows the wallpaper untouched (dark={dark})");
        }
    }
}

/// BL5591: the menu/dialog liquid edge must produce identical rim and body
/// luminance on both CPU and GPU paths when composited through the real
/// compositor. The previous test called liquid_edge_rrect directly on an
/// opaque raster without compositing, so it could not detect incorrect GPU
/// premultiplication from missing alpha updates. This test uploads the
/// edge-treated panel as a layer surface and verifies both paths match.
#[test]
fn bl5591_menu_dialog_edge_matches_on_cpu_and_gpu_via_compositor() {
    use sankasi_compositor::state::ShellKind;
    for dark in [true, false] {
        let fill = if dark { [30u8, 34, 42] } else { [238u8, 240, 245] };
        for (name, radius, kind) in [("menu", 10.0f32, ShellKind::ControlCentre), ("dialog", 16.0, ShellKind::Launcher)] {
            // Build the panel with liquid edge applied, then composite as a layer.
            let (px, pw, ph) = drawn_panel(fill, radius, dark);
            let pm = Pixmap::from_vec(px.clone(), tiny_skia::IntSize::from_wh(pw, ph).unwrap()).unwrap();
            let (cpu, gpu) = composite_layer(Some(&pm), kind, "sankasi-test-panel", true, dark);
            let mut rims = Vec::new();
            // BL5591 VERIFY FAIL fix: GPU output must exist; do not silently
            // substitute CPU when GPU fails — that hides real GPU regressions.
            let gpu_frame = gpu.as_ref().expect(
                "BL5591: GPU compositor must produce a frame for menu/dialog edge verification; \
                 silent CPU fallback hides GPU rendering defects"
            );
            for (path, f) in [("CPU", &cpu), ("GPU", gpu_frame)] {
                let l = |x: u32, y: u32| luma3(&f[((y * FW + x) * 4) as usize..]);
                let (bx, by) = BAR_AT;
                let rim = (pw / 8..pw / 2).flat_map(|x| (0..3).map(move |y| (x, y)))
                    .map(|(x, y)| l(bx + x, by + y)).fold(0.0, f64::max);
                let body = l(bx + pw / 2, by + ph / 2);
                let shadow = (ph - 6..ph - 1).map(|y| l(bx + pw / 2, by + y)).fold(f64::MAX, f64::min);
                eprintln!("TABLE|{}|{name}-composited|{path}|rim {rim:.1}|body {body:.1}|lower shadow {shadow:.1}", mode(dark));
                if dark {
                    assert!(rim >= body + 8.0, "{name} {path}: upper rim ({rim:.1}) must be brighter than body ({body:.1})");
                }
                assert!(shadow <= body - 1.0, "{name} {path}: lower inner shadow ({shadow:.1}) must be darker than body ({body:.1})");
                rims.push(rim);
            }
            // CPU and GPU rim luminance must agree within tolerance, proving
            // the alpha updates in liquid_edge_rrect produce correct GPU
            // premultiplication (no double-darkening or missing edge).
            if rims.len() == 2 {
                assert!((rims[0] - rims[1]).abs() <= 15.0,
                    "{name}: CPU rim {:.1} vs GPU rim {:.1} differ too much — \
                     alpha updates may be incorrect for GPU premultiplication",
                    rims[0], rims[1]);
            }
        }
    }
}
