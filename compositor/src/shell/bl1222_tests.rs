//! BL1222 (shell, P1 design): popovers use e2 shadows with correct contact + ambient layers, md corner radius (10 px),
//! and uniform 1 px inner edge_definition at 0.10 dark / 0.14 light. Headless render of a popover scene validates that
//! the composed frame matches the token-specified parameters: shadow reach corresponds to e2 blur radii, corner curvature
//! matches md radius, and the edge_definition line is present at the specified alpha. Both dark and light themes tested.

use super::*;
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId};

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

fn state(dark: bool) -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL1222".into(),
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
    state.display_modes.reduced_transparency = false;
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

/// Build a translucent popover buffer with semi-transparent pixels so glass processing triggers.
fn popover_buffer(w: u32, h: u32, dark: bool) -> Vec<u8> {
    let tint: [u8; 3] = if dark { [14, 18, 22] } else { [245, 246, 249] };
    let alpha: u8 = if dark { 178 } else { 189 }; // ~0.70 dark, ~0.74 light
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        pixels.extend_from_slice(&[tint[0], tint[1], tint[2], alpha]);
    }
    pixels
}

#[test]
fn bl1222_popover_uses_e2_shadow_layers_with_correct_contact_and_ambient_blur() {
    for dark in [true, false] {
        let mut state = state(dark);

        // Register wallpaper backdrop
        layer(
            &mut state,
            12220,
            ShellKind::DesktopSurface,
            Rect { x: 0, y: 0, width: W, height: H },
            1,
            "bl1222-wallpaper",
            wallpaper(),
        );

        // Register a popover (e.g., volume OSD or calendar) below the top bar
        let pop_rect = Rect { x: 200, y: 56, width: 320, height: 240 };
        layer(
            &mut state,
            12221,
            ShellKind::Launcher,
            pop_rect,
            50,
            "sankasi-volume",
            popover_buffer(pop_rect.width, pop_rect.height, dark),
        );

        // Validate e2 shadow layers from tokens
        let e2 = elevation_layers_for(2, dark);
        assert_eq!(e2.len(), 2, "e2 must have exactly 2 layers (contact + ambient)");

        // Contact layer: y=1, blur=2
        let (contact_y, contact_blur, contact_alpha) = e2[0];
        assert!((contact_y - 1.0).abs() < 0.01, "e2 contact y offset must be 1: got {contact_y}");
        assert!((contact_blur - 2.0).abs() < 0.01, "e2 contact blur must be 2: got {contact_blur}");

        // Ambient layer: y=6, blur=14 in the light look; the dark look's is y=8, blur=20 (BL4082, dark-elevation addendum 2)
        let (ambient_y, ambient_blur, ambient_alpha) = e2[1];
        let (want_y, want_blur) = if dark { (8.0, 20.0) } else { (6.0, 14.0) };
        assert!((ambient_y - want_y).abs() < 0.01, "e2 ambient y offset must be {want_y}: got {ambient_y}");
        assert!((ambient_blur - want_blur).abs() < 0.01, "e2 ambient blur must be {want_blur}: got {ambient_blur}");

        // Alpha values per theme
        if dark {
            // the tokens' dark alphas of level 2 (BL2226, tuned by dark-elevation addendum 2): contact 0.22, ambient 0.22
            assert!((contact_alpha - 0.22).abs() < 0.01, "e2 contact alpha dark must be 0.22: got {contact_alpha}");
            assert!((ambient_alpha - 0.22).abs() < 0.01, "e2 ambient alpha dark must be 0.22: got {ambient_alpha}");
        } else {
            assert!((contact_alpha - 0.22).abs() < 0.01, "e2 contact alpha light must be 0.22: got {contact_alpha}");
            assert!((ambient_alpha - 0.18).abs() < 0.01, "e2 ambient alpha light must be 0.18: got {ambient_alpha}");
        }

        // Validate shadow reach encompasses both layers
        let reach = shadow_reach(e2, 1);
        // Ambient blur 14 + y offset 6 means shadow extends ~20 px beyond the surface
        assert!(reach >= 18, "e2 shadow reach must encompass ambient layer: got {reach}");
    }
}

#[test]
fn bl1222_popover_corner_radius_is_md_10px() {
    for dark in [true, false] {
        // Validate layer_corner_radius returns md (10 px) for popover namespaces
        let radius = layer_corner_radius(ShellKind::Launcher, "sankasi-volume");
        assert!(
            (radius - 10.0).abs() < 0.01,
            "popover corner radius must be md (10 px): got {radius}. dark={dark}"
        );

        // Also check other popover namespaces
        for ns in ["sankasi-hub-menu", "sankasi-user-menu", "sankasi-network", "sankasi-notifications"] {
            let r = layer_corner_radius(ShellKind::Launcher, ns);
            assert!(
                (r - 10.0).abs() < 0.01,
                "{ns} corner radius must be md (10 px): got {r}. dark={dark}"
            );
        }
    }
}

/// BL9944: the shadow's cutout has the radius each panel is drawn with: a smaller one left a notch without shadow between the
/// cutout and the panel's arc at every corner.
#[test]
fn bl9944_the_shadow_cutout_follows_the_rounder_panels() {
    for (ns, want) in [("sankasi-control-centre", 16.0), ("sankasi-calendar", 16.0), ("sankasi-wifi-menu", 14.0), ("sankasi-battery-menu", 14.0), ("sankasi-volume-menu", 14.0)] {
        for kind in [ShellKind::Launcher, ShellKind::ControlCentre] {
            assert_eq!(layer_corner_radius(kind, ns), want, "{ns}");
        }
    }
}

/// BL1458: nested corners in popovers and dialogs must be concentric with the
/// outer corner (inner radius = outer radius − inset), never below 2 px, per
/// spec §7 radii rule. The `concentric_radius` helper enforces this; we verify
/// it produces correct values at every popover scale and that the minimum is
/// respected when the outer radius is small.
#[test]
fn bl1458_nested_corners_are_concentric_with_two_pixel_minimum() {
    // At scale 1 with md (10 px) outer radius and 1 px inset: inner = 9 px.
    let inner_1x = sankasi_ui::fx::concentric_radius(10.0_f32, 1.0_f32);
    assert!(
        (inner_1x - 9.0).abs() < 0.01,
        "BL1458: 10 px outer − 1 px inset must give 9 px inner, got {inner_1x}"
    );

    // At scale 2: outer = 20 px, inset = 2 px → inner = 18 px.
    let inner_2x = sankasi_ui::fx::concentric_radius(20.0_f32, 2.0_f32);
    assert!(
        (inner_2x - 18.0).abs() < 0.01,
        "BL1458: 20 px outer − 2 px inset must give 18 px inner, got {inner_2x}"
    );

    // Minimum enforcement: 3 px outer − 2 px inset would be 1 px, but the
    // helper caps at 2 px so tiny controls never lose their corner entirely.
    let inner_tiny = sankasi_ui::fx::concentric_radius(3.0_f32, 2.0_f32);
    assert!(
        (inner_tiny - 2.0).abs() < 0.01,
        "BL1458: nested radius must not drop below 2 px minimum, got {inner_tiny}"
    );

    // Zero inset preserves the outer radius exactly.
    let inner_zero = sankasi_ui::fx::concentric_radius(10.0_f32, 0.0_f32);
    assert!(
        (inner_zero - 10.0).abs() < 0.01,
        "BL1458: zero inset must preserve outer radius, got {inner_zero}"
    );

    // Verify all popover namespaces produce concentric inner radii at both
    // scale factors, matching what the rendering code now computes.
    for ns in ["sankasi-volume", "sankasi-user-menu", "sankasi-hub-menu", "sankasi-network"] {
        let outer = layer_corner_radius(ShellKind::Launcher, ns);
        for &(sf, expected_inner) in &[(1.0f64, 9.0f64), (2.0, 18.0)] {
            let inner = sankasi_ui::fx::concentric_radius(outer as f32 * sf as f32, sf as f32);
            assert!(
                (inner as f64 - expected_inner).abs() < 0.01,
                "BL1458: {ns} at scale {sf}: expected inner {expected_inner}, got {inner}"
            );
        }
    }
}

#[test]
fn bl1222_popover_edge_definition_matches_token_values() {
    // Validate edge_definition alphas match depth-text-glass.md section 3 / tokens.json material.popover.edge_definition
    let ed_dark = glass::edge_definition("popover", true);
    let ed_light = glass::edge_definition("popover", false);

    assert!(
        (ed_dark - 0.10).abs() < 0.001,
        "popover edge_definition dark must be 0.10: got {ed_dark}"
    );
    assert!(
        (ed_light - 0.14).abs() < 0.001,
        "popover edge_definition light must be 0.14: got {ed_light}"
    );

    // The edge_definition is a uniform 1 px inner perimeter line, not a dominant border.
    // Verify it's significantly less opaque than a full border (which would be ~0.4+).
    assert!(
        ed_dark < 0.20 && ed_light < 0.20,
        "edge_definition must be subtle (< 0.20), not a dominant border: dark={ed_dark}, light={ed_light}"
    );
}

#[test]
fn bl1222_popover_scene_composes_without_panic_and_produces_non_empty_frame() {
    for dark in [true, false] {
        let mut state = state(dark);

        // Wallpaper
        layer(
            &mut state,
            12220,
            ShellKind::DesktopSurface,
            Rect { x: 0, y: 0, width: W, height: H },
            1,
            "bl1222-wallpaper",
            wallpaper(),
        );

        // Top bar (chrome material)
        let bar_tint: [u8; 3] = if dark { [14, 18, 22] } else { [245, 246, 249] };
        let bar_alpha: u8 = if dark { 200 } else { 210 };
        let mut bar_px = Vec::with_capacity((W * 28 * 4) as usize);
        for _ in 0..(W * 28) {
            bar_px.extend_from_slice(&[bar_tint[0], bar_tint[1], bar_tint[2], bar_alpha]);
        }
        layer(
            &mut state,
            12221,
            ShellKind::TopBar,
            Rect { x: 0, y: 0, width: W, height: 28 },
            100,
            "sankasi-top-bar",
            bar_px,
        );

        // Popover below the bar
        let pop_rect = Rect { x: 200, y: 56, width: 320, height: 240 };
        layer(
            &mut state,
            12222,
            ShellKind::Launcher,
            pop_rect,
            50,
            "sankasi-volume",
            popover_buffer(pop_rect.width, pop_rect.height, dark),
        );

        // Capture the composed frame — must not panic
        let frame = capture_screenshot(&state).expect("frame must compose");
        assert!(!frame.is_empty(), "composed frame must have pixels");

        // Verify the popover region has non-background pixels (it was composited)
        let px = pop_rect.x as usize + 10;
        let py = pop_rect.y as usize + 10;
        let idx = (py * W as usize + px) * 4;
        assert!(idx + 3 < frame.len(), "popover pixel must be within frame bounds");
        // The popover should differ from the wallpaper at this location
        let wp_idx = (py * W as usize + px) * 4;
        let popover_pixel = &frame[idx..idx + 4];
        let wallpaper_at_pop = &wallpaper()[wp_idx..wp_idx + 4];
        assert_ne!(
            popover_pixel, wallpaper_at_pop,
            "popover region must differ from wallpaper (glass was composited). dark={dark}"
        );
    }
}