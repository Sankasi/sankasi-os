//! BL1348: measure presentation pixels, including glyphs, rather than palette constants.
use sankasi_toolkit::{
    controls, controls_skia,
    render::{rgb_to_u32, u32_to_rgb, Renderer},
    text::{draw_text_baseline, FontCache},
};
use sankasi_ui::theme::Theme;
use tiny_skia::{Color, Pixmap};

// Independent WCAG relative-luminance oracle, fed only sampled render pixels.
fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let luminance = |rgb: [u8; 3]| {
        let linear = |c: u8| {
            let v = c as f64 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn at(frame: &Renderer, x: f32, y: f32) -> [u8; 3] {
    let s = frame.scale_f();
    let i = (y * s).floor() as usize * frame.size_px().0 as usize + (x * s).floor() as usize;
    u32_to_rgb(frame.pixels()[i])
}

fn native(theme: &Theme, scale: f32, surface: bool, backdrop: usize) -> Renderer {
    let mut frame = Renderer::new_scaled_f(260, 64, scale);
    let width = frame.size_px().0 as usize;
    for (i, p) in frame.pixels_mut().iter_mut().enumerate() {
        let rgb = if backdrop == 0 {
            [0; 3]
        } else if (i % width / 9 + i / width / 7) % 2 == 0 {
            [245, 250, 255]
        } else {
            [10, 35, 60]
        };
        *p = rgb_to_u32(rgb);
    }
    if surface {
        controls::draw_selected_row_surface(&mut frame, theme, 12, 12, 236, 40, 10.0);
    } else {
        controls::draw_selected_row_solid(&mut frame, theme, 12, 12, 236, 40);
    }
    frame
}

fn skia(theme: &Theme, scale: f32, surface: bool, backdrop: usize) -> Pixmap {
    let mut frame = Pixmap::new(
        (260.0 * scale).round() as u32,
        (64.0 * scale).round() as u32,
    )
    .unwrap();
    if backdrop != 0 {
        frame.fill(Color::from_rgba8(245, 250, 255, 255));
    }
    // backdrop 0 is transparent: the selected body must become fully opaque.
    if surface {
        controls_skia::draw_selected_row_surface(
            &mut frame, scale, theme, 12.0, 12.0, 236.0, 40.0, 10.0,
        );
    } else {
        controls_skia::draw_selected_row_solid(&mut frame, scale, theme, 12.0, 12.0, 236.0, 40.0);
    }
    frame
}

fn variants() -> Vec<(String, Theme)> {
    let mut themes: Vec<_> = sankasi_ui::theme::tokens()["theme"]
        .as_object()
        .unwrap()
        .keys()
        .map(|name| (name.clone(), Theme::named(name)))
        .collect();
    for name in ["obsidian-black", "sankasi-silver"] {
        let mut low_accent = Theme::named(name);
        low_accent.set_accent(low_accent.panel);
        themes.push((format!("{name}-panel-accent"), low_accent));
    }
    themes
}

fn measure_marker(sample: impl Fn(f32, f32) -> [u8; 3], scale: f32) -> ([u8; 3], [u8; 3], f64) {
    let body = sample(210.0, 32.0);
    let marker = sample(17.5, 32.0);
    let ratio = contrast(marker, body);
    assert!(
        ratio >= 3.0,
        "actual marker {marker:?} / body {body:?}: {ratio:.6}:1 at {scale}x"
    );
    let start = (15.0 * scale).floor() as usize;
    let end = (24.0 * scale).ceil() as usize;
    let mut changed = 0;
    let mut readable_core = 0;
    for x in start..end {
        let pixel = sample((x as f32 + 0.5) / scale, 32.0);
        changed += usize::from(pixel != body);
        readable_core += usize::from(contrast(pixel, body) >= 3.0);
    }
    assert!(
        changed <= (3.0 * scale).ceil() as usize + 2,
        "selection uses a narrow 3px marker: {changed}"
    );
    assert!(
        readable_core >= ((3.0 * scale).floor() as usize).saturating_sub(1).max(1),
        "the narrow marker must have a visible 3:1 core, not just one accidental swatch"
    );
    (body, marker, ratio)
}

#[test]
fn bl1348_rendered_surfaces_are_opaque_and_markers_keep_three_to_one_in_both_backends() {
    let mut measurements = Vec::new();
    for (name, theme) in variants() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for surface in [false, true] {
                let a = native(&theme, scale, surface, 0);
                let b = native(&theme, scale, surface, 1);
                let glass = skia(&theme, scale, surface, 0);
                let opaque = skia(&theme, scale, surface, 1);
                let (body, marker, ratio) = measure_marker(|x, y| at(&a, x, y), scale);
                for x in [35.0, 90.0, 155.0, 210.0, 235.0] {
                    for y in [24.0, 32.0, 40.0] {
                        assert_eq!(at(&a, x, y), body);
                        assert_eq!(
                            at(&b, x, y),
                            body,
                            "{name}: opaque body cannot depend on wallpaper"
                        );
                    }
                }
                let read = |pm: &Pixmap, x: f32, y: f32| {
                    let p = pm
                        .pixel((x * scale).floor() as u32, (y * scale).floor() as u32)
                        .unwrap();
                    assert_eq!(
                        p.alpha(),
                        255,
                        "{name}: persistent body and marker protect text over glass"
                    );
                    [p.red(), p.green(), p.blue()]
                };
                let (skia_body, skia_marker, skia_ratio) =
                    measure_marker(|x, y| read(&glass, x, y), scale);
                assert_eq!(skia_body, body);
                assert_eq!(skia_marker, marker);
                assert_eq!(read(&opaque, 210.0, 32.0), body);
                let (other_body, other_marker, _) = measure_marker(|x, y| at(&b, x, y), scale);
                assert_eq!((other_body, other_marker), (body, marker));
                measurements.push(
                    serde_json::json!({"theme":name,"scale":scale,"surface":surface,
                    "body":body,"marker":marker,"cpu_contrast":ratio,"skia_contrast":skia_ratio}),
                );
            }
        }
    }
    let dir = std::env::temp_dir().join(format!("sankasi-bl1348-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("rendered-contrast.json"),
        serde_json::to_vec_pretty(&measurements).unwrap(),
    )
    .unwrap();
    eprintln!("BL1348 measured output: {}", dir.display());
}

#[test]
fn bl1348_actual_selection_glyphs_keep_normal_foreground_despite_stale_selected_ink() {
    let mut font = FontCache::new(13.0);
    for name in ["obsidian-black", "sankasi-silver"] {
        let mut theme = Theme::named(name);
        // Both alternatives are readable but a persistent selection must retain
        // the normal foreground instead of inheriting a coloured legacy label.
        let stale = if theme.dark {
            [110, 190, 220]
        } else {
            [30, 80, 115]
        };
        theme.x.insert("selected_fg".into(), stale);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for surface in [false, true] {
                let mut actual = native(&theme, scale, surface, 1);
                let body = at(&actual, 210.0, 32.0);
                let mut expected = Renderer::new_scaled_f(260, 64, scale);
                expected.clear(body);
                draw_text_baseline(
                    &mut actual,
                    &mut font,
                    36,
                    38,
                    "Selected navigation",
                    controls::selected_row_solid_fg(&theme),
                );
                draw_text_baseline(
                    &mut expected,
                    &mut font,
                    36,
                    38,
                    "Selected navigation",
                    theme.fg,
                );
                let width = actual.size_px().0 as usize;
                let mut ink_pixels = Vec::new();
                for y in (19.0 * scale).floor() as usize..(44.0 * scale).ceil() as usize {
                    let start = y * width + (35.0 * scale).floor() as usize;
                    let end = y * width + (190.0 * scale).ceil() as usize;
                    assert!(actual.pixels()[start..end] == expected.pixels()[start..end],
                        "{name}/{scale}: actual selected glyphs must match normal foreground at row {y}");
                    ink_pixels.extend(
                        actual.pixels()[start..end]
                            .iter()
                            .copied()
                            .map(u32_to_rgb)
                            .filter(|&p| p != body),
                    );
                }
                assert!(ink_pixels.len() > 30, "measure real font strokes");
                let ink = ink_pixels
                    .into_iter()
                    .max_by(|a, b| contrast(*a, body).total_cmp(&contrast(*b, body)))
                    .unwrap();
                assert!(
                    contrast(ink, body) >= 4.5,
                    "actual selected text stays readable"
                );
                if scale == 2.0 && surface {
                    let dir =
                        std::env::temp_dir().join(format!("sankasi-bl1348-{}", std::process::id()));
                    std::fs::create_dir_all(&dir).unwrap();
                    let (w, h) = actual.size_px();
                    let mut png = Pixmap::new(w, h).unwrap();
                    for (rgba, &pixel) in png.data_mut().chunks_exact_mut(4).zip(actual.pixels()) {
                        let [r, g, b] = u32_to_rgb(pixel);
                        rgba.copy_from_slice(&[r, g, b, 255]);
                    }
                    png.save_png(dir.join(format!("{name}-selection-2x.png")))
                        .unwrap();
                }
            }
        }
    }
}
