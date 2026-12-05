//! Verification batch 46 (A4): the status popover rows' tile hue, from the real caller names, at scale 2.
use tiny_skia::Pixmap;

/// BL4087: the Do Not Disturb row passes `bell` / `bell-off`; the notifications category is coral (colourful-everywhere.md section 1), and the
/// tile must be that, not the slate fallback.
#[test]
fn bl4087_the_dnd_row_tile_is_the_notifications_hue() {
    for dark in [true, false] {
        let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        let scale = 2.0_f32;
        let (w, h) = (280u32, 48u32);
        let mut pm = Pixmap::new((w as f32 * scale) as u32, (h as f32 * scale) as u32).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
        let mut text = crate::text::TextRenderer::new(13.0);
        // BL3771: bell glyph uses "notifications" category (coral hue).
        crate::draw::draw_status_toggle_row(&mut pm, &mut text, &theme, crate::popover_data::PAD, crate::popover_data::PAD, w as f32 - 2.0 * crate::popover_data::PAD, "bell", "notifications", "Do Not Disturb", 0.0, false, true, scale);
        let (top, bottom) = theme.icon_hue(sankasi_ui::theme::icon_category_hue("notifications").unwrap()).unwrap();
        let x = (crate::popover_data::PAD * scale) as u32 + 4;
        let y = ((crate::popover_data::PAD + (crate::status_menu::TOGGLE_ROW_H - 24.0) / 2.0) * scale) as u32 + 4;
        let c = pm.pixel(x, y).unwrap();
        let got = [c.red(), c.green(), c.blue()];
        let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|k| a[k].abs_diff(b[k]) <= 14);
        assert!(near(got, top) || near(got, bottom), "dark={dark}: the DND tile is {got:?}, the notifications hue is {top:?}/{bottom:?}");
    }
}
