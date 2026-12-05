//! BL1222: measure the lower contact/ambient footprint in composed frames,
//! including fully opaque clients. No backend may mistake frost eligibility for elevation.
use sankasi_compositor::{
    gpu::{GlContext, GpuCompositor, OffscreenTarget, Target},
    layer_shell, shell,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
};
const WIDTH: u32 = 800;
const HEIGHT: u32 = 800;
const PANEL: Rect = Rect {
    x: 100,
    y: 70,
    width: 240,
    height: 180,
};
fn scene(scale: f64) -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL1222-lower-shadow".into(),
        physical_size: (WIDTH, HEIGHT),
        scale,
        ..Default::default()
    });
    state.cursor_position = (790., 590.);
    state.display_modes.reduced_motion = true;
    state.active_theme.motion.reduce_motion = true;
    let rect = Rect {
        x: 0,
        y: 0,
        width: (WIDTH as f64 / scale) as u32,
        height: (HEIGHT as f64 / scale) as u32,
    };
    layer_shell::register_layer_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::DesktopSurface,
        rect,
        0,
        0,
        None,
        "shadow-test-wall".into(),
    );
    layer_shell::set_layer_buffer(
        &mut state,
        ShellSurfaceId(1),
        ClientBufferPixels {
            width: rect.width,
            height: rect.height,
            scale: 1,
            pixels: [28, 32, 40, 255].repeat((rect.width * rect.height) as usize),
        },
    );
    state
}
fn popup(state: &mut CompositorState, namespace: &str, alpha: u8, layer: u32) {
    layer_shell::register_layer_surface(
        state,
        ShellSurfaceId(2),
        ShellKind::Launcher,
        PANEL,
        layer,
        0,
        None,
        namespace.into(),
    );
    let radius = shell::layer_corner_radius(ShellKind::Launcher, namespace) as f32;
    let mut pixels = Vec::new();
    for y in 0..PANEL.height {
        for x in 0..PANEL.width {
            // Binary rounded coverage deliberately has no incidental antialias alpha.
            // A solid client must still cast elevation without triggering backdrop blur.
            let inside = shell::corner_coverage(
                x.min(PANEL.width - 1 - x) as f32,
                y.min(PANEL.height - 1 - y) as f32,
                radius,
            ) >= 0.5;
            let pixel = if inside {
                [alpha / 8, alpha / 7, alpha / 6, alpha]
            } else {
                [0, 0, 0, 0]
            };
            pixels.extend_from_slice(&pixel);
        }
    }
    layer_shell::set_layer_buffer(
        state,
        ShellSurfaceId(2),
        ClientBufferPixels {
            width: PANEL.width,
            height: PANEL.height,
            scale: 1,
            pixels,
        },
    );
}
fn value(frame: &[u8], scale: f64, x: f64, y: f64) -> i32 {
    frame[(((y * scale).floor() as u32 * WIDTH + (x * scale).floor() as u32) * 4) as usize] as i32
}
fn measure(before: &[u8], after: &[u8], scale: f64, namespace: &str) {
    let bottom = (PANEL.y + PANEL.height as i32) as f64;
    // BL3794: e3 ambient is y 14 / blur 32 (dark-elevation addendum 2): sampled where it is, not past its tail at +32
    let ambient = if namespace == "sankasi-launcher" {
        16.
    } else {
        12.
    };
    let drop =
        |dy: f64| value(before, scale, 220., bottom + dy) - value(after, scale, 220., bottom + dy);
    let (contact, ambient_drop) = (drop(1.), drop(ambient));
    eprintln!("{namespace} {scale}x contact={contact}/28 ambient={ambient_drop}/28");
    assert!(
        contact >= 5, // e3 contact 0.26 (addendum 2)
        "{namespace} {scale}x: lower contact missing: {contact}"
    );
    assert!(
        ambient_drop >= 2 && contact > ambient_drop,
        "{namespace} {scale}x: distinct ambient missing: {ambient_drop}"
    );
    let profile: Vec<_> = (1..120).map(|dy| drop(dy as f64)).collect();
    assert!(
        profile.windows(2).all(|v| v[1] <= v[0] + 1),
        "no detached shadow band: {profile:?}"
    );
    assert_eq!(drop(120.), 0, "no distant halo");
}
#[test]
fn bl1222_cpu_lower_shadows_survive_opaque_panels_and_fractional_outputs() {
    for scale in [1., 1.25, 1.5, 2.] {
        for layer in [2, 50] {
            for namespace in ["sankasi-launcher", "sankasi-notifications"] {
                for alpha in [180, 255, 0] {
                    let mut state = scene(scale);
                    let before = shell::capture_screenshot(&state).unwrap();
                    popup(&mut state, namespace, alpha, layer);
                    let after = shell::capture_screenshot(&state).unwrap();
                    if alpha == 0 {
                        assert_eq!(
                            after, before,
                            "fully transparent client has no shadow ghost"
                        );
                    } else {
                        measure(&before, &after, scale, namespace);
                    }
                    state.display_modes.reduced_transparency = true;
                    let solid = shell::capture_screenshot(&state).unwrap();
                    assert_eq!(
                        value(&solid, scale, 220., 251.),
                        value(&before, scale, 220., 251.),
                        "explicit solid accessibility mode clears elevation"
                    );
                    state.display_modes.reduced_transparency = false;
                    let restored = shell::capture_screenshot(&state).unwrap();
                    if alpha != 0 {
                        measure(&before, &restored, scale, namespace);
                    }
                    let mut empty = state.shell_surfaces[&ShellSurfaceId(2)]
                        .client_pixels
                        .clone()
                        .unwrap();
                    let painted = empty.clone();
                    empty.pixels.fill(0);
                    layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(2), empty);
                    assert_eq!(
                        shell::capture_screenshot(&state).unwrap(),
                        before,
                        "transparent commit must clear the old shadow before surface removal"
                    );
                    layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(2), painted);
                    let repainted = shell::capture_screenshot(&state).unwrap();
                    if alpha != 0 {
                        measure(&before, &repainted, scale, namespace);
                    } else {
                        assert!(repainted == before, "transparent repaint has no CPU ghost");
                    }
                    layer_shell::remove_layer_surface(&mut state, ShellSurfaceId(2));
                    assert_eq!(
                        shell::capture_screenshot(&state).unwrap(),
                        before,
                        "dismissed panel leaves no shadow"
                    );
                }
            }
        }
    }
}
#[test]
#[serial_test::serial(gpu)]
fn bl1222_gpu_lower_shadows_survive_opaque_panels_without_blurring_them() {
    for scale in [1., 2.] {
        let mut state = scene(scale);
        let context = GlContext::new(None).expect("Mesa EGL is required");
        let target = OffscreenTarget::new(&context.gl, WIDTH, HEIGHT).unwrap();
        let mut gpu =
            GpuCompositor::new(context, Target::Offscreen(target), (WIDTH, HEIGHT), true).unwrap();
        gpu.frame(&state, true, 0).unwrap();
        let before = gpu.read_offscreen().unwrap();
        for namespace in ["sankasi-launcher", "sankasi-notifications"] {
            for alpha in [180, 255, 0] {
                let blurs = gpu.blurs;
                popup(&mut state, namespace, alpha, 50);
                gpu.frame(&state, true, 0).unwrap();
                let after = gpu.read_offscreen().unwrap();
                if alpha == 0 {
                    assert_eq!(
                        after, before,
                        "fully transparent client has no GPU shadow ghost"
                    );
                } else {
                    measure(&before, &after, scale, namespace);
                }
                if alpha == 255 || alpha == 0 {
                    assert_eq!(gpu.blurs, blurs, "opaque clients must not trigger frost");
                }
                let cpu = shell::capture_screenshot(&state).unwrap();
                for dy in 1..90 {
                    assert!(
                        (value(&cpu, scale, 220., 250. + dy as f64)
                            - value(&after, scale, 220., 250. + dy as f64))
                        .abs()
                            <= 2,
                        "CPU/GPU footprint parity"
                    );
                }
                state.display_modes.reduced_transparency = true;
                gpu.frame(&state, true, 0).unwrap();
                let solid = gpu.read_offscreen().unwrap();
                assert_eq!(
                    value(&solid, scale, 220., 251.),
                    value(&before, scale, 220., 251.)
                );
                state.display_modes.reduced_transparency = false;
                gpu.frame(&state, true, 0).unwrap();
                let restored = gpu.read_offscreen().unwrap();
                if alpha != 0 {
                    measure(&before, &restored, scale, namespace);
                }
                let mut empty = state.shell_surfaces[&ShellSurfaceId(2)]
                    .client_pixels
                    .clone()
                    .unwrap();
                let painted = empty.clone();
                empty.pixels.fill(0);
                layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(2), empty);
                gpu.frame(&state, true, 0).unwrap();
                assert!(
                    gpu.read_offscreen().unwrap() == before,
                    "transparent commit must clear the old GPU shadow before surface removal"
                );
                layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(2), painted);
                gpu.frame(&state, true, 0).unwrap();
                let repainted = gpu.read_offscreen().unwrap();
                if alpha != 0 {
                    measure(&before, &repainted, scale, namespace);
                } else {
                    assert!(repainted == before, "transparent repaint has no GPU ghost");
                }
                layer_shell::remove_layer_surface(&mut state, ShellSurfaceId(2));
                gpu.frame(&state, true, 0).unwrap();
                assert_eq!(
                    gpu.read_offscreen().unwrap(),
                    before,
                    "dismissed panel leaves no GPU shadow"
                );
            }
        }
    }
}
