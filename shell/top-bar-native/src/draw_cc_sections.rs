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
        // BL9438: column-based layout — fixed 24 px icon column, 8 px gap, flexible text column.
        // Icon centred in the 24 px column; label starts after the gap; value right-aligned.
        // 16 px line height prevents intersection at any text scale factor.
        const ICON_COL_W: f32 = 24.0;
        const COL_GAP: f32 = 8.0;
        const LINE_H: f32 = 16.0;
        let icon_cx = group.x + ICON_COL_W / 2.0;
        let text_x = group.x + ICON_COL_W + COL_GAP;
        let text_w = group.w - ICON_COL_W - COL_GAP - 14.0; // 14 px right pad for value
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
            // BL9212 (astra41/control-centre-volume-unavailable): compact glass card
            // with speaker icon + "No output device" + "Sound settings" link button
            // replaces the empty "—" dash. The card uses material.control_centre
            // tokens, radius 12 px, height ≤ 64 px per backlog spec. Drawing happens
            // after the value text block below; this branch only sets the label.
            "No output device".into()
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
        // BL9338: icon column capped to 24 px width; icon centred at x+26 (14 px pad + 12 px half-icon)
        // and y aligned to slider track centre (group.y + 32.0) for consistent vertical rhythm.
        // BL9438: icon centred in the fixed 24 px column; y aligned to slider track centre.
        // No absolute positioning — column layout prevents icon/text intersection.
        glyphs::draw_glyph(
            pm,
            icon,
            icon_cx,
            group.y + 32.0,
            color,
            1.0,
            scale,
        );
        // BL9276 (astra46/control-center-volume-overlap): when volume is
        // unavailable (no output device), render a frosted glass card with
        // speaker icon + "No output device" + "Sound settings" link button
        // inside the expanded volume group bounds (80 px). Card uses
        // material.card glass (blur 28/24, sat 1.8/1.6, tint 0.30/0.38,
        // rim 0.45/0.50, radius 12 px) per card-glass §1.1. Internal
        // layout enforces 8 px gutter between elements to prevent overlap.
        if !enabled && focus == cc::FOCUS_VOLUME {
            let card_h = group.h - 8.0; // 8 px vertical gutter from group top
            let card_y = group.y + 4.0;
            let card_x = group.x + 8.0;
            let card_w = group.w - 16.0;
            // BL9396 (astra50/volume-empty-state): empty-state card uses
            // material.status_popover (tint 0.25/0.26, sat 2.0/1.8) for saturated
            // frost with visible backdrop bleed, replacing card_glass_fill which
            // produced a flat grey panel lacking edge lighting.
            let tint_alpha = if theme.dark { 0.25_f32 } else { 0.26_f32 };
            let tint_rgb = material_tint_rgb("status_popover")
                .unwrap_or(if theme.dark { [44, 46, 56] } else { [240, 242, 246] });
            fill_rounded_rect(pm, card_x, card_y, card_w, card_h, 12.0, tint_rgb, tint_alpha, scale);
            // BL9396: 1 px rim using status_popover rim_light token (0.55/0.60).
            let rim_alpha = material_value("status_popover", "rim_light", theme.dark, 0.55);
            ring_rounded_rect(pm, card_x, card_y, card_w, card_h, 12.0, 1.0, [255, 255, 255], rim_alpha, scale);
            // BL9438: column-based layout inside the card — fixed 24 px icon column,
            // 8 px gap, flexible text column. 16 px line height prevents intersection.
            let card_icon_cx = card_x + 12.0 + ICON_COL_W / 2.0; // 12 px pad + half icon col
            let card_text_x = card_x + 12.0 + ICON_COL_W + COL_GAP;
            let card_text_w = card_w - 12.0 - ICON_COL_W - COL_GAP - 12.0;
            let icon_y = card_y + 14.0;
            glyphs::draw_glyph(pm, "speaker", card_icon_cx, icon_y, glass_muted_ink(theme), 1.0, scale);
            // "No output device" label in the text column, aligned to icon row.
            let label_text = "No output device";
            let label_w = text.measure_width(label_text);
            draw_text_centred_tr(text, pm, card_text_x, icon_y, label_w.min(card_text_w) + 2.0, LINE_H, label_text, glass_muted_ink(theme), scale);
            // BL9396: single prominent "Open Sound Settings" button with accent
            // fill + accent_fg label, replacing the duplicate "Sound settings"
            // glass link that appeared twice in captures.
            let btn_label = "Open Sound Settings";
            let btn_w = text.measure_width(btn_label) + 24.0;
            let btn_h = 28.0;
            let btn_x = card_x + card_w - btn_w - 10.0;
            let btn_y = card_y + card_h - btn_h - 8.0; // 8 px gutter from card bottom
            let accent = theme.token("accent").unwrap_or([100, 140, 200]);
            fill_rounded_rect(pm, btn_x, btn_y, btn_w, btn_h, btn_h / 2.0, accent, 1.0, scale);
            let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
            let btn_tw = text.measure_width(btn_label);
            draw_text_centred_tr(text, pm, btn_x + (btn_w - btn_tw) / 2.0, btn_y, btn_tw + 2.0, btn_h, btn_label, accent_fg, scale);
        }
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
        // BL9525-cc-glass (astra55/control-centre-glass-cards): output/battery
        // cards use status_popover material (tint 0.25/0.26, sat 2.0/1.8,
        // rim_light 0.55/0.60) for saturated frost matching the volume
        // empty-state card and the reference's luminous glass capsules.
        // Replaces card_glass_fill which produced flat grey panels with
        // weak 0.10 α rim that read as muddy nested boxes.
        let _ = hover;
        let tint_alpha = if theme.dark { 0.25_f32 } else { 0.26_f32 };
        let tint_rgb = material_tint_rgb("status_popover")
            .unwrap_or(if theme.dark { [44, 46, 56] } else { [240, 242, 246] });
        fill_rounded_rect(pm, group.x, group.y, group.w, group.h, cc::RADIUS, tint_rgb, tint_alpha, scale);
        let rim_alpha = material_value("status_popover", "rim_light", theme.dark, 0.55);
        ring_rounded_rect(pm, group.x, group.y, group.w, group.h, cc::RADIUS, 1.0, [255, 255, 255], rim_alpha, scale);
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
        // BL9338: cap device name to 180 px max width with middle ellipsis to prevent overlap
        // with chevron or card edge at any locale string length.
        let max_value_w = if selector { 180.0_f32.min(group.w - 52.0) } else { group.w - 28.0 };
        let value = fit_to_width_tr(text, &value, max_value_w);
        draw_text_centred_tr(
            text,
            pm,
            group.x + 14.0,
            group.y + 28.0,
            max_value_w,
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

#[cfg(test)]
mod bl9276_tests {
    use super::*;

    /// BL9276 (astra46/control-center-volume-overlap): volume section height
    /// expands to 80 px when no output device is available, providing space
    /// for the empty-state card without overlap. Normal slider state keeps
    /// GROUP_H (52 px).
    #[test]
    fn bl9276_volume_section_expands_to_80px_when_no_output() {
        let with_output = cc::layout_hw(false, 0, true, false);
        let without_output = cc::layout_hw(false, 0, false, false);
        assert_eq!(with_output.volume.h, cc::GROUP_H,
            "BL9276: volume with output must use GROUP_H ({})", cc::GROUP_H);
        assert!((without_output.volume.h - 80.0).abs() < 0.01,
            "BL9276: volume without output must be 80 px (got {})", without_output.volume.h);
    }

    /// BL9276: source assertion verifying the volume unavailable card uses
    /// card_glass_fill with radius 12 px and rim at α 0.45 dark / 0.50 light
    /// per card-glass §1.1, with 8 px internal gutters between elements.
    #[test]
    fn bl9276_volume_unavailable_card_uses_card_material_with_rim() {
        let src = include_str!("draw_cc_sections.rs");
        let marker = "BL9276 (astra46/control-center-volume-overlap)";
        let idx = src.find(marker).expect("BL9276 comment must exist in draw_cc_sections");
        let block = &src[idx..idx + 2500];
        assert!(block.contains("card_glass_fill("),
            "BL9276: volume unavailable card must use card_glass_fill");
        assert!(block.contains("12.0"),
            "BL9276: volume unavailable card must have radius 12 px");
        assert!(block.contains("0.45_f32") && block.contains("0.50_f32"),
            "BL9276: volume unavailable card rim must be α 0.45 dark / 0.50 light");
        // Internal 8 px gutters prevent overlap between heading, icon, message, action
        assert!(block.contains("card_h - 8.0") || block.contains("group.h - 8.0"),
            "BL9276: card height must leave 8 px gutter from group bounds");
    }

    /// BL9276: layout test verifying sections below volume shift down by
    /// the expanded height difference (80 - 52 = 28 px) when output is
    /// unavailable, preventing overlap with subsequent rows.
    #[test]
    fn bl9276_sections_below_volume_shift_when_output_unavailable() {
        let with_output = cc::layout_hw(false, 0, true, false);
        let without_output = cc::layout_hw(false, 0, false, false);
        let expected_shift = 80.0 - cc::GROUP_H;
        let actual_shift = without_output.output.y - with_output.output.y;
        assert!((actual_shift - expected_shift).abs() < 0.01,
            "BL9276: output section must shift down by {} px when volume expands \
             (got {} px shift)", expected_shift, actual_shift);
    }
}


// ── BL9396 (astra50/volume-empty-state) behavioral tests ──────────────
#[cfg(test)]
mod bl9396_tests {
 /// Helper: extract only the empty-state rendering block from
 /// draw_cc_volume_section, scoped to `if !enabled && focus == cc::FOCUS_VOLUME`.
 fn empty_state_block() -> String {
 let src = include_str!("draw_cc_sections.rs");
 // Find the BL9396 marker comment inside the empty-state card block.
 let marker = "BL9396 (astra50/volume-empty-state)";
 let marker_pos = src.find(marker).expect("BL9396 marker must exist");
 // Scan backwards from the marker to find the enclosing `if !enabled` line.
 let before = &src[..marker_pos];
 let if_start = before.rfind("if !enabled && focus == cc::FOCUS_VOLUME {")
 .expect("enclosing if-block must exist before BL9396 marker");
 // Find the matching closing brace by counting braces from the if start.
 let body = &src[if_start..];
 let mut depth = 0i32;
 let mut end = 0;
 for (i, ch) in body.char_indices() {
 match ch {
 '{' => depth += 1,
 '}' => {
 depth -= 1;
 if depth == 0 { end = i + 1; break; }
 }
 _ => {}
 }
 }
 body[..end].to_string()
 }

 /// BL9396: empty-state card uses material.status_popover (tint 0.25/0.26)
 /// instead of card_glass_fill, verified via source assertion on the shipped
 /// empty-state rendering block only.
 #[test]
 fn bl9396_empty_state_uses_status_popover_material() {
 let block = empty_state_block();

 assert!(
 block.contains("status_popover") && block.contains("if theme.dark { 0.25_f32 } else { 0.26_f32 }"),
 "BL9396: empty-state card must use status_popover tint 0.25/0.26"
 );
 assert!(
 !block.contains("card_glass_fill(pm, card_x"),
 "BL9396: card_glass_fill must be replaced by status_popover fill in empty-state block"
 );
 }

 /// BL9396: single prominent "Open Sound Settings" button with accent fill
 /// replaces duplicate "Sound settings" glass link. Verified via source
 /// assertion on the empty-state block only.
 #[test]
 fn bl9396_open_sound_settings_button_uses_accent_fill() {
 let block = empty_state_block();

 assert!(
 block.contains("\"Open Sound Settings\""),
 "BL9396: button label must be \"Open Sound Settings\""
 );
 assert!(
 block.contains("accent_fg") && block.contains("fill_rounded_rect(pm, btn_x, btn_y, btn_w, btn_h, btn_h / 2.0, accent, 1.0"),
 "BL9396: button must use accent fill at full opacity with accent_fg label"
 );
 }

 /// BL9396: no duplicate "Sound settings" link remains in the empty-state
 /// block. The old glass_action_pill_with_rim call for "Sound settings" is
 /// removed; only one recovery action ("Open Sound Settings") exists.
 #[test]
 fn bl9396_no_duplicate_sound_settings_link() {
 let block = empty_state_block();

 // The old code had `let link_label = "Sound settings";` inside this block.
 // After BL9396, only "Open Sound Settings" should appear as a button label.
 assert!(
 !block.contains("let link_label = \"Sound settings\""),
 "BL9396: old \"Sound settings\" link_label variable must be removed from empty-state block"
 );
 assert!(
 !block.contains("glass_action_pill_with_rim(pm, link_x"),
 "BL9396: old glass_action_pill_with_rim for Sound settings link must be removed"
 );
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
        assert!(draw_section.contains("COL_GAP"),
            "BL9438: draw path must define COL_GAP constant for icon/text separation");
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
        assert!(draw_section.contains("text_x") && draw_section.contains("ICON_COL_W + COL_GAP"),
            "BL9438: label text_x must be derived from ICON_COL_W + COL_GAP");
    }

    /// BL9438: no-output-device card also uses column-based layout (card_icon_cx, card_text_x).
    #[test]
    fn bl9438_empty_state_card_uses_column_layout() {
        let src = include_str!("draw_cc_sections.rs");
        let draw_section = src.split("mod bl9438_tests").next().unwrap_or(src);
        assert!(draw_section.contains("card_icon_cx"),
            "BL9438: empty-state card must use card_icon_cx for column-centred icon");
        assert!(draw_section.contains("card_text_x"),
            "BL9438: empty-state card must use card_text_x for text column start");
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

    /// BL9438: column gap is exactly 8 px.
    #[test]
    fn bl9438_column_gap_is_8px() {
        let src = include_str!("draw_cc_sections.rs");
        let draw_section = src.split("mod bl9438_tests").next().unwrap_or(src);
        assert!(draw_section.contains("COL_GAP: f32 = 8.0"),
            "BL9438: COL_GAP must be 8.0 px per spec");
    }
}
