//! BL1944 (compositor/elevation, P1): Power, User, Volume and Network popover elevation.
//!
//! All four bar popovers draw e2 contact and ambient layers regardless of their small size,
//! with the ambient radius scaled by the token not by panel area. This test renders each
//! popover at two different sizes (a small Volume-like panel and a larger User-like panel)
//! over a bright backdrop and asserts the shadow falloff profile at 6 px and 16 px below
//! the bottom edge is consistent within tolerance — the small panel is not under-shadowed.

use sankasi_compositor::{
    layer_shell, shell,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
};

/// The four bar popover namespaces that must all draw e2 elevation.
const BAR_POPOVERS: [(&str, &str); 4] = [
    ("power", "sankasi-battery-menu"),
    ("user", "sankasi-user-menu"),
    ("volume", "sankasi-volume-menu"),
    ("network", "sankasi-wifi-menu"),
];

fn surface(
    state: &mut CompositorState,
    id: u64,
    namespace: &str,
    rect: Rect,
    kind: ShellKind,
    value: u8,
    layer: u32,
) {
    layer_shell::register_layer_surface(state, ShellSurfaceId(id), kind, rect, layer, 0, None, namespace.into());
    layer_shell::set_layer_buffer(
        state,
        ShellSurfaceId(id),
        ClientBufferPixels {
            width: rect.width,
            height: rect.height,
            scale: 1,
            pixels: [value, value, value, 255].repeat((rect.width * rect.height) as usize),
        },
    );
}

/// Sample luminance at a logical position from an RGBA frame.
fn lum(frame: &[u8], w: u32, x: u32, y: u32) -> i32 {
    let i = ((y * w + x) * 4) as usize;
    if i + 2 >= frame.len() {
        return 0;
    }
    frame[i] as i32
}

/// Render a single bar popover at the given size and return (baseline_delta_6, baseline_delta_16).
fn measure_popover(namespace: &str, pop_w: u32, pop_h: u32) -> (i32, i32) {
    let pw = 800u32;
    let ph = 600u32;
    let mut state = CompositorState::new(OutputConfig {
        name: format!("bl1944-{namespace}").into(),
        physical_size: (pw, ph),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    });
    // Bright desktop background so shadow darkening is measurable.
    surface(&mut state, 1, "", Rect { x: 0, y: 0, width: pw, height: ph }, ShellKind::DesktopSurface, 200, 0);
    let baseline = shell::capture_screenshot(&state).unwrap();

    // Popover centred horizontally, near the top so there is room below for shadow sampling.
    let pop_x = (pw - pop_w) / 2;
    let pop_y = 80u32;
    surface(
        &mut state,
        2,
        namespace,
        Rect { x: pop_x as i32, y: pop_y as i32, width: pop_w, height: pop_h },
        ShellKind::Launcher,
        40,
        shell::ABOVE_WINDOWS,
    );
    let rendered = shell::capture_screenshot(&state).unwrap();

    // Sample below the popover's bottom edge, centred on its width.
    let sample_x = pop_x + pop_w / 2;
    let bottom_y = pop_y + pop_h;

    let delta_6 = lum(&baseline, pw, sample_x, bottom_y + 6) - lum(&rendered, pw, sample_x, bottom_y + 6);
    let delta_16 = lum(&baseline, pw, sample_x, bottom_y + 16) - lum(&rendered, pw, sample_x, bottom_y + 16);

    (delta_6, delta_16)
}

/// BL1944: each of the four bar popovers draws measurable e2 shadow at 6 px and 16 px,
/// and the small Volume panel is not under-shadowed compared to the larger User panel.
#[test]
fn bl1944_four_bar_popovers_draw_e2_with_consistent_falloff() {
    // Two sizes: a small panel (Volume-like, 120x80) and a larger one (User-like, 200x140).
    let small = (120u32, 80u32);
    let large = (200u32, 140u32);

    for (label, namespace) in BAR_POPOVERS {
        let (d6_small, d16_small) = measure_popover(namespace, small.0, small.1);
        let (d6_large, d16_large) = measure_popover(namespace, large.0, large.1);

        // Both sizes must produce measurable shadow at 6 px (e2 contact + near-field ambient).
        assert!(
            d6_small > 3,
            "BL1944: {label} ({namespace}) small panel must have measurable shadow at 6 px, got {d6_small}"
        );
        assert!(
            d6_large > 3,
            "BL1944: {label} ({namespace}) large panel must have measurable shadow at 6 px, got {d6_large}"
        );

        // At 16 px the ambient layer should still be visible but weaker than at 6 px.
        assert!(
            d16_small >= 0,
            "BL1944: {label} ({namespace}) small panel shadow at 16 px must not be negative, got {d16_small}"
        );
        assert!(
            d16_large >= 0,
            "BL1944: {label} ({namespace}) large panel shadow at 16 px must not be negative, got {d16_large}"
        );

        // The critical invariant: the small panel's shadow at both distances must be within
        // tolerance of the large panel's. The ambient radius is token-scaled, not area-scaled,
        // so panel size does not change the falloff profile. Tolerance accounts for rasterisation
        // differences at different rect sizes.
        let tol_6 = 8;
        let tol_16 = 5;
        assert!(
            (d6_small - d6_large).abs() <= tol_6,
            "BL1944: {label} ({namespace}) shadow at 6 px differs by size: small={d6_small} large={d6_large} (tol {tol_6}). \
             Ambient radius must be token-scaled, not panel-area-scaled."
        );
        assert!(
            (d16_small - d16_large).abs() <= tol_16,
            "BL1944: {label} ({namespace}) shadow at 16 px differs by size: small={d16_small} large={d16_large} (tol {tol_16}). \
             Ambient radius must be token-scaled, not panel-area-scaled."
        );
    }
}

/// BL1944: all four bar popovers produce the same e2 shadow profile at 6 px and 16 px,
/// confirming they share the same elevation level and token-scaled ambient radius.
#[test]
fn bl1944_all_four_popovers_share_the_same_e2_profile() {
    let pop_w = 160u32;
    let pop_h = 100u32;

    let mut results: Vec<(&str, i32, i32)> = Vec::new();
    for (label, namespace) in BAR_POPOVERS {
        let (d6, d16) = measure_popover(namespace, pop_w, pop_h);
        results.push((label, d6, d16));
    }

    // All four must have measurable shadow at 6 px.
    for &(label, d6, _) in &results {
        assert!(d6 > 3, "BL1944: {label} must have measurable e2 shadow at 6 px, got {d6}");
    }

    // Pairwise: each popover's 6 px and 16 px deltas must be within tolerance of every other.
    let tol_6 = 10;
    let tol_16 = 6;
    for i in 0..results.len() {
        for j in (i + 1)..results.len() {
            let (la, d6a, d16a) = results[i];
            let (lb, d6b, d16b) = results[j];
            assert!(
                (d6a - d6b).abs() <= tol_6,
                "BL1944: {la} vs {lb} shadow at 6 px differs: {d6a} vs {d6b} (tol {tol_6})"
            );
            assert!(
                (d16a - d16b).abs() <= tol_16,
                "BL1944: {la} vs {lb} shadow at 16 px differs: {d16a} vs {d16b} (tol {tol_16})"
            );
        }
    }
}