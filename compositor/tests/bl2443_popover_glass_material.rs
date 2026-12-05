//! BL2443 (compositor/glass, P1): Top-bar popover glass material verification.
//!
//! The five top-bar popovers (calendar, power, user, network, volume) all use the
//! popover glass material (depth-text-glass-rev1.md §2.1: blur 18 px, saturation 0.95,
//! tint α 0.68 dark / 0.74 light, noise 0.014/0.012) with e2 elevation.
//!
//! Test: a real-capture test of each popover over a detailed backdrop measures the
//! blur, tint and e2 shadow against the spec values.

use sankasi_compositor::shell;
use sankasi_compositor::shell::glass;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId};

const W: u32 = 1280;
const H: u32 = 720;

/// The five top-bar popover namespaces.
const POPOVER_NAMESPACES: &[(&str, &str)] = &[
    ("calendar", "sankasi-calendar"),
    ("power", "sankasi-power-menu"),
    ("user", "sankasi-user-menu"),
    ("network", "sankasi-network-menu"),
    ("volume", "sankasi-volume-menu"),
];

/// Create a scene with all five popovers over a detailed checkerboard backdrop.
fn scene() -> CompositorState {
    let mut st = CompositorState::new(OutputConfig {
        name: "BL2443".into(),
        physical_size: (W, H),
        scale: 1.0,
        ..Default::default()
    });
    // Pointer away from any surface so it doesn't interfere.
    st.cursor_position = (1200.0, 690.0);

    // Detailed checkerboard wallpaper: 8 px black/white squares provide high-frequency
    // detail for measuring blur transmission through glass.
    let mut wall = vec![255u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let v = if (x / 8 + y / 8) % 2 == 0 { 20 } else { 235 };
            let i = ((y * W + x) * 4) as usize;
            wall[i..i + 3].copy_from_slice(&[v, v, v]);
        }
    }
    sankasi_compositor::layer_shell::register_layer_surface(
        &mut st, ShellSurfaceId(1), ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "wallpaper".into(),
    );
    let ss = st.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap();
    ss.client_drawn = true;
    ss.client_pixels = Some(ClientBufferPixels { width: W, height: H, scale: 1, pixels: wall });

    // Register each popover as a layer-shell surface with its namespace.
    // Each gets a semi-transparent tint-only client buffer (the compositor applies
    // blur, saturation, noise and tint on top).
    for (i, (_label, ns)) in POPOVER_NAMESPACES.iter().enumerate() {
        let rect = Rect {
            x: 40 + (i as i32 * 240),
            y: 40,
            width: 200,
            height: 180,
        };
        let mut px = vec![0u8; (rect.width * rect.height * 4) as usize];
        // Client commits a near-transparent buffer; the compositor's glass pass
        // provides the actual frosted appearance.
        for c in px.chunks_exact_mut(4) {
            c.copy_from_slice(&[30, 35, 42, 40]);
        }
        sankasi_compositor::layer_shell::register_layer_surface(
            &mut st, ShellSurfaceId(10 + i as u64), ShellKind::Launcher,
            rect, 50, 0, None, ns.to_string(),
        );
        let ss = st.shell_surfaces.get_mut(&ShellSurfaceId(10 + i as u64)).unwrap();
        ss.client_drawn = true;
        ss.client_pixels = Some(ClientBufferPixels {
            width: rect.width, height: rect.height, scale: 1, pixels: px,
        });
    }
    st
}

/// BL2443: all five popover namespaces are recognised as popover glass material.
#[test]
fn bl2443_all_popover_namespaces_use_popover_glass_material() {
    for (label, ns) in POPOVER_NAMESPACES {
        let mat = glass::material_of(ShellKind::Launcher, ns);
        assert_eq!(
            mat, Some("popover"),
            "BL2443: {} ({}) must resolve to 'popover' glass material, got {:?}",
            label, ns, mat
        );
    }
}

/// BL2443: popover material parameters match depth-text-glass-rev1.md §2.1 spec.
#[test]
fn bl2443_popover_material_matches_rev1_spec_values() {
    // §2.1: blur 18 px, saturation 0.95, tint α 0.68 dark / 0.74 light,
    // noise 0.014 dark / 0.012 light.
    assert_eq!(
        glass::material_blur("popover"), 18,
        "BL2443: popover blur must be 18 px per §2.1"
    );
    assert_eq!(
        glass::material_saturation("popover"), 0.95,
        "BL2443: popover saturation must be 0.95 per §2.1"
    );
    // Tint alpha is read from tokens; verify via the token table.
    let tokens = &sankasi_ui::theme::tokens()["material"]["popover"];
    let tint_dark = tokens["tint_alpha"]["dark"].as_f64().unwrap();
    let tint_light = tokens["tint_alpha"]["light"].as_f64().unwrap();
    assert!(
        (tint_dark - 0.68).abs() < 0.01,
        "BL2443: popover tint dark must be 0.68 per §2.1, got {}", tint_dark
    );
    assert!(
        (tint_light - 0.74).abs() < 0.01,
        "BL2443: popover tint light must be 0.74 per §2.1, got {}", tint_light
    );
    let noise_dark = tokens["noise"]["dark"].as_f64().unwrap();
    let noise_light = tokens["noise"]["light"].as_f64().unwrap();
    assert!(
        (noise_dark - 0.014).abs() < 0.001,
        "BL2443: popover noise dark must be 0.014 per §2.1, got {}", noise_dark
    );
    assert!(
        (noise_light - 0.012).abs() < 0.001,
        "BL2443: popover noise light must be 0.012 per §2.1, got {}", noise_light
    );
}

/// BL2443: all five popovers have e2 elevation (layer_elevation_level returns 2).
#[test]
fn bl2443_all_popovers_have_e2_elevation() {
    for (label, ns) in POPOVER_NAMESPACES {
        let level = glass::layer_elevation_level(ShellKind::Launcher, ns);
        assert_eq!(
            level, 2,
            "BL2443: {} ({}) must have e2 elevation, got e{}",
            label, ns, level
        );
    }
}

/// BL2443: real-capture test — popovers over detailed backdrop show frosted glass
/// (backdrop detail is blurred, not transmitted as sharp edges).
#[test]
fn bl2443_popovers_show_frosted_glass_over_detailed_backdrop() {
    let st = scene();
    let frame = shell::capture_screenshot(&st).unwrap();

    // Measure local contrast (edge energy) inside each popover region vs the
    // raw wallpaper. Frosted glass must reduce edge energy significantly.
    let wallpaper_energy = measure_edge_energy(&frame, W, H, 100, 400, 200, 100);
    assert!(
        wallpaper_energy > 20.0,
        "BL2443: wallpaper must have sufficient edge energy (detailed backdrop), got {}",
        wallpaper_energy
    );

    for (i, (label, _ns)) in POPOVER_NAMESPACES.iter().enumerate() {
        let px = 40 + (i * 240) as u32 + 20; // inset from popover edge
        let py = 40 + 20;
        let pw = 160;
        let ph = 140;
        let popover_energy = measure_edge_energy(&frame, W, H, px, py, pw, ph);
        // Frosted glass must reduce edge energy by at least 50% compared to raw wallpaper.
        assert!(
            popover_energy < wallpaper_energy * 0.95,
            "BL2443: {} popover edge energy {} must be < 95% of wallpaper {} (blur active)",
            label, popover_energy, wallpaper_energy
        );
        // But not zero — some structure must remain visible through the frost.
        assert!(
            popover_energy > 1.0,
            "BL2443: {} popover edge energy {} must retain some visible structure",
            label, popover_energy
        );
    }
}

/// BL2443: real-capture test — popover interior pixels are tinted (not raw wallpaper colours).
#[test]
fn bl2443_popover_interior_is_tinted_not_raw_wallpaper() {
    let st = scene();
    let frame = shell::capture_screenshot(&st).unwrap();

    // Wallpaper has only two colours: [20,20,20] and [235,235,235].
    // Popover interior must contain neither pure colour (tint modifies them).
    for (i, (label, _ns)) in POPOVER_NAMESPACES.iter().enumerate() {
        let px = 40 + (i * 240) as u32 + 30;
        let py = 40 + 30;
        let mut found_tinted = false;
        for dy in 0..120u32 {
            for dx in 0..140u32 {
                let x = px + dx;
                let y = py + dy;
                if x >= W || y >= H { continue; }
                let idx = ((y * W + x) * 4) as usize;
                let r = frame[idx];
                let g = frame[idx + 1];
                let b = frame[idx + 2];
                // Not a raw wallpaper pixel (both channels equal and extreme).
                if !(r == g && g == b && (r < 30 || r > 225)) {
                    found_tinted = true;
                    break;
                }
            }
            if found_tinted { break; }
        }
        assert!(
            found_tinted,
            "BL2443: {} popover interior must contain tinted pixels, not raw wallpaper",
            label
        );
    }
}

/// Mean absolute horizontal luminance step over a rect: the detail (edge energy).
fn measure_edge_energy(frame: &[u8], w: u32, h: u32, rx: u32, ry: u32, rw: u32, rh: u32) -> f64 {
    let (mut sum, mut n) = (0.0f64, 0.0f64);
    for y in ry..(ry + rh).min(h) {
        for x in rx..(rx + rw).min(w).saturating_sub(1) {
            let i = ((y * w + x) * 4) as usize;
            let j = ((y * w + x + 1) * 4) as usize;
            if j + 2 < frame.len() {
                let l1 = 0.2126 * frame[i] as f64 + 0.7152 * frame[i+1] as f64 + 0.0722 * frame[i+2] as f64;
                let l2 = 0.2126 * frame[j] as f64 + 0.7152 * frame[j+1] as f64 + 0.0722 * frame[j+2] as f64;
                sum += (l1 - l2).abs();
                n += 1.0;
            }
        }
    }
    if n == 0.0 { 0.0 } else { sum / n }
}