/// BL1427: status menu popovers (Wi-Fi, volume, battery) must have a 1 px
/// border token stroke. Headless pixel test renders each popover's chrome
/// and samples edge pixels to verify the border colour matches the theme's
/// `border` token at the spec material alpha.
use super::*;
use crate::popup::PopupKind;

#[test]
fn bl1427_status_popovers_have_1px_border_token_stroke() {
    let kinds = [
        PopupKind::WifiMenu,
        PopupKind::VolumeMenu,
        PopupKind::BatteryMenu,
    ];
    for mut theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        theme.reduce_transparency = true;
        let border = theme.token("border").unwrap_or(theme.line);
        // a solid (Reduce transparency) panel keeps the plain 1 px outline at 0.14; the glass one has the inset edge_definition ring
        let edge_alpha = 0.14f64;

        for kind in &kinds {
            let scale = 2.0_f32;
            let w = (*kind).width() as f32;
            let h = (*kind).height() as f32;
            let pw = (w * scale).round() as u32;
            let ph = (h * scale).round() as u32;
            let mut pm = Pixmap::new(pw, ph).unwrap();
            draw_popup_chrome(&mut pm, &theme, (*kind).radius(), scale);

            // Sample the left edge at vertical centre: pixel (0, h/2) should
            // be the border token blended over the popover body at edge_alpha.
            let mid_y = ph / 2;
            let edge_px = pm.pixel(0, mid_y).expect("BL1427: left edge pixel");
            // Sample an interior pixel a few pixels inward for the body colour.
            let body_px = pm.pixel((8.0 * scale) as u32, mid_y).expect("BL1427: body pixel");

            // The edge pixel must differ from transparent (alpha > 0) and
            // must not be identical to the body — confirming a border exists.
            assert!(
                edge_px.alpha() > 0,
                "BL1427: {kind:?} left edge must have visible border pixels \
                 (alpha={}) at scale {scale}",
                edge_px.alpha()
            );
            assert_ne!(
                [edge_px.red(), edge_px.green(), edge_px.blue()],
                [body_px.red(), body_px.green(), body_px.blue()],
                "BL1427: {kind:?} edge must differ from body (border present)"
            );

            // Verify the edge colour is consistent with the border token
            // blended at the expected alpha over the body colour.
            for ch in 0..3 {
                let body_ch = match ch {
                    0 => body_px.red(),
                    1 => body_px.green(),
                    _ => body_px.blue(),
                };
                let border_ch = border[ch];
                let expected =
                    (border_ch as f64 * edge_alpha + body_ch as f64 * (1.0 - edge_alpha)).round()
                        as u8;
                let actual = match ch {
                    0 => edge_px.red(),
                    1 => edge_px.green(),
                    _ => edge_px.blue(),
                };
                assert!(
                    actual.abs_diff(expected) <= 3,
                    "BL1427: {kind:?} edge channel {ch}: got {actual}, expected {expected} \
                     (border={border:?}, alpha={edge_alpha}, body={body_ch})"
                );
            }

            // Verify the border is exactly 1 logical pixel wide: the pixel
            // at (2*scale, mid_y) should match the body, not the border.
            let inner_px = pm
                .pixel((2.0 * scale) as u32, mid_y)
                .expect("BL1427: inner pixel");
            assert_eq!(
                [inner_px.red(), inner_px.green(), inner_px.blue()],
                [body_px.red(), body_px.green(), body_px.blue()],
                "BL1427: {kind:?} border must be exactly 1 px wide (inner pixel \
                 matches body, not border)"
            );
        }
    }
}