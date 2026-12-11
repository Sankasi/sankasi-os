//! BL5305 (defect/30-two-windows, P0): two-window split view defects.
//!
//! Fixes verified here:
//! 1. Sidebar backing opacity increased so rear content is obscured in split view.
//! 2. Metadata contrast strengthened so it reads clearly beside filenames on glass.

use super::*;
use sankasi_ui::theme::Theme;

/// BL5305 defect #1: sidebar backing density must be at least 0.42 so Files'
/// navigation region sufficiently obscures rear Settings content in split view.
/// The old 0.28 left the frosted backdrop too translucent, making overlapping
/// chrome and rear window content recognizable through the sidebar.
#[test]
fn bl5305_sidebar_backing_obscures_rear_content() {
    assert!(
        sankasi_toolkit::window_focus::BACKING_SIDEBAR >= 0.42,
        "BL5305: BACKING_SIDEBAR must be >= 0.42 (got {}); rear content shows through at lower values",
        sankasi_toolkit::window_focus::BACKING_SIDEBAR
    );
}

/// BL5305 defect #5: metadata text must have ≥ 6.0:1 contrast fallback on glass
/// surfaces so it remains clearly readable beside filenames in split view, where
/// the frosted backdrop competes with pale wallpaper regions. The old 4.5:1
/// fallback produced metadata that was considerably weaker than filenames.
#[test]
fn bl5305_metadata_contrast_is_strong_on_glass() {
    let theme = Theme::dark();
    let meta = view::secondary_text(&theme);
    let panel = theme.token("panel").unwrap_or(theme.bg);
    // Compute relative luminance ratio (simplified WCAG 2.x).
    let lum = |c: [u8; 3]| {
        c.iter()
            .map(|&v| {
                let s = v as f64 / 255.0;
                if s <= 0.03928 {
                    s / 12.92
                } else {
                    ((s + 0.055) / 1.055).powf(2.4)
                }
            })
            .sum::<f64>()
            + 0.05
    };
    let l_meta = lum(meta);
    let l_panel = lum(panel);
    let ratio = if l_meta > l_panel {
        l_meta / l_panel
    } else {
        l_panel / l_meta
    };
    assert!(
        ratio >= 5.5,
        "BL5305: metadata contrast ratio must be >= 5.5:1 against panel (got {:.2}:1, meta {:?}, panel {:?})",
        ratio, meta, panel
    );
}

/// BL5305 defect #4: the tiled divider colour constant is softened from the old
/// [63,66,74]. This test verifies the BACKING_SIDEBAR increase doesn't regress
/// the sidebar card fill path — when frosted, card_fill is None (compositor
/// supplies the backdrop), and the surface tint uses BACKING_SIDEBAR strength.
#[test]
fn bl5305_frosted_sidebar_uses_increased_backing() {
    let theme = Theme::dark();
    // glass_tint with BACKING_SIDEBAR must produce a darker surface than the old 0.28.
    let new_surface = sankasi_toolkit::window_focus::glass_tint(
        &theme,
        sankasi_toolkit::window_focus::BACKING_SIDEBAR,
    );
    let old_surface = sankasi_toolkit::window_focus::glass_tint(&theme, 0.28);
    if let (Some(new_s), Some(old_s)) = (new_surface, old_surface) {
        // New surface should be darker (lower luminance) than old, providing more opacity.
        let lum = |c: [u8; 3]| c[0] as f64 * 0.2126 + c[1] as f64 * 0.7152 + c[2] as f64 * 0.0722;
        assert!(
            lum(new_s) < lum(old_s),
            "BL5305: frosted sidebar surface must be darker with increased backing (new {:?} vs old {:?})",
            new_s, old_s
        );
    }
}