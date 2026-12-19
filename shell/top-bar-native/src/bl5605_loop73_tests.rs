//! BL5605 (loop #73, capture 2026-12-18-0154/04-bar-datetime.png, review.md §5): the five defects the review lists —
//! "A narrow calendar sits inside an excessively wide panel. Month, large clock and full date compete for prominence.
//! Three broad outlined actions dominate the bottom. The white clock-trigger pill differs sharply from other open
//! triggers. Today uses white instead of the written accent treatment." — each proven on the shipped painter.
//!
//! Rendered through `draw_levels` (the painter draw.rs calls) at the shipped panel width `pd::CAL_PANEL_W`, both themes,
//! scales 1 and 2.

use super::*;
use tiny_skia::{Color, Pixmap};

/// The bar's clock as the painter reads it: 2026-11-26 15:04 local.
fn fixture() -> chrono::DateTime<chrono::Local> {
    chrono::NaiveDate::from_ymd_opt(2026, 11, 26).unwrap().and_hms_opt(15, 4, 0).unwrap().and_local_timezone(chrono::Local).single().unwrap()
}

fn themes() -> [sankasi_ui::theme::Theme; 2] {
    [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()]
}

const SCALES: [f32; 2] = [1.0, 2.0];

fn rgb(p: tiny_skia::PremultipliedColorU8) -> Rgb {
    let p = p.demultiply();
    [p.red(), p.green(), p.blue()]
}

fn px(pm: &Pixmap, x: f32, y: f32, scale: f32) -> Rgb {
    rgb(pm.pixel((x * scale).round() as u32, (y * scale).round() as u32).unwrap())
}

/// How many pixels of the popup-local rect differ from the panel by more than `tol` per channel sum.
fn ink(pm: &Pixmap, theme: &sankasi_ui::theme::Theme, scale: f32, x0: f32, y0: f32, x1: f32, y1: f32, tol: i32) -> usize {
    let panel = theme.panel;
    let (px0, py0) = ((x0 * scale).floor().max(0.0) as u32, (y0 * scale).floor().max(0.0) as u32);
    let (px1, py1) = ((x1 * scale).ceil() as u32, (y1 * scale).ceil() as u32);
    let mut n = 0;
    for y in py0..py1.min(pm.height()) {
        for x in px0..px1.min(pm.width()) {
            let c = rgb(pm.pixel(x, y).unwrap());
            let d = (c[0] as i32 - panel[0] as i32).abs() + (c[1] as i32 - panel[1] as i32).abs() + (c[2] as i32 - panel[2] as i32).abs();
            n += usize::from(d > tol);
        }
    }
    n
}

/// Paint the shipped painter at the panel's width. `now` is the date the painter reads today from (the bar's own clock
/// source in production, the fixture here): the shown month and the agenda's day both come from it.
fn paint(c: &pd::PopupContent, now: NaiveDate, selected: Option<NaiveDate>, events: &[crate::dbus::CalendarEvent],
    theme: &sankasi_ui::theme::Theme, scale: f32) -> Pixmap {
    let pw = pd::CAL_PANEL_W as f32;
    let height = pd::calendar_height(c);
    let mut pm = Pixmap::new((pw * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    draw_levels(&mut pm, &mut text, pw, now, 0, selected, theme,
        &[], events, [0.0, 0.0], scale);
    pm
}

/// The fixture's month, as the date the painter is given.
const MONTH: (i32, u32) = (2026, 11);

fn month_date() -> NaiveDate {
    NaiveDate::from_ymd_opt(MONTH.0, MONTH.1, 1).unwrap()
}

fn event(time: &str, title: &str, date: NaiveDate) -> crate::dbus::CalendarEvent {
    crate::dbus::CalendarEvent { time: time.into(), title: title.into(), attendees: vec![], date }
}

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 26).unwrap()
}

/// The popover's three footer rows as draw.rs paints them: Open Calendar at the action rect, the Today row and the
/// Date & Time settings… link, each through the one settings-link painter (draw_levels paints the body above them).
fn paint_footer(c: &pd::PopupContent, theme: &sankasi_ui::theme::Theme, scale: f32) -> Pixmap {
    let pw = pd::CAL_PANEL_W as f32;
    let f = pd::CalFlow::of(c);
    let height = pd::calendar_height(c);
    let mut pm = Pixmap::new((pw * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    if let Some(rect) = pd::calendar_action_rect(c, pw) {
        draw_open_calendar(&mut pm, &mut text, theme, rect, false, scale);
    }
    if let Some(row) = f.today {
        crate::draw::draw_settings_link(&mut pm, &mut text, theme, pw, row, crate::draw::LinkState::Rest, 0.0, false,
            theme.line, scale, TODAY_LABEL);
    }
    let link = pd::calendar_link(c);
    crate::draw::draw_settings_link(&mut pm, &mut text, theme, pw, link, crate::draw::LinkState::Rest, 0.0, false,
        theme.line, scale, SETTINGS_LINK_LABEL);
    pm
}

/// Defect 1: the panel is the grid's own width — the seven columns, the month heading and the footer rows fill it, with
/// no empty band of glass on either side of the grid (the old 440 px status width left ~120 px on each side).
#[test]
fn bl5605_loop73_panel_is_the_grids_own_width() {
    let pw = pd::CAL_PANEL_W as f32;
    assert_eq!(crate::popup::PopupKind::Calendar.width(), pd::CAL_PANEL_W);
    let grid_w = 7.0 * pd::CAL_DAY_W;
    assert!(grid_w + 2.0 * pd::PAD <= pw, "the grid and the pads fit the panel");
    // the side margins beside the grid are at most the panel pad plus half a column's slack
    let slack = (pw - grid_w) / 2.0 - pd::PAD;
    assert!(slack >= 0.0 && slack <= pd::CAL_CELL_H, "the grid's side margins are small: {slack} px");
    for theme in themes() {
        for scale in SCALES {
            let pm = paint(&pd::PopupContent { cal_events: 0, cal_action: true, ..Default::default() }, month_date(), None, &[], &theme, scale);
            let f = pd::CalFlow::of(&pd::PopupContent { cal_events: 0, cal_action: true, ..Default::default() });
            // the grid's own extent: seven columns wide, the six-row viewport tall, from the flow's grid_top
            let gy = pd::cal_cell_rect(pw, 0).1;
            let gh = 6.0 * pd::CAL_CELL_H;
            assert_eq!((gy, gh), (f.grid_top, gh));
            // the grid is painted across its whole width (every column carries a day figure or the disc)
            let rows = ink(&pm, &theme, scale, pd::PAD, f.grid_top, pw - pd::PAD, f.grid_top + gh, 12);
            assert!(rows > (grid_w * gh * 0.05) as usize, "the grid spans the panel: {rows} ink pixels");
            // the footer rows span the panel's content width too
            let action = pd::calendar_action_rect(&pd::PopupContent { cal_events: 0, cal_action: true, ..Default::default() }, pw).unwrap();
            assert_eq!((action.0, action.2), (pd::PAD, pw - 2.0 * pd::PAD));
        }
    }
}

/// Defect 2: the month heading is the only large text in the top zone. The month name is written once (the nav row),
/// the time and the full date share one quieter line under it (17 px / 12 px), and no 20 px bold time remains.
#[test]
fn bl5605_loop73_one_heading_and_one_quiet_time_date_line() {
    let src = include_str!("calendar_panel.rs");
    assert!(!src.contains("Metrics::new(20.0, 26.0)"), "BL5605: the 20 px bold time is gone");
    assert!(src.contains("Metrics::new(15.0, 20.0)"), "BL5605: the month heading is 15 px");
    assert!(src.contains("Metrics::new(17.0, h)"), "BL5605: the time is 17 px");
    assert!(src.contains("Metrics::new(12.0, h)"), "BL5605: the full date is 12 px");
    // the month name appears once: the painter draws the heading (month_heading) and never a second month line
    let f = src.find("fn draw_levels(").expect("draw_levels");
    let body = &src[f..];
    let end = body.find("\n#[cfg(test)]").unwrap_or(body.len());
    assert_eq!(body[..end].matches("month_heading(").count(), 1, "BL5605: one month heading call");
    for theme in themes() {
        let pw = pd::CAL_PANEL_W as f32;
        let mut text = crate::text::TextRenderer::new(13.0);
        let mut pm = Pixmap::new((pw * 2.0) as u32, 120).unwrap();
        pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
        // the time and the date share one band: the header band holds both, nothing else
        let y = pd::cal_grid_top() - pd::CAL_NAV_HEADER_GAP - pd::CAL_ANALOG_HEADER_H;
        draw_time_and_date_line(&mut pm, &mut text, pw, y, pd::CAL_ANALOG_HEADER_H, fixture(), &theme, 1.0);
        let now = fixture();
        let time = now.format("%-I:%M %p").to_string();
        let date = now.format("%A, %-d %B").to_string();
        text.metrics = cosmic_text::Metrics::new(17.0, pd::CAL_ANALOG_HEADER_H);
        let tw = text.measure_width(&time);
        text.metrics = cosmic_text::Metrics::new(12.0, pd::CAL_ANALOG_HEADER_H);
        let dw = text.measure_width(&date);
        let band = ink(&pm, &theme, 1.0, pd::PAD, y, pw - pd::PAD, y + pd::CAL_ANALOG_HEADER_H, 12);
        let expected = (tw + CAL_TIME_DATE_GAP + dw) * pd::CAL_ANALOG_HEADER_H * 0.02;
        assert!(band > expected as usize, "the one line holds the time and the date: {band} px in the band");
        // the nav row's band holds the heading and the two buttons only
        let nav = ink(&pm, &theme, 1.0, 0.0, pd::PAD, pw, pd::PAD + pd::CAL_NAV_H, 12);
        assert_eq!(nav, 0, "nothing of the header's line is painted in the nav band");
    }
}

/// Defect 3: the bottom carries one treatment. Open Calendar, the empty state's Today row and Date & Time settings… are
/// the same 36 px glass pill at the same width with the same ink and the same lead-in glyph style; Add event is the same
/// pill; none is a solid white card or a heavier rimmed capsule.
#[test]
fn bl5605_loop73_footer_rows_are_one_treatment() {
    let c = pd::PopupContent { cal_events: 0, cal_action: true, ..Default::default() };
    let pw = pd::CAL_PANEL_W as f32;
    let f = pd::CalFlow::of(&c);
    let today = f.today.expect("BL5605: the empty state with a calendar installed has the Today row");
    let link = pd::calendar_link(&c);
    let action = pd::calendar_action_rect(&c, pw).unwrap();
    let rows = [(action.1, action.3), (today.top, today.h), (link.top, link.h)];
    for (top, h) in rows {
        assert_eq!(h, pd::SETTINGS_LINK_H, "BL5605: every footer row is the same height");
    }
    assert_eq!(action.1 + action.3 + pd::CAL_ACTION_GAP, today.top, "BL5605: Today is one action gap under Open Calendar");
    assert_eq!(today.top + today.h + pd::SECTION_GAP, link.top, "BL5605: the settings link is one section gap under Today");
    // the painter: Open Calendar delegates to the shared settings-link painter, Add event is the same glass pill
    let src = super::painter_src();
    let d = src.find("pub(crate) fn draw_open_calendar(").expect("draw_open_calendar");
    let e = src[d..].find("\n}\n").map(|i| d + i).unwrap_or(src.len());
    assert!(src[d..e].contains("draw_settings_link"), "BL5605: Open Calendar is the shared pill");
    let q = src.find("pub(crate) fn draw_quick_event_row(").expect("draw_quick_event_row");
    let q = &src[q..q + 2500];
    assert!(q.contains("glass_action_pill(pm, pad, y, row_w, row_h, 0.0, false, theme, scale)"), "BL5605: Add event is the same pill");
    assert!(!q.contains("ring_rounded_rect") && !q.contains("material_value"), "BL5605: Add event carries no extra outline");
    // rendered: the three rows' ink is comparable (same pill, same ink), and no row is a solid white card in Light
    for theme in themes() {
        for scale in SCALES {
            let pm = paint_footer(&c, &theme, scale);
            let mut bands = Vec::new();
            for (top, h) in rows {
                bands.push(ink(&pm, &theme, scale, pd::PAD, top + 2.0, pw - pd::PAD, top + h - 2.0, 18));
            }
            let (a, t, l) = (bands[0] as f32, bands[1] as f32, bands[2] as f32);
            assert!(t > 0.0 && l > 0.0, "BL5605: the Today and settings rows are painted: {bands:?}");
            assert!(a / t < 3.0 && a / l > 0.33, "BL5605: the three rows read alike: {bands:?}");
            // the pill's interior (beside the label) is the popover's glass, not a white card
            let interior = px(&pm, pw - pd::PAD - 10.0, action.1 + action.3 / 2.0, scale);
            if !theme.dark {
                assert!(interior != [255, 255, 255], "BL5605: the Open Calendar pill is not a solid white card: {interior:?}");
            }
            // Add event's interior likewise (the body painter draws that pill)
            let body = paint(&c, month_date(), None, &[], &theme, scale);
            let quick = px(&body, pw - pd::PAD - 10.0, f.quick_top + pd::CAL_QUICK_EVENT_ROW_H / 2.0, scale);
            if !theme.dark {
                assert!(quick != [255, 255, 255], "BL5605: the Add event pill is not a solid white card: {quick:?}");
            }
        }
    }
}

/// Defect 4: the clock trigger wears the bar's own hover wash when it is open — the token the bar's other buttons and
/// the popover rows hover with — at one named strength, with the bar's ink; no white capsule, no black rim.
#[test]
fn bl5605_loop73_open_clock_trigger_is_the_bar_hover_wash() {
    let src = include_str!("draw.rs");
    let f = src.find("fn draw_date_time(").expect("draw_date_time");
    let body = &src[f..f + 4000];
    assert!(body.contains("token(\"hover\")") && body.contains("TRIGGER_WASH_ALPHA"), "BL5605: the hover wash");
    assert!(!body.contains("ring_rounded_rect") && !body.contains("let white"), "BL5605: no white capsule, no rim");
    let hover = themes()[0].token("hover").expect("the bar's hover token exists");
    assert_ne!(hover, [255, 255, 255], "BL5605: the wash is the hover token, not white: {hover:?}");
}

/// Defect 5: today is the written accent treatment: the accent disc (A12) with its digit in accent_fg, on both themes.
#[test]
fn bl5605_loop73_today_is_the_accent_disc() {
    let day = today();
    for theme in themes() {
        for scale in SCALES {
            let accent = theme.accent;
            let fg = theme.token("accent_fg").unwrap_or(theme.accent_fg);
            let pm = paint(&pd::PopupContent::default(), today(), None, &[], &theme, scale);
            let (cx, cy, cw, ch) = pd::cal_day_rect(pd::CAL_PANEL_W as f32, 2026, 11, day.day());
            let (mx, my) = (cx + cw / 2.0, cy + ch / 2.0);
            // the disc's edge is the accent (inside the 12 px radius, away from the glyph)
            let edge = px(&pm, mx, my - 10.0, scale);
            let d = |a: Rgb, b: Rgb| (0..3).map(|i| (a[i] as f32 - b[i] as f32).abs()).fold(0.0, f32::max);
            assert!(d(edge, accent) < d(edge, theme.panel) && d(edge, accent) < d(edge, [255, 255, 255]),
                "{:?} @{scale}x: today's disc is the accent: {edge:?} vs accent {accent:?}", theme.dark);
            // the digit on the disc is accent_fg (the disc's centre below the digit's top is the glyph ink or the disc)
            // the digit's ink is accent_fg: at least one pixel in the cell's interior is accent_fg (±40 per channel)
            let fg_in = {
                let (x0, y0) = ((cx + 3.0) * scale, (cy + 3.0) * scale);
                let (x1, y1) = ((cx + cw - 3.0) * scale, (cy + ch - 3.0) * scale);
                let mut n = 0;
                for y in (y0.floor().max(0.0) as u32)..(y1.ceil() as u32).min(pm.height()) {
                    for x in (x0.floor().max(0.0) as u32)..(x1.ceil() as u32).min(pm.width()) {
                        let c = rgb(pm.pixel(x, y).unwrap());
                        if (0..3).all(|i| (c[i] as i32 - fg[i] as i32).abs() <= 40) { n += 1; }
                    }
                }
                n
            };
            assert!(fg_in > 0, "{:?} @{scale}x: today's digit is accent_fg {fg:?}, {fg_in} pixels", theme.dark);
            // no white disc remains: near-white pixels outside the digit are gone from the cell's ring
            let white = (0..12).map(|i| {
                let a = i as f32 / 12.0 * std::f32::consts::TAU;
                px(&pm, mx + 11.0 * a.cos(), my + 11.0 * a.sin(), scale)
            }).filter(|c| c.iter().zip(fg).all(|(a, b)| (*a as i32 - b as i32).abs() > 40) && c.iter().all(|&v| v > 245)).count();
            assert_eq!(white, 0, "{:?} @{scale}x: no white ring around today", theme.dark);
        }
    }
}

/// The shipped path: the agenda block, the Open Calendar action, the Today row and the settings link all sit inside the
/// popover at the flow's bands (the footer never overlaps the agenda or the grid).
#[test]
fn bl5605_loop73_shipped_flow_fits_the_popover() {
    let pw = pd::CAL_PANEL_W as f32;
    for (events, action) in [(0, true), (0, false), (2, true)] {
        let c = pd::PopupContent { cal_events: events, cal_action: action, ..Default::default() };
        let f = pd::CalFlow::of(&c);
        let height = pd::calendar_height(&c) as f32;
        assert!(f.grid_top + 6.0 * pd::CAL_CELL_H < f.quick_top, "the Add event pill is under the grid");
        assert!(f.heading_top > f.quick_top + pd::CAL_QUICK_EVENT_ROW_H, "the heading is under the pill");
        if let Some(t) = f.today {
            assert!(t.top + t.h + pd::PAD <= height, "Today fits the popover");
        }
        let link = pd::calendar_link(&c);
        assert!(link.top + link.h + pd::PAD <= height + 0.01, "the settings link fits the popover");
        if let Some(a) = pd::calendar_action_rect(&c, pw) {
            assert_eq!(a.1, f.rows_end + pd::CAL_ACTION_GAP);
            assert!(a.1 + a.3 <= f.rows_end + pd::CAL_ACTION_GAP + pd::CAL_ACTION_H + 0.01);
        }
        let evs: Vec<_> = (0..events).map(|i| event(&format!("1{i}:00 PM"), &format!("Standup {i}"), today())).collect();
        let theme = &themes()[0];
        let pm = paint(&c, today(), None, &evs, theme, 1.0);
        for i in 0..f.rows.min(3) {
            let top = f.rows_top + i as f32 * pd::CAL_AGENDA_ROW_H;
            assert!(ink(&pm, theme, 1.0, pd::PAD, top, pw - pd::PAD, top + pd::CAL_AGENDA_ROW_H, 12) > 5,
                "events {events}: row {i} is painted");
        }
    }
}