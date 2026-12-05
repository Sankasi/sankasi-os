//! Real font rasterisation oracle for the complete §5 role table.
use fontdue::{Font, FontSettings};
use sankasi_toolkit::{
    render::Renderer,
    text::{draw_text_top, FontCache},
    typography::Role,
};
struct Spec {
    role: Role,
    size: f32,
    line: f32,
    weight: u16,
}
fn specs() -> Vec<Spec> {
    [
        (Role::Display, 40., 44., 500),
        (Role::LargeTitle, 26., 32., 600),
        (Role::Title1, 22., 28., 600),
        (Role::Title2, 20., 26., 600),
        (Role::Title3, 18., 24., 650),
        (Role::Headline, 13., 20., 600),
        (Role::Body, 13., 18., 400),
        (Role::Callout, 14., 20., 400),
        (Role::Caption, 12., 16., 400),
        (Role::Overline, 11., 14., 600),
        (Role::Mono, 12., 18., 400),
        (Role::Figure, 32., 36., 500),
    ]
    .into_iter()
    .map(|(role, size, line, weight)| Spec {
        role,
        size,
        line,
        weight,
    })
    .collect()
}
fn bytes(spec: &Spec) -> &'static [u8] {
    if spec.role == Role::Mono {
        include_bytes!("../src/fallback_font.ttf")
    } else {
        match spec.weight {
            400 => include_bytes!("../fonts/Inter-Regular.ttf"),
            500 => include_bytes!("../fonts/Inter-Medium.ttf"),
            600 => include_bytes!("../fonts/Inter-SemiBold.ttf"),
            650 => include_bytes!("../fonts/Inter-Title3.ttf"),
            _ => unreachable!(),
        }
    }
}
fn oracle(spec: &Spec, scale: f32, input: &str) -> Renderer {
    let font = Font::from_bytes(bytes(spec), FontSettings::default()).unwrap();
    let mut out = Renderer::new_scaled_f(560, 160, scale);
    out.clear([19, 27, 41]);
    let text = if spec.role == Role::Overline {
        input.to_uppercase()
    } else {
        input.into()
    };
    let face = rustybuzz::Face::from_slice(bytes(spec), 0).unwrap();
    let mut b = rustybuzz::UnicodeBuffer::new();
    b.push_str("0123456789");
    b.guess_segment_properties();
    let figures = rustybuzz::shape(
        &face,
        &["tnum=1".parse().unwrap(), "lnum=1".parse().unwrap()],
        b,
    );
    let ascent = font
        .horizontal_line_metrics(spec.size)
        .unwrap()
        .ascent
        .round();
    let origin = ((8. + ascent) * scale).round();
    for (line, text) in text.split('\n').enumerate() {
        let baseline = (origin + line as f32 * spec.line * scale).round() as i32;
        let mut x = (8. * scale).round();
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            let (m, alpha) = if spec.role == Role::Figure && ch.is_ascii_digit() {
                font.rasterize_indexed(
                    figures.glyph_infos()[ch as usize - '0' as usize].glyph_id as u16,
                    spec.size * scale,
                )
            } else {
                font.rasterize(ch, spec.size * scale)
            };
            out.blit_glyph_px(
                (x + m.xmin as f32).round() as i32,
                baseline - m.ymin - m.height as i32,
                m.width as u32,
                m.height as u32,
                &alpha,
                [237, 242, 249],
            );
            x += m.advance_width;
            if spec.role == Role::Overline && chars.peek().is_some() {
                x += spec.size * 0.08 * scale;
            }
        }
    }
    out
}
fn bands(buf: &Renderer) -> Vec<(usize, usize)> {
    let w = buf.size_px().0 as usize;
    let background = buf.pixels()[0];
    let rows: Vec<_> = buf
        .pixels()
        .chunks(w)
        .map(|row| row.iter().any(|p| *p != background))
        .collect();
    let mut out = Vec::new();
    let mut start = None;
    for (y, ink) in rows.into_iter().chain(std::iter::once(false)).enumerate() {
        if ink && start.is_none() {
            start = Some(y)
        }
        if !ink {
            if let Some(s) = start.take() {
                out.push((s, y));
            }
        }
    }
    out
}
#[test]
fn bl1354_every_role_measures_real_size_line_weight_and_features_at_all_output_scales() {
    for scale in [1., 1.25, 2.] {
        for spec in specs() {
            let input = "Hgj019\nHgj019";
            let mut font = FontCache::for_role(spec.role);
            let mut out = Renderer::new_scaled_f(560, 160, scale);
            out.clear([19, 27, 41]);
            draw_text_top(&mut out, &mut font, 8, 8, input, [237, 242, 249]);
            let reference = oracle(&spec, scale, input);
            let mismatch = out
                .pixels()
                .iter()
                .zip(reference.pixels())
                .enumerate()
                .find(|(_, (a, b))| a != b);
            assert!(mismatch.is_none(),"real raster differs for {:?} at {scale}: {mismatch:?}; size/weight/line/features must match spec",spec.role);
            let rows = bands(&out);
            assert_eq!(
                rows.len(),
                2,
                "two distinct rendered lines for {:?}: {rows:?}",
                spec.role
            );
            let pitch = rows[1].0 - rows[0].0;
            assert!(
                (pitch as f32 - spec.line * scale).abs() <= 1.,
                "measured line pitch {pitch} for {:?}",
                spec.role
            );
            assert!(rows[0].1 - rows[0].0 > 5, "must have real ink");
            println!(
                "BL1354 {:?} scale={scale}: ink_height={} measured_line_pitch={pitch}",
                spec.role,
                rows[0].1 - rows[0].0
            );
            if let Some(dir) = std::env::var_os("BL1354_EVIDENCE_DIR") {
                if scale == 1. {
                    save(
                        &out,
                        std::path::Path::new(&dir).join(format!("{}.png", spec.role.name())),
                    );
                }
            }
        }
    }
}
fn save(buf: &Renderer, path: std::path::PathBuf) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let (w, h) = buf.size_px();
    let mut png = tiny_skia::Pixmap::new(w, h).unwrap();
    for (pixel, rgba) in buf.pixels().iter().zip(png.data_mut().chunks_exact_mut(4)) {
        rgba.copy_from_slice(&[
            ((pixel >> 16) & 255) as u8,
            ((pixel >> 8) & 255) as u8,
            (pixel & 255) as u8,
            255,
        ]);
    }
    png.save_png(path).unwrap();
}

#[test]
fn bl1354_overline_uppercase_tracking_and_figure_mono_have_real_distinct_pixels() {
    let mut over = FontCache::for_role(Role::Overline);
    let mut lower = Renderer::new(500, 80);
    lower.clear([0; 3]);
    let mut upper = Renderer::new(500, 80);
    upper.clear([0; 3]);
    draw_text_top(&mut lower, &mut over, 8, 8, "straße section", [255; 3]);
    draw_text_top(&mut upper, &mut over, 8, 8, "STRASSE SECTION", [255; 3]);
    assert_eq!(
        lower.pixels(),
        upper.pixels(),
        "Unicode uppercase expansion must be measured and drawn consistently"
    );
    let plain = Font::from_bytes(
        include_bytes!("../fonts/Inter-SemiBold.ttf").as_slice(),
        FontSettings::default(),
    )
    .unwrap();
    let text = "STRASSE SECTION";
    let plain_width: f32 = text
        .chars()
        .map(|c| plain.metrics(c, 11.).advance_width)
        .sum();
    assert!(
        (over.measure("straße section")
            - plain_width
            - 11. * 0.08 * (text.chars().count() - 1) as f32)
            .abs()
            < 0.01
    );
    let figure = FontCache::for_role(Role::Figure);
    assert!((figure.measure("111111") - figure.measure("888888")).abs() < 0.01);
    let mono = FontCache::for_role(Role::Mono);
    assert!((mono.measure("iiii") - mono.measure("WWWW")).abs() < 0.01);
    // A real 650 face must not silently resolve to the existing 600 outlines.
    let mut semibold = FontCache::with_weight(18., 600);
    let mut title3 = FontCache::for_role(Role::Title3);
    let mut a = Renderer::new(500, 80);
    a.clear([0; 3]);
    let mut b = Renderer::new(500, 80);
    b.clear([0; 3]);
    draw_text_top(&mut a, &mut semibold, 8, 8, "Settings display", [255; 3]);
    draw_text_top(&mut b, &mut title3, 8, 8, "Settings display", [255; 3]);
    assert_ne!(
        a.pixels(),
        b.pixels(),
        "650 must have real distinct outlines"
    );
    let ink = |r: &Renderer| r.pixels().iter().map(|p| (p & 255) as u64).sum::<u64>();
    assert!(ink(&b) > ink(&a), "650 must be visibly heavier than 600");
}

#[test]
fn bl1354_shared_button_label_uses_headline_even_with_body_font_argument() {
    use sankasi_toolkit::{text::baseline_for_row, widgets::Button, Theme};
    for scale in [1.0, 1.25, 2.0] {
        let theme = Theme::dark();
        let mut actual = Renderer::new_scaled_f(300, 80, scale);
        actual.clear(theme.bg);
        let mut expected = Renderer::new_scaled_f(300, 80, scale);
        expected.clear(theme.bg);
        let mut button = Button::new("", 10, 10, 200, 36);
        button.draw(&mut expected, &theme, &mut FontCache::new(13.0));
        button.label = "Apply settings".into();
        button.draw(&mut actual, &theme, &mut FontCache::new(13.0));
        let mut headline = FontCache::for_role(Role::Headline);
        let x = 10 + ((200.0 - headline.measure(&button.label)) / 2.0) as i32;
        let y = baseline_for_row(&headline, 10, 36);
        sankasi_toolkit::text::draw_text_baseline(
            &mut expected,
            &mut headline,
            x,
            y,
            &button.label,
            theme.fg,
        );
        assert!(
            actual.pixels() == expected.pixels(),
            "shared buttons must render 13/20/600 at {scale}"
        );
    }
}

#[test]
fn bl1354_shared_card_title_uses_real_title3_and_reserves_its_line_box() {
    use sankasi_toolkit::{widgets::Card, Theme};
    let theme = Theme::dark();
    for scale in [1.0, 1.25, 2.0] {
        let mut actual = Renderer::new_scaled_f(400, 160, scale);
        actual.clear(theme.bg);
        let mut expected = Renderer::new_scaled_f(400, 160, scale);
        expected.clear(theme.bg);
        let card = Card::new(10, 10, 320, 120);
        card.draw(&mut expected, &theme, &mut FontCache::new(13.0));
        let content = card.with_title("Settings display").draw(
            &mut actual,
            &theme,
            &mut FontCache::new(13.0),
        );
        draw_text_top(
            &mut expected,
            &mut FontCache::for_role(Role::Title3),
            26,
            26,
            "Settings display",
            theme.fg,
        );
        assert!(
            actual.pixels() == expected.pixels(),
            "cards must draw 18/24/650 at {scale}"
        );
        assert_eq!(
            content.1,
            26 + 24 + 8,
            "reserve the real title3 line box plus its gap"
        );
    }
}

#[test]
fn bl1354_same_pixel_size_caches_keep_role_case_tracking_and_line_height_separate() {
    use sankasi_toolkit::typography::with_role_scaled;
    for (role, scale) in [
        (Role::Headline, 11. / 13.),
        (Role::Overline, 1.),
        (Role::Headline, 11. / 13.),
        (Role::Overline, 1.),
    ] {
        let mut actual = Renderer::new_scaled_f(560, 160, 1.25);
        actual.clear([19, 27, 41]);
        with_role_scaled(role, scale, |font| {
            draw_text_top(&mut actual, font, 8, 8, "Hgj019\nHgj019", [237, 242, 249]);
        });
        let spec = Spec {
            role,
            size: 11.,
            line: if role == Role::Overline {
                14.
            } else {
                20. * 11. / 13.
            },
            weight: 600,
        };
        let expected = oracle(&spec, 1.25, "Hgj019\nHgj019");
        assert!(
            actual.pixels() == expected.pixels(),
            "same-size cache must retain semantic {role:?} features"
        );
    }
}

#[test]
fn bl1354_child_role_inherits_text_scale_instead_of_parent_role_size() {
    use sankasi_toolkit::{widgets::Button, Theme};
    let theme = Theme::dark();
    let mut reference = Renderer::new(300, 80);
    reference.clear(theme.bg);
    Button::new("Apply", 10, 10, 200, 36).draw(
        &mut reference,
        &theme,
        &mut FontCache::for_role(Role::Body),
    );
    for parent in [
        Role::Body,
        Role::Headline,
        Role::Caption,
        Role::Title3,
        Role::Display,
    ] {
        let mut actual = Renderer::new(300, 80);
        actual.clear(theme.bg);
        Button::new("Apply", 10, 10, 200, 36).draw(
            &mut actual,
            &theme,
            &mut FontCache::for_role(parent),
        );
        assert!(
            actual.pixels() == reference.pixels(),
            "a child headline must retain 13/20/600 under {parent:?}"
        );
        let mut scoped = Renderer::new(300, 80);
        scoped.clear(theme.bg);
        sankasi_toolkit::typography::with_role(parent, |font| {
            Button::new("Apply", 10, 10, 200, 36).draw(&mut scoped, &theme, font);
        });
        assert!(
            scoped.pixels() == reference.pixels(),
            "nested {parent:?} scopes must remain composable and use child roles"
        );
    }
}
