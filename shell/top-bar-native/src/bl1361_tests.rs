//! Pixel measurements through the production status separator and row painters.
use super::*;

#[test]
fn bl1361_status_section_gap_and_insets_are_measured_from_painted_controls() {
    use crate::popup::PopupKind;
    for kind in [
        PopupKind::WifiMenu,
        PopupKind::VolumeMenu,
        PopupKind::BatteryMenu,
        PopupKind::UserMenu,
        PopupKind::Notifications,
        PopupKind::Calendar,
    ] {
        for theme in [
            sankasi_ui::theme::Theme::dark(),
            sankasi_ui::theme::Theme::light(),
        ] {
            for scale in [1.0, 1.25, 2.0] {
                let width = kind.width() as f32;
                let mut pm = Pixmap::new((width * scale) as u32, (120.0 * scale) as u32).unwrap();
                draw_popup_chrome(&mut pm, &theme, 10.0, scale);
                draw_row_chrome(
                    &mut pm,
                    crate::status_menu::PAD,
                    16.0,
                    width - 2.0 * crate::status_menu::PAD,
                    32.0,
                    true,
                    false,
                    &theme,
                    scale,
                );
                let next = draw_status_section_gap(
                    &mut pm,
                    48.0,
                    width,
                    theme.token("border").unwrap_or(theme.line),
                    scale,
                );
                draw_row_chrome(
                    &mut pm,
                    crate::status_menu::PAD,
                    next,
                    width - 2.0 * crate::status_menu::PAD,
                    32.0,
                    true,
                    false,
                    &theme,
                    scale,
                );
                let cx = (width * scale / 2.0) as u32;
                let fill = pm.pixel(cx, (32.0 * scale) as u32).unwrap();
                let mut spans = Vec::new();
                let mut start = None;
                for y in 0..pm.height() {
                    if pm.pixel(cx, y).unwrap() == fill {
                        if start.is_none() {
                            start = Some(y);
                        }
                    } else if let Some(top) = start.take() {
                        spans.push((top, y));
                    }
                }
                assert_eq!(
                    spans.len(),
                    2,
                    "{kind:?}: two actual painted control surfaces"
                );
                assert_eq!(
                    spans[1].0 - spans[0].1,
                    (12.0 * scale) as u32,
                    "{kind:?}: section gap measured between painted edges at {scale}x"
                );
                let row = (32.0 * scale) as u32;
                let pixels: Vec<_> = (0..pm.width())
                    .filter(|x| pm.pixel(*x, row).unwrap() == fill)
                    .collect();
                assert_eq!(pixels[0], (16.0 * scale) as u32, "left space.4 inset");
                assert_eq!(
                    pm.width() - pixels.last().unwrap() - 1,
                    (16.0 * scale) as u32,
                    "right space.4 inset"
                );
            }
        }
    }
}
