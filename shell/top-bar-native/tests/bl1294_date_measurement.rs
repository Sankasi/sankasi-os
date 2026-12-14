//! BL1294: independent full-line shaping oracle for the right-cluster clock.
use sankasi_top_bar_native::{
    bar::{BarLayout, ClockFormat, Element},
    text::TextRenderer,
};
use std::cell::RefCell;

fn shaped_width(label: &str, size: f32) -> f32 {
    let bytes = include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-Medium.ttf");
    let face = rustybuzz::Face::from_slice(bytes, 0).unwrap();
    let mut input = rustybuzz::UnicodeBuffer::new();
    input.push_str(label);
    input.guess_segment_properties();
    let output = rustybuzz::shape(
        &face,
        &["tnum=1".parse().unwrap(), "lnum=1".parse().unwrap()],
        input,
    );
    output
        .glyph_positions()
        .iter()
        .map(|p| p.x_advance as f32)
        .sum::<f32>()
        / face.units_per_em() as f32
        * size
}

#[test]
fn bl1294_clock_width_uses_full_line_shaping_instead_of_character_estimates() {
    for size in [11.0, 13.0, 18.0] {
        let mut text = TextRenderer::new(size);
        for label in [
            "Tue 17 Mar 11:11",
            "Wed 25 Nov 14:30",
            "Fri 11 Jul 8:08 AM",
            "Sat 28 Feb 12:00 PM",
        ] {
            let expected = shaped_width(label, size);
            let actual = text.measure_line(label);
            assert!(
                (actual - expected).abs() < 0.001,
                "{label} at {size}px: measured {actual}, full-line shaping {expected}"
            );
        }
    }
}

#[test]
fn bl1294_date_hit_width_reserves_the_actual_shaped_line_in_both_layout_apis() {
    for size in [13.0, 18.0] {
        let text = RefCell::new(TextRenderer::new(size));
        for format in [ClockFormat::TwentyFour, ClockFormat::Twelve] {
            for explicit_clock in [false, true] {
                let measure = |label: &str| text.borrow_mut().measure_line(label);
                let mut layout = BarLayout::new();
                if explicit_clock {
                    layout.compute_with_clock_measure(
                        1280.0,
                        28.0,
                        &[],
                        "Files",
                        &measure,
                        &measure,
                        0,
                        "us",
                        &[],
                        format,
                    );
                } else {
                    layout.compute(1280.0, 28.0, &[], "Files", &measure, 0, "us", &[], format);
                }
                let (label, x, width) = layout
                    .elements
                    .iter()
                    .find_map(|(e, x, _, w)| {
                        if let Element::DateTime(s) = e {
                            Some((s, *x, *w))
                        } else {
                            None
                        }
                    })
                    .unwrap();
                assert!(
                    // BL1438: compute() sizes the clock itself at the production 13 px, whatever the caller's title measure
                    (width - shaped_width(label, if explicit_clock { size } else { 13.0 }) - 8.0).abs() < 0.001,
                    "clock hit box must reserve the whole shaped line plus padding"
                );
                assert!(x >= 0.0 && x + width <= 1280.0);
            }
        }
    }
}

#[test]
fn bl1294_shaped_date_pixels_fit_their_right_cluster_hit_box() {
    let trays: Vec<_> = (0..24)
        .map(|i| Element::TrayIcon {
            bus_name: format!("fixture.{i}"),
            icon_name: String::new(),
            title: format!("Tray {i}"),
        })
        .collect();
    for size in [13.0, 18.0] {
        let text = RefCell::new(TextRenderer::new(size));
        for width in [1024.0, 1280.0, 1920.0] {
            for format in [ClockFormat::TwentyFour, ClockFormat::Twelve] {
                let mut layout = BarLayout::new();
                layout.compute_with_clock_measure(
                    width,
                    28.0,
                    &trays,
                    "Files",
                    &|s| text.borrow_mut().measure_width(s),
                    &|s| text.borrow_mut().measure_line(s),
                    0,
                    "us",
                    &[],
                    format,
                );
                let (label, x, date_w) = layout
                    .elements
                    .iter()
                    .find_map(|(e, x, _, w)| {
                        if let Element::DateTime(s) = e {
                            Some((s, *x, *w))
                        } else {
                            None
                        }
                    })
                    .unwrap();
                assert!((date_w - shaped_width(label, size) - 8.0).abs() < 0.001);
                for (element, other_x, _, other_w) in &layout.elements {
                    if matches!(
                        element,
                        Element::AppGrid
                            | Element::AppMenu
                            | Element::AppIcon { .. }
                            | Element::CentreTitle { .. }
                            | Element::DateTime(_)
                    ) {
                        continue;
                    }
                    assert!(
                        *other_x + *other_w <= x + 0.001 || x + date_w <= *other_x + 0.001,
                        "date must not overlap adjacent right-cluster controls"
                    );
                }
                for scale in [1.0_f32, 1.25, 2.0] {
                    let mut image = tiny_skia::Pixmap::new(
                        (width * scale).ceil() as u32,
                        (28.0 * scale).ceil() as u32,
                    )
                    .unwrap();
                    let origin_x = ((x + 4.0) * scale).round() as i32;
                    let baseline = (((28.0 - size) / 2.0 + size * 0.8) * scale).round() as i32;
                    text.borrow_mut().draw_tabular_scaled(
                        &mut image, label, origin_x, baseline, [255; 3], scale,
                    );
                    let ink: Vec<_> = image
                        .pixels()
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.alpha() > 0)
                        .map(|(i, _)| {
                            (
                                (i % image.width() as usize) as f32,
                                i / image.width() as usize,
                            )
                        })
                        .collect();
                    assert!(ink.len() > 100, "real date glyphs must be painted");
                    assert!(
                        ink.iter().all(|(px, _)| *px >= (x * scale).floor()
                            && *px < ((x + date_w) * scale).ceil()),
                        "{label}: date ink escaped its hit box at {size}px, {scale}x"
                    );
                }
            }
        }
    }
}
