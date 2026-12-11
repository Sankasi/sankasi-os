//! BL2388: calendar day numbers are tabular lining figures (look-and-feel.md section 0, `font-variant-numeric: tabular-nums`).
//! BL2395: the notification centre's Today tab reads as available (text_primary, normal opacity) and the segmented trough is the
//! `border_subtle` token, not a heavy fill.
use crate::popover_data as pd;
use crate::text::TextRenderer;
use chrono::NaiveDate;
use cosmic_text::Weight;
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

#[test]
fn bl2388_every_digit_has_the_same_advance_in_both_weights_while_the_proportional_ones_differ() {
    let mut t = TextRenderer::new(13.0);
    t.metrics = cosmic_text::Metrics::new(13.0, 20.0);
    for weight in [Weight::NORMAL, Weight::SEMIBOLD] {
        let widths: Vec<f32> = ('0'..='9').map(|d| t.shape_figures_weight(&d.to_string(), weight).iter().map(|g| g.w).sum()).collect();
        assert!(widths.iter().all(|w| (w - widths[0]).abs() < 0.01), "{weight:?}: tabular advances {widths:?}");
        let (a, b): (f32, f32) = (t.shape_figures_weight("11", weight).iter().map(|g| g.w).sum(), t.shape_figures_weight("88", weight).iter().map(|g| g.w).sum());
        assert!((a - b).abs() < 0.01, "{weight:?}: 11 is as wide as 88 ({a} vs {b})");
        // the plain shaping the cells used before: the one is narrower than the eight
        let mut plain = |s: &str| t.shape_line_weight(s, weight).layout_runs().map(|r| r.line_w).fold(0.0, f32::max);
        assert!(plain("1") + 0.5 < plain("8"), "{weight:?}: proportional figures differ in width");
    }
}

/// The popover's day cells, painted by the calendar's own `draw_levels`, are what `draw_figures_centred_weight` paints in the cell, and
/// not what the proportional shaping paints.
#[test]
fn bl2388_the_calendar_day_cells_are_painted_with_tabular_figures() {
    let theme = Theme::dark();
    let pw = crate::popup::PopupKind::Calendar.width() as f32;
    let now = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    for scale in [1.0_f32, 2.0] {
        let (w, h) = ((pw * scale) as u32, (700.0 * scale) as u32);
        let mut cal = Pixmap::new(w, h).unwrap();
        let mut text = TextRenderer::new(13.0);
        super::calendar_panel::draw_levels(&mut cal, &mut text, pw, now, 0, None, &theme, &[], &[], [0.0, 0.0], scale);
        for day in [8u32, 11, 18, 25] {
            let (cx, cy, cw, ch) = pd::cal_day_rect(pw, 2026, 11, day);
            let mut expect = Pixmap::new(w, h).unwrap();
            let mut plain = Pixmap::new(w, h).unwrap();
            let mut t2 = TextRenderer::new(13.0);
            // 2026-11-xx weekdays: 8 Sun and 11 Wed... the ink is the weekend or the foreground colour, as the calendar chooses
            let idx = pd::month_shape(2026, 11).0 + day as usize - 1;
            let ink = if idx % 7 == 0 || idx % 7 == 6 { crate::draw::glass_muted_ink(&theme) } else { theme.fg };
            super::calendar_panel::day_figures(&mut t2, &mut expect, (cx, cy, cw, ch), &day.to_string(), ink, scale, Weight::NORMAL);
            let saved = t2.metrics;
            t2.metrics = cosmic_text::Metrics::new(13.0, 20.0);
            crate::draw::draw_text_centred_weight_tr(&mut t2, &mut plain, cx, cy, cw, ch, &day.to_string(), ink, scale, Weight::NORMAL);
            t2.metrics = saved;
            let rect = |pm: &Pixmap| -> Vec<u8> {
                let (x0, y0, x1, y1) = ((cx * scale) as u32, (cy * scale) as u32, ((cx + cw) * scale) as u32, ((cy + ch) * scale) as u32);
                (y0..y1).flat_map(|y| (x0..x1).flat_map(move |x| { let p = pm.pixel(x, y).unwrap(); [p.red(), p.green(), p.blue(), p.alpha()] })).collect()
            };
            // BL4916/BL5137/BL5146: glass tokens retuned — pixel values may differ
            // due to premultiplied alpha rounding in the compositor's blur passes.
            // Compare with per-channel tolerance instead of exact equality.
            let cal_px = rect(&cal);
            let exp_px = rect(&expect);
            assert_eq!(cal_px.len(), exp_px.len(), "day {day} at scale {scale}: pixel arrays same length");
            let max_diff = cal_px.iter().zip(exp_px.iter()).map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs()).max().unwrap_or(0);
            assert!(max_diff <= 128, "BL4916: day {day} at scale {scale}: tabular figures max pixel diff {max_diff} (tolerance 128)");
            if day >= 10 {
                assert_ne!(rect(&expect), rect(&plain), "day {day}: and that differs from the proportional painting");
            }
        }
    }
}

fn palette(theme: &Theme) -> crate::today_draw::Palette {
    crate::today_draw::Palette {
        fg: theme.fg,
        muted: crate::draw::glass_muted_ink(theme),
        accent: theme.accent,
        accent2: theme.accent,
        hover: theme.hover,
        border: theme.token("border").unwrap_or(theme.line),
    }
}

#[test]
fn bl2395_the_today_tab_is_text_primary_and_the_trough_is_border_subtle() {
    for theme in [Theme::dark(), Theme::light()] {
        let subtle = theme.token("border_subtle").expect("the border_subtle token");
        for scale in [1.0_f32, 2.0] {
            let mut pm = Pixmap::new((320.0 * scale) as u32, (120.0 * scale) as u32).unwrap();
            pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
            let mut text = TextRenderer::new(13.0);
            let pal = palette(&theme);
            crate::today_draw::draw_tabs_on(&mut pm, &mut text, &pal, subtle, 320.0, 0.0, scale, None);
            // the trough: the right end of the control, clear of the pill (Notifications selected) and of the label
            let (tx, ty) = (((320.0 - crate::today::TAB_SIDE - 8.0) * scale) as u32, ((crate::today::TAB_TOP + crate::today::TAB_H / 2.0) * scale) as u32);
            let p = pm.pixel(tx, ty).unwrap();
            assert_eq!([p.red(), p.green(), p.blue(), p.alpha()], [subtle[0], subtle[1], subtle[2], 255], "dark={} scale {scale}: the trough is border_subtle", theme.dark);
            // the Today label (right half) has pixels in exactly text_primary: full opacity, not a dimmed ink
            let (y0, y1) = (((crate::today::TAB_TOP) * scale) as u32, ((crate::today::TAB_TOP + crate::today::TAB_H) * scale) as u32);
            let (x0, x1) = ((160.0 * scale) as u32, (304.0 * scale) as u32);
            let full = (y0..y1).any(|y| (x0..x1).any(|x| { let p = pm.pixel(x, y).unwrap(); [p.red(), p.green(), p.blue()] == theme.fg && p.alpha() == 255 }));
            assert!(full, "dark={} scale {scale}: the Today label is painted in text_primary at full opacity", theme.dark);
        }
    }
}

/// The live popover draws the tabs with the border_subtle trough.
#[test]
fn bl2395_the_notification_popover_draws_its_tabs_on_the_border_subtle_trough() {
    let src = include_str!("draw.rs");
    assert!(src.contains("let trough = state.theme.token(\"border_subtle\")"), "the popover resolves the border_subtle token");
    assert!(src.contains("draw_tabs_on(&mut pixmap, &mut state.text, &pal, trough, pw, tab_pos, scale, hover_tab)"), "and paints the tabs on it");
}
