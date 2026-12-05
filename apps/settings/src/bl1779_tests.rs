//! BL1779: the search placeholder is whole, inset from the field's edge, and the field clears the traffic lights.
use crate::{layout, state::SettingsState, IconCache};
use sankasi_toolkit::{focus::FocusManager, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

const CLUSTER_RIGHT: i32 = 96;

fn frame(w: u32, h: u32, scale: f32) -> Renderer {
    layout::set_unified(true);
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let state = SettingsState::new();
    let mut fm = FocusManager::new();
    let mut buf = Renderer::new_scaled_f(w, h, scale);
    let mut scratch = Renderer::new_scaled_f(w, h - layout::ROW_H as u32, scale);
    crate::paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());
    layout::set_unified(false);
    buf
}

#[test]
fn bl1779_the_placeholder_is_whole_and_inset_and_the_field_clears_the_traffic_lights() {
    for (w, h) in [(1920u32, 1080u32), (1280, 720)] {
        for scale in [1.0f32, 2.0] {
            let buf = frame(w, h, scale);
            let (fx, fy, fw, fh) = layout::search_field();
            assert!(fx >= CLUSTER_RIGHT + 16, "{w}x{h}: the field starts at {fx}");
            assert!(fw >= layout::SEARCH_MIN_W, "{w}x{h} scale {scale}: the field is {fw} px wide, the minimum is {}", layout::SEARCH_MIN_W);
            let stride = buf.size_px().0;
            let at = |x: i32, y: i32| buf.pixels()[(buf.px(y) as u32 * stride + buf.px(x) as u32) as usize];
            // the ink of the placeholder: every pixel inside the field (clear of its border) that is not the field fill
            let fill = at(fx + fw - 6, fy + fh / 2);
            let (mut left, mut right) = (i32::MAX, i32::MIN);
            // (the middle rows only: the pill's rounded ends curve in at the top and bottom of the field)
            for y in (fy + 6)..(fy + fh - 6) {
                for px in buf.px(fx + 5)..buf.px(fx + fw - 5) {
                    if buf.pixels()[(buf.px(y) as u32 * stride + px as u32) as usize] != fill {
                        left = left.min(px as i32);
                        right = right.max(px as i32);
                    }
                }
            }
            assert!(left != i32::MAX, "{w}x{h} scale {scale}: the placeholder is drawn");
            let inset = buf.px(layout::SEARCH_TEXT_INSET);
            assert!(left >= buf.px(fx) + inset, "{w}x{h} scale {scale}: the first glyph starts at {left}, the inset edge is {}", buf.px(fx) + inset);
            assert!(right <= buf.px(fx + fw) - inset, "{w}x{h} scale {scale}: the last glyph ends at {right}, past the inset edge {}", buf.px(fx + fw) - inset);
            // the whole word: the ink is as wide as "Search" measures (a cut first letter would be narrower)
            let font = FontCache::new(13.0);
            let word = buf.px(font.measure("Search").ceil() as i32);
            assert!(right - left + 1 >= word - 4, "{w}x{h} scale {scale}: ink {} px wide, \"Search\" is {word} px", right - left + 1);
        }
    }
}
