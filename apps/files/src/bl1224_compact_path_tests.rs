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
                // BL4936: a narrow window keeps the location context — with the
                // search idle the path bar is wider than the old 32 px folder
                // glyph so the protected rightmost breadcrumb segment fits (up
                // to 120 px). While a compact search is typing it legitimately
                // expands into the location's space (BL4754), so only the idle
                // case is pinned here.
                if !search_active {
                    assert!(
                        path.w > 32,
                        "BL4936: the idle compact location keeps real width (got {})", path.w
                    );
                }
                // BL4936: with the wider bar the drawn crumb (the single rightmost
                // segment) may register first at the pill centre; both it and the
                // whole-pill PathEdit open or navigate the location.
                let mid = controls::at(path.x + path.w / 2, path.y + path.h / 2);
                assert!(
                    matches!(mid, Some(controls::Act::PathEdit) | Some(controls::Act::Crumb(_))),
                    "the compact location must still be clickable (got {:?})", mid
                );
                // BL4936: the wider location bar shows real ink — the location's
                // crumb text (fg/secondary), not the bare pill.
                let ink_a = sankasi_toolkit::render::rgb_to_u32(
                    theme.token("secondary").unwrap_or(theme.mut_),
                );
                let ink_b = sankasi_toolkit::render::rgb_to_u32(theme.fg);
                let stride = frame.size_px().0;
                let mut pixels = 0;
                for y in
                    frame.px(path.y.max(0))..frame.px((path.y + path.h).min(layout::toolbar_h()))
                {
                    for x in frame.px(path.x + 2)..frame.px(path.x + path.w - 2) {
                        let p = frame.pixels()[(y as u32 * stride + x as u32) as usize];
                        pixels += usize::from(p == ink_a || p == ink_b);
                    }
                }
                assert!(pixels >= (30.0 * scale * scale) as usize,
                    "width={width} search={search_active} scale={scale}: compact location is visually empty ({pixels} icon pixels)");
            }
        }
    }
}
