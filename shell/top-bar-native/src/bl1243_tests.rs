//! BL1243: paint the actual compact volume container/master section and inspect pixels.
use super::*;
use crate::popover_data::{popup_size, PopupContent};
use crate::popup::PopupKind;
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;

#[test]
fn bl1243_volume_surface_is_200px_and_master_ink_is_compact_at_output_scales() {
    let mut text = TextRenderer::new(13.0);
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let (w, h) = popup_size(PopupKind::VolumeMenu, false, &PopupContent::default());
            let mut blank =
                Pixmap::new((w as f32 * scale) as u32, (h as f32 * scale) as u32).unwrap();
            draw_popup_chrome(&mut blank, &theme, 10.0, scale);
            let mut frame = blank.clone();
            draw_volume_master(&mut text, &mut frame, &theme, w as f32, 63, false, scale);
            // Measure the physical body painted into a larger transparent image.
            let mut canvas = Pixmap::new((340.0 * scale) as u32, (200.0 * scale) as u32).unwrap();
            let offset = (8.0 * scale) as i32;
            canvas.draw_pixmap(
                offset,
                offset,
                frame.as_ref(),
                &Default::default(),
                Transform::identity(),
                None,
            );
            let row = offset as u32 + frame.height() / 2;
            let xs: Vec<_> = (0..canvas.width())
                .filter(|x| canvas.pixel(*x, row).unwrap().alpha() > 0)
                .collect();
            assert_eq!(
                (xs.last().unwrap() - xs[0] + 1) as f32 / scale,
                crate::volume_slider::VOLUME_POPUP_W, // BL1709: 200 px track + padding
                "painted container width"
            );
            // BL5097: the no-device recovery card grows the compact surface to 206 log px;
            // at fractional scales the physical buffer truncates, so compare with a
            // one-physical-pixel tolerance instead of exact equality.
            let expected_h = crate::popover_data::volume_height(&PopupContent::default()) as f32;
            assert!(
                (frame.height() as f32 / scale - expected_h).abs() <= 1.0,
                "compact base surface height: {} vs {expected_h}",
                frame.height() as f32 / scale
            );
            let mut counts = [0; 2];
            for y in 0..frame.height() {
                for x in 0..frame.width() {
                    if !crate::text::differs_by_ink(frame.pixel(x, y), blank.pixel(x, y)) { // BL9003: the text shadow is not ink
                        continue;
                    }
                    let ly = y as f32 / scale;
                    let band = if (16.0..40.0).contains(&ly) {
                        0
                    } else if (44.0..92.0).contains(&ly) {
                        1
                    } else {
                        panic!("unexpected ink outside compact title/slider/caption at ({x},{y}) scale={scale}")
                    };
                    counts[band] += 1;
                    assert!(
                        x as f32 / scale >= 16.0 && (x as f32 / scale) < crate::volume_slider::VOLUME_POPUP_W - 16.0,
                        "content stays inset"
                    );
                }
            }
            assert!(
                counts.iter().all(|n| *n > 20),
                "all master controls visibly painted: {counts:?}"
            );
            if scale == 1.0 {
                let dir = std::env::temp_dir().join("bl1243-dev");
                std::fs::create_dir_all(&dir).unwrap();
                frame
                    .save_png(dir.join(if theme.dark {
                        "volume-dark.png"
                    } else {
                        "volume-light.png"
                    }))
                    .unwrap();
            }
        }
    }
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
