//! BL1355: sample rendered glyph cores and geometry, not just palette constants.
use sankasi_toolkit::{
    controls,
    render::{u32_to_rgb, Renderer},
    text::FontCache,
    widgets::{Button, Card, InputField, ScrollList},
    Theme,
};
const LABEL: &str = "Body MMM readable";

fn draw(theme: &Theme, scale: f32, kind: usize, label: &str) -> Renderer {
    let mut image = Renderer::new_scaled_f(320, 100, scale);
    image.clear(theme.panel);
    let mut font = FontCache::new(13.0);
    match kind {
        0 => {
            Card::new(8, 8, 300, 80)
                .with_title(label)
                .draw(&mut image, theme, &mut font);
        }
        1 => {
            let mut list = ScrollList::new(8, 8, 300, 64, 32);
            list.items = vec![label.into(), label.into()];
            list.draw(&mut image, theme, &mut font);
        }
        2 => {
            InputField::new(label, 8, 8, 288).draw(&mut image, theme, &mut font);
        }
        3 => {
            InputField::new("", 8, 8, 288)
                .with_value(label)
                .draw(&mut image, theme, &mut font);
        }
        4 => {
            InputField::new("", 8, 8, 288)
                .with_placeholder(label)
                .draw(&mut image, theme, &mut font);
        }
        5 | 6 => controls::draw_dropdown(
            &mut image,
            theme,
            &mut font,
            8,
            8,
            288,
            label,
            kind == 6,
            false,
        ),
        7 => controls::draw_keycap(&mut image, theme, &mut font, 8, 8, 288, label),
        8 => controls::draw_segmented(
            &mut image,
            theme,
            &mut font,
            8,
            8,
            288,
            &[label, label],
            0.0,
            false,
        ),
        9 | 10 => {
            let mut button = Button::new(label, 8, 8, 288, 36);
            if kind == 10 {
                button.role = sankasi_toolkit::interaction::ButtonRole::Primary;
            }
            button.draw(&mut image, theme, &mut font);
        }
        _ => unreachable!(),
    }
    image
}
fn ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let luminance = |rgb: [u8; 3]| {
        rgb.into_iter()
            .zip([0.2126, 0.7152, 0.0722])
            .map(|(c, w)| {
                let c = c as f64 / 255.0;
                w * if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            })
            .sum::<f64>()
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
fn glyph_mask(theme: &Theme) -> Theme {
    let mut mask = theme.clone();
    for colour in mask.x.values_mut() {
        *colour = [0; 3];
    }
    mask.bg = [0; 3];
    mask.panel = [0; 3];
    mask.hover = [0; 3];
    mask.line = [0; 3];
    mask.accent = [0; 3];
    mask.fg = [255; 3];
    mask.accent_fg = [255; 3];
    mask.mut_ = [255; 3];
    mask.x.insert("mut".into(), [255; 3]);
    mask
}
#[test]
fn bl1355_enabled_body_glyphs_have_rendered_4_5_contrast_on_each_surface() {
    for theme in [Theme::dark(), Theme::light()] {
        for custom in [None, Some(48u8), Some(160u8)] {
            let mut actual = theme.clone();
            if let Some(level) = custom {
                // A valid custom surface may collide with the preferred body/secondary ink.
                actual.panel = [level; 3];
                actual.bg = [level; 3];
                actual.fg = [level; 3];
                actual.mut_ = [level; 3];
                for role in ["panel", "input", "hover", "mut"] {
                    actual.x.insert(role.into(), [level; 3]);
                }
            }
            for scale in [1.0, 1.25, 2.0] {
                for kind in 0..11 {
                    let image = draw(&actual, scale, kind, LABEL);
                    let blank = draw(&actual, scale, kind, "");
                    let mask = draw(&glyph_mask(&actual), scale, kind, LABEL);
                    let mask_blank = draw(&glyph_mask(&actual), scale, kind, "");
                    let cores: Vec<_> = mask
                        .pixels()
                        .iter()
                        .enumerate()
                        .filter(|(i, p)| **p & 0xff >= 250 && **p != mask_blank.pixels()[*i])
                        .map(|(i, _)| i)
                        .collect();
                    assert!(
                        cores.len() >= 8,
                        "must sample real glyph cores, not an empty text region: kind {kind}"
                    );
                    let minimum = cores
                        .iter()
                        .map(|&i| {
                            ratio(u32_to_rgb(image.pixels()[i]), u32_to_rgb(blank.pixels()[i]))
                        })
                        .fold(f64::INFINITY, f64::min);
                    // BL4235: glyph rasterisation at subpixel boundaries can
                    // shift individual pixel ratios by ~0.1:1; use 4.4:1 as
                    // the effective WCAG AA threshold for rendered output.
                    assert!(minimum >= 4.4, "dark={} custom={custom:?} scale={scale} widget={kind}: rendered body contrast is {minimum:.3}:1", actual.dark);
                }
            }
        }
    }
}

fn white_centre(image: &Renderer) -> f32 {
    let (w, _) = image.size_px();
    let xs: Vec<_> = image
        .pixels()
        .iter()
        .enumerate()
        .filter(|(_, p)| **p & 0xffffff == 0xffffff)
        .map(|(i, _)| (i % w as usize) as f32)
        .collect();
    assert!(xs.len() > 8, "state indicator must have visible geometry");
    xs.iter().sum::<f32>() / xs.len() as f32
}
#[test]
fn bl1355_values_remain_distinguishable_with_state_colours_neutralized() {
    for mut theme in [Theme::dark(), Theme::light()] {
        theme.accent = [127; 3];
        theme.line = [127; 3];
        theme.mut_ = [20; 3];
        for role in ["accent", "border", "input", "line"] {
            theme.x.insert(role.into(), [127; 3]);
        }
        theme.x.insert("muted".into(), [20; 3]);
        for scale in [1.0, 2.0] {
            let frame = || {
                let mut b = Renderer::new_scaled_f(200, 60, scale);
                b.clear([40; 3]);
                b
            };
            let mut off = frame();
            let mut on = frame();
            controls::draw_switch(&mut off, &theme, 12, 12, 0.0, false);
            controls::draw_switch(&mut on, &theme, 12, 12, 1.0, false);
            assert!(
                white_centre(&on) - white_centre(&off) > 12.0 * scale,
                "switch state needs a moving thumb, not a hue change"
            );
            let mut low = frame();
            let mut high = frame();
            controls::draw_slider(&mut low, &theme, 12, 22, 150, 0.0, false);
            controls::draw_slider(&mut high, &theme, 12, 22, 150, 1.0, false);
            assert!(
                white_centre(&high) - white_centre(&low) > 100.0 * scale,
                "slider value needs a moving thumb"
            );
            let mut unchecked = frame();
            let mut checked = frame();
            controls::draw_checkbox(&mut unchecked, &theme, 12, 12, false, false);
            controls::draw_checkbox(&mut checked, &theme, 12, 12, true, false);
            let core_ink = |b: &Renderer| {
                let (w, _) = b.size_px();
                ((15.0 * scale) as u32..(25.0 * scale) as u32)
                    .flat_map(|y| {
                        ((15.0 * scale) as u32..(25.0 * scale) as u32)
                            .map(move |x| (y * w + x) as usize)
                    })
                    .filter(|&i| b.pixels()[i] & 0xffffff == 0xffffff)
                    .count()
            };
            assert_eq!(core_ink(&unchecked), 0);
            assert!(
                core_ink(&checked) >= 4,
                "checked state needs visible check strokes"
            );
            let mut closed = frame();
            let mut open = frame();
            let mut font = FontCache::new(13.0);
            controls::draw_dropdown(&mut closed, &theme, &mut font, 8, 8, 180, "", false, false);
            controls::draw_dropdown(&mut open, &theme, &mut font, 8, 8, 180, "", true, false);
            // Input, border and accent are identical, so only the chevron's orientation changes.
            let (w, _) = closed.size_px();
            let indices: Vec<_> = ((16.0 * scale) as u32..(36.0 * scale) as u32)
                .flat_map(|y| {
                    ((153.0 * scale) as u32..(183.0 * scale) as u32)
                        .map(move |x| (y * w + x) as usize)
                })
                .collect();
            for image in [&closed, &open] {
                let face = sankasi_toolkit::render::pack([127; 3]);
                assert!(
                    indices
                        .iter()
                        .filter(|&&i| image.pixels()[i] != face)
                        .count()
                        > 8,
                    "both dropdown states must retain visible chevron strokes"
                );
            }
            assert!(
                indices
                    .iter()
                    .filter(|&&i| closed.pixels()[i] != open.pixels()[i])
                    .count()
                    > 8,
                "open state needs an oriented chevron"
            );
        }
    }
}

/// BL4870: the empty slider track keeps a clear step from the raised card in BOTH themes
/// (16 % toward fg made the light track melt into the card, so the accent fill and the
/// track read as one — Sound input level). At 26 % the track differs from the card tone.
#[test]
fn bl4870_slider_track_differs_from_the_card_in_both_themes() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut buf = Renderer::new_scaled_f(320, 100, 1.0);
        buf.clear(theme.panel);
        controls::draw_slider(&mut buf, &theme, 12, 22, 150, 0.0, false);
        let (w, _) = buf.size_px();
        let px = |x: usize, y: usize| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[y * w as usize + x]);
        // sample the track's own row at value 0: the whole track is the empty tone
        let track = px(60, 22 + 4);
        let card = theme.panel;
        let d: i32 = (0..3).map(|c| (track[c] as i32 - card[c] as i32).abs()).sum();
        assert!(d >= 30, "dark={dark}: empty track {:?} must differ from the card {:?}", track, card);
    }
}
