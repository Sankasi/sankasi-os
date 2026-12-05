//! BL4428: the glass frame Settings presents is the two passes and nothing more: no dark text halo under the white ink (BL4411 laid one; BL4418's
//! thick frost keeps white ink at 4.5:1 on the material alone, measured over the worst wallpapers in apps/files/src/bl4420_tests.rs).
use super::*;
use sankasi_toolkit::{icons::IconCache, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

#[test]
fn bl4428_the_settings_glass_frame_has_no_halo_under_its_white_ink() {
    let theme = Theme::dark();
    let state = SettingsState::new();
    let (mut black, mut white, mut scratch) = (Renderer::new(1280, 800), Renderer::new(1280, 800), Renderer::new(1, 1));
    let f = crate::glass_frame(&mut black, &mut white, &mut scratch, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), &state, None, std::time::Instant::now(), None);
    // there is white ink a halo would darken around ...
    let would = sankasi_toolkit::vibrancy::halo_alpha(&f, 1280, 800, 1.0);
    assert!(would.iter().filter(|a| **a > 0).count() > 500, "the frame has white ink on the glass");
    // ... and nothing is laid under it: the frame is exactly the premultiplied pair of the two passes
    let plain = sankasi_toolkit::vibrancy::premultiplied_from_black_white(black.pixels(), white.pixels());
    let differ = f.iter().zip(&plain).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "{differ} pixels of the glass frame were changed after the passes (a halo)");
}
