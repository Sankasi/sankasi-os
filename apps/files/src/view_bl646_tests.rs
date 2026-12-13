//! Exercise the actual Files row after a pointer selection, including scrolled
//! entry identity and fractional backing buffers. Expected colour comes from
//! the theme contract rather than from another invocation of the row painter.
use super::*;
use sankasi_toolkit::{render::rgb_to_u32, text::FontCache};

#[test]
fn bl646_pointer_selected_row_keeps_opaque_role_and_round_corners() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for background in [theme.bg, theme.panel] {
                for hovered in [false, true] {
                    let entries = super::tests::entries(9);
                    let mut view = ContentView::new();
                    view.scroll_offset = 3;
                    let selected = view.click(200, LIST_HEADER_H + LIST_ROW_H + 12, 480, &entries).unwrap();
                    assert_eq!(selected.path, entries[4].path);
                    assert_eq!(view.selected_index, Some(4));
                    view.hovered_index = hovered.then_some(4);
                    let mut frame = Renderer::new_scaled_f(520, 320, scale);
                    frame.clear(background);
                    let mut font = FontCache::new(13.0);
                    let mut icons = IconCache::new();
                    let (ox, oy) = (19, 17);
                    view.draw(
                        &mut frame,
                        &theme,
                        &mut font,
                        &mut icons,
                        ox,
                        oy,
                        480,
                        280,
                        &entries,
                        "",
                        "/tmp",
                        view.selected_index,
                        None,
                    );
                    let (stride, _) = frame.size_px();
                    let pixel = |x: i32, y: i32| {
                        frame.pixels()[(frame.px(y) as u32 * stride + frame.px(x) as u32) as usize]
                    };
                    let (x, y, w, h) = (ox + 8, oy + LIST_HEADER_H + LIST_ROW_H + 2, 464, LIST_ROW_H - 4);
                    // BL5028: BL4883 deepens the selected token so the selection face sits
                    // >=30 units from the idle face; the shipped row surface reads
                    // controls::selected_row_solid_bg(theme), still the opaque selected role.
                    let expected = rgb_to_u32(sankasi_toolkit::controls::selected_row_solid_bg(&theme));
                    assert_eq!(pixel(x + 220, y + 4), expected,
                        "persistent selection must use the opaque selected role: scale={scale}, hover={hovered}, background={background:?}");
                    // BL5290 (newer): the list sits on a frosted card whose 1 px rim runs along x = card edge = the selection's left edge, and the card tint is a few levels
                    // off the bare backdrop: the corners are probed one pixel in and compared within that tolerance
                    for (cx, cy) in [
                        (x + 1, y),
                        (x + w - 2, y),
                        (x + 1, y + h - 1),
                        (x + w - 2, y + h - 1),
                    ] {
                        assert!(crate::px_near(pixel(cx, cy), rgb_to_u32(background), 8),
                            "all four selection corners must retain the backdrop: scale={scale}, corner=({cx},{cy})");
                    }
                    assert!(crate::px_near(pixel(x - 2, y + 4), rgb_to_u32(background), 8));
                    assert!(crate::px_near(pixel(x + w + 2, y + 4), rgb_to_u32(background), 8));
                    assert!(
                        crate::px_near(pixel(x + 220, y - LIST_ROW_H + 4), rgb_to_u32(background), 8),
                        "the preceding unselected row must retain its backdrop"
                    );
                    assert!(
                        !view.keyboard_nav,
                        "pointer selection must not create keyboard focus"
                    );
                }
            }
        }
    }
}
