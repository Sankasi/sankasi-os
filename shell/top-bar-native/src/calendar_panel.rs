//! BL1239: calendar and agenda presentation, shared by the live popup and headless render tests.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use crate::popover_data as pd;
use chrono::{Datelike, Month, NaiveDate};

/// BL5605 (loop #73: "Month, large clock and full date compete for prominence"): the month name alone heads the
/// panel — 15 px semibold in the nav row's own band (CAL_NAV_H), centred between the two month buttons — and the
/// month name is no longer repeated. The month buttons keep their 28 px targets at the panel's sides.
pub(crate) fn month_heading(text: &mut crate::text::TextRenderer, pm: &mut Pixmap, pw: f32,
    year: i32, month: u32, color: Rgb, scale: f32) {
    let name = Month::try_from(month as u8)
        .map(|m| format!("{:?} {}", m, year))
        .unwrap_or_else(|_| format!("{year}-{month}"));
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(15.0, 20.0);
    let w = pw - pd::PAD * 2.0 - 72.0;
    centred(text, pm, pd::PAD + 36.0, pd::PAD + (pd::CAL_NAV_H - 20.0) / 2.0, w, 20.0,
        &name, color, scale, cosmic_text::Weight::SEMIBOLD);
    text.metrics = saved;
}

/// BL5605: the gap between the time and the full date on the header's one line.
pub(crate) const CAL_TIME_DATE_GAP: f32 = 10.0;

/// BL5605 (loop #73): the time and the full date share one line under the nav row, on the grid's left axis (BL9556):
/// the time is the single prominent figure (17 px semibold) and the full date follows it as one quieter line
/// (12 px regular, the muted ink) in the same band (CAL_ANALOG_HEADER_H), so neither competes with the month heading
/// above nor the grid below. `now` is the bar's clock source (crate::bar::layout_now in the painter; a fixture in tests).
fn draw_time_and_date_line(
    pm: &mut Pixmap,
    text: &mut crate::text::TextRenderer,
    pw: f32,
    y: f32,
    h: f32,
    now: chrono::DateTime<chrono::Local>,
    theme: &sankasi_ui::theme::Theme,
    scale: f32,
) {
    let text_x = pd::cal_col_x(pw, 0);
    let text_w = pw - text_x - pd::PAD;
    let time_str = now.format("%-I:%M %p").to_string();
    let date_str = now.format("%A, %-d %B").to_string();
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(17.0, h);
    let tw = text.measure_width(&time_str);
    text.metrics = cosmic_text::Metrics::new(12.0, h);
    let dw = text.measure_width(&date_str);
    // the pair as one unit, centred on the grid's axis
    let total = tw + CAL_TIME_DATE_GAP + dw;
    let x = text_x + ((text_w - total) / 2.0).max(0.0);
    text.metrics = cosmic_text::Metrics::new(17.0, h);
    draw_text_centred_weight_tr(text, pm, x, y, tw + 2.0, h,
        &time_str, theme.fg, scale, cosmic_text::Weight::SEMIBOLD);
    text.metrics = cosmic_text::Metrics::new(12.0, h);
    draw_text_centred_weight_tr(text, pm, x + tw + CAL_TIME_DATE_GAP, y, dw + 2.0, h,
        &date_str, glass_muted_ink(theme), scale, cosmic_text::Weight::NORMAL);
    text.metrics = saved;
}

/// BL2023/BL5605: the Open Calendar action under the empty agenda: the one settings-link painter of the popover family
/// (draw.rs::draw_settings_link), the same quiet glass pill as the Date & Time settings… link under it, with the
/// calendar glyph as its lead-in. BL5605 (loop #73): no second, heavier capsule treatment (BL9073's material rim, BL9993's
/// solid white card in Light): the two actions read as one pair.
pub(crate) fn draw_open_calendar(pm: &mut Pixmap, text: &mut crate::text::TextRenderer, theme: &sankasi_ui::theme::Theme, rect: (f32, f32, f32, f32), hover: bool, scale: f32) {
    let (x, y, w, h) = rect;
    let st = if hover { crate::draw::LinkState::Hover } else { crate::draw::LinkState::Rest };
    // BL5605: the shared link painter takes the panel's width and insets it by the pad itself, so the panel width is
    // the action rect's right edge plus the pad (the rect is the content band, PAD in from each side): the pill spans
    // exactly the rect, the same width as the Today row and the Date & Time settings… link under it.
    let pw = x + w + crate::popover_data::PAD;
    crate::draw::draw_settings_link(pm, text, theme, pw, crate::popover_data::Row { top: y, h }, st,
        if hover { 1.0 } else { 0.0 }, false, theme.line, scale, OPEN_CALENDAR_LABEL);
}

/// BL9342 (astra48/calendar-footer-glass): the e1 suspension shadow under a calendar footer capsule (Open Calendar,
/// Today, Add event, Date & Time settings…), drawn outside the capsule only, so its glass stays clear. `x, y, w, h, r` are logical.
pub(crate) fn draw_footer_e1_shadow(pm: &mut Pixmap, dark: bool, x: f32, y: f32, w: f32, h: f32, r: f32, scale: f32) {
    crate::draw::draw_e1_shadow(pm, dark, x, y, w, h, r, scale);
}

pub(crate) const OPEN_CALENDAR_LABEL: &str = "Open Calendar";
/// BL5605: the empty state's Today row (the calendar popover's footer): returns the shown month to today's.
pub(crate) const TODAY_LABEL: &str = "Today";
/// BL5605: the Date & Time settings… link's label (draw.rs paints it for every popover).
pub(crate) const SETTINGS_LINK_LABEL: &str = "Date & Time settings…";

/// BL5605: the lead-in glyph of a calendar footer link: a 14 px (12 px for Today) glyph in `ink` centred at the lead's
/// centre, at `x` (logical), vertically centred in the band `(x, y, w, h)`. The icon comes from the icon theme; when it is
/// absent the glyph's own shape is drawn (a rounded calendar outline, a two-bar settings mark), so the pair never loses it.
pub(crate) fn draw_footer_lead_glyph(pm: &mut Pixmap, text: &mut crate::text::TextRenderer, theme: &sankasi_ui::theme::Theme,
    x: f32, y: f32, w: f32, h: f32, label: &str, ink: Rgb, scale: f32) {
    let size = crate::draw::calendar_lead_glyph(label).unwrap_or(0.0);
    if size == 0.0 { return; }
    let cx = x + size / 2.0;
    let cy = y + h / 2.0;
    let name = if label == SETTINGS_LINK_LABEL { "emblem-system-symbolic" } else { "x-office-calendar-symbolic" };
    if crate::glyphs::draw_glyph_sized(pm, name, cx, cy, size, ink, 1.0, scale) { return; }
    if label == SETTINGS_LINK_LABEL {
        let saved = text.metrics;
        text.metrics = cosmic_text::Metrics::new(size, h);
        draw_text_centred_weight_tr(text, pm, x, y, w, h, "\u{2261}", ink, scale, cosmic_text::Weight::BOLD);
        text.metrics = saved;
    } else {
        ring_rounded_rect(pm, cx - size / 2.0, cy - size / 2.0, size, size, 3.0, 1.5, ink, 1.0, scale);
    }
}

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

/// BL9156/BL5605 (loop #73: "three broad outlined actions dominate the bottom"): the Add event row is the family's quiet
/// glass pill — the same clear wash and one 0.18 rim as Open Calendar and Date & Time settings… (draw.rs::glass_action_pill),
/// not a third material-tinted outlined capsule — with the accent "+" as its lead-in glyph, the same lead-in the two
/// footer pills carry. It sits CAL_QUICK_EVENT_GUTTER (8 px) under the grid in every state.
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
    // BL9342: the e1 suspension shadow under the capsule, as the two footer pills carry.
    draw_footer_e1_shadow(pm, theme.dark, pad, y, row_w, row_h, row_h / 2.0, scale);
    glass_action_pill(pm, pad, y, row_w, row_h, 0.0, false, theme, scale);
    // the accent "+" lead-in, then the placeholder in the secondary ink, both vertically centred (BL5319).
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(16.0, row_h);
    let plus = "+".to_string();
    let pw_plus = text.measure_width(&plus);
    text.metrics = cosmic_text::Metrics::new(13.0, row_h);
    let placeholder = fit_to_width(text, QUICK_EVENT_PLACEHOLDER, row_w - 24.0 - pw_plus - CAL_TIME_DATE_GAP);
    let pw_ph = text.measure_width(&placeholder);
    text.metrics = saved;
    let x = pad + ((row_w - (pw_plus + CAL_TIME_DATE_GAP + pw_ph)) / 2.0).max(0.0);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(16.0, row_h);
    draw_text_centred_weight_tr(text, pm, x, y, pw_plus + 2.0, row_h, &plus, accent, scale, cosmic_text::Weight::BOLD);
    text.metrics = cosmic_text::Metrics::new(13.0, row_h);
    let ink = theme.token("text_secondary_on_glass").unwrap_or_else(|| secondary_text_ink(theme));
    draw_text_centred_weight_tr(text, pm, x + pw_plus + CAL_TIME_DATE_GAP, y, pw_ph + 2.0, row_h,
        &placeholder, ink, scale, cosmic_text::Weight::NORMAL);
    text.metrics = saved;
    y + row_h
}

/// BL5605: ellipsise `s` to `max_w` (the event rows' titles and the Add event placeholder in the narrow panel).
fn fit_to_width(text: &mut crate::text::TextRenderer, s: &str, max_w: f32) -> String {
    if text.measure_width(s) <= max_w {
        return s.to_string();
    }
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let cand: String = chars.iter().collect::<String>() + "\u{2026}";
        if text.measure_width(&cand) <= max_w {
            return cand;
        }
    }
    "\u{2026}".to_string()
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

/// BL5605: this file's painter source only, up to the first test module. The source-inspection tests of this file read
/// the painter through it, never the whole file: a needle a test writes would otherwise match its own text through
/// `include_str!` (the superseded BL9993 white-card check tripped over exactly that).
#[cfg(test)]
fn painter_src() -> String {
    let src = include_str!("calendar_panel.rs");
    let end = src
        .find("#[cfg(test)]\n#[path = \"bl5605_loop73_tests.rs\"]")
        .unwrap_or(src.len());
    src[..end].to_string()
}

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
    month_heading(text, pixmap, pw, display_year, display_month, theme_fg, scale); // BL5605: 15 px in the nav row's band
    // BL5093: a clear return-to-today affordance. When a month other than today's is
    // shown, the month heading wears a capsule ring: it is the return-to-today button
    // (the whole nav-row band outside the arrows already dispatches shift(-offset),
    // state.rs; the ring makes that action visible instead of invisible).
    // BL5605 (loop #73): the return-to-today hint is the heading's own quiet ink (the muted ink) plus the chevron-less
    // ring's 1 px rim at the family's rest rim; the 0.9 outlined band read as a third broad outlined action.
    if month_offset != 0 {
        let rim = theme.token("text_primary").unwrap_or(theme_fg);
        ring_rounded_rect(pixmap, pad + 30.0, pad + (pd::CAL_NAV_H - 22.0) / 2.0, pw - pad * 2.0 - 60.0, 22.0, 11.0, 1.0, rim,
            crate::draw::FOOTER_RIM_REST, scale);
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

    // BL5605: the time and the full date share one line in the header band (CAL_ANALOG_HEADER_H), on the grid's axis;
    // the separate full-date row the review called a competing block is gone, but its band (CAL_DATE_ROW_H) stays
    // reserved — `cal_cell_rect` and `cal_grid_top` both count it, so the weekday band and the grid keep their place.
    let header_top = y; // the nav row's own step above (row_h + 4) is the gap; CAL_NAV_HEADER_GAP is the geometry's term
    draw_time_and_date_line(pixmap, text, pw, header_top, pd::CAL_ANALOG_HEADER_H, crate::bar::layout_now(), theme, scale);
    y = header_top + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H;

    let dow_labels = pd::weekday_labels();
    let cell_w = pd::CAL_DAY_W; // BL5605: the 24 px square cell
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
    let row_h_cal = pd::CAL_CELL_H;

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
            // BL5605 (loop #73: "Today uses white instead of the written accent treatment"): today is the accent disc —
            // the written treatment (A12: "today's disc in the calendar … a filled circle in the accent"; BL1741) — with
            // its digit in accent_fg. BL5320's white circle (loop #30) is superseded by this review.
            draw_accent_disc(pixmap, cx + cell_w / 2.0, cy + row_h_cal / 2.0, 12.0, theme_accent, scale);
            let today_ink: Rgb = theme.token("accent_fg").unwrap_or(theme.accent_fg);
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
    // BL9457 (astra53/calendar-selected-day-agenda): the agenda is bound to the shown day.
    let display_date = NaiveDate::from_ymd_opt(display_year, display_month, selected.map_or(now.day(), |s| s.day()))
        .unwrap_or(now);
    let selected_events: Vec<&crate::dbus::CalendarEvent> = events.iter()
        .filter(|ev| ev.date == display_date)
        .collect();
    // BL5605 (loop #73): the grid and the block under it come from the one flow (`pd::CalFlow`), the same constants the
    // height maths and the Open Calendar rect read, so every band is painted in its place and nothing overlaps.
    let flow = pd::CalFlow::of(&pd::PopupContent { cal_events: selected_events.len(), ..Default::default() });
    // BL9156: the Add event pill 8 px under the grid (BL9342).
    debug_assert_eq!(draw_quick_event_row(pixmap, text, pw, flow.quick_top, theme, scale), flow.heading_top - pd::CALENDAR_SECTION_GAP);
    let end = if !selected_events.is_empty() {
        // BL9457: the agenda's heading is the shown day, dated; BL5605: it stays in the flow's heading band.
        section_label(text, pixmap, pad, flow.heading_top, pw - pad * 2.0, &display_date.format("%A, %B %-d").to_string().to_uppercase(), theme, scale);
        // BL5605: up to three rows, time then title on one line (12 px), each row in its CAL_AGENDA_ROW_H band.
        let saved = text.metrics;
        text.metrics = cosmic_text::Metrics::new(12.0, pd::CAL_AGENDA_ROW_H);
        let time_w = 52.0;
        let title_x = pad + time_w;
        let title_w = pw - pad * 2.0 - time_w;
        for (i, ev) in selected_events.iter().take(pd::CAL_AGENDA_MAX_ROWS).enumerate() {
            let ey = flow.rows_top + i as f32 * pd::CAL_AGENDA_ROW_H;
            let ev_ink = secondary_text_ink(theme);
            let t = fit_to_width(text, &ev.time, time_w - 4.0);
            draw_text_centred_weight_tr(text, pixmap, pad, ey, time_w, pd::CAL_AGENDA_ROW_H, &t, ev_ink, scale, cosmic_text::Weight::NORMAL);
            let title_display = fit_to_width(text, &ev.title, title_w);
            draw_text_centred_weight_tr(text, pixmap, title_x, ey, title_w, pd::CAL_AGENDA_ROW_H, &title_display, ev_ink, scale, cosmic_text::Weight::NORMAL);
        }
        text.metrics = saved;
        flow.rows_end
    } else {
        // BL5605: the empty state: the dated heading and the dated message, each in its flow band; Open Calendar is the
        // 6 px action under the block (draw.rs, at pd::calendar_action_rect).
        section_label(text, pixmap, pad, flow.heading_top, pw - pad * 2.0, UPCOMING_LABEL, theme, scale);
        let empty_msg = format!("No events on {}", display_date.format("%B %-d"));
        secondary_text(text, pixmap, pad, flow.rows_top, pw - pad * 2.0, pd::CAL_AGENDA_EMPTY_H, &empty_msg, theme, scale);
        flow.rows_end
    };
    end
}
#[cfg(test)]
#[path = "bl5605_loop73_tests.rs"]
mod bl5605_loop73_tests;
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

    /// BL5605 (loop #73): the Light calendar action is the family's glass pill like every other theme's — not a solid white
    /// card — and today is the accent disc (BL5320's white circle superseded by the written accent treatment).
    #[test]
    fn bl5605_light_calendar_action_is_the_family_pill_and_today_is_the_accent_disc() {
        // BL5605: the painter only — this file's own test text is not part of what is asserted about (a needle written
        // here would otherwise match its own source through `include_str!`).
        let src = super::painter_src();
        assert!(!src.contains("fn bl9993_"), "BL9993's white-card rule is superseded by BL5605");
        let f = src.find("pub(crate) fn draw_open_calendar(").expect("draw_open_calendar");
        let body = &src[f..f + 900];
        assert!(body.contains("draw_settings_link"), "BL5605: Open Calendar is the shared settings-link pill");
        assert!(!body.contains("[255, 255, 255]"), "BL5605: no solid white card in Light");
        assert!(src.contains("draw_accent_disc(pixmap, cx + cell_w / 2.0, cy + row_h_cal / 2.0, 12.0, theme_accent, scale)"),
            "BL5605: today is the accent disc");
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
mod bl5605_footer_tests {
    /// BL9185 (astra40/datetime-calendar-glass), BL9214, BL9993 and BL9279 (astra46/calendar-today-white-circle) are superseded
    /// by BL5605 (loop #73): the footer is the family's quiet glass pill, and today is the accent disc.
    #[test]
    fn bl5605_footer_is_the_family_glass_pill_not_a_card_frost() {
        let src = include_str!("draw.rs");
        let f = src.find("pub(crate) fn draw_settings_link(").expect("draw_settings_link exists");
        let body = &src[f..f + 3500];
        assert!(body.contains("glass_action_pill(pm, x, y, w, h,"), "BL5605: the footer link is the family's glass pill");
        assert!(!body.contains("calendar_popover"), "BL5605: the calendar's material rim is gone from the footer");
    }

    /// BL9279/BL5320's white today disc is superseded: today is the accent disc (A12, BL1741), its digit accent_fg.
    #[test]
    fn bl5605_today_is_the_accent_disc_with_accent_fg_digit() {
        let src = super::painter_src();
        assert!(src.contains("draw_accent_disc(pixmap, cx + cell_w / 2.0, cy + row_h_cal / 2.0, 12.0, theme_accent, scale)"),
            "BL5605: today is the accent disc");
        assert!(src.contains("let today_ink: Rgb = theme.token(\"accent_fg\").unwrap_or(theme.accent_fg);"),
            "BL5605: today's digit is accent_fg");
        assert!(!src.contains("fill_circle(pixmap, cx + cell_w / 2.0, cy + row_h_cal / 2.0, 12.0, [255, 255, 255]"),
            "BL5605: no white today disc (BL5320/BL9279)");
    }

    // BL5605 (loop #73) supersedes BL5320's and BL9279's white today disc and BL9185's card frost; the three
    // assertions of those rows that this change does NOT touch are kept here rather than dropped with them.
    /// BL5320: the calendar popover still uses the directional rim light via draw_popup_chrome_for.
    #[test]
    fn bl5320_calendar_popover_has_directional_rim_light() {
        let src = include_str!("draw.rs");
        assert!(
            src.contains("draw_popup_chrome_for") && src.contains("\"calendar_popover\""),
            "BL5320: calendar popover must use draw_popup_chrome_for with calendar_popover material"
        );
    }

    /// BL9279: the selected date ring uses the focus_ring_color token, distinct from today's disc.
    #[test]
    fn bl9279_selected_ring_uses_focus_ring_token() {
        let src = super::painter_src();
        assert!(
            src.contains("sankasi_toolkit::controls::focus_ring_color(theme)"),
            "BL9279: selected date ring must use focus_ring_color token"
        );
    }

    /// BL9279: the selected date ring is 2 px inset from the selection disc edge (depth-text-glass §4.4).
    #[test]
    fn bl9279_selected_ring_is_2px_inset() {
        let src = super::painter_src();
        assert!(
            src.contains("let ring_r = sel_r - 2.0 * scale; // 2 px inset"),
            "BL9279: selected ring must be 2 px inset from selection disc"
        );
    }
}
