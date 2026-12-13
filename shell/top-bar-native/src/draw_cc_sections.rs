//! BL1291: shared quick-settings section painter, used by the live popup and pixel tests.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use crate::control_center as cc;

pub(super) fn draw_quick_sections(
    pm: &mut Pixmap,
    text: &mut crate::text::TextRenderer,
    theme: &sankasi_ui::theme::Theme,
    data: &cc::CcData,
    layout: &cc::CcLayout,
    selected: Option<usize>,
    scale: f32,
) {
    draw_quick_sections_animated(pm, text, theme, data, layout, selected, scale, None);
}

/// The value texts of the brightness and volume rows (slot 0 and 1) and the clock they change on, in ms.
pub(super) type ValueTexts<'a> = Option<(&'a mut [sankasi_motion::micro::AnimatedText; 2], f64)>;

/// `values`: when given, a changed value ("45%") cross-fades from the old one with a slight vertical shift (BL1753).
pub(super) fn draw_quick_sections_animated(
    pm: &mut Pixmap,
    text: &mut crate::text::TextRenderer,
    theme: &sankasi_ui::theme::Theme,
    data: &cc::CcData,
    layout: &cc::CcLayout,
    selected: Option<usize>,
    scale: f32,
    mut values: ValueTexts,
) {
    for (slot, (focus, group, label, icon, fraction, enabled)) in [
        (
            cc::FOCUS_BRIGHTNESS,
            layout.brightness,
            "Brightness",
            "sun",
            data.brightness.unwrap_or(0) as f32 / 100.0,
            data.brightness.is_some(),
        ),
        (
            cc::FOCUS_VOLUME,
            layout.volume,
            "Volume",
            "volume",
            if data.muted {
                0.0
            } else {
                data.volume as f32 / 100.0
            },
            // BL5120: the volume slider is disabled when there is no output device;
            // the row shows the unavailable state with a Sound settings link instead.
            data.has_output,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        draw_cc_slider_bg(
            pm,
            &group,
            fraction,
            enabled,
            selected == Some(focus),
            theme,
            scale,
        );
        // BL5069: the slider rows sit on the glass popover; the disabled label is the
        // glass-tuned muted ink so it stays AA in the light theme (raw mut_ reads pale-on-pale).
        let color = if enabled { theme.fg } else { glass_muted_ink(theme) };
        draw_text_centred_weight_tr(
            text,
            pm,
            group.x + 14.0,
            group.y + 6.0,
            group.w / 2.0,
            18.0,
            label,
            color,
            scale,
            cosmic_text::Weight::MEDIUM,
        );
        // BL5075: one audio state on every surface - without an output device the volume
        // row says the shared honest wording (sankasi_audio_state::NO_OUTPUT_DEVICE), the
        // same string the volume popover and Settings > Sound show, never a dead percentage.
        // BL5120: the disabled value text depends on which slider is disabled —
        // Brightness shows "No backlight", Volume shows the shared honest wording
        // with a Sound link. The old code leaked "No backlight" into the Volume row.
        let value = if !enabled && focus == cc::FOCUS_BRIGHTNESS {
            "No backlight".into()
        } else if !enabled && focus == cc::FOCUS_VOLUME {
            // BL5120: volume tile is unavailable when there is no output device;
            // the row shows the shared honest wording and a link to Sound settings.
            // BL5604 LATEST: lower sections must NOT repeat hardware-absence info.
            // The Output device card below already says "No output device"; the
            // volume row now shows only "—" (a quiet dash) so the two rows don't
            // echo each other. The slider is visually disabled (plain muted track).
            "—".to_string()
        } else if focus == cc::FOCUS_VOLUME && data.muted {
            "Muted".into()
        } else {
            format!("{}%", (fraction * 100.0).round() as u32)
        };
        // BL5069: the value text sits on the glass popover; the glass-tuned muted ink keeps it AA in the light theme.
        let value_ink = glass_muted_ink(theme);
        let width = text.measure_width(&value);
        let animated = values.as_mut().map(|(texts, now)| {
            texts[slot].set(&value, *now);
            let (f, old) = texts[slot].frame(*now, theme.reduce_motion);
            (f, old.to_string())
        });
        match animated {
            Some((f, old)) if !f.done => {
                let right = group.x + group.w - 14.0;
                draw_text_faded(text, pm, &old, right, group.y + 6.0, 18.0, value_ink, scale, f.old_alpha as f32, f.old_dy as f32);
                draw_text_faded(text, pm, &value, right, group.y + 6.0, 18.0, value_ink, scale, f.new_alpha as f32, f.new_dy as f32);
            }
            _ => draw_text_centred_tr(
                text,
                pm,
                group.x + group.w - 14.0 - width,
                group.y + 6.0,
                width + 2.0,
                18.0,
                &value,
                value_ink,
                scale,
            ),
        }
        glyphs::draw_glyph(
            pm,
            icon,
            group.x + 22.0,
            group.y + group.h - 18.0,
            color,
            1.0,
            scale,
        );
    }
    let hover = theme.token("hover").unwrap_or(theme.fg);
    for (group, label, value, focused, selector) in [
        (
            layout.output,
            "Output device",
            data.output_name.clone(),
            selected == Some(cc::FOCUS_OUTPUT),
            true,
        ),
        (
            layout.battery,
            "Battery",
            data.battery_status(),
            false,
            false,
        ),
    ] {
        if focused {
            draw_cc_focus_outline(pm, &group, cc::RADIUS, theme.fg, 0.95, scale);
        }
        // BL5604 LATEST loop #6: output/battery cards use a quiet glass fill
        // without the directional rim arc that creates "short unexplained
        // strokes" above these cards. The plain fill + subtle rim is enough
        // to distinguish them from the popover background.
        let _ = hover;
        card_glass_fill(pm, group.x, group.y, group.w, group.h, cc::RADIUS, theme.dark, scale);
        ring_rounded_rect(pm, group.x, group.y, group.w, group.h, cc::RADIUS, 1.0, theme.fg, 0.10, scale);
        draw_text_centred_weight_tr(
            text,
            pm,
            group.x + 14.0,
            group.y + 6.0,
            group.w - 28.0,
            18.0,
            label,
            theme.fg,
            scale,
            cosmic_text::Weight::MEDIUM,
        );
        // BL5069: this value text also sits on the glass popover; the glass-tuned muted ink keeps it AA in the light theme.
        let value = fit_to_width_tr(text, &value, group.w - if selector { 52.0 } else { 28.0 });
        draw_text_centred_tr(
            text,
            pm,
            group.x + 14.0,
            group.y + 28.0,
            group.w - 28.0,
            18.0,
            &value,
            glass_muted_ink(theme),
            scale,
        );
        if selector {
            glyphs::draw_glyph(
                pm,
                "chevron-right",
                group.x + group.w - 18.0,
                group.y + group.h / 2.0,
                theme.mut_,
                1.0,
                scale,
            );
        }
    }
}

/// `s` right-aligned at `right`, drawn at `alpha` and `dy` pixels down: the text goes on a scratch pixmap and is composited.
fn draw_text_faded(text: &mut crate::text::TextRenderer, pm: &mut Pixmap, s: &str, right: f32, y: f32, h: f32, color: Rgb, scale: f32, alpha: f32, dy: f32) {
    use tiny_skia::{PixmapPaint, Transform};
    if s.is_empty() || alpha <= 0.0 {
        return;
    }
    let w = text.measure_width(s);
    let pad = 6.0;
    let (pw, ph) = (((w + 2.0) * scale).ceil() as u32 + 2, ((h + 2.0 * pad) * scale).ceil() as u32);
    let Some(mut scratch) = Pixmap::new(pw, ph) else { return };
    draw_text_centred_tr(text, &mut scratch, 0.0, pad + dy, w + 2.0, h, s, color, scale);
    let paint = PixmapPaint { opacity: alpha.clamp(0.0, 1.0), ..Default::default() };
    pm.draw_pixmap(((right - w) * scale).round() as i32, ((y - pad) * scale).round() as i32, scratch.as_ref(), &paint, Transform::identity(), None);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bl1291_live_section_painter_draws_labels_pills_and_battery_in_both_themes() {
        for theme in [
            sankasi_ui::theme::Theme::dark(),
            sankasi_ui::theme::Theme::light(),
        ] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let layout = cc::layout(false);
                let mut pm = Pixmap::new(
                    (cc::WIDTH * scale).ceil() as u32,
                    (layout.height * scale).ceil() as u32,
                )
                .unwrap();
                let mut text = crate::text::TextRenderer::new(13.0);
                let data = cc::CcData {
                    brightness: Some(65),
                    volume: 50,
                    has_output: true,
                    battery: Some(73),
                    charging: true,
                    output_name: "Built-in speakers".into(),
                    ..Default::default()
                };
                draw_quick_sections(
                    &mut pm,
                    &mut text,
                    &theme,
                    &data,
                    &layout,
                    Some(cc::FOCUS_OUTPUT),
                    scale,
                );
                for (name, group) in [
                    ("Volume", layout.volume),
                    ("Brightness", layout.brightness),
                    ("Battery", layout.battery),
                    ("Output device", layout.output),
                ] {
                    let mut ink = 0;
                    for y in ((group.y + 6.0) * scale).ceil() as u32
                        ..((group.y + 24.0) * scale).floor() as u32
                    {
                        for x in ((group.x + 14.0) * scale).ceil() as u32
                            ..((group.x + 130.0) * scale).floor() as u32
                        {
                            let pixel = pm.pixel(x, y).unwrap().demultiply();
                            if [pixel.red(), pixel.green(), pixel.blue()] == theme.fg {
                                ink += 1;
                            }
                        }
                    }
                    assert!(
                        ink > 3,
                        "{name} must have real foreground label ink at scale {scale}"
                    );
                }
                // Both sliders use the real shared pill painter, with accent fill and a white thumb.
                for (group, fraction) in [(layout.volume, 0.5), (layout.brightness, 0.65)] {
                    let (x, w, y) = cc::slider_track(&group);
                    let at = |x: f32, y: f32| {
                        pm.pixel((x * scale).round() as u32, (y * scale).round() as u32)
                            .unwrap()
                            .demultiply()
                    };
                    let fill = at(x + w * 0.2, y);
                    // BL5038: the Control Centre slider fill is the thick white glass fill, not the accent.
                    assert_eq!([fill.red(), fill.green(), fill.blue()], [255; 3]);
                    let thumb = at(x + w * fraction, y);
                    assert_eq!([thumb.red(), thumb.green(), thumb.blue()], [255; 3]);
                    assert!(group.y + group.h + cc::GAP <= layout.height);
                }
                if let Ok(dir) = std::env::var("BL1291_EVIDENCE") {
                    std::fs::create_dir_all(&dir).unwrap();
                    pm.save_png(format!(
                        "{dir}/quick-sections-{}-{scale}.png",
                        if theme.dark { "dark" } else { "light" }
                    ))
                    .unwrap();
                }
            }
        }
    }

    #[test]
    fn bl1435_popover_renders_three_labelled_sections_with_pill_sliders_and_output_selector() {
        let theme = sankasi_ui::theme::Theme::dark();
        let layout = cc::layout(false);
        let scale = 1.0f32;
        let mut pm = Pixmap::new(
            (cc::WIDTH * scale).ceil() as u32,
            (layout.height * scale).ceil() as u32,
        )
        .unwrap();
        let mut text = crate::text::TextRenderer::new(13.0);
        let data = cc::CcData {
            brightness: Some(40),
            volume: 70,
            has_output: true,
            battery: Some(55),
            output_name: "Built-in speakers".into(),
            ..Default::default()
        };
        draw_quick_sections(&mut pm, &mut text, &theme, &data, &layout, None, scale);
        let ink = |x0: f32, y0: f32, x1: f32, y1: f32| {
            let mut n = 0;
            for y in y0.ceil() as u32..y1.floor() as u32 {
                for x in x0.ceil() as u32..x1.floor() as u32 {
                    let p = pm.pixel(x, y).unwrap().demultiply();
                    if [p.red(), p.green(), p.blue()] == theme.fg {
                        n += 1;
                    }
                }
            }
            n
        };
        // Three labelled sections (plus the output selector), top-to-bottom, each separate.
        let sections = [
            ("Brightness", layout.brightness),
            ("Volume", layout.volume),
            ("Battery", layout.battery),
        ];
        for (name, g) in sections {
            assert!(
                ink(g.x + 14.0, g.y + 6.0, g.x + 130.0, g.y + 24.0) > 3,
                "{name} section has no label ink"
            );
        }
        for pair in [layout.brightness, layout.volume, layout.output, layout.battery].windows(2) {
            assert!(pair[0].y + pair[0].h + cc::GAP <= pair[1].y, "sections overlap");
        }
        // Only Volume and Brightness are sliders: pill track + thick white glass fill (BL5038) + white thumb.
        for (g, fraction) in [(layout.volume, 0.7f32), (layout.brightness, 0.4f32)] {
            let (x, w, y) = cc::slider_track(&g);
            assert!(w > 40.0, "slider track must have real width");
            let at = |x: f32, y: f32| pm.pixel(x.round() as u32, y.round() as u32).unwrap().demultiply();
            let fill = at(x + w * 0.1, y);
            assert_eq!([fill.red(), fill.green(), fill.blue()], [255; 3]);
            let thumb = at(x + w * fraction, y);
            assert_eq!([thumb.red(), thumb.green(), thumb.blue()], [255; 3]);
        }
        // Output device selector is its own labelled row.
        let o = layout.output;
        assert!(ink(o.x + 14.0, o.y + 6.0, o.x + 130.0, o.y + 24.0) > 3, "Output device label");
        // Gaps between sections carry no label ink.
        let gap = layout.volume.y + layout.volume.h;
        assert_eq!(ink(layout.volume.x + 14.0, gap, layout.volume.x + 130.0, gap + cc::GAP - 1.0), 0);
    }

    /// BL1753: the volume percent in the Control Center cross-fades from the old value to the new one.
    #[test]
    fn bl1753_volume_percent_cross_fades_with_both_texts_present_and_a_small_shift() {
        use sankasi_motion::micro::AnimatedText;
        for scale in [1.0f32, 2.0] {
            let layout = cc::layout(false);
            // BL5120: has_output must be true so the volume row shows the percent value, not "No output device".
            let data = |v: u8| cc::CcData { brightness: Some(50), volume: v, has_output: true, output_name: "Built-in speakers".into(), ..Default::default() };
            let render = |theme: &sankasi_ui::theme::Theme, v: u8, texts: Option<(&mut [AnimatedText; 2], f64)>| {
                let mut pm = Pixmap::new((cc::WIDTH * scale).ceil() as u32, (layout.height * scale).ceil() as u32).unwrap();
                let mut text = crate::text::TextRenderer::new(13.0);
                draw_quick_sections_animated(&mut pm, &mut text, theme, &data(v), &layout, None, scale, texts);
                pm
            };
            let theme = sankasi_ui::theme::Theme::dark();
            let g = layout.volume;
            // the value text box: right edge of the volume row, top 6..24
            let rect = (((g.x + g.w - 64.0) * scale) as u32, ((g.y) * scale) as u32, ((g.x + g.w) * scale) as u32, ((g.y + 30.0) * scale) as u32);
            let px = |pm: &Pixmap, x: u32, y: u32| {
                let p = pm.pixel(x, y).unwrap().demultiply();
                [p.red() as i32, p.green() as i32, p.blue() as i32]
            };
            let bg = px(&render(&theme, 40, None), rect.0, rect.1);
            let ink_of = |pm: &Pixmap, x: u32, y: u32| {
                let a = px(pm, x, y);
                (0..3).map(|c| (a[c] - bg[c]).abs()).sum::<i32>()
            };
            let (r_old, r_new) = (render(&theme, 40, None), render(&theme, 45, None));
            let coords: Vec<(u32, u32)> = (rect.1..rect.3).flat_map(|y| (rect.0..rect.2).map(move |x| (x, y))).collect();
            let old_only: Vec<_> = coords.iter().copied().filter(|&(x, y)| ink_of(&r_old, x, y) > 150 && ink_of(&r_new, x, y) < 20).collect();
            let new_only: Vec<_> = coords.iter().copied().filter(|&(x, y)| ink_of(&r_new, x, y) > 150 && ink_of(&r_old, x, y) < 20).collect();
            assert!(old_only.len() > 5 && new_only.len() > 5, "the two values differ in some pixels ({} / {})", old_only.len(), new_only.len());

            let mut texts: [AnimatedText; 2] = Default::default();
            render(&theme, 40, Some((&mut texts, 0.0)));
            let frame = |texts: &mut [AnimatedText; 2], v: u8, t: f64, th: &sankasi_ui::theme::Theme| render(th, v, Some((texts, t)));

            // first frame of the change: the new value is already readable
            let f0 = frame(&mut texts, 45, 1000.0, &theme);
            // the mean ink of a text over its pixels, sampled where the text sits `dy` px (at this scale) off its resting place
            let mean = |pm: &Pixmap, set: &[(u32, u32)], dy: f64| {
                let sh = (dy * scale as f64).round() as i32;
                set.iter().map(|&(x, y)| ink_of(pm, x, (y as i32 + sh).clamp(0, pm.height() as i32 - 1) as u32) as f64).sum::<f64>() / set.len() as f64
            };
            let at = |t: f64| sankasi_motion::micro::text_transition(t, false);
            assert!(mean(&f0, &new_only, at(0.0).new_dy) >= 0.3 * mean(&r_new, &new_only, 0.0), "{scale}x new text readable at the first frame");
            // mid transition: both the old text and the new text are on screen
            let mid = frame(&mut texts, 45, 1060.0, &theme);
            assert!(mean(&mid, &old_only, at(60.0).old_dy) >= 0.1 * mean(&r_old, &old_only, 0.0), "{scale}x the old text is still there mid-transition");
            assert!(mean(&mid, &new_only, at(60.0).new_dy) >= 0.3 * mean(&r_new, &new_only, 0.0), "{scale}x and so is the new text");
            // the vertical offset stays within 4 px of where the text finally sits
            let rows = |pm: &Pixmap| {
                let ys: Vec<u32> = coords.iter().filter(|&&(x, y)| ink_of(pm, x, y) > 60).map(|&(_, y)| y).collect();
                (*ys.iter().min().unwrap() as f32, *ys.iter().max().unwrap() as f32)
            };
            let (fin_lo, fin_hi) = rows(&r_new);
            for pm in [&f0, &mid] {
                let (lo, hi) = rows(pm);
                assert!(fin_lo - lo <= 4.0 * scale + 2.0 && hi - fin_hi <= 4.0 * scale + 2.0, "{scale}x shift within 4 px: {lo}..{hi} vs {fin_lo}..{fin_hi}");
            }
            // final frame: only the new text, identical to the static render
            let end = frame(&mut texts, 45, 1121.0, &theme);
            assert_eq!(end.data(), r_new.data(), "{scale}x the last frame is only the new text");
            // reduced motion: the swap is instant
            let mut reduced = sankasi_ui::theme::Theme::dark();
            reduced.reduce_motion = true;
            let mut t2: [AnimatedText; 2] = Default::default();
            render(&reduced, 40, Some((&mut t2, 0.0)));
            let swap = frame(&mut t2, 45, 2000.0, &reduced);
            assert_eq!(swap.data(), render(&reduced, 45, None).data(), "{scale}x reduced motion swaps at once");
        }
    }
}
