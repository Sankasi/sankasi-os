//! A compact location control needs a visible purpose when text cannot fit.
use super::*;

#[test]
fn bl1224_compact_location_controls_show_a_folder_and_keep_the_edit_target() {
    for (width, search_active) in [
        (400, false),
        (404, false),
        (400, true),
        (404, true),
        (440, true),
        (480, true),
    ] {
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 2.0] {
                let toolbar = Toolbar { search_active };
                let mut font = FontCache::new(13.0);
                let mut frame = Renderer::new_scaled_f(width, layout::toolbar_h() as u32, scale);
                frame.clear(theme.bg);
                controls::clear();
                toolbar.draw(
                    &mut frame,
                    &theme,
                    &mut font,
                    0,
                    0,
                    width,
                    "/home/user/Documents/A very long folder name",
                    "",
                );
                let path = controls::all()
                    .into_iter()
                    .find(|h| h.act == controls::Act::PathEdit)
                    .unwrap();
                assert!(
                    (24..=32).contains(&path.w),
                    "exercise the actual compact location layout"
                );
                assert_eq!(
                    controls::at(path.x + path.w / 2, path.y + path.h / 2),
                    Some(controls::Act::PathEdit),
                    "the compact folder must still open the editable location"
                );
                let ink = sankasi_toolkit::render::rgb_to_u32(
                    theme.token("secondary").unwrap_or(theme.mut_),
                );
                let stride = frame.size_px().0;
                let mut pixels = 0;
                for y in
                    frame.px(path.y.max(0))..frame.px((path.y + path.h).min(layout::toolbar_h()))
                {
                    for x in frame.px(path.x + 2)..frame.px(path.x + path.w - 2) {
                        pixels += usize::from(
                            frame.pixels()[(y as u32 * stride + x as u32) as usize] == ink,
                        );
                    }
                }
                assert!(pixels >= (30.0 * scale * scale) as usize,
                    "width={width} search={search_active} scale={scale}: compact location is visually empty ({pixels} icon pixels)");
            }
        }
    }
}
