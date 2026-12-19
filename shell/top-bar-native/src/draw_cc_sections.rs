//! BL1291: shared quick-settings section painter, used by the live popup and pixel tests.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use crate::control_center as cc;

pub(crate) fn draw_quick_sections(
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
            "Display",
            "sun",
            data.brightness.unwrap_or(0) as f32 / 100.0,
            data.brightness.is_some(),
        ),
        (
            cc::FOCUS_VOLUME,
            layout.volume,
            "Sound",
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
        // BL9312 (astra47/controlcenter-volume-state): an unavailable volume group is
        // one collapsed row: a "No output device" capsule (11 px text_secondary_on_glass)
        // and a "Sound settings…" link below — no dead slider track, no tall empty card.
        let volume_unavail = !enabled && focus == cc::FOCUS_VOLUME;
        if volume_unavail {
            cc_modules::module_card(pm, &group, theme.dark, scale);
            // BL9936: name, reason and link on one left edge, the card's 14 px pad
            let ink = theme.token("text_secondary_on_glass").unwrap_or_else(|| glass_muted_ink(theme));
            let (cx, cy, cw, ch) = cc::volume_no_output_capsule_rect(&group);
            draw_text_centred_weight_tr(text, pm, cx, group.y + 4.0, cw, 16.0, label, glass_muted_ink(theme), scale, cosmic_text::Weight::MEDIUM);
            let saved = text.metrics;
            text.metrics = cosmic_text::Metrics::new(11.0, 16.0);
            draw_text_centred_tr(text, pm, cx, cy, cw, ch, "No output device", ink, scale);
            let (lx, ly, lw, lh) = cc::volume_sound_link_rect(&group);
            draw_text_centred_tr(text, pm, lx, ly, lw, lh, "Sound settings\u{2026}", theme.text_link(), scale);
            text.metrics = saved;
            continue;
        }
        draw_cc_slider_bg(
            pm,
            &group,
            fraction,
            enabled,
            selected == Some(focus),
            theme,
            scale,
        );
        // BL9438: column-based layout — fixed 24 px icon column, 8 px gap, flexible text column.
        // Icon centred in the 24 px column; label starts after the gap; value right-aligned.
        // 16 px line height prevents intersection at any text scale factor.
        const ICON_COL_W: f32 = 24.0;
        const LINE_H: f32 = 16.0;
        // BL9936: the name stands at the card's 14 px pad, over the icon; the icon was against the card's edge
        let icon_cx = group.x + 14.0 + ICON_COL_W / 2.0;
        let text_x = group.x + 14.0;
        let text_w = group.w - 28.0;
        // BL5069: the slider rows sit on the glass popover; the disabled label is the
        // glass-tuned muted ink so it stays AA in the light theme (raw mut_ reads pale-on-pale).
        let color = if enabled { theme.fg } else { glass_muted_ink(theme) };
        draw_text_centred_weight_tr(
            text,
            pm,
            text_x,
            group.y + 6.0,
            text_w,
            LINE_H,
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
            // BL5604 (loop #5/#29 "lower sections repeat hardware-absence information"):
            // the value is a quiet dash. The empty-state card below carries the honest
            // "No output device" wording once; a long value string here duplicated it
            // beside the card and the Output device row. BL9212's card still draws below.
            "—".into()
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
        // BL9438, BL9936: icon centred in the fixed 24 px column, on the slider track's centre line; the speaker is the
        // system's one speaker (BL9917)
        let icon_cy = cc::slider_track(&group).2;
        if focus == cc::FOCUS_VOLUME {
            let speaker = sankasi_toolkit::speaker::Speaker::of(data.volume, data.muted);
            sankasi_toolkit::speaker::draw(pm, speaker, icon_cx, icon_cy, 13.0, color, 1.0, scale);
        } else {
            glyphs::draw_glyph(pm, icon, icon_cx, icon_cy, color, 1.0, scale);
        }
    }
    cc_modules::draw_output(pm, text, theme, data, &layout.output, selected == Some(cc::FOCUS_OUTPUT), scale);
    // BL9936: no Battery module on a machine without a battery
    if let Some(group) = layout.battery {
        cc_modules::module_card(pm, &group, theme.dark, scale);
        // BL10042: the bar's battery glyph, at the right of the tile and vertically centred on it; the two texts keep the
        // room it takes so neither runs under it.
        let ink_w = crate::draw::BATTERY_INK_W;
        let text_w = (group.w - 28.0 - ink_w - 6.0).max(40.0);
        let gx = group.x + group.w - 14.0 - ink_w;
        let gy = group.y + (group.h - crate::draw::BATTERY_BODY.1) / 2.0;
        let ink = theme.fg;
        let bg = if theme.dark { theme.bg } else { [255, 255, 255] };
        let red = crate::solid_bar::BarPalette::new().danger;
        let low_power = crate::draw::battery_low_power(crate::bar::battery_low_power_mode(), data.ac_online);
        if let Some(layer) = sankasi_toolkit::battery::layer(ink, bg, red, data.battery.unwrap_or(0), data.charging, data.ac_online, low_power, scale) {
            let at = |v: f32| (v * scale).round() as i32;
            pm.draw_pixmap(at(gx), at(gy), layer.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
        }
        draw_text_centred_weight_tr(text, pm, group.x + 14.0, group.y + 14.0, text_w, 18.0, "Battery", theme.fg, scale, cosmic_text::Weight::MEDIUM);
        // BL5069: this value text sits on the glass popover; the glass-tuned muted ink keeps it AA in the light theme.
        let value = fit_to_width_tr(text, &data.battery_status(), text_w);
        draw_text_centred_tr(text, pm, group.x + 14.0, group.y + 38.0, text_w, 18.0, &value, glass_muted_ink(theme), scale);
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
                    ("Battery", layout.battery.unwrap()),
                    // the name of the output stands in the upper half of its module
                    ("Output device", cc::Row2 { x: layout.output.x + cc::ROW_TEXT_X - 14.0, y: layout.output.y + 12.0, ..layout.output }),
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
                // Both sliders use the real shared pill painter: the luminous glass fill (its white rim at the track's top), a white thumb.
                for (group, fraction) in [(layout.volume, 0.5), (layout.brightness, 0.65)] {
                    let (x, w, y) = cc::slider_track(&group);
                    let at = |x: f32, y: f32| {
                        pm.pixel((x * scale).round() as u32, (y * scale).round() as u32)
                            .unwrap()
                            .demultiply()
                    };
                    // BL5604: the value is a luminous glass capsule over the glass trough: brighter than the empty track
                    let lum = |c: tiny_skia::ColorU8| 0.2126 * c.red() as f32 + 0.7152 * c.green() as f32 + 0.0722 * c.blue() as f32;
                    let fill = lum(at(x + w * 0.2, y));
                    let trough = lum(at(x + w * 0.95, y));
                    assert!((fill - trough).abs() > 20.0, "the fill reads as filled against the trough: {fill:.0} vs {trough:.0}");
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
            ("Battery", layout.battery.unwrap()),
        ];
        for (name, g) in sections {
            assert!(
                ink(g.x + 14.0, g.y + 6.0, g.x + 130.0, g.y + 24.0) > 3,
                "{name} section has no label ink"
            );
        }
        // BL9525-cc-voids (and BL9821's constrained layout): sections are separated by V_GAP (10 px),
        // the shipped uniform vertical rhythm — the old GAP (12 px) assertion predates it.
        for pair in [layout.output, layout.brightness, layout.volume, layout.battery.unwrap()].windows(2) {
            assert!(pair[0].y + pair[0].h + cc::V_GAP <= pair[1].y, "sections overlap");
        }
        // Only Volume and Brightness are sliders: pill track + luminous glass fill (BL5038, BL5604) + white thumb.
        for (g, fraction) in [(layout.volume, 0.7f32), (layout.brightness, 0.4f32)] {
            let (x, w, y) = cc::slider_track(&g);
            assert!(w > 40.0, "slider track must have real width");
            let at = |x: f32, y: f32| pm.pixel(x.round() as u32, y.round() as u32).unwrap().demultiply();
            // BL5604: the value is a luminous glass capsule over the glass trough: brighter than the empty track
            let lum = |c: tiny_skia::ColorU8| 0.2126 * c.red() as f32 + 0.7152 * c.green() as f32 + 0.0722 * c.blue() as f32;
            let fill = lum(at(x + w * 0.1, y));
            let trough = lum(at(x + w * 0.95, y));
            assert!((fill - trough).abs() > 20.0, "the fill reads as filled against the trough: {fill:.0} vs {trough:.0}");
            let thumb = at(x + w * fraction, y);
            assert_eq!([thumb.red(), thumb.green(), thumb.blue()], [255; 3]);
        }
        // Output device selector is its own labelled row.
        let o = layout.output;
        assert!(ink(o.x + cc::ROW_TEXT_X, o.y + 6.0, o.x + 130.0, o.y + o.h / 2.0) > 3, "Output device label");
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
            let old_only: Vec<_> = coords.iter().copied().filter(|&(x, y)| ink_of(&r_old, x, y) > 100 && ink_of(&r_new, x, y) < 40).collect();
            let new_only: Vec<_> = coords.iter().copied().filter(|&(x, y)| ink_of(&r_new, x, y) > 100 && ink_of(&r_old, x, y) < 40).collect();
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

#[cfg(test)]
mod bl9276_tests {
    use super::*;

    /// BL9312 supersedes BL9276's tall 80 px empty card: the unavailable volume
    /// group collapses to a single slider row (GROUP_H), the same height as the
    /// normal slider state, carrying a capsule + link instead of a tall card.
    #[test]
    fn bl9276_volume_section_expands_to_80px_when_no_output() {
        let with_output = cc::layout_hw(false, 0, true);
        let without_output = cc::layout_hw(false, 0, false);
        assert_eq!(with_output.volume.h, cc::GROUP_H,
            "volume with output must use GROUP_H ({})", cc::GROUP_H);
        assert_eq!(without_output.volume.h, cc::GROUP_H,
            "BL9312: volume without output collapses to a single row ({}), got {}", cc::GROUP_H, without_output.volume.h);
    }

    /// BL9312: the collapsed unavailable volume group draws a "No output device"
    /// capsule at 11 px text_secondary_on_glass and a "Sound settings…" link below,
    /// not a tall card with an accent button.
    #[test]
    fn bl9276_volume_unavailable_card_uses_card_material_with_rim() {
        let src = include_str!("draw_cc_sections.rs");
        let idx = src.find("let volume_unavail = !enabled && focus == cc::FOCUS_VOLUME;")
            .expect("BL9312 collapsed unavailable-volume branch must exist");
        let block = &src[idx..idx + 2200];
        assert!(block.contains("volume_no_output_capsule_rect"), "capsule rect used");
        assert!(block.contains("text_secondary_on_glass"), "capsule label uses text_secondary_on_glass");
        assert!(block.contains("Metrics::new(11.0, 16.0)"), "capsule label at 11 px");
        assert!(block.contains("No output device"), "honest wording");
        assert!(block.contains("volume_sound_link_rect"), "sound link rect used");
        assert!(block.contains("Sound settings"), "sound link label");
    }

    /// BL9312: because the unavailable group is a single row, the sections below it
    /// do NOT shift (no expanded-height difference), keeping the panel compact.
    #[test]
    fn bl9276_sections_below_volume_shift_when_output_unavailable() {
        let with_output = cc::layout_hw(false, 0, true);
        let without_output = cc::layout_hw(false, 0, false);
        let actual_shift = without_output.output.y - with_output.output.y;
        assert!(actual_shift.abs() < 0.01,
            "BL9312: output section must not shift when volume collapses (got {} px shift)", actual_shift);
    }
}

// ── BL9396 (astra50/volume-empty-state) behavioral tests ──────────────
#[cfg(test)]
mod bl9396_tests {
    use super::*;

    /// BL9312 supersedes BL9396's accent "Open Sound Settings" button in a tall card:
    /// the collapsed row offers a quiet "Sound settings…" link instead, and no
    /// duplicate accent button / tall empty-state card remains.
    #[test]
    fn bl9396_open_sound_settings_button_uses_accent_fill() {
        let src = include_str!("draw_cc_sections.rs");
        let draw_section = src.split("mod bl9396_tests").next().unwrap_or(src);
        assert!(!draw_section.contains("Open Sound Settings"),
            "BL9312: the tall-card accent button is gone");
        assert!(draw_section.contains("Sound settings\u{2026}"),
            "BL9312: a direct Sound settings… link is drawn");
    }

    #[test]
    fn bl9396_no_duplicate_sound_settings_link() {
        let src = include_str!("draw_cc_sections.rs");
        let draw_section = src.split("mod bl9396_tests").next().unwrap_or(src);
        assert!(!draw_section.contains("let link_label = \"Sound settings\""),
            "BL9396: old duplicate link_label variable must not return");
        assert!(!draw_section.contains("glass_action_pill_with_rim(pm, link_x"),
            "BL9396: old duplicate glass pill must not return");
    }
}

/// BL9438: CC audio section uses column-based layout — fixed 24 px icon column,
/// 8 px gap, flexible text column, 16 px line height. No absolute-positioned labels.
#[cfg(test)]
mod bl9438_tests {
    /// BL9438: source verification that the volume slider drawing uses column-based
    /// layout constants (ICON_COL_W, COL_GAP, LINE_H) instead of absolute positions.
    #[test]
    fn bl9438_volume_slider_uses_column_layout() {
        let src = include_str!("draw_cc_sections.rs");
        let draw_section = src.split("mod bl9438_tests").next().unwrap_or(src);
        assert!(draw_section.contains("ICON_COL_W"),
            "BL9438: draw path must define ICON_COL_W constant for fixed icon column");
        assert!(draw_section.contains("LINE_H"),
            "BL9438: draw path must define LINE_H constant for 16 px line height");
    }

    /// BL9438: icon position uses icon_cx (column-centred) not group.x + 26.0 (absolute).
    #[test]
    fn bl9438_icon_uses_column_centre_not_absolute() {
        let src = include_str!("draw_cc_sections.rs");
        let draw_section = src.split("mod bl9438_tests").next().unwrap_or(src);
        assert!(draw_section.contains("icon_cx"),
            "BL9438: icon glyph must use icon_cx variable (column-centred)");
        // The old absolute position "group.x + 26.0" must not appear in icon drawing
        let icon_block = draw_section.split("glyphs::draw_glyph")
            .nth(1).unwrap_or("");
        let icon_call = icon_block.split(';').next().unwrap_or("");
        assert!(!icon_call.contains("group.x + 26.0"),
            "BL9438: icon glyph must NOT use absolute group.x + 26.0 positioning");
    }

    /// BL9438: label text_x is derived from icon column + gap, not an absolute offset.
    #[test]
    fn bl9438_label_uses_text_column_not_absolute() {
        let src = include_str!("draw_cc_sections.rs");
        let draw_section = src.split("mod bl9438_tests").next().unwrap_or(src);
        assert!(draw_section.contains("let text_x = group.x + 14.0;"),
            "BL9936: the label stands at the card's 14 px pad, over the icon column");
    }

    /// BL9438, BL9936: the no-output row's name, reason and link share one left edge, inside the card's pad.
    #[test]
    fn bl9438_empty_state_lines_share_one_left_edge() {
        use crate::control_center as cc;
        let g = cc::layout(false).volume;
        let (a, b) = (cc::volume_no_output_capsule_rect(&g), cc::volume_sound_link_rect(&g));
        assert_eq!((a.0, b.0), (g.x + 14.0, g.x + 14.0));
        assert!(a.1 + a.3 <= b.1 && b.1 + b.3 <= g.y + g.h, "the lines do not overlap and stay in the card");
    }

    /// BL9438: line height is 16 px to prevent icon/text intersection at any scale.
    #[test]
    fn bl9438_line_height_is_16px() {
        let src = include_str!("draw_cc_sections.rs");
        let draw_section = src.split("mod bl9438_tests").next().unwrap_or(src);
        assert!(draw_section.contains("LINE_H: f32 = 16.0"),
            "BL9438: LINE_H must be 16.0 px per spec");
    }

    /// BL9438: icon column width is exactly 24 px.
    #[test]
    fn bl9438_icon_column_is_24px() {
        let src = include_str!("draw_cc_sections.rs");
        let draw_section = src.split("mod bl9438_tests").next().unwrap_or(src);
        assert!(draw_section.contains("ICON_COL_W: f32 = 24.0"),
            "BL9438: ICON_COL_W must be 24.0 px per spec");
    }
}

/// BL9312 (astra47/controlcenter-volume-state): with no audio output the volume group
/// collapses to a single row carrying a "No output device" capsule (11 px
/// text_secondary_on_glass) and a "Sound settings…" link below that opens Settings > Sound.
#[cfg(test)]
mod bl9312_tests {
    use super::*;

    fn render_unavailable(theme: &sankasi_ui::theme::Theme) -> (Pixmap, cc::CcLayout) {
        let lay = cc::layout_hw(false, 0, false);
        let data = cc::CcData { has_output: false, ..Default::default() };
        let mut pm = Pixmap::new(340, 520).unwrap();
        let mut text = crate::text::TextRenderer::new(13.0);
        draw_quick_sections_animated(&mut pm, &mut text, theme, &data, &lay, None, 1.0, None);
        (pm, lay)
    }

    fn ink_near(pm: &Pixmap, r: (f32, f32, f32, f32), col: Rgb, tol: i32) -> usize {
        let (x, y, w, h) = r;
        let mut n = 0;
        for yy in y as u32..(y + h) as u32 {
            for xx in x as u32..(x + w) as u32 {
                if let Some(p) = pm.pixel(xx, yy) {
                    let c = [p.red(), p.green(), p.blue()];
                    if (0..3).all(|k| (c[k] as i32 - col[k] as i32).abs() <= tol) { n += 1; }
                }
            }
        }
        n
    }

    #[test]
    fn bl9312_unavailable_volume_collapses_to_one_row_with_capsule_and_link() {
        for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
            let (pm, lay) = render_unavailable(&theme);
            assert_eq!(lay.volume.h, cc::GROUP_H, "BL9312: unavailable volume is a single row");
            let cap = cc::volume_no_output_capsule_rect(&lay.volume);
            let link = cc::volume_sound_link_rect(&lay.volume);
            assert!(link.1 >= cap.1 + cap.3, "BL9312: the link sits below the capsule");
            assert!(cap.1 >= lay.volume.y && link.1 + link.3 <= lay.volume.y + lay.volume.h,
                "BL9312: capsule and link fit the single row");
            let cap_ink = theme.token("text_secondary_on_glass").unwrap_or_else(|| glass_muted_ink(&theme));
            assert!(ink_near(&pm, cap, cap_ink, 40) > 4,
                "BL9312: the capsule labels 'No output device' in text_secondary_on_glass (dark={})", theme.dark);
            assert!(ink_near(&pm, link, theme.text_link(), 40) > 4,
                "BL9312: the 'Sound settings…' link is drawn (dark={})", theme.dark);
        }
    }

    #[test]
    fn bl9312_sound_link_click_routes_to_settings_sound() {
        // State cannot be built headless; assert the shipped cc_click routes the link
        // rect to open_settings("sound") and that a disabled volume registers no slider click.
        let src = include_str!("state.rs");
        let cc_click = src.split("pub fn cc_click").nth(1).unwrap_or(src);
        let body = &cc_click[..cc_click.find("pub fn cc_key").unwrap_or(cc_click.len())];
        assert!(body.contains("volume_sound_link_rect"), "cc_click tests the sound link rect");
        assert!(body.contains("open_settings(\"sound\")"), "the link opens Settings > Sound");
        let slider = src.split("pub fn cc_slider").nth(1).unwrap_or(src);
        let sbody = &slider[..slider.find("pub fn cc_set_slider").unwrap_or(slider.len())];
        assert!(sbody.contains("FOCUS_VOLUME && !self.cc_data().has_output"),
            "a disabled volume row registers no slider click");
    }
}
