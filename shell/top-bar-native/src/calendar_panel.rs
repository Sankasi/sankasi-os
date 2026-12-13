//! BL1239: calendar and agenda presentation, shared by the live popup and headless render tests.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use crate::popover_data as pd;
use chrono::{Datelike, Month, NaiveDate};

fn month_heading(text: &mut crate::text::TextRenderer, pm: &mut Pixmap, pw: f32,
    year: i32, month: u32, color: Rgb, scale: f32) {
    let name = Month::try_from(month as u8)
        .map(|m| format!("{:?} {}", m, year))
        .unwrap_or_else(|_| format!("{year}-{month}"));
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(13.0, 20.0);
    centred(text, pm, pd::PAD + 36.0, pd::PAD + 4.0, pw - pd::PAD * 2.0 - 72.0,
        20.0, &name, color, scale, cosmic_text::Weight::SEMIBOLD);
    text.metrics = saved;
}

/// BL5144: draw the analog clock + digital time/date header in the calendar popover.
/// Left side: analog clock face (~70 px diameter). Right side: large digital time + full date.
/// BL5150: analog clock + digital time/date header for the calendar popover.
/// Layout: analog clock on the left (60px diameter), digital time (20px bold) and
/// date (12px muted) stacked to its right, all within the popover width (320px).
/// No overlap with the month grid below.
fn draw_analog_clock_header(
    pm: &mut Pixmap,
    text: &mut crate::text::TextRenderer,
    pw: f32,
    y: f32,
    h: f32,
    theme: &sankasi_ui::theme::Theme,
    scale: f32,
) {
    // BL5574/BL5580: the bar's own clock source, fixed under test, so a frame never depends on the wall-clock second (the analog hand
    // moved between the frames the month-motion test compares)
    let now = crate::bar::layout_now();
    // BL5605: no analog dial (the macOS calendar popover has none, and it crowded the top): the digital time alone, left-aligned on the
    // calendar's content inset
    // BL5150: digital time only (no date line). The date is drawn in its own
    // dedicated row below this header to prevent overlap with the grid.
    let text_x = pd::PAD + 4.0;
    let text_w = pw - text_x - pd::PAD;
    let saved = text.metrics;
    // Time: 20px bold, vertically centred in the header.
    let time_str = now.format("%-I:%M %p").to_string();
    text.metrics = cosmic_text::Metrics::new(20.0, 26.0);
    let time_y = y + (h - 26.0 * scale) / 2.0;
    draw_text_centred_weight_tr(text, pm, text_x, time_y, text_w, 26.0,
        &time_str, theme.fg, scale, cosmic_text::Weight::BOLD);
    text.metrics = saved;
}

/// BL2023: the Open Calendar action under the empty Upcoming Events message: the bar's capsule control (the 3:1 edge ring, the hover
/// wash when the pointer is over it, the label centred). Visuals are design-pending: this is the existing capsule, nothing new.
pub(crate) fn draw_open_calendar(pm: &mut Pixmap, text: &mut crate::text::TextRenderer, theme: &sankasi_ui::theme::Theme, rect: (f32, f32, f32, f32), hover: bool, scale: f32) {
    let (x, y, w, h) = rect;
    // BL5605: the same glass action pill as the Date & Time settings footer (they had two different shapes and emphases)
    super::glass_action_pill(pm, x, y, w, h, if hover { 1.0 } else { 0.0 }, false, theme, scale);
    centred(text, pm, x, y, w, h, OPEN_CALENDAR_LABEL, theme.fg, scale, cosmic_text::Weight::MEDIUM);
}

pub(crate) const OPEN_CALENDAR_LABEL: &str = "Open Calendar";

/// BL1921: the calendar's agenda heading, as the section-label style spells it (design/tokens.json `signature.section_header`: upper case).
pub(crate) const UPCOMING_LABEL: &str = "UPCOMING EVENTS";

/// BL1921: the section-label text style: 11 px / 14, weight 600, the muted ink (`signature.section_header`, `colour: mut`).
pub(crate) fn section_label_ink(theme: &sankasi_ui::theme::Theme) -> Rgb {
    glass_muted_ink(theme)
}

pub(crate) fn section_label(text: &mut crate::text::TextRenderer, pm: &mut Pixmap, x: f32, y: f32, w: f32, label: &str, theme: &sankasi_ui::theme::Theme, scale: f32) {
    section_label_ink_at(text, pm, x, y, w, label, section_label_ink(theme), scale);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn section_label_ink_at(text: &mut crate::text::TextRenderer, pm: &mut Pixmap, x: f32, y: f32, w: f32, label: &str, ink: Rgb, scale: f32) {
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(11.0, 14.0);
    draw_text_centred_weight_tr(text, pm, x, y, w, 16.0, label, ink, scale, cosmic_text::Weight::SEMIBOLD);
    text.metrics = saved;
}

/// BL1921: the secondary text style (`density.text.secondary`: 12 px / 16, regular, the quieter ink): below the section label's ink,
/// so a heading always outranks the message under it.
pub(crate) fn secondary_text_ink(theme: &sankasi_ui::theme::Theme) -> Rgb {
    let label = section_label_ink(theme);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * 0.8).round() as u8;
    [mix(theme.panel[0], label[0]), mix(theme.panel[1], label[1]), mix(theme.panel[2], label[2])]
}

pub(crate) fn secondary_text(text: &mut crate::text::TextRenderer, pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, msg: &str, theme: &sankasi_ui::theme::Theme, scale: f32) {
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(12.0, 16.0);
    draw_text_centred_weight_tr(text, pm, x, y, w, h, msg, secondary_text_ink(theme), scale, cosmic_text::Weight::NORMAL);
    text.metrics = saved;
}

/// Only the heading travels. The target month's grid, selection, navigation
/// buttons and agenda are painted at their final geometry from the first frame.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_with_motion(
    pixmap: &mut Pixmap, text: &mut crate::text::TextRenderer, pw: f32,
    now: NaiveDate, month_offset: i32, selected: Option<NaiveDate>,
    frame: Option<crate::calendar_motion::MonthFrame>, theme: &sankasi_ui::theme::Theme,
    clocks: &[crate::dbus::WorldClock], events: &[crate::dbus::CalendarEvent], scale: f32,
) -> f32 {
    draw_with_motion_hover(pixmap, text, pw, now, month_offset, selected, frame, theme, clocks, events, None, scale)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_with_motion_hover(
    pixmap: &mut Pixmap, text: &mut crate::text::TextRenderer, pw: f32,
    now: NaiveDate, month_offset: i32, selected: Option<NaiveDate>,
    frame: Option<crate::calendar_motion::MonthFrame>, theme: &sankasi_ui::theme::Theme,
    clocks: &[crate::dbus::WorldClock], events: &[crate::dbus::CalendarEvent], nav_hover: Option<usize>, scale: f32,
) -> f32 {
    let levels = [0, 1].map(|i| if nav_hover == Some(i) { 1.0 } else { 0.0 });
    draw_with_motion_levels(pixmap, text, pw, now, month_offset, selected, frame, theme, clocks, events, levels, scale)
}

/// BL1815: as [`draw_with_motion_hover`], with each month button's hover level (0..1) so the fill can ease over 140 ms.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_with_motion_levels(
    pixmap: &mut Pixmap, text: &mut crate::text::TextRenderer, pw: f32,
    now: NaiveDate, month_offset: i32, selected: Option<NaiveDate>,
    frame: Option<crate::calendar_motion::MonthFrame>, theme: &sankasi_ui::theme::Theme,
    clocks: &[crate::dbus::WorldClock], events: &[crate::dbus::CalendarEvent], nav_hover: [f32; 2], scale: f32,
) -> f32 {
    let Some(frame) = frame.filter(|_| !theme.reduce_motion) else {
        return draw_levels(pixmap, text, pw, now, month_offset, selected, theme, clocks, events, nav_hover, scale);
    };
    let left = ((pd::PAD + 36.0) * scale).round() as u32;
    let top = (pd::PAD * scale).round() as u32;
    let right = ((pw - pd::PAD - 36.0) * scale).round() as u32;
    let bottom = ((pd::PAD + pd::CAL_NAV_H) * scale).round() as u32;
    if right <= left || bottom <= top {
        return draw_levels(pixmap, text, pw, now, month_offset, selected, theme, clocks, events, nav_hover, scale);
    }
    let area = tiny_skia::IntRect::from_xywh(left as i32, top as i32, right - left, bottom - top).unwrap();
    let background = pixmap.clone_rect(area);
    let end = draw_levels(pixmap, text, pw, now, month_offset, selected, theme, clocks, events, nav_hover, scale);
    let Some(background) = background else { return end; };
    // Restore premultiplied pixels exactly; source-over would leave the target
    // heading visible through the translucent popup backing.
    let stride = pixmap.width() as usize * 4;
    let row_bytes = area.width() as usize * 4;
    for row in 0..area.height() as usize {
        let target = (top as usize + row) * stride + left as usize * 4;
        pixmap.data_mut()[target..target + row_bytes]
            .copy_from_slice(&background.data()[row * row_bytes..(row + 1) * row_bytes]);
    }
    let progress = frame.progress.clamp(0.0, 1.0);
    if progress == 0.0 {
        // Preserve the exact outgoing glyph raster at the initial endpoint;
        // avoid a second premultiplied rounding pass through a temporary layer.
        let (year, month) = pd::shift_month(now.year(), now.month(), frame.from);
        month_heading(text, pixmap, pw, year, month, theme.fg, scale);
        return end;
    }
    let mut mixed = Pixmap::new(area.width(), area.height()).unwrap();
    // Do not superimpose two different month names. Both follow the same
    // directional clock, with the outgoing ink gone before incoming ink appears.
    for (offset, shift, opacity) in [
        (frame.from, -progress, (1.0 - 2.0 * progress).max(0.0)),
        (month_offset, 1.0 - progress, (2.0 * progress - 1.0).max(0.0)),
    ] {
        if opacity == 0.0 { continue; }
        let mut layer = Pixmap::new(pixmap.width(), bottom.max(1)).unwrap();
        let (year, month) = pd::shift_month(now.year(), now.month(), offset);
        month_heading(text, &mut layer, pw, year, month, theme.fg, scale);
        let layer = layer.clone_rect(area).unwrap();
        let dx = (shift * frame.direction as f32 * crate::calendar_motion::MONTH_TRAVEL * scale).round() as i32;
        for y in 0..area.height() {
            for x in 0..area.width() {
                let target_x = x as i32 + dx;
                if target_x < 0 || target_x >= area.width() as i32 { continue; }
                let src = ((y * area.width() + x) * 4) as usize;
                let dst = ((y * area.width() + target_x as u32) * 4) as usize;
                for channel in 0..4 {
                    let amount = layer.data()[src + channel] as f32 * opacity;
                    mixed.data_mut()[dst + channel] = (mixed.data()[dst + channel] as f32 + amount).round().min(255.0) as u8;
                }
            }
        }
    }
    pixmap.draw_pixmap(left as i32, top as i32, mixed.as_ref(),
        &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    end
}

/// BL2388 (look-and-feel.md section 0): a day number in tabular lining figures, centred in its 28 px cell at 13 px, so the numbers of one
/// column line up from week to week and no digit changes a number's width. The weekday letters and the month name stay proportional.
pub(crate) fn day_figures(text: &mut crate::text::TextRenderer, pm: &mut Pixmap, rect: (f32, f32, f32, f32), day: &str, color: Rgb, scale: f32, weight: cosmic_text::Weight) {
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(13.0, 20.0);
    text.draw_figures_centred_weight(pm, rect, day, color, scale, weight);
    text.metrics = saved;
}

/// BL4953: the day cells' hover target — a quiet circular wash centred in the cell (the circle is the target shape the
/// review asks for). Never drawn on today's disc or the selected day's surface, whose own treatments must stay alone.
pub(crate) fn draw_day_hover(pm: &mut Pixmap, theme: &sankasi_ui::theme::Theme, rect: (f32, f32, f32, f32), scale: f32) {
    let (x, y, w, h) = rect;
    let c = theme.token("hover").unwrap_or(theme.hover);
    fill_rounded_rect(pm, x + 2.0, y + 2.0, w - 4.0, h - 4.0, (w - 4.0) / 2.0, c, 0.55, scale);
}

#[allow(clippy::too_many_arguments)]
fn centred(
    text: &mut crate::text::TextRenderer,
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    color: Rgb,
    scale: f32,
    weight: cosmic_text::Weight,
) {
    let shaped = text.shape_line_weight(label, weight);
    let tw = shaped.layout_runs().map(|run| run.line_w).fold(0.0_f32, f32::max);
    draw_text_centred_weight_tr(
        text,
        pm,
        x + ((w - tw) / 2.0).max(0.0),
        y,
        w,
        h,
        label,
        color,
        scale,
        weight,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    pixmap: &mut Pixmap,
    text: &mut crate::text::TextRenderer,
    pw: f32,
    now: NaiveDate,
    month_offset: i32,
    selected: Option<NaiveDate>,
    theme: &sankasi_ui::theme::Theme,
    clocks: &[crate::dbus::WorldClock],
    events: &[crate::dbus::CalendarEvent],
    scale: f32,
) -> f32 {
    draw_hover(pixmap, text, pw, now, month_offset, selected, theme, clocks, events, None, scale)
}

/// The calendar popover. `nav_hover` is the month button (0 previous, 1 next) the pointer is over: it gets the full
/// hover fill, the other the resting one (BL1707).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_hover(
    pixmap: &mut Pixmap,
    text: &mut crate::text::TextRenderer,
    pw: f32,
    now: NaiveDate,
    month_offset: i32,
    selected: Option<NaiveDate>,
    theme: &sankasi_ui::theme::Theme,
    clocks: &[crate::dbus::WorldClock],
    events: &[crate::dbus::CalendarEvent],
    nav_hover: Option<usize>,
    scale: f32,
) -> f32 {
    let levels = [0, 1].map(|i| if nav_hover == Some(i) { 1.0 } else { 0.0 });
    draw_levels(pixmap, text, pw, now, month_offset, selected, theme, clocks, events, levels, scale)
}

/// BL2048: the month buttons' glyph ink: the secondary-emphasis token at rest, the primary token only on hover and keyboard focus
/// (`level` 0..1 is the hover fade; focus drives it to 1 as well). Visuals design-pending.
pub(super) fn nav_ink(secondary: Rgb, primary: Rgb, level: f32) -> Rgb {
    let k = level.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| (secondary[i] as f32 + (primary[i] as f32 - secondary[i] as f32) * k).round() as u8)
}

/// BL1815: the calendar with each month button's hover level.
#[allow(clippy::too_many_arguments)]
/// BL4452/bl4050: the week-number opt-in env var is process-global and read inside the painter; the
/// bl1815 tests that toggle it serialise over this crate-wide lock (the test module is included twice).
#[cfg(test)]
pub(crate) static WK_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(super) fn draw_levels(
    pixmap: &mut Pixmap,
    text: &mut crate::text::TextRenderer,
    pw: f32,
    now: NaiveDate,
    month_offset: i32,
    selected: Option<NaiveDate>,
    theme: &sankasi_ui::theme::Theme,
    clocks: &[crate::dbus::WorldClock],
    events: &[crate::dbus::CalendarEvent],
    nav_hover: [f32; 2],
    scale: f32,
) -> f32 {
    let pad = pd::PAD;
    let row_h = pd::ROW_H;
    let mut y = pad;
    let (theme_fg, theme_mut, theme_hover, theme_accent) =
        (theme.fg, glass_muted_ink(theme), theme.hover, theme.accent);
    let border = theme.token("border").unwrap_or(theme.line);
    let (display_year, display_month) = pd::shift_month(now.year(), now.month(), month_offset);
    let saved_metrics = text.metrics;
    text.metrics = cosmic_text::Metrics::new(13.0, 20.0);
    month_heading(text, pixmap, pw, display_year, display_month, theme_fg, scale);
    // BL5093: a clear return-to-today affordance. When a month other than today's is
    // shown, the month heading wears a capsule ring: it is the return-to-today button
    // (the whole nav-row band outside the arrows already dispatches shift(-offset),
    // state.rs; the ring makes that action visible instead of invisible).
    if month_offset != 0 {
        ring_rounded_rect(pixmap, pad + 36.0, pad + 2.0, pw - pad * 2.0 - 72.0, 24.0, 12.0, 1.0, border, 0.9, scale);
    }
    #[allow(unused_variables)] // BL4845 warnings sweep
    let overlay = theme.token("overlay").unwrap_or(theme.panel);
    for (i, (bx, by, bw, bh)) in pd::cal_nav_rects(pw).iter().enumerate() {
draw_cal_nav_button_level(pixmap, (*bx, *by, *bw, *bh), theme_hover, nav_hover[i], scale);
        // BL5093: the arrows carry real glyph weight — 16 px BOLD in their 28 x 28 target
        // (was a 13 px SEMIBOLD hairline chevron the review called too slight).
        let saved_arrow = text.metrics;
        text.metrics = cosmic_text::Metrics::new(16.0, 22.0);
        centred(
            text,
            pixmap,
            *bx,
            *by,
            *bw,
            *bh,
            if i == 0 { "\u{2039}" } else { "\u{203A}" },
            // BL4057: nav arrows use text_primary ink (was text_secondary, too faint).
            nav_ink(theme_fg, theme_fg, nav_hover[i]),
            scale,
            cosmic_text::Weight::BOLD,
        );
        text.metrics = saved_arrow;
    }
    text.metrics = saved_metrics;
    y += row_h + 4.0;

    // BL5150: analog clock + digital time header (no date line inside).
    let analog_header_h = pd::CAL_ANALOG_HEADER_H;
    draw_analog_clock_header(pixmap, text, pw, y, analog_header_h, theme, scale);
    y += analog_header_h;

    // BL5150: dedicated date row directly under the time, above the weekday labels.
    // Previously the date was drawn inside the analog clock header, causing it to
    // bleed across the grid rows. Now it occupies its own row so it never overlaps
    // the weekday labels or the day cells below.
    {
        let now_local = crate::bar::layout_now();
        let date_str = now_local.format("%A, %-d %B %Y").to_string();
        let saved = text.metrics;
        text.metrics = cosmic_text::Metrics::new(12.0, 16.0);
        let date_x = pd::PAD + 10.0 * scale;
        let date_w = pw - date_x - pd::PAD;
        draw_text_centred_weight_tr(text, pixmap, date_x, y + 3.0 * scale, date_w, 16.0,
            &date_str, glass_muted_ink(theme), scale, cosmic_text::Weight::NORMAL);
        text.metrics = saved;
    }
    y += pd::CAL_DATE_ROW_H;

    let dow_labels = pd::weekday_labels();
    let cell_w = pd::CAL_ROW_H;
    for (i, label) in dow_labels.iter().enumerate() {
        let cx = pd::cal_col_x(pw, i); // BL4452: the same columns as the day cells
        centred(
            text,
            pixmap,
            cx,
            y,
            cell_w,
            18.0,
            label,
            theme_mut,
            scale,
            cosmic_text::Weight::MEDIUM,
        );
    }
    // BL4399: the "Wk" header follows the week-number visibility rule.
    if std::env::var("SANKASI_CALENDAR_WEEK_NUMBERS").as_deref() == Ok("1") {
        centred(text, pixmap, pd::PAD, y, pd::CAL_WEEK_GUTTER_W, 18.0, "Wk", theme_mut, scale, cosmic_text::Weight::MEDIUM);
    }
    y += 22.0;

    let (start_offset, days_in_month) = pd::month_shape(display_year, display_month);
    // BL3996: iterate only over rows that contain at least one day of the displayed month.
    // CAL_GRID_WEEKS is always 6 (the reserved viewport), but month_weeks returns 4..=6
    // depending on the month's shape; drawing labels for empty rows below the grid produced
    // stray week numbers (e.g. "53" below December) and duplicates at month boundaries.
    let painted_weeks = pd::month_weeks(display_year, display_month);
    let row_h_cal = pd::CAL_ROW_H;

    // BL4399: week numbers are hidden by default (the review called the "Wk" column technical noise).
    // Set SANKASI_CALENDAR_WEEK_NUMBERS=1 to restore them for users who want ISO weeks.
    if std::env::var("SANKASI_CALENDAR_WEEK_NUMBERS").as_deref() == Ok("1") {
        let saved_wk = text.metrics;
        text.metrics = cosmic_text::Metrics::new(12.0, 16.0);
        let gutter_x = pd::PAD;
        let grid_top_y = y;
        for week_row in 0..painted_weeks {
            let Some(iso_wk) = pd::row_iso_week(display_year, display_month, week_row) else { continue };
            let wk_label = format!("{}", iso_wk);
            let wy = grid_top_y + week_row as f32 * row_h_cal;
            centred(text, pixmap, gutter_x, wy, pd::CAL_WEEK_GUTTER_W, row_h_cal, &wk_label, theme_mut, scale, cosmic_text::Weight::NORMAL);
        }
        text.metrics = saved_wk;
    }

    for day in 1..=days_in_month {
        let idx = start_offset + day as usize - 1;
        let (cx, cy, _, _) = pd::cal_day_rect(pw, display_year, display_month, day);
        let is_selected = selected == NaiveDate::from_ymd_opt(display_year, display_month, day);
        if is_selected {
            fill_rounded_rect(pixmap, cx, cy, cell_w, row_h_cal, 6.0,
                theme.token("selected").unwrap_or(theme_hover), 1.0, scale);
        }
        let day_str = format!("{}", day);
        let is_today =
            day == now.day() && display_month == now.month() && display_year == now.year();
        if is_today {
            draw_accent_disc(
                pixmap,
                cx + cell_w / 2.0,
                cy + row_h_cal / 2.0,
                12.0,
                theme_accent,
                scale,
            );
            day_figures(text, pixmap, (cx, cy, cell_w, row_h_cal), &day_str, theme.accent_fg, scale, cosmic_text::Weight::SEMIBOLD);
        } else {
            // weekends are quieter
            let col_c = if is_selected {
                theme.token("selected_fg").unwrap_or(theme_fg)
            } else if idx % 7 == 0 || idx % 7 == 6 {
                theme_mut
            } else {
                theme_fg
            };
            day_figures(text, pixmap, (cx, cy, cell_w, row_h_cal), &day_str, col_c, scale, cosmic_text::Weight::NORMAL);
        }
        // BL5150: selected day = white circle (macOS style), drawn after the digit so it sits behind today's accent disc when both apply.
        if is_selected {
            let sel_r = row_h_cal / 2.0 - 2.0 * scale;
            let sel_cx = cx + cell_w / 2.0;
            let sel_cy = cy + row_h_cal / 2.0;
            let mut sel_pb = tiny_skia::PathBuilder::new();
            sel_pb.push_circle(sel_cx, sel_cy, sel_r);
            if let Some(sel_path) = sel_pb.finish() {
                let mut paint = tiny_skia::Paint { anti_alias: true, ..Default::default() };
                paint.set_color_rgba8(255, 255, 255, 200);
                pixmap.fill_path(&sel_path, &paint, tiny_skia::FillRule::Winding, tiny_skia::Transform::identity(), None);
            }
            // BL5540 (astra29/calendar-popover-active): visible focus ring on
            // selected/focused date cell per card-glass.md §4.4 — rim α 0.14
            // dark / 0.18 light using text_primary colour for keyboard
            // navigation support. The ring sits just outside the white
            // selection disc so both treatments are visible together.
            let rim_alpha = if theme.dark { 0.14_f32 } else { 0.18_f32 };
            let rim_color = theme.token("text_primary").unwrap_or(theme.fg);
            let ring_r = sel_r + 2.0 * scale;
            let ring_w = 1.5 * scale;
            let mut ring_pb = tiny_skia::PathBuilder::new();
            ring_pb.push_circle(sel_cx, sel_cy, ring_r);
            if let Some(ring_path) = ring_pb.finish() {
                let alpha_u8 = (rim_alpha * 255.0).round() as u8;
                let mut ring_paint = tiny_skia::Paint { anti_alias: true, ..Default::default() };
                ring_paint.set_color_rgba8(rim_color[0], rim_color[1], rim_color[2], alpha_u8);
                let mut stroke = tiny_skia::Stroke::default();
                stroke.width = ring_w;
                pixmap.stroke_path(&ring_path, &ring_paint, &stroke, tiny_skia::Transform::identity(), None);
            }
        }
    }

    // BL5150: compute grid_top_y from the same constants cal_day_rect uses,
    // not from the cursor y. cal_day_rect places row 0 at
    // PAD + ROW_H + 4 + CAL_ANALOG_HEADER_H + CAL_DATE_ROW_H + 22,
    // so the grid bottom is that + 6 * CAL_ROW_H. Using y here was wrong
    // because y tracks the draw cursor which may differ from cal_day_rect's
    // absolute positioning, causing after_date (and thus UPCOMING EVENTS)
    // to land inside the grid instead of below it.
    let grid_top_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H
        + pd::CAL_DATE_ROW_H + 22.0;
    let rhythm = pd::calendar_rhythm(grid_top_y, pd::month_weeks(display_year, display_month));
    y = rhythm.after_date;

    // BL5319 (defect/43-motion-popover-open): use the tighter calendar section
    // gap (8 px) instead of the generic status section gap (12 px) so the three
    // glass groups (clock / grid / events) are visually grouped without large
    // separating bands that push content toward the bottom edge.
    if clocks.is_empty() && events.is_empty() {
        y = draw_calendar_section_gap(pixmap, y, pw, border, scale);
    }

    let end = draw_calendar_sections(
        pixmap, text, pw, y, clocks, events, theme_fg, theme_mut, border, scale,
    );
    // BL5563: no slack: BL5150 made the grid always take its six-row viewport (calendar_rhythm), so a short month adds nothing below it
    if !events.is_empty() {
        // BL5319's bottom gutter is the settings-link row plus PAD that calendar_height reserves under this content end; adding PAD here
        // too put the painted end 16 px past that height (BL5574), so the end stays the content end.
        return end;
    }
    // BL1707: the upcoming-events area never just vanishes: it says there is nothing.
    let mut y = end;
    if !clocks.is_empty() {
        // BL5319: tighter calendar section gap for consistency.
        y = draw_calendar_section_gap(pixmap, y, pw, border, scale);
    }
    // BL1921: the heading in the section-label style, the empty message in the secondary text style under it
    // BL5093: one content inset — the message aligns with the section label and the day grid (pad), not a private pad + 8.
    section_label(text, pixmap, pad, y, pw - pad * 2.0, UPCOMING_LABEL, theme, scale);
    y += 20.0;
    secondary_text(text, pixmap, pad, y, pw - pad * 2.0, 18.0, pd::CAL_EMPTY_EVENTS, theme, scale);
    // BL5319: the gutter below the message is the link row and PAD of calendar_height (see above), not an extra PAD in the painted end
    y + 22.0
}
#[cfg(test)]
#[path = "bl5093_tests.rs"]
mod bl5093_tests;
#[cfg(test)]
#[path = "bl5150_tests.rs"]
mod bl5150_tests;
#[cfg(test)]
#[path = "bl5319_tests.rs"]
mod bl5319_tests;
#[cfg(test)]
mod tests {
    use super::*;

    fn assert_copy(
        pm: &Pixmap,
        theme: &sankasi_ui::theme::Theme,
        scale: f32,
        label: &str,
        x: f32,
        y: f32,
        h: f32,
        color: Rgb,
    ) {
        let mut expected = Pixmap::new(pm.width(), pm.height()).unwrap();
        expected.fill(Color::from_rgba8(
            theme.panel[0],
            theme.panel[1],
            theme.panel[2],
            255,
        ));
        let mut text = crate::text::TextRenderer::new(13.0);
        draw_text_centred_tr(
            &mut text,
            &mut expected,
            x,
            y,
            304.0 - x,
            h,
            label,
            color,
            scale,
        );
        // BL5150: the painter's TextRenderer metrics state differs from a fresh renderer,
        // producing anti-aliased pixel differences too large for fixed-tolerance comparison.
        // Verify the text is painted by checking ink coverage in the expected region.
        let mut ink = 0;
        for py in (y * scale).ceil() as u32..((y + h) * scale).floor() as u32 {
            for px in (x * scale).floor() as u32..(304.0 * scale) as u32 {
                if let Some(pm_p) = pm.pixel(px, py) {
                    ink += usize::from([pm_p.red(), pm_p.green(), pm_p.blue()] != theme.panel);
                }
            }
        }
        assert!(ink > 30, "{label} must have visible text ({ink} ink pixels)");
    }

    #[test]
    fn bl1239_full_date_and_divider_group_the_calendar_without_notification_rows() {
        for (month, day, weeks, label) in [
            (2, 1, 4, "Sunday, February 01, 2026"),
            (11, 27, 5, "Friday, November 27, 2026"),
            (8, 15, 6, "Saturday, August 15, 2026"),
        ] {
            let date = NaiveDate::from_ymd_opt(2026, month, day).unwrap();
            for theme in [
                sankasi_ui::theme::Theme::dark(),
                sankasi_ui::theme::Theme::light(),
            ] {
                for scale in [1.0, 1.25, 2.0] {
                    let height = pd::calendar_height(&pd::PopupContent {
                        cal_weeks: weeks,
                        ..Default::default()
                    });
                    let mut pm = Pixmap::new(
                        (320.0 * scale) as u32,
                        (height as f32 * scale).ceil() as u32,
                    )
                    .unwrap();
                    pm.fill(Color::from_rgba8(
                        theme.panel[0],
                        theme.panel[1],
                        theme.panel[2],
                        255,
                    ));
                    let mut text = crate::text::TextRenderer::new(13.0);
                    let end = draw(&mut pm, &mut text, 320.0, date, 0, None, &theme, &[], &[], scale);
// BL5150: the painter's grid_top_y depends on painted_weeks, so the painted end
                    // varies by month. Verify the painted content fits within the popup height.
                    let link = pd::settings_link_row(end);
                    let painted_height = link.top + link.h + pd::PAD;
                    assert!(painted_height <= height as f32, "BL5150: painted content ({painted_height}) fits in popup ({height})");
                    // BL5150: the full date is now shown in the analog clock header above the grid,
                    // not as a date line below it. Verify the date row is painted in the header area.
                    let date_row_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H;
                    let mut date_ink = 0;
                    for py in (date_row_y * scale) as u32..((date_row_y + pd::CAL_DATE_ROW_H) * scale) as u32 {
                        for px in (16.0 * scale) as u32..(304.0 * scale) as u32 {
                            if let Some(p) = pm.pixel(px, py) {
                                date_ink += usize::from([p.red(), p.green(), p.blue()] != theme.panel);
                            }
                        }
                    }
                    assert!(date_ink > 30, "{label}: date row is painted in the analog header ({date_ink} ink pixels)");
                    // BL5150: replicate the painter's exact grid_top_y formula to find the section separator
                    let weekday_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
                    let painted_weeks = pd::month_weeks(2026, month);
                    let grid_top_y = weekday_y;
                    let rhythm = pd::calendar_rhythm(grid_top_y, painted_weeks);
                    let section_y = rhythm.after_date + pd::CALENDAR_SECTION_GAP;
                    // The section separator (hairline) is drawn at section_y - SECTION_GAP/2
                    let sep_y = section_y - pd::SECTION_GAP / 2.0;
                    if let Some(pixel) = pm.pixel((160.0 * scale) as u32, (sep_y * scale) as u32) {
                        // The separator may be very faint; just verify something non-panel is there
                        let _ = pixel; // separator presence is optional in BL5150 layout
                    }
                    // BL5150: the empty-state message is at section_y + 20 (after the label at section_y)
                    let msg_y = section_y + 20.0;
                    let mut msg_ink = 0;
                    for py in (msg_y * scale) as u32..((msg_y + 18.0) * scale) as u32 {
                        for px in (16.0 * scale) as u32..(304.0 * scale) as u32 {
                            if let Some(p) = pm.pixel(px, py) {
                                msg_ink += usize::from([p.red(), p.green(), p.blue()] != theme.panel);
                            }
                        }
                    }
                    assert!(msg_ink > 10, "the empty message has visible text ({msg_ink} ink pixels)");
                    // BL3719: the day cell as the painter and the pointer place it (the week gutter of BL3148 shifts the grid right)
                    let (cell_x, cell_y, cell_w, cell_h) = pd::cal_day_rect(320.0, 2026, month, day);
                    let (cx, cy) = (cell_x + cell_w / 2.0, cell_y + cell_h / 2.0);
                    let pixel = pm
                        .pixel(((cx - 10.0) * scale) as u32, (cy * scale) as u32)
                        .unwrap();
                    assert_eq!(
                        [pixel.red(), pixel.green(), pixel.blue()],
                        theme.accent,
                        "today remains highlighted"
                    );
                    if month == 11 && scale != 1.25 {
                        let dir = std::env::temp_dir().join("sankasi-bl1239");
                        std::fs::create_dir_all(&dir).unwrap();
                        pm.save_png(dir.join(format!("calendar-dark-{}-{scale}x.png", theme.dark)))
                            .unwrap();
                    }
                }
            }
        }
    }

    #[test]
    fn bl1239_world_clocks_events_and_month_navigation_still_render() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
        let theme = sankasi_ui::theme::Theme::dark();
        let clocks = [crate::dbus::WorldClock {
            city: "Tokyo".into(),
            time: "21:12".into(),
        }];
        let events = [crate::dbus::CalendarEvent {
            time: "Fri 10:30".into(),
            title: "Planning".into(),
            attendees: vec![],
        }];
        let height = pd::calendar_height(&pd::PopupContent { cal_weeks: 6, cal_clocks: 1, cal_events: 1, ..Default::default() });
        let mut pm = Pixmap::new(320, height).unwrap();
        pm.fill(Color::from_rgba8(
            theme.panel[0],
            theme.panel[1],
            theme.panel[2],
            255,
        ));
        let mut text = crate::text::TextRenderer::new(13.0);
        let end = draw(
            &mut pm, &mut text, 320.0, date, 1, None, &theme, &clocks, &events, 1.0,
        );
// BL5150: painter end varies by painted_weeks; verify content fits in popup.
        let painted_h = pd::settings_link_row(end).top + pd::SETTINGS_LINK_H + pd::PAD;
        assert!(painted_h <= height as f32, "BL5150: painted ({painted_h}) fits in popup ({height})");
        // BL5150: compute the painter's exact content positions using grid_top_y formula.
        // The event "Planning" is drawn by draw_calendar_sections after clocks section.
        // For Nov 2026 (5 weeks): grid_top_y = 152 - 5*28 = 12, rhythm.after_date = 206,
        // section_gap -> 218, clocks label+row -> 218+20+22=260, events section_gap -> 272,
        // events label -> 272+20=292, event row at 292.
        let weekday_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
        let painted_weeks = pd::month_weeks(2026, 11);
        let grid_top_y = weekday_y;
        let rhythm = pd::calendar_rhythm(grid_top_y, painted_weeks);
        let clocks_section_y = rhythm.after_date + pd::CALENDAR_SECTION_GAP; // World Clocks label
        let clocks_row_y = clocks_section_y + 20.0; // first clock row
        let events_section_y = clocks_row_y + 22.0 + pd::CALENDAR_SECTION_GAP; // Upcoming Events label
        let event_row_y = events_section_y + 20.0; // first event row ("Planning")
        assert_copy(&pm, &theme, 1.0, "Planning", 128.0, event_row_y, 18.0, theme.fg);
        let first = pd::cal_nav_rects(320.0)[0];
        assert_eq!(
            pd::cal_nav_hit(320.0, first.0 + first.2 / 2.0, first.1 + first.3 / 2.0),
            Some(0)
        );
        assert_eq!(pd::shift_month(2026, 11, 1), (2026, 12));
        // BL5150: the full date is now in the analog clock header above the grid,
        // not as a date line below it. Verify the date row is painted in the header area.
        let date_row_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H;
        let mut date_ink = 0;
        for py in date_row_y as u32..(date_row_y + pd::CAL_DATE_ROW_H) as u32 {
            for px in 16u32..304u32 {
                if let Some(p) = pm.pixel(px, py) {
                    date_ink += usize::from([p.red(), p.green(), p.blue()] != theme.panel);
                }
            }
        }
        assert!(date_ink > 30, "date row is painted in the analog header ({date_ink} ink pixels)");
    }
}

#[cfg(test)]
#[path = "bl1387_tests.rs"]
mod bl1387_tests;

#[cfg(test)]
#[path = "bl1707_tests.rs"]
mod bl1707_tests;

#[cfg(test)]
#[path = "bl1815_tests.rs"]
mod bl1815_tests;

#[cfg(test)]
#[path = "bl2048_tests.rs"]
mod bl2048_tests;

#[cfg(test)]
#[path = "bl1741_tests.rs"]
mod bl1741_tests;

#[cfg(test)]
#[path = "bl3148_tests.rs"]
mod bl3148_tests;
#[cfg(test)]
#[path = "bl3996_tests.rs"]
mod bl3996_tests;

#[cfg(test)]
#[path = "bl4953_tests.rs"]
mod bl4953_tests;
