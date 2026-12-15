//! BL1243: paint the actual compact volume container/master section and inspect pixels.
use super::*;
use crate::popover_data::{popup_size, PopupContent};
use crate::popup::PopupKind;
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;

/// BL1243: the volume surface is compact at every output scale.
/// BL9859: Tahoe's Sound menu is 300 px wide and as tall as its rows; the painted panel matches its size at each scale.
#[test]
fn bl1243_volume_surface_is_200px_and_master_ink_is_compact_at_output_scales() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        for sinks in [0usize, 1, 3] {
            let (w, h) = popup_size(PopupKind::VolumeMenu, false, &PopupContent { sinks, ..Default::default() });
            assert_eq!(w, crate::sound_menu::W);
            assert_eq!(h, crate::sound_menu::layout(sinks).height);
            let mut pm = Pixmap::new((w as f32 * scale) as u32, (h as f32 * scale) as u32).unwrap();
            draw_popup_chrome(&mut pm, &Theme::dark(), PopupKind::VolumeMenu.radius(), scale);
            let row = pm.height() / 2;
            let xs: Vec<_> = (0..pm.width()).filter(|x| pm.pixel(*x, row).unwrap().alpha() > 0).collect();
            assert!(((xs.last().unwrap() - xs[0] + 1) as f32 / scale - w as f32).abs() <= 1.0, "painted container width");
            assert!(h < 260, "compact: {h}");
        }
    }
    let _ = TextRenderer::new(13.0);
}

#[test]
fn bl1243_rendered_thumb_and_click_geometry_agree_for_levels_and_mute() {
    for scale in [1.0_f32, 1.25, 2.0] {
        let theme = Theme::dark();
        let track = crate::volume_slider::volume_track(PopupKind::VolumeMenu.width() as f32);
        for level in [0, 25, 50, 75, 100] {
            assert!(track.contains(track.thumb_x(level), track.row_top + track.row_h / 2.0));
            assert!((track.level_at(track.thumb_x(level)) as i16 - level as i16).abs() <= 1);
            for muted in [false, true] {
                let mut pm = Pixmap::new((PopupKind::VolumeMenu.width() as f32 * scale) as u32, (116.0 * scale) as u32).unwrap();
                draw_volume_master(
                    &mut TextRenderer::new(13.0),
                    &mut pm,
                    &theme,
                    PopupKind::VolumeMenu.width() as f32,
                    level,
                    muted,
                    scale,
                );
                let cx = track
                    .thumb_x(if muted { 0 } else { level })
                    .clamp(track.x + 9.0, track.x + track.w - 9.0);
                let p = pm
                    .pixel(
                        (cx * scale).floor() as u32,
                        ((track.row_top + track.row_h / 2.0) * scale).floor() as u32,
                    )
                    .unwrap();
                assert_eq!(
                    [p.red(), p.green(), p.blue()],
                    [255; 3],
                    "actual white thumb follows click value"
                );
            }
        }
    }
}

#[test]
fn bl1243_optional_labels_fit_the_narrow_surface_without_splitting_unicode() {
    let mut text = TextRenderer::new(13.0);
    for label in [
        "● Headphones with a very long device name",
        "தமிழ் ஒலிபெருக்கி நீண்ட பெயர்",
        "音声デバイスの非常に長い名前",
        "A 🎧 output device with a long name",
    ] {
        let fitted = fit_volume_label(&mut text, label, 144.0);
        assert!(!fitted.is_empty(), "labels retain text or an ellipsis");
        assert!(
            text.measure_width(&fitted) <= 144.01,
            "label fits: {fitted}"
        );
        let mut pm = Pixmap::new(200, 32).unwrap();
        draw_text_centred_tr(
            &mut text, &mut pm, 28.0, 0.0, 144.0, 32.0, &fitted, [255; 3], 1.0,
        );
        assert!(
            pm.pixels()
                .iter()
                .enumerate()
                .filter(|(_, p)| p.alpha() > 0)
                .all(|(i, _)| i % 200 >= 27 && i % 200 < 173),
            "painted label remains in its row"
        );
    }
}
