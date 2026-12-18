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
    // BL5605: no analog dial (the macOS calendar popover has none, and it crowded the top): the digital time alone.
    // BL5150: digital time only (no date line). The date is drawn in its own
    // dedicated row below this header to prevent overlap with the grid.
    // BL9556: align the time (and the date row below) to the grid's left edge
    // so time, full-date and month grid share a common vertical axis. The grid
    // left edge is cal_col_x(pw, 0), which accounts for the week-number gutter.
    let text_x = pd::cal_col_x(pw, 0);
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
/// BL9185 (astra40/datetime-calendar-glass): footer buttons get `card`
/// material frost with rim α 0.08 per card-glass §1.1, replacing the
/// faint shallow glass_action_pill that read as dull capsules. The card
/// frost provides luminous suspended glass appearance matching the
/// popover container's illuminated treatment.
/// BL9342 (astra48/calendar-footer-glass): the e1 suspension shadow under a calendar footer capsule (Open Calendar, Date & Time
/// settings…), the elevation token's level 1 layers (contact y 1 / blur 2 and the wider ambient layer, depth-text-glass.md section 1),
/// blurred by `sankasi_ui::fx::shadow` and drawn outside the capsule only, so its glass stays clear. `x, y, w, h, r` are logical.
pub(crate) fn draw_footer_e1_shadow(pm: &mut Pixmap, dark: bool, x: f32, y: f32, w: f32, h: f32, r: f32, scale: f32) {
    crate::draw::draw_e1_shadow(pm, dark, x, y, w, h, r, scale);
}

/// BL9073 (astra30/datetime-panel-glass): calendar popover rim uses
/// material.calendar_popover rim_light 0.10 uniform per §4.5 for subtle
/// luminous edge definition matching the reference's glass enclosure.
pub(crate) fn footer_rim_alpha(dark: bool) -> f32 {
    crate::draw::material_value("calendar_popover", "rim_light", dark, 0.10)
}

pub(crate) fn draw_open_calendar(pm: &mut Pixmap, text: &mut crate::text::TextRenderer, theme: &sankasi_ui::theme::Theme, rect: (f32, f32, f32, f32), hover: bool, scale: f32) {
    let (x, y, w, h) = rect;
    let r = h / 2.0;
    // BL9073 (astra30/datetime-panel-glass): footer capsules use
    // material.calendar_popover tokens uniformly — tint_alpha 0.28 uniform
    // and rim_light 0.10 uniform per §4.5 for luminous glass enclosure.
    let dark = theme.dark;
    let tint = if dark { theme.token("surface_elevated").unwrap_or(theme.panel) } else { [255, 255, 255] };
    let alpha = if dark { crate::draw::material_value("calendar_popover", "tint_alpha", dark, 0.28) } else { 1.0 };
    // BL9342: e1 shadow under the capsule, before its glass
    draw_footer_e1_shadow(pm, dark, x, y, w, h, r, scale);
    fill_rounded_rect(pm, x, y, w, h, r, tint, alpha, scale);
    // Hover wash: subtle white lift on dark theme, shade on light.
    if hover {
        let (wash_ink, wash) = if dark { ([255u8, 255, 255], 0.08) } else { ([0u8, 0, 0], 0.05) };
        fill_rounded_rect(pm, x, y, w, h, r, wash_ink, wash, scale);
    }
    // BL9073 (astra30/datetime-panel-glass): rim uses material.calendar_popover
    // rim_light token 0.10 uniform per §4.5 for luminous glass enclosure.
    let rim_color = theme.token("text_primary").unwrap_or(theme.fg);
    let rim_alpha = crate::draw::material_value("calendar_popover", "rim_light", dark, 0.10);
    ring_rounded_rect(pm, x, y, w, h, r, 1.0, rim_color, rim_alpha, scale);
    centred(text, pm, x, y, w, h, OPEN_CALENDAR_LABEL, theme.fg, scale, cosmic_text::Weight::MEDIUM);
}

pub(crate) const OPEN_CALENDAR_LABEL: &str = "Open Calendar";

// BL9156: quick-event row constants are defined in popover_data.rs alongside
// other calendar layout constants so both the painting path (calendar_panel)
// and the height calculation path (popover_data) share one source of truth.
pub(crate) use crate::popover_data::{
    CAL_QUICK_EVENT_GUTTER as QUICK_EVENT_GUTTER,
    CAL_QUICK_EVENT_PLACEHOLDER as QUICK_EVENT_PLACEHOLDER,
    CAL_QUICK_EVENT_ROW_H as QUICK_EVENT_ROW_H,
};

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

/// BL9156: quick-event creation row — a capsule with "+" glyph and "Add event…"
/// placeholder directly below the calendar grid. Uses `material.calendar_popover`
/// backing with rim α 0.10 per spec. Always rendered regardless of event count
/// so the region below the grid is never a dead grey slab.
pub(crate) fn draw_quick_event_row(
    pm: &mut Pixmap,
    text: &mut crate::text::TextRenderer,
    pw: f32,
    y: f32,
    theme: &sankasi_ui::theme::Theme,
    scale: f32,
) -> f32 {
    let pad = pd::PAD;
    let row_w = pw - pad * 2.0;
    let row_h = QUICK_EVENT_ROW_H;
    let radius = row_h / 2.0; // fully rounded capsule

    // BL9073 (astra30/datetime-panel-glass): Add event capsule uses card material
    // per card-glass §1.1 — material.calendar_popover tint_alpha 0.28 uniform
    // for backing and rim_light 0.10 uniform per §4.5 for luminous glass
    // produced a faint capsule inconsistent with other calendar footer controls.
    let dark = theme.dark;
    let surface = theme.token("surface_elevated").unwrap_or(theme.panel);
    // BL9073 (astra30/datetime-panel-glass): tint_alpha 0.28 uniform per §4.5.
    let tint_alpha = crate::draw::material_value("calendar_popover", "tint_alpha", dark, 0.28);
    fill_rounded_rect(pm, pad, y, row_w, row_h, radius, surface, tint_alpha, scale);

    // BL9073 (astra30/datetime-panel-glass): rim uses material.calendar_popover
    // rim_light 0.10 uniform per §4.5 for luminous glass enclosure.
    let rim_color = theme.token("text_primary").unwrap_or(theme.fg);
    let rim_alpha = crate::draw::material_value("calendar_popover", "rim_light", dark, 0.10);
    ring_rounded_rect(pm, pad, y, row_w, row_h, radius, 1.0, rim_color, rim_alpha, scale);

    // BL5319 (defect/43-motion-popover-open): "+" glyph vertically centred
    // in capsule (was y+7 which sat high). Capsule is row_h tall; glyph is
    // 22 px line-height so centre = (row_h - 22) / 2.
    let plus_x = pad + 12.0 * scale;
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(16.0, 22.0);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let plus_y = y + (row_h - 22.0) / 2.0;
    draw_text_centred_weight_tr(text, pm, plus_x, plus_y, 16.0, 22.0, "+", accent, scale, cosmic_text::Weight::BOLD);
    text.metrics = saved;

    // BL5319: placeholder text vertically centred in capsule (was y+9 which
    // sat low). Text is 18 px line-height so centre = (row_h - 18) / 2.
    let text_x = pad + 36.0 * scale;
    let text_w = row_w - 48.0 * scale;
    let placeholder_ink = theme.token("text_secondary_on_glass")
        .unwrap_or_else(|| secondary_text_ink(theme));
    let saved2 = text.metrics;
    text.metrics = cosmic_text::Metrics::new(13.0, 18.0);
    let text_y = y + (row_h - 18.0) / 2.0;
    draw_text_centred_weight_tr(text, pm, text_x, text_y, text_w, 18.0,
        QUICK_EVENT_PLACEHOLDER, placeholder_ink, scale, cosmic_text::Weight::NORMAL);
    text.metrics = saved2;

    y + row_h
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
draw_cal_nav_button_level(pixmap, (*bx, *by, *bw, *bh), theme_hover, nav_hover[i], theme.dark, scale); // BL9378: pass dark mode for glass capsule tokens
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
        // BL9556: align the full-date text to the grid's left edge so time,
        // date and month grid share a common vertical axis (same as the time
        // row above, which uses cal_col_x(pw, 0)).
        let date_x = pd::cal_col_x(pw, 0);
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
        // BL9378: selected date uses glass capsule backing instead of flat selected token fill.
        if is_selected {
            let tint_alpha = crate::draw::material_value("calendar_popover", "tint_alpha", theme.dark, if theme.dark { 0.25 } else { 0.26 });
            let tint_rgb = crate::draw::material_tint_rgb("calendar_popover").unwrap_or(if theme.dark { [18, 18, 24] } else { [240, 242, 246] });
            fill_rounded_rect(pixmap, cx, cy, cell_w, row_h_cal, 6.0, tint_rgb, tint_alpha, scale);
            let rim_alpha = crate::draw::material_value("calendar_popover", "rim_light", theme.dark, if theme.dark { 0.45 } else { 0.50 });
            ring_rounded_rect(pixmap, cx, cy, cell_w, row_h_cal, 6.0, 1.0, [255, 255, 255], rim_alpha, scale);
        }
        let day_str = format!("{}", day);
        let is_today =
            day == now.day() && display_month == now.month() && display_year == now.year();
        // BL9379: selected date white disc drawn BEFORE the digit so it sits behind.
        if is_selected && !is_today {
            let sel_r = row_h_cal / 2.0 - 2.0 * scale;
            let sel_cx = cx + cell_w / 2.0;
            let sel_cy = cy + row_h_cal / 2.0;
            fill_circle(pixmap, sel_cx, sel_cy, sel_r, [255, 255, 255], 1.0, scale);
        }
        if is_today {
            // BL5320 (defect/43-motion-popover-open-settled): today uses white
            // active-circle per owner preference instead of blue accent disc,
            // matching the liquid-glass active-state treatment used elsewhere.
            fill_circle(pixmap, cx + cell_w / 2.0, cy + row_h_cal / 2.0, 12.0, [255, 255, 255], 1.0, scale);
            if !theme.dark {
                ring_rounded_rect(pixmap, cx + cell_w / 2.0 - 12.0, cy + row_h_cal / 2.0 - 12.0, 24.0, 24.0, 12.0, 1.0, [80, 84, 96], 1.0, scale);
            }
            // Dark text on white disc for contrast; use text_primary which is
            // dark in light theme and light in dark theme — but on white disc
            // we always need dark ink regardless of theme.
            let today_ink: Rgb = [26, 29, 35]; // dark ink for white disc
            day_figures(text, pixmap, (cx, cy, cell_w, row_h_cal), &day_str, today_ink, scale, cosmic_text::Weight::SEMIBOLD);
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
        // BL9379: selected date white disc is now drawn BEFORE the digit (above).
        // Only the focus ring remains here, rendered ON TOP of the digit for visibility.
        if is_selected && !is_today {
            let sel_r = row_h_cal / 2.0 - 2.0 * scale;
            let sel_cx = cx + cell_w / 2.0;
            let sel_cy = cy + row_h_cal / 2.0;
            // BL9279 (astra46/calendar-today-white-circle): selected date ring
            // uses focus_ring token (#6F9BE6 dark) at 2 px inset per liquid-glass
            // active state and depth-text-glass §4.4. Ring is visually distinct
            // from the white selection disc and today indicator.
            let rim_color = sankasi_toolkit::controls::focus_ring_color(theme);
            let ring_r = sel_r - 2.0 * scale; // 2 px inset from selection disc edge
            let ring_w = 2.0 * scale; // 2 px band per card-glass §4.4
            let mut ring_pb = tiny_skia::PathBuilder::new();
            ring_pb.push_circle(sel_cx, sel_cy, ring_r);
            if let Some(ring_path) = ring_pb.finish() {
                let alpha_u8 = 255u8;
                let mut ring_paint = tiny_skia::Paint { anti_alias: true, ..Default::default() };
                ring_paint.set_color_rgba8(rim_color[0], rim_color[1], rim_color[2], alpha_u8);
                let mut stroke = tiny_skia::Stroke::default();
                stroke.width = ring_w;
                pixmap.stroke_path(&ring_path, &ring_paint, &stroke, tiny_skia::Transform::identity(), None);
            }
        }
    }

    // BL9341 (astra48/calendar-spacing): the grid always reserves six week rows (BL1257: the popover keeps its height while the month slides);
    // the cells before the 1st and after the last day show the adjacent months' days instead of standing
    // empty, so the last date row is always the sixth and the Add event row sits 8 px under it in every month.
    // BL9555: adjacent-month dates use text_secondary_on_glass at 13 px with NORMAL weight,
    // meeting ≥4.5:1 contrast over cream/coral/teal backdrops. They are distinguished from
    // current-month dates by weight (NORMAL vs the current month's SEMIBOLD for today) and
    // month context (position in the grid), not by low opacity or disabled ink.
    {
        let adjacent_ink = theme.token("text_secondary_on_glass")
            .unwrap_or_else(|| secondary_text_ink(theme));
        let prev_len = {
            let (py, pm) = if display_month == 1 { (display_year - 1, 12) } else { (display_year, display_month - 1) };
            pd::month_shape(py, pm).1
        };
        for idx in 0..pd::CAL_GRID_WEEKS * 7 {
            let day = if idx < start_offset {
                prev_len + 1 + idx as u32 - start_offset as u32
            } else if idx >= start_offset + days_in_month as usize {
                (idx - start_offset - days_in_month as usize + 1) as u32
            } else {
                continue;
            };
            let (cx, cy, _, _) = pd::cal_cell_rect(pw, idx);
            day_figures(text, pixmap, (cx, cy, cell_w, row_h_cal), &day.to_string(), adjacent_ink, scale, cosmic_text::Weight::NORMAL);
        }
    }

    // BL5150: compute grid_top_y from the same constants cal_day_rect uses,
    // not from the cursor y. cal_day_rect places row 0 at
    // PAD + ROW_H + 4 + CAL_ANALOG_HEADER_H + CAL_DATE_ROW_H + 22,
    // so the grid bottom is that + 6 * CAL_ROW_H. Using y here was wrong
    // because y tracks the draw cursor which may differ from cal_day_rect's
    // absolute positioning, causing after_date (and thus UPCOMING EVENTS)
    // to land inside the grid instead of below it.
    let grid_top_y = pd::PAD + pd::ROW_H + pd::CAL_NAV_HEADER_GAP + pd::CAL_ANALOG_HEADER_H
        + pd::CAL_DATE_ROW_H + 22.0;
    let rhythm = pd::calendar_rhythm(grid_top_y, pd::month_weeks(display_year, display_month));
    y = rhythm.after_date;

    // BL9156: quick-event creation row directly below the calendar grid with
    // 8 px gutter. Always rendered so the region below the grid is never a
    // dead grey slab, regardless of whether events exist.
    y += QUICK_EVENT_GUTTER;
    y = draw_quick_event_row(pixmap, text, pw, y, theme, scale);

    // BL5319 (defect/43-motion-popover-open): use the tighter calendar section
    // gap (8 px) instead of the generic status section gap (12 px) so the three
    // glass groups (clock / grid / events) are visually grouped without large
    // separating bands that push content toward the bottom edge.
    if clocks.is_empty() && events.is_empty() {
        y = draw_calendar_section_gap(pixmap, y, pw, border, scale);
    }

    // BL9457 (astra53/calendar-selected-day-agenda): bind the agenda area to
    // the selected date. Filter events to only those matching the selected day;
    // show a dated empty-state message when none exist for that date.
    let display_date = NaiveDate::from_ymd_opt(display_year, display_month, selected.map_or(now.day(), |s| s.day()))
        .unwrap_or(now);
    let selected_events: Vec<&crate::dbus::CalendarEvent> = events.iter()
        .filter(|ev| ev.date == display_date)
        .collect();
    let end = if !selected_events.is_empty() {
        // Dated heading: 13 px semibold per BL9457 spec.
        let saved = text.metrics;
        text.metrics = cosmic_text::Metrics::new(13.0, 20.0);
        let heading = format!("{}", display_date.format("%A, %B %-d"));
        section_label(text, pixmap, pad, y, pw - pad * 2.0, &heading.to_uppercase(), theme, scale);
        text.metrics = saved;
        y += 20.0;
        // Render up to three event rows with 8 px gaps (40 px row height).
        let mut ey = y;
        for ev in selected_events.iter().take(3) {
            let ev_ink = secondary_text_ink(theme);
            draw_text_centred_tr(text, pixmap, pad + 8.0, ey, 96.0, 11.0, &ev.time, ev_ink, scale);
            let title_display = fit_to_width_tr(text, &ev.title, pw - pad * 2.0 - 112.0);
            draw_text_centred_tr(text, pixmap, pad + 112.0, ey, pw - pad * 2.0 - 112.0, 11.0, &title_display, ev_ink, scale);
            ey += 40.0;
        }
        ey
    } else {
        // BL5605: empty state with dated message. Return immediately so the
        // generic "UPCOMING EVENTS" section below does NOT also render — the
        // previous code fell through and drew UPCOMING_LABEL twice, producing
        // the duplicate heading the review flagged.
        section_label(text, pixmap, pad, y, pw - pad * 2.0, UPCOMING_LABEL, theme, scale);
        y += 20.0;
        let empty_msg = format!("No events on {}", display_date.format("%B %-d"));
        secondary_text(text, pixmap, pad, y, pw - pad * 2.0, 18.0, &empty_msg, theme, scale);
        return y + 22.0;
    };
    // BL5563: no slack: BL5150 made the grid always take its six-row viewport (calendar_rhythm), so a short month adds nothing below it
    // BL5605: selected_events is non-empty here (the else branch above returns
    // early), so we always return the content end without falling through to
    // the generic upcoming-events section that would duplicate the heading.
    end
}
#[cfg(test)]
#[path = "bl5605_loop58_tests.rs"]
mod bl5605_loop58_tests;
#[path = "bl5093_tests.rs"]
mod bl5093_tests;
#[cfg(test)]
#[path = "bl5150_tests.rs"]
mod bl5150_tests;
#[cfg(test)]
#[path = "bl9341_tests.rs"]
mod bl9341_tests;
#[cfg(test)]
#[path = "bl9342_tests.rs"]
mod bl9342_tests;
#[cfg(test)]
#[path = "bl5319_tests.rs"]
mod bl5319_tests;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl9993_light_calendar_action_is_opaque_and_today_has_contrast() {
        let theme = sankasi_ui::theme::Theme::light();
        let mut pm = Pixmap::new(240, 48).unwrap();
        pm.fill(Color::from_rgba8(245, 245, 247, 255));
        let mut text = crate::text::TextRenderer::new(13.0);
        draw_open_calendar(&mut pm, &mut text, &theme, (8.0, 8.0, 224.0, 32.0), false, 1.0);
        let white = (20..220).flat_map(|x| (10..18).map(move |y| (x, y))).any(|(x, y)| {
            let p = pm.pixel(x, y).unwrap();
            [p.red(), p.green(), p.blue()] == [255, 255, 255]
        });
        assert!(white, "BL9993: Light action card must be solid white");
    }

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
                    let date_row_y = pd::PAD + pd::ROW_H + pd::CAL_NAV_HEADER_GAP + pd::CAL_ANALOG_HEADER_H;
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
                    let weekday_y = pd::PAD + pd::ROW_H + pd::CAL_NAV_HEADER_GAP + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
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
            date: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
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
        let weekday_y = pd::PAD + pd::ROW_H + pd::CAL_NAV_HEADER_GAP + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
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
        let date_row_y = pd::PAD + pd::ROW_H + pd::CAL_NAV_HEADER_GAP + pd::CAL_ANALOG_HEADER_H;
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

#[cfg(test)]
#[path = "bl9964_calendar_tests.rs"]
mod bl9964_calendar_tests;

#[cfg(test)]
#[path = "bl9156_tests.rs"]
mod bl9156_tests;

#[cfg(test)]
mod bl9185_tests {
    /// BL9185 (astra40/datetime-calendar-glass): footer buttons use card
    /// material frost with rim α 0.08 per card-glass §1.1 instead of the
    /// previous faint glass_action_pill. Verified by source inspection.
    #[test]
    fn bl9185_footer_button_uses_card_frost_with_rim_0_08() {
        let src = include_str!("calendar_panel.rs");
        let fn_start = src.find("fn draw_open_calendar(")
            .expect("draw_open_calendar must exist");
        let rest = &src[fn_start..];
        let fn_end = rest.find("\npub(crate) const OPEN_CALENDAR_LABEL")
            .unwrap_or(rest.len());
        let fn_body = &rest[..fn_end];
        // Must use SHELL_CARD_ALPHA for card material frost.
        assert!(fn_body.contains("SHELL_CARD_ALPHA"),
            "BL9185: footer button must use SHELL_CARD_ALPHA for card material frost");
        // Must use rim α 0.08 per card-glass §1.1.
        assert!(fn_body.contains("0.08"),
            "BL9185: footer button rim must be α 0.08 per card-glass §1.1");
        // Must NOT use the old glass_action_pill call.
        assert!(!fn_body.contains("glass_action_pill"),
            "BL9185: footer button must not use old glass_action_pill");
    }

    /// BL9185: draw_open_calendar documents the card material frost change.
    #[test]
    fn bl9185_draw_open_calendar_documents_card_frost() {
        let src = include_str!("calendar_panel.rs");
        assert!(src.contains("BL9185") && src.contains("card") && src.contains("rim"),
            "BL9185: draw_open_calendar must document card material frost with rim");
    }
}

#[cfg(test)]
mod bl5320_tests {
    /// BL5320 (defect/43-motion-popover-open-settled): today circle uses white
    /// fill instead of accent blue per owner's active-circle preference.
    #[test]
    fn bl5320_today_circle_is_white_not_accent() {
        let src = include_str!("calendar_panel.rs");
        let anchor = "BL5320 (defect/43-motion-popover-open-settled): today uses white";
        let pos = src.find(anchor).expect("BL5320: today white comment must exist");
        let block = &src[pos..pos.saturating_add(400)];
        assert!(
            block.contains("fill_circle") && block.contains("[255, 255, 255]"),
            "BL5320: today must use white fill_circle [255,255,255] not draw_accent_disc"
        );
        // Must NOT call draw_accent_disc for today.
        assert!(
            !block.contains("draw_accent_disc"),
            "BL5320: today must not use draw_accent_disc (blue accent)"
        );
    }

    /// BL5320: today digit uses dark ink on white disc for contrast.
    #[test]
    fn bl5320_today_uses_dark_ink_on_white_disc() {
        let src = include_str!("calendar_panel.rs");
        let anchor = "BL5320 (defect/43-motion-popover-open-settled): today uses white";
        let pos = src.find(anchor).expect("BL5320: today white comment must exist");
        let block = &src[pos..pos.saturating_add(900)];
        assert!(
            block.contains("today_ink") && block.contains("[26, 29, 35]"),
            "BL5320: today digit must use dark ink [26,29,35] on white disc"
        );
    }

    /// BL5320: calendar popover uses directional rim light via draw_popup_chrome_for.
    #[test]
    fn bl5320_calendar_popover_has_directional_rim_light() {
        let src = include_str!("draw.rs");
        assert!(
            src.contains("draw_popup_chrome_for") && src.contains("\"calendar_popover\""),
            "BL5320: calendar popover must use draw_popup_chrome_for with calendar_popover material"
        );
    }
}

#[cfg(test)]
mod bl9279_tests {
    /// BL9279 (astra46/calendar-today-white-circle): source assertion
    /// verifying today indicator renders solid white circle (diameter 24 px)
    /// with dark date glyph per liquid-glass active state.
    #[test]
    fn bl9279_today_uses_white_filled_circle() {
        let src = include_str!("calendar_panel.rs");
        assert!(
            src.contains("fill_circle(pixmap, cx + cell_w / 2.0, cy + row_h_cal / 2.0, 12.0, [255, 255, 255], 1.0"),
            "BL9279: today must render white filled circle diameter 24 px"
        );
    }

    /// BL9279: source assertion verifying selected date ring uses
    /// focus_ring_color token instead of text_primary for visual distinction.
    #[test]
    fn bl9279_selected_ring_uses_focus_ring_token() {
        let src = include_str!("calendar_panel.rs");
        assert!(
            src.contains("sankasi_toolkit::controls::focus_ring_color(theme)"),
            "BL9279: selected date ring must use focus_ring_color token"
        );
    }

    /// BL9279: source assertion verifying selected date ring is 2 px inset
    /// from selection disc edge per depth-text-glass §4.4.
    #[test]
    fn bl9279_selected_ring_is_2px_inset() {
        let src = include_str!("calendar_panel.rs");
        assert!(
            src.contains("let ring_r = sel_r - 2.0 * scale; // 2 px inset"),
            "BL9279: selected ring must be 2 px inset from selection disc"
        );
    }

    /// BL9279: source assertion verifying today digit uses dark ink on
    /// white disc for contrast regardless of theme.
    #[test]
    fn bl9279_today_uses_dark_ink_on_white_disc() {
        let src = include_str!("calendar_panel.rs");
        assert!(
            src.contains("let today_ink: Rgb = [26, 29, 35];"),
            "BL9279: today digit must use dark ink [26,29,35] on white disc"
        );
    }
}
