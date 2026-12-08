//! BL4812 (loop8/installer-installer-glass-material, P1): the installer's window
//! surface carries the shared BL4477 glass material — the compositor's acrylic,
//! whose ruled ~38% wallpaper share bl4801/bl4724 measure on the shipped shade
//! path — instead of an opaque present. The app half of that rule is: in a glass
//! pass the frame's root is alpha 0 (the acrylic shows through), the material is
//! not hidden by any whole-frame fill, and the step's own ink stays opaque, in
//! both themes.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn state() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = crate::state::Step::Welcome;
    s
}

fn opaque_frame(theme: &Theme) -> Renderer {
    let mut buf = Renderer::new_scaled_f(900, 640, 1.0);
    let mut font = FontCache::new(16.0);
    crate::interact::clear_hits();
    draw_frame(&mut buf, theme, &mut font, &state());
    buf
}

fn glass_frame(theme: &Theme) -> Vec<u32> {
    let mut black = Renderer::new_scaled_f(900, 640, 1.0);
    let mut white = Renderer::new_scaled_f(900, 640, 1.0);
    let mut font = FontCache::new(16.0);
    crate::interact::clear_hits();
    let st = state();
    sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, theme, |b, t| draw_frame(b, t, &mut font, &st))
}

/// BL4812: the installer's redraw loop presents through the shared glass path
/// (`vibrancy::present_glass`, the BL4416/BL4477 route every glass app uses) —
/// not a bare opaque `window.present`.
#[test]
fn bl4812_the_installer_window_is_presented_through_the_shared_glass_path() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs")).unwrap();
    assert!(src.contains("vibrancy::present_glass(&mut window"),
        "BL4812: the installer must present its window through the shared glass path");
}

/// BL4812: through the production painters, a glass-pass frame's root background
/// is alpha 0 in BOTH themes — the compositor's acrylic (the wallpaper at its
/// ruled 38% share) is the backdrop — and the window is mostly that backdrop,
/// with the step's own ink opaque on top of it.
#[test]
fn bl4812_the_glass_frame_root_is_the_acrylic_in_both_themes() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let argb = glass_frame(&theme);
        assert_eq!(argb.len(), 900 * 640, "dark={dark}: one premultiplied pixel per frame px");
        // the root (top-left, no content there on the Welcome step) is alpha 0
        let a = |p: u32| (p >> 24) & 0xFF;
        assert_eq!(a(argb[0]), 0, "dark={dark}: the glass frame's root is alpha 0 — the acrylic shows");
        assert_eq!(a(argb[899]), 0, "dark={dark}: the top edge is the acrylic too");
        // the window is MOSTLY backdrop: no whole-frame fill hides the material
        let transparent = argb.iter().filter(|&&p| a(p) == 0).count();
        assert!(transparent > argb.len() / 2, "dark={dark}: the acrylic dominates the frame (transparent {transparent}/{} )", argb.len());
        // and the step's own ink is opaque over it (shapes and colour stay visible)
        let ink = argb.iter().filter(|&&p| a(p) == 255).count();
        assert!(ink > 5000, "dark={dark}: the step's ink drew opaque over the acrylic (ink px {ink})");
    }
}

/// BL4812: a glass-pass frame is NOT the opaque fallback's flat backdrop — the
/// two renders differ materially — while the opaque fallback (no vibrancy,
/// Reduce transparency, high contrast) still exists unchanged for both themes.
#[test]
fn bl4812_the_glass_frame_is_not_the_opaque_fallback_in_both_themes() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let op = opaque_frame(&theme).pixels().to_vec();
        let gl = glass_frame(&theme);
        assert_eq!(op.len(), gl.len(), "dark={dark}: same pixel count");
        // compare the RGB planes: the glass frame's backdrop is alpha 0 where the
        // opaque one painted its lit backdrop, so the frames cannot agree everywhere
        let rgb = |p: u32| p & 0xFFFFFF;
        let same = op.iter().zip(&gl).filter(|(a, b)| rgb(**a) == rgb(**b)).count();
        assert!(same < op.len() * 9 / 10, "dark={dark}: the glass pass must not reproduce the opaque backdrop (same {same}/{} )", op.len());
    }
}
