//! BL4428: the glass frame Files presents is the two passes and nothing more: no dark text halo under the white ink (BL4418's thick frost keeps
//! white ink at 4.5:1 on the material alone: bl4420_tests measures it over the worst wallpapers).
use super::*;

#[test]
fn bl4428_the_files_glass_frame_has_no_halo_under_its_white_ink() {
    layout::reset_sidebar_w();
    let theme = Theme::dark();
    let (mut black, mut white) = (Renderer::new(1200, 800), Renderer::new(1200, 800));
    let f = glass_frame(
        &mut black,
        &mut white,
        &theme,
        &mut FontCache::new(13.0),
        &mut sankasi_toolkit::icons::IconCache::new(),
        &FileModel::new(),
        &Sidebar::new(),
        &Toolbar::new(),
        &ContentView::new(),
        &focusnav::FilesFocus::new(),
    );
    let would = sankasi_toolkit::vibrancy::halo_alpha(&f, 1200, 800, 1.0);
    assert!(would.iter().filter(|a| **a > 0).count() > 500, "the frame has white ink on the glass");
    let plain = sankasi_toolkit::vibrancy::premultiplied_from_black_white(black.pixels(), white.pixels());
    let differ = f.iter().zip(&plain).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "{differ} pixels of the glass frame were changed after the passes (a halo)");
}
