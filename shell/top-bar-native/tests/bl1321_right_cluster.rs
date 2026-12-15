//! BL1321: edge-anchored core slots and actual 4K/2x clock/glyph coverage.
use sankasi_top_bar_native::{
    bar::{BarLayout, ClockFormat, Element},
    glyphs,
    text::TextRenderer,
};
use std::cell::RefCell;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

fn right(element: &Element) -> bool {
    !matches!(
        element,
        Element::AppGrid | Element::AppIcon { .. } | Element::CentreTitle { .. }
    )
}
fn trays(n: usize) -> Vec<Element> {
    (0..n)
        .map(|i| Element::TrayIcon {
            bus_name: format!("org.bl1321.Tray{i}"),
            icon_name: "box".into(),
            title: format!("Tray {i}"),
        })
        .collect()
}
fn layout(width: f32, n: usize, format: ClockFormat) -> BarLayout {
    let text = RefCell::new(TextRenderer::new(13.0));
    let clock = RefCell::new(TextRenderer::new(13.0));
    let mut result = BarLayout::new();
    result.compute_with_power(
        width,
        28.0,
        &trays(n),
        "Application — Sankasi OS",
        &|s| text.borrow_mut().measure_width(s),
        &|s| clock.borrow_mut().measure_line(s),
        3,
        "us",
        &["us".into(), "de".into()],
        format,
        (true, true, 78),
    );
    result
}

#[test]
fn bl1321_core_painted_slots_do_not_move_when_tray_items_appear_or_overflow() {
    let mut baseline: Option<Vec<u8>> = None;
    // Use the actual first clock advance for every tray variant, independently
    // of a possible wall-clock tick while the test is running.
    let advance = std::cell::Cell::new(None);
    let clock = RefCell::new(TextRenderer::new(13.0));
    let text = RefCell::new(TextRenderer::new(13.0));
    for count in [0, 2, 14, 48] {
        let mut layout = BarLayout::new();
        layout.compute_with_clock_measure(
            1920.0,
            28.0,
            &trays(count),
            "",
            &|s| text.borrow_mut().measure_width(s),
            &|s| match advance.get() {
                Some(value) => value,
                None => {
                    let value = clock.borrow_mut().measure_line(s);
                    advance.set(Some(value));
                    value
                }
            },
            0,
            "us",
            &["us".into(), "de".into()],
            ClockFormat::TwentyFour,
        );
        let mut frame = Pixmap::new(3840, 56).unwrap();
        for (e, x, y, w) in &layout.elements {
            if !right(e) || matches!(e, Element::TrayIcon { .. } | Element::OverflowChevron) {
                continue;
            }
            glyphs::draw_button_states(
                &mut frame,
                *x,
                *y,
                *w,
                28.0,
                glyphs::ButtonState {
                    hover: 1.0,
                    ..Default::default()
                },
                [255; 3],
                [255; 3],
                [255; 3],
                2.0,
            );
        }
        if let Some(expected) = &baseline {
            assert!(
                frame.data() == expected.as_slice(),
                "tray arrival/overflow must not shift any painted core slot: {count} entries"
            );
        } else {
            baseline = Some(frame.data().to_vec());
        }
        if count == 48 {
            assert!(!layout.hidden_tray.is_empty());
        }
    }
}

#[test]
fn bl1321_real_clock_and_status_ink_never_overlap_at_3840_scale_two() {
    for (physical_width, scale) in [(1920u32, 1.0), (3840, 2.0), (3840, 1.0)] {
        let width = physical_width as f32 / scale;
        for format in [ClockFormat::TwentyFour, ClockFormat::Twelve] {
            for count in [0, 2, 48] {
                let layout = layout(width, count, format);
                let mut text = TextRenderer::new(13.0);
                let mut combined = Pixmap::new(physical_width, (28.0 * scale) as u32).unwrap();
                let mut slots: Vec<_> = layout.elements.iter().filter(|(e, ..)| right(e)).collect();
                slots.sort_by(|a, b| a.1.total_cmp(&b.1));
                for pair in slots.windows(2) {
                    assert!(
                        (pair[1].1 - (pair[0].1 + pair[0].3) - 4.0).abs() < 0.01,
                        "slot gaps"
                    );
                }
                for (e, x, y, w) in slots {
                    let mut ink = Pixmap::new(combined.width(), combined.height()).unwrap();
                    let cx = x + w / 2.0;
                    let cy = y + 14.0;
                    let name = match e {
                        Element::DateTime(label) => {
                            text.draw_clock_centred(
                                &mut ink,
                                label,
                                (*x, *y, *w, 28.0),
                                [255; 3],
                                scale,
                            );
                            None
                        }
                        Element::ShowDesktop => {
                            glyphs::draw_show_desktop_icon(&mut ink, cx, cy, [255; 3], 1.0, scale);
                            None
                        }
                        Element::KeyboardLayout(label) => {
                            let buf = text.shape_line(label);
                            text.draw_buffer_scaled(
                                &mut ink,
                                &buf,
                                ((x + 4.0) * scale).round() as i32,
                                (18.0 * scale).round() as i32,
                                [255; 3],
                                scale,
                            );
                            None
                        }
                        Element::Power {
                            battery,
                            charging,
                            percent,
                            ..
                        } => {
                            glyphs::draw_bar_glyph(
                                &mut ink,
                                if *battery { "battery" } else { "plug" },
                                x + 14.0,
                                cy,
                                [255; 3],
                                1.0,
                                scale,
                            );
                            // BL9654: ac_online added to battery_label signature; defaults to false in existing tests.
                            if let Some(label) = sankasi_top_bar_native::bar::battery_label(
                                *battery, *charging, false, *percent,
                            ) {
                                let buf = text.shape_line(&label);
                                text.draw_buffer_scaled(
                                    &mut ink,
                                    &buf,
                                    ((x + 32.0) * scale).round() as i32,
                                    (18.0 * scale).round() as i32,
                                    [255; 3],
                                    scale,
                                );
                            }
                            None
                        }
                        Element::User => {
                            glyphs::draw_silhouette(&mut ink, cx, cy, 20.0, [255; 3], scale);
                            None
                        }
                        Element::Capture { .. } => None,
                        Element::Volume { .. } => Some("volume-2"),
                        Element::Wifi { .. } => Some("wifi"),
                        Element::Notifications { .. } => Some("bell"),
                        Element::ControlCenter => Some("sliders"),
                        Element::OverflowChevron => Some("chevron-down"),
                        Element::TrayIcon { .. } => Some("box"),
                        _ => unreachable!(),
                    };
                    if let Some(name) = name {
                        assert!(glyphs::draw_bar_glyph(
                            &mut ink, name, cx, cy, [255; 3], 1.0, scale
                        ));
                    }
                    if !matches!(e, Element::Capture { .. }) {
                        assert!(
                            ink.pixels().iter().any(|p| p.alpha() > 0),
                            "{e:?} must produce real visible ink"
                        );
                    }
                    for (i, _p) in ink
                        .pixels()
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.alpha() > 0)
                    {
                        let px = (i % physical_width as usize) as f32;
                        assert!(
                            px >= (x * scale).floor() && px < ((x + w) * scale).ceil(),
                            "{e:?} ink escaped its allocated slot at {scale}x: {px}, x={x}, w={w}"
                        );
                        assert_eq!(
                            combined.pixels()[i].alpha(),
                            0,
                            "actual glyph pixels must not collide"
                        );
                    }
                    combined.draw_pixmap(
                        0,
                        0,
                        ink.as_ref(),
                        &PixmapPaint::default(),
                        Transform::identity(),
                        None,
                    );
                }
                assert!(combined.pixels().iter().filter(|p| p.alpha() > 0).count() > 200);
                if physical_width == 3840 && scale == 2.0 && count == 2 {
                    let dir = std::env::temp_dir().join("bl1321-dev");
                    std::fs::create_dir_all(&dir).unwrap();
                    combined
                        .save_png(dir.join(format!("right-cluster-{format:?}-3840-2x.png")))
                        .unwrap();
                }
            }
        }
    }
}
