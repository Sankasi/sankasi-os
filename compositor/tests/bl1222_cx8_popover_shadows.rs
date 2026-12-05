//! Pixel evidence for the six native popover shadows and their removal.
use sankasi_compositor::{gpu::{GlContext, GpuCompositor, OffscreenTarget, Target},
    layer_shell, shell, state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId}};

fn surface(state: &mut CompositorState, id: u64, namespace: &str, rect: Rect, kind: ShellKind, value: u8, layer: u32) {
    layer_shell::register_layer_surface(state, ShellSurfaceId(id), kind, rect, layer, 0, None, namespace.into());
    layer_shell::set_layer_buffer(state, ShellSurfaceId(id), ClientBufferPixels {
        width: rect.width, height: rect.height, scale: 1,
        pixels: [value, value, value, if kind == ShellKind::Launcher { 180 } else { 255 }].repeat((rect.width * rect.height) as usize),
    });
}

#[test]
#[serial_test::serial(gpu)]
fn bl1222_native_popover_contact_ambient_and_dismissal_pixels() {
    for (scale, popup_layer) in [1.0, 2.0].into_iter().flat_map(|scale| [2, 50].map(move |layer| (scale, layer))) {
        let mut state = CompositorState::new(OutputConfig {
            name: "bl1222-cx8".into(), physical_size: (800, 600), scale,
            refresh_hz: 60, ..Default::default()
        });
        let logical = Rect { x: 0, y: 0, width: (800.0 / scale) as u32, height: (600.0 / scale) as u32 };
        surface(&mut state, 1, "", logical, ShellKind::DesktopSurface, 200, 0);
        let ctx = GlContext::new(None).expect("Mesa EGL is required for native popover regression");
        let target = OffscreenTarget::new(&ctx.gl, 800, 600).unwrap();
        let mut gpu = GpuCompositor::new(ctx, Target::Offscreen(target), (800, 600), true).unwrap();
        gpu.frame(&state, true, 0).unwrap();
        let baseline = gpu.read_offscreen().unwrap();
        for namespace in ["sankasi-calendar", "sankasi-notifications", "sankasi-battery-menu",
            "sankasi-user-menu", "sankasi-volume-menu", "sankasi-wifi-menu"] {
            let rect = Rect { x: 100, y: 70, width: 180, height: 120 };
            let before_base = gpu.base_frames;
            surface(&mut state, 2, namespace, rect, ShellKind::Launcher, 40, popup_layer);
            gpu.frame(&state, true, 0).unwrap();
            assert!(gpu.layered_frames > 0, "exercise native GPU layers");
            if popup_layer >= shell::ABOVE_WINDOWS {
                assert_eq!(gpu.base_frames, before_base, "real popovers must use the native overlay pass");
                assert!(gpu.blurs > 0, "exercise native glass blur and its shadow shader");
            } else {
                assert!(gpu.base_frames > before_base, "retain the below-window background upload regression");
            }
            let rendered = gpu.read_offscreen().unwrap();
            let cpu = shell::capture_screenshot(&state).unwrap();
            let index = |x: f64, y: f64| (((y * scale) as u32 * 800 + (x * scale) as u32) * 4) as usize;
            let sample = |image: &[u8], y: f64| image[index(190.0, y)] as i32;
            let contact = sample(&baseline, 192.0) - sample(&rendered, 192.0);
            let ambient = sample(&baseline, 216.0) - sample(&rendered, 216.0);
            assert!(contact > 12, "{namespace} scale={scale}: missing contact shadow ({contact})");
            assert!(ambient > 0 && contact > 2 * ambient,
                "{namespace} scale={scale}: contact={contact}, ambient={ambient}");
            assert!((sample(&baseline, 250.0) - sample(&rendered, 250.0)).abs() <= 1,
                "{namespace} scale={scale}: distant halo");
            for y in 192..250 {
                let i = index(190.0, y as f64);
                assert!((0..3).all(|c| rendered[i + c].abs_diff(cpu[i + c]) <= 3),
                    "{namespace} scale={scale}: CPU/GPU shadow mismatch at row {y}, layer {popup_layer}: GPU {:?}, CPU {:?}", &rendered[i..i+3], &cpu[i..i+3]);
            }
            layer_shell::remove_layer_surface(&mut state, ShellSurfaceId(2));
            gpu.frame(&state, true, 0).unwrap();
            assert!(gpu.read_offscreen().unwrap() == baseline,
                "{namespace} scale={scale}: dismissed popover left stale panel/shadow pixels");
        }
    }
}

// Native GPU composition explicitly rejects fractional outputs; the exact CPU
// compositor supplies those frames. Verify its real pixels and cleanup as well.
#[test]
#[serial_test::serial(gpu)]
fn bl1222_fractional_popover_shadow_and_dismissal_pixels() {
    for (scale, popup_layer) in [1.25, 1.5].into_iter().flat_map(|scale| [2, 50].map(move |layer| (scale, layer))) {
        let mut state = CompositorState::new(OutputConfig {
            name: "bl1222-cx8-fractional".into(), physical_size: (800, 600), scale,
            refresh_hz: 60, ..Default::default()
        });
        surface(&mut state, 1, "", Rect { x: 0, y: 0,
            width: (800.0 / scale) as u32, height: (600.0 / scale) as u32 }, ShellKind::DesktopSurface, 200, 0);
        let baseline = shell::capture_screenshot(&state).unwrap();
        for namespace in ["sankasi-calendar", "sankasi-notifications", "sankasi-battery-menu",
            "sankasi-user-menu", "sankasi-volume-menu", "sankasi-wifi-menu"] {
            surface(&mut state, 2, namespace, Rect { x: 100, y: 70, width: 180, height: 120 }, ShellKind::Launcher, 40, popup_layer);
            let rendered = shell::capture_screenshot(&state).unwrap();
            let sample = |image: &[u8], y: f64| image[(((y * scale) as u32 * 800 + (190.0 * scale) as u32) * 4) as usize] as i32;
            let contact = sample(&baseline, 192.0) - sample(&rendered, 192.0);
            let ambient = sample(&baseline, 216.0) - sample(&rendered, 216.0);
            assert!(contact > 12, "{namespace} scale={scale}: contact={contact}");
            assert!(ambient > 0 && contact > 2 * ambient,
                "{namespace} scale={scale}: contact={contact}, ambient={ambient}");
            assert!((sample(&baseline, 250.0) - sample(&rendered, 250.0)).abs() <= 1,
                "{namespace} scale={scale}: distant halo");
            layer_shell::remove_layer_surface(&mut state, ShellSurfaceId(2));
            assert!(shell::capture_screenshot(&state).unwrap() == baseline,
                "{namespace} scale={scale}: dismissed fractional popover left stale pixels");
        }
    }
}
