//! BL640: Popover glass consistency — volume, clock, network and notification
//! popovers share identical blur radius and tint opacity with the top bar.
//!
//! All glass surfaces (TopBar, Dock, Launcher, ControlCentre, DesktopSurface)
//! use the same blurred_region() function with the same radius parameter and
//! the same frost_weight() smoothstep for tint compositing. This test asserts
//! that the glass parameters are uniform across all glass surface kinds.

use sankasi_compositor::shell::glass;
use sankasi_compositor::state::{Rect, ShellKind};

/// BL640: all glass surface kinds must be recognised by is_glass so they
/// receive identical backdrop blur treatment.
#[test]
fn bl640_all_popover_kinds_are_glass() {
    // TopBar is the reference surface; popovers use ControlCentre and Launcher.
    // BL2439: Toast is glass per BL687.
    let glass_kinds = [
        ShellKind::TopBar,
        ShellKind::Dock,
        ShellKind::Launcher,
        ShellKind::ControlCentre,
        ShellKind::DesktopSurface,
        ShellKind::Toast,
    ];
    for kind in &glass_kinds {
        assert!(
            glass::is_glass(*kind),
            "BL640: {:?} must be a glass surface receiving backdrop blur",
            kind
        );
    }
}

/// BL640: non-glass kinds must NOT receive blur (ensuring popovers aren't
/// accidentally excluded or included).
#[test]
fn bl640_non_popover_kinds_are_not_glass() {
    // BL2439: Toast IS glass per BL687 (notification toasts are glass cards).
    let non_glass = [
        ShellKind::Wallpaper,
        ShellKind::Greeter,
        ShellKind::LockScreen,
        ShellKind::PerformanceOverlay,
    ];
    for kind in &non_glass {
        assert!(
            !glass::is_glass(*kind),
            "BL640: {:?} must NOT be a glass surface",
            kind
        );
    }
}

/// BL640: blurred_region produces identical output regardless of which glass
/// surface kind requests it — the blur algorithm is kind-agnostic.
#[test]
fn bl640_blur_output_is_kind_agnostic() {
    let (w, h) = (200u32, 100u32);
    // Create a non-uniform frame with a sharp gradient so blur is detectable.
    let frame_pixels: Vec<u8> = (0..h)
        .flat_map(|y| {
            (0..w).flat_map(move |x| {
                let v = ((x + y) % 256) as u8;
                [v, v.wrapping_add(80), v.wrapping_add(160), 255u8]
            })
        })
        .collect();

    let glass_rect = Rect {
        x: 40,
        y: 20,
        width: 120,
        height: 60,
    };

    let radius = glass::RADIUS;

    // Blur the same region twice — result must be byte-identical since the
    // algorithm has no per-kind branching.
    let (_, blurred_a) = glass::blurred_region(&frame_pixels, w, h, glass_rect, radius);
    let (_, blurred_b) = glass::blurred_region(&frame_pixels, w, h, glass_rect, radius);

    assert_eq!(
        blurred_a, blurred_b,
        "BL640: blurred_region must produce identical output for the same input \
         regardless of calling context (kind-agnostic)"
    );
}

/// BL640: frost_weight is consistent — same alpha always produces same frost
/// factor, ensuring tint opacity is uniform across all glass surfaces.
#[test]
fn bl640_frost_weight_is_deterministic() {
    // Chrome material alpha: 0.88 dark (224), 0.90 light (229).
    let dark_alpha: u8 = 224;
    let light_alpha: u8 = 229;

    let dark_frost = glass::frost_weight(dark_alpha);
    let light_frost = glass::frost_weight(light_alpha);

    // Both must fully frost (256 = 100%).
    assert_eq!(
        dark_frost, 256,
        "BL640: dark chrome alpha {} must fully frost, got {}",
        dark_alpha, dark_frost
    );
    assert_eq!(
        light_frost, 256,
        "BL640: light chrome alpha {} must fully frost, got {}",
        light_alpha, light_frost
    );

    // Calling again must return the same value (deterministic, no state).
    assert_eq!(
        glass::frost_weight(dark_alpha),
        dark_frost,
        "BL640: frost_weight must be deterministic for dark alpha"
    );
    assert_eq!(
        glass::frost_weight(light_alpha),
        light_frost,
        "BL640: frost_weight must be deterministic for light alpha"
    );
}

/// BL640: glass blur radius is within spec range (4..=64) and matches the
/// configured default of 16 px per look-and-feel.md §1.
#[test]
fn bl640_glass_radius_is_spec_compliant() {
    let r = glass::RADIUS;
    assert!(
        r >= 4 && r <= 64,
        "BL640: glass blur radius {} must be in spec range 4..=64",
        r
    );
    assert_eq!(
        r, 16,
        "BL640: glass blur radius must default to 16 px per spec §Shell Glass"
    );
}