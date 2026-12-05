//! Real composed frames: fractional client restoration must respect the same
//! popover elevation and accessibility settings as the initial scene pass.
use sankasi_compositor::{
    layer_shell, shell,
    state::{
        ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId,
        WindowId,
    },
    windows,
};

const CLIENT: [u8; 4] = [200, 210, 220, 255];
const POPOVERS: [&str; 6] = [
    "sankasi-calendar",
    "sankasi-notifications",
    "sankasi-battery-menu",
    "sankasi-user-menu",
    "sankasi-volume-menu",
    "sankasi-wifi-menu",
];

fn scene(scale: f64, namespace: &str, reduced: bool) -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL1222-fractional-shadow".into(),
        physical_size: (960, 640),
        scale,
        ..Default::default()
    });
    state.display_modes.reduced_transparency = reduced;
    state.display_modes.reduced_motion = true;
    state.cursor_position = (500.0, 350.0);
    let rect = Rect {
        x: 80,
        y: 160,
        width: 240,
        height: 140,
    };
    let id = WindowId(1);
    windows::add_window(
        &mut state,
        id,
        "Native fractional client".into(),
        rect,
        String::new(),
    );
    let window = state.windows.get_mut(&id).unwrap();
    window.geometry = rect;
    window.chrome = false;
    window.ssd_radius = 0;
    window.client_dest = Some((rect.width, rect.height));
    let (w, h) = (
        (rect.width as f64 * scale).round() as u32,
        (rect.height as f64 * scale).round() as u32,
    );
    window.client_pixels = Some(ClientBufferPixels {
        width: w,
        height: h,
        scale: 1,
        pixels: CLIENT.repeat((w * h) as usize),
    });
    state.motion.active.clear();
    state.retained.entering.clear();
    let popup = ShellSurfaceId(2);
    layer_shell::register_layer_surface(
        &mut state,
        popup,
        ShellKind::Launcher,
        Rect {
            x: 80,
            y: 40,
            width: 240,
            height: 120,
        },
        30,
        0,
        None,
        namespace.into(),
    );
    layer_shell::set_layer_buffer(
        &mut state,
        popup,
        ClientBufferPixels {
            width: 240,
            height: 120,
            scale: 1,
            pixels: [33, 38, 46, if reduced { 255 } else { 184 }].repeat(240 * 120),
        },
    );
    assert_eq!(
        shell::fractional_exact::exact_windows(&state),
        vec![id],
        "the popup touches but does not overlap the native client"
    );
    assert!(
        shell::fractional_exact::exact_layer_surfaces(&state).is_empty(),
        "exercise restoration beneath an integer-buffer popover"
    );
    state
}

fn at(frame: &[u8], x: u32, y: u32) -> [u8; 4] {
    frame[((y * 960 + x) * 4) as usize..((y * 960 + x) * 4 + 4) as usize]
        .try_into()
        .unwrap()
}

#[test]
fn bl1222_reduced_transparency_cannot_restore_ghost_popover_shadows_over_exact_clients() {
    for scale in [1.25f64, 1.5, 1.75] {
        for namespace in POPOVERS {
            let state = scene(scale, namespace, true);
            let frame = shell::capture_screenshot(&state).unwrap();
            let (x, y) = (
                (80.0 * scale).round() as u32,
                (160.0 * scale).round() as u32,
            );
            let client = state.windows[&WindowId(1)].client_pixels.as_ref().unwrap();
            for dy in 0..client.height {
                for dx in 0..client.width {
                    assert_eq!(at(&frame, x + dx, y + dy), CLIENT,
                        "{namespace} scale={scale}: solid mode must preserve every native client pixel, including beneath the popover's disabled shadow");
                }
            }
        }
    }
}

#[test]
fn bl1222_normal_glass_retains_contact_and_ambient_elevation_over_exact_clients() {
    for scale in [1.25f64, 1.5, 1.75] {
        for namespace in POPOVERS {
            let state = scene(scale, namespace, false);
            let frame = shell::capture_screenshot(&state).unwrap();
            let darkness = |logical_y: f64| {
                CLIENT[0] as i32 - at(&frame, 250, (logical_y * scale).round() as u32)[0] as i32
            };
            let contact = darkness(162.0);
            let ambient = darkness(184.0);
            assert!(
                contact > 12,
                "{namespace}: a visible contact shadow remains ({contact})"
            );
            assert!(
                ambient > 0 && contact > ambient,
                "{namespace}: contact and ambient falloff stay distinct ({contact}, {ambient})"
            );
            assert_eq!(
                darkness(260.0),
                0,
                "{namespace}: no distant glow over the client"
            );
        }
    }
}
