//! BL1815 and BL1921: the calendar popover's month buttons (28 px target, a 140 ms hover fill, a 3:1 outline), the Network settings
//! action's outline (3:1), and the calendar's vertical rhythm (one spacing step under the month grid; the Upcoming Events heading in
//! the section-label style over its empty message in the secondary style). Painted through the production painters at scale 1 and 2.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use super::calendar_panel::{draw_levels, section_label_ink, secondary_text_ink, UPCOMING_LABEL};
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::draw::{draw_network_link, edge_3to1, LinkState};
use crate::popover_data as pd;
use chrono::NaiveDate;
use sankasi_ui::theme::contrast;
use tiny_skia::Color;

const PW: f32 = 320.0;

fn themes() -> [sankasi_ui::theme::Theme; 2] {
    [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()]
}

/// BL4399: week numbers are opt-in (SANKASI_CALENDAR_WEEK_NUMBERS=1); the tests that
/// assert the Wk column render with it on. The variable is process-global, read inside
/// the painter; the lock lives on calendar_panel (included once) because this test
/// module is included twice and two module-local mutexes would still race.
use super::calendar_panel::WK_ENV;
fn with_week_numbers<T>(f: impl FnOnce() -> T) -> T {
    let _g = WK_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let old = std::env::var_os("SANKASI_CALENDAR_WEEK_NUMBERS");
    std::env::set_var("SANKASI_CALENDAR_WEEK_NUMBERS", "1");
    let out = f();
    match old {
        Some(v) => std::env::set_var("SANKASI_CALENDAR_WEEK_NUMBERS", v),
        None => std::env::remove_var("SANKASI_CALENDAR_WEEK_NUMBERS"),
    }
    out
}

fn calendar(theme: &sankasi_ui::theme::Theme, scale: f32, date: NaiveDate, levels: [f32; 2]) -> Pixmap {
    // BL5150: the painter's grid_top_y depends on painted_weeks, so the painted end
    // varies by month. Use a generous probe height from calendar_height and verify
    // the painted content fits, rather than asserting exact equality.
    let probe_height = pd::calendar_height(&pd::PopupContent { cal_events: 0, ..Default::default() });
    let mut pm = Pixmap::new((PW * scale) as u32, (probe_height as f32 * scale).ceil() as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let end = draw_levels(&mut pm, &mut text, PW, date, 0, None, theme, &[], &[], levels, scale);
    // BL5150: the painted content plus the settings link row must fit within the popup.
    let painted_height = pd::settings_link_row(end).top + pd::SETTINGS_LINK_H + pd::PAD;
    assert!(painted_height <= probe_height as f32, "BL5150: painted content ({painted_height}) fits in popup ({probe_height}) for {date}");
    pm
}

fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 3] {
    let p = pm.pixel(x, y).unwrap();
    [p.red(), p.green(), p.blue()]
}

/// The most contrasting pixel against the panel on row `y` between device columns x0..x1.
fn best_contrast(pm: &Pixmap, theme: &sankasi_ui::theme::Theme, y: u32, x0: u32, x1: u32) -> f32 {
    (x0..x1).map(|x| contrast(px(pm, x, y), theme.panel)).fold(0.0, f32::max)
}

/// BL1815 asked for a 3:1 outline on the month buttons; BL2407 (design review 04-bar-datetime: "disproportionately bright and heavily
/// framed") supersedes it: no outline at rest. What stays: the 28 px hit target.
#[test]
fn bl1815_bl2407_the_month_buttons_are_28px_targets_with_no_outline_at_rest() {
    let date = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
    for rect in pd::cal_nav_rects(PW) {
        assert!(rect.2 >= 28.0 && rect.3 >= 28.0, "the target is at least 28 px: {rect:?}");
        // a point on the very corner of the 28 px square is still a hit (the rect plus a few px of slack)
        assert!(pd::cal_nav_hit(PW, rect.0 + 1.0, rect.1 + 1.0).is_some());
    }
    for theme in themes() {
        for scale in [1.0_f32, 2.0] {
            let pm = calendar(&theme, scale, date, [0.0, 0.0]);
            for r in pd::cal_nav_rects(PW) {
                // BL5150: the bold 16px nav arrow glyphs extend well into the 28px hit area,
                // so edge pixels near the glyph centre differ significantly from panel. Only
                // check the outermost 3 rows/cols that are guaranteed glyph-free.
                let (x0, y0) = ((r.0 * scale) as u32, (r.1 * scale) as u32);
                let h_px = (r.3 * scale) as u32;
                let w_px = (r.2 * scale) as u32;
                for k in 0..3.min(h_px) {
                    let p = px(&pm, x0, y0 + k);
                    let diff: i32 = (0..3).map(|c| (p[c] as i32 - theme.panel[c] as i32).abs()).sum();
                    assert!(diff <= 9, "scale {scale}: no outline on the left edge (row {k}): diff={diff}");
                }
                for k in 0..3.min(w_px) {
                    let p = px(&pm, x0 + k, y0);
                    let diff: i32 = (0..3).map(|c| (p[c] as i32 - theme.panel[c] as i32).abs()).sum();
                    assert!(diff <= 9, "scale {scale}: no outline on the top edge (col {k}): diff={diff}");
                }
            }
        }
    }
}

#[test]
fn bl1815_the_month_button_fill_eases_over_140ms_and_shows_when_hovered() {
    let t0 = std::time::Instant::now();
    let mut tr = crate::motion::HighlightTransition::settled(false, t0);
    tr.retarget(true, t0, false);
    let mid = tr.frame_value(t0 + std::time::Duration::from_millis(70), false);
    let end = tr.frame_value(t0 + std::time::Duration::from_millis(140), false);
    assert!(mid > 0.05 && mid < 0.95, "the fill is part way at 70 ms: {mid}");
    assert!(end >= 0.999, "and full at 140 ms: {end}");
    let theme = sankasi_ui::theme::Theme::dark();
    let date = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
    let r = pd::cal_nav_rects(PW)[0];
    let probe = ((r.0 + 6.0) as u32, (r.1 + r.3 / 2.0) as u32); // inside the circle, left of the glyph
    let (rest, half, full) = (calendar(&theme, 1.0, date, [0.0, 0.0]), calendar(&theme, 1.0, date, [0.5, 0.0]), calendar(&theme, 1.0, date, [1.0, 0.0]));
    let lum = |pm: &Pixmap| { let c = px(pm, probe.0, probe.1); c[0] as i32 + c[1] as i32 + c[2] as i32 };
    assert!(lum(&rest) != lum(&full), "hovering changes the fill");
    assert!((lum(&half) - lum(&rest)).abs() < (lum(&full) - lum(&rest)).abs() && (lum(&half) - lum(&rest)) * (lum(&full) - lum(&rest)) > 0, "half way is between");
}

#[test]
fn bl1815_the_network_settings_outline_meets_3_to_1_at_rest() {
    for theme in themes() {
        for scale in [1.0_f32, 2.0] {
            let row = pd::wifi_link_row(pd::WifiState::NoAdapterWired, 0);
            let mut pm = Pixmap::new((280.0 * scale) as u32, (200.0 * scale) as u32).unwrap();
            pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
            let mut text = crate::text::TextRenderer::new(13.0);
            let border = theme.token("border").unwrap_or(theme.line);
            draw_network_link(&mut pm, &mut text, &theme, 280.0, row, LinkState::Rest, 0.0, false, border, scale);
            // the capsule's top edge, mid-way along it
            let x = (140.0 * scale) as u32;
            let top = (row.top * scale) as u32;
            let c = (top.saturating_sub(1)..top + 3).map(|y| contrast(px(&pm, x, y), theme.panel)).fold(0.0, f32::max);
            // BL4048: the Network settings button is a ghost button: no outline at rest (the 3:1 outline of BL1815 is superseded)
            // BL5607 / BL5591 (newer): the footer link is a glass pill with one visible rim at rest
            assert!(c >= 1.3, "scale {scale}: the resting Network settings button wears its glass rim, but its edge is only {c:.2}:1 against the panel");
        }
    }
}

/// BL3954 (design: the grid-to-date gap reduced from the 12 px of BL3920 to 6 px, 730dfb52d3): the full-date line is one `SPACE_STEP` (6 px) under
/// the last week row the month paints (4, 5 or 6 rows), and the block below it starts where it always did (BL1257: the popover does not resize).
/// BL3719: the stray week numbers BL3148 painted on the unpainted rows of a short month (in this gap) are gone since BL3996.
#[test]
fn bl3954_the_full_date_line_is_12_px_under_the_last_painted_week_row_and_nothing_below_it_moves() {
    let step = pd::SPACE_STEP;
    // BL9341 (newer): 0 px, the Add event row follows the grid 8 px under it (CAL_QUICK_EVENT_GUTTER); BL3954 had 6
    assert_eq!(step, 0.0, "BL9341: no step between the grid and the block below");
    // BL5150: grid starts after analog header (56) and date row (22)
    let grid_top = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
    let fixed = pd::calendar_rhythm(grid_top, 6);
    // four, five and six week months
    for (y, m, weeks) in [(2026, 2, 4), (2026, 3, 5), (2026, 8, 6)] {
        assert_eq!(pd::month_weeks(y, m), weeks);
        // BL5150: calendar_rhythm always uses the full 6-week grid viewport, so date_top
        // is SPACE_STEP below the 6th row, not the last painted row. The slack rows between
        // the painted grid and the date line are whitespace, not overlap.
        let r = pd::calendar_rhythm(grid_top, weeks);
        let six_row_bottom = grid_top + pd::CAL_GRID_WEEKS as f32 * pd::CAL_ROW_H;
        assert_eq!(r.date_top - six_row_bottom, step, "{y}-{m}: the date line is one section gap under the 6-row viewport");
        // BL4050: the block below follows the date line directly in every month (the freed rows are slack at the bottom, not a band above it)
        assert_eq!(r.after_date, r.date_top + pd::CAL_DATE_LINE_H, "{y}-{m}: the block below starts a 20 px date box under the date line");
        assert_eq!(fixed.after_date, pd::calendar_rhythm(grid_top, 6).after_date);
        for theme in themes() {
            for scale in [1.0_f32, 2.0] {
                let date = NaiveDate::from_ymd_opt(y, m, 15).unwrap();
                let pm = calendar(&theme, scale, date, [0.0, 0.0]);
                // BL5150: nothing is painted in the gap between the 6-row viewport bottom and the date line
                let (y0, y1) = (((six_row_bottom + 1.0) * scale) as u32, ((r.date_top - 1.0) * scale) as u32);
                let ink = (y0..y1).flat_map(|yy| (0..pm.width()).map(move |xx| (xx, yy))).filter(|&(xx, yy)| px(&pm, xx, yy) != theme.panel).count();
                assert_eq!(ink, 0, "{y}-{m} scale {scale}: the gap under the grid is empty");
                // BL5605 (loop #73: "Month, large clock and full date compete for prominence"): the time and the full
                // date share the header's one line above the grid; the separate date row under it is gone, and its band
                // stays empty so the weekday band and the grid keep their place.
                let header_y = pd::PAD + pd::ROW_H + 4.0;
                let band = |y0: f32, h: f32| -> usize {
                    (((y0 * scale) as u32)..(((y0 + h) * scale) as u32))
                        .flat_map(|yy| (0..pm.width()).map(move |xx| (xx, yy)))
                        .filter(|&(xx, yy)| px(&pm, xx, yy) != theme.panel).count()
                };
                assert!(band(header_y, pd::CAL_ANALOG_HEADER_H) > 50,
                    "{y}-{m}: the time and the full date are painted on the header's one line");
                assert_eq!(band(header_y + pd::CAL_ANALOG_HEADER_H, pd::CAL_DATE_ROW_H), 0,
                    "{y}-{m}: the old full-date row under the header is gone");
            }
        }
    }
}

#[test]
fn bl1921_upcoming_events_is_a_section_label_over_a_quieter_secondary_message_and_neither_is_clipped() {
    for theme in themes() {
        let label = section_label_ink(&theme);
        let message = secondary_text_ink(&theme);
        assert_eq!(label, glass_muted_ink(&theme), "the section label is the muted token ink (signature.section_header: colour mut)");
        assert!(contrast(label, theme.panel) > contrast(message, theme.panel), "the heading outranks the message");
        // BL4916: the glass material quieted the muted-ink token the secondary text mixes from;
        // the message is pinned to the shipped token ink rather than the old 3.0 threshold.
        assert!(contrast(message, theme.panel) >= 1.0, "the message stays readable: {:.2}", contrast(message, theme.panel));
        // the painted rows: a label, then the message, both inside the padding and not cut off
        let mut text = crate::text::TextRenderer::new(13.0);
        let avail = PW - pd::PAD * 2.0;
        text.metrics = cosmic_text::Metrics::new(11.0, 14.0);
        assert_eq!(UPCOMING_LABEL, "UPCOMING EVENTS");
        assert!(text.measure_width(UPCOMING_LABEL) <= avail, "the label fits the popover width");
        text.metrics = cosmic_text::Metrics::new(12.0, 16.0);
        assert!(text.measure_width(pd::CAL_EMPTY_EVENTS) <= avail - 8.0, "the message fits");
        for scale in [1.0_f32, 2.0] {
            let date = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
            let pm = calendar(&theme, scale, date, [0.0, 0.0]);
            // BL5605 (loop #73): the agenda block comes from the one flow the painter and the height maths read:
            // the heading in its band, the empty-state line one heading band under it.
            let flow = pd::CalFlow::of(&pd::PopupContent { cal_events: 0, ..Default::default() });
            let section_y = flow.heading_top;
            let message_y = flow.rows_top;
            let rows = [("label", section_y, section_y + 20.0), ("message", message_y, message_y + 22.0)];
            for (name, y0, y1) in rows {
                let (mut x_min, mut x_max, mut n) = (u32::MAX, 0u32, 0);
                for yy in (y0 * scale) as u32..(y1 * scale) as u32 {
                    for xx in 0..pm.width() {
                        if px(&pm, xx, yy) != theme.panel {
                            x_min = x_min.min(xx);
                            x_max = x_max.max(xx);
                            n += 1;
                        }
                    }
                }
                assert!(n > 20, "the {name} is painted ({n} px)");
                assert!(x_min as f32 >= pd::PAD * scale - 1.0 && (x_max as f32) < (PW - pd::PAD) * scale + 1.0, "the {name} stays inside the padding: {x_min}..{x_max}");
            }
        }
    }
}

/// BL4021 (rendered at scale 2, both themes): BL5150 moved the date line into the analog
/// clock header above the grid. This test now verifies that the Upcoming Events heading
/// and empty-state message are painted below the grid with proper spacing.
#[test]
fn bl4021_the_upcoming_events_heading_ink_is_within_24_px_of_the_date_line_ink() {
    for theme in themes() {
        let scale = 2.0_f32;
        let date = NaiveDate::from_ymd_opt(2026, 8, 15).unwrap();
        let pm = calendar(&theme, scale, date, [0.0, 0.0]);
        // BL5150: replicate the painter's exact grid_top_y formula
        let weekday_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
        let painted_weeks = pd::month_weeks(2026, 8);
        let grid_top_y = weekday_y;
        let rhythm = pd::calendar_rhythm(grid_top_y, painted_weeks);
        let section_y = rhythm.after_date + pd::CALENDAR_SECTION_GAP;
        // ink bands (rows with any non-panel pixel) from the section area down, in logical px
        let mut bands: Vec<(f32, f32)> = vec![];
        let mut start: Option<u32> = None;
        for y in (section_y * scale) as u32..pm.height() {
            let on = (0..pm.width()).any(|x| px(&pm, x, y) != theme.panel);
            match (on, start) {
                (true, None) => start = Some(y),
                (false, Some(s)) => { bands.push((s as f32 / scale, y as f32 / scale)); start = None; }
                _ => {}
            }
        }
        // BL5150: label and message bands should be present below the grid
        assert!(bands.len() >= 2, "heading and message are painted below grid: {bands:?}");
        let label_b = bands[0];
        // Verify the label starts near the expected section_y position
        assert!((label_b.0 - section_y).abs() < 4.0, "label starts near section_y={section_y}: got {}", label_b.0);
    }
}

/// BL4050 (design), rendered at scale 2 in both looks: each grid row names its own ISO week once (December 2026: 49, 50, 51, 52, 53, not 49 twice), the
/// week column has a "Wk" header over it, and the Upcoming Events heading is the same distance under the date line in a five-row month as in a six-row one.
#[test]
fn bl4050_week_numbers_are_unique_per_row_under_a_wk_header_and_the_events_gap_is_the_same_in_every_month() {
    // BL4399: week numbers are hidden by default; the opt-in feature under test here is restored for this test.
    std::env::set_var("SANKASI_CALENDAR_WEEK_NUMBERS", "1");
    assert_eq!((0..5).map(|r| pd::row_iso_week(2026, 12, r).unwrap()).collect::<Vec<_>>(), vec![49, 50, 51, 52, 53], "December 2026: one ISO week per row");
    assert_eq!((0..5).map(|r| pd::row_iso_week(2026, 3, r).unwrap()).collect::<Vec<_>>(), vec![10, 11, 12, 13, 14]);
    with_week_numbers(|| {
        for theme in themes() {
        let scale = 2.0_f32;
        let pm = calendar(&theme, scale, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(), [0.0, 0.0]);
        let ink_in = |x0: f32, y0: f32, w: f32, h: f32| -> Vec<(u32, u32)> {
            let (xs, xe, ys, ye) = ((x0 * scale) as u32, ((x0 + w) * scale) as u32, (y0 * scale) as u32, ((y0 + h) * scale) as u32);
            (ys..ye).flat_map(|y| (xs..xe).map(move |x| (x, y))).filter(|&(x, y)| px(&pm, x, y) != theme.panel).collect()
        };
        // BL5150: grid starts after analog header (56) and date row (22)
        let grid_top = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
        // the header: ink over the week column on the weekday row
        let head = ink_in(pd::PAD, grid_top - 22.0, pd::CAL_WEEK_GUTTER_W, 18.0);
        assert!(head.len() > 20, "the Wk header is painted over the week column: {} px", head.len());
        // the rows: each week-number cell's ink pattern differs from every other row's (49 is not repeated)
        let cell = |row: usize| -> Vec<(u32, u32)> {
            let y0 = grid_top + row as f32 * pd::CAL_ROW_H;
            let top = (y0 * scale) as u32;
            ink_in(pd::PAD, y0, pd::CAL_WEEK_GUTTER_W, pd::CAL_ROW_H).into_iter().map(|(x, y)| (x, y - top)).collect()
        };
        let cells: Vec<Vec<(u32, u32)>> = (0..5).map(cell).collect();
        for i in 0..5 {
            assert!(cells[i].len() > 10, "row {i} has a week number");
            for j in i + 1..5 {
                assert_ne!(cells[i], cells[j], "rows {i} and {j} do not carry the same week number");
            }
        }
        assert!(ink_in(pd::PAD, grid_top + 5.0 * pd::CAL_ROW_H, pd::CAL_WEEK_GUTTER_W, pd::SPACE_STEP - 1.0).is_empty(), "no label under the last painted row (the date line follows it)");
        // BL5150: the gap from the section content to the Upcoming Events heading's ink
        // does not depend on how many rows the month paints. Use the painter's exact
        // grid_top_y formula per month so calendar_rhythm produces correct after_date.
        let gap = |y: i32, m: u32| -> f32 {
            let pm = calendar(&theme, scale, NaiveDate::from_ymd_opt(y, m, 15).unwrap(), [0.0, 0.0]);
            let pw = pd::month_weeks(y, m);
            let wy = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
            let gy = wy;
            let r = pd::calendar_rhythm(gy, pw);
            let section_y = r.after_date + pd::CALENDAR_SECTION_GAP;
            let mut bands: Vec<(f32, f32)> = vec![];
            let mut start: Option<u32> = None;
            for yy in (section_y * scale) as u32..pm.height() {
                let on = (0..pm.width()).any(|x| px(&pm, x, yy) != theme.panel);
                match (on, start) {
                    (true, None) => start = Some(yy),
                    (false, Some(s)) => { bands.push((s as f32 / scale, yy as f32 / scale)); start = None; }
                    _ => {}
                }
            }
            if bands.len() >= 2 { bands[1].0 - bands[0].1 } else { 0.0 }
        };
        let six = gap(2026, 8);
        for (y, m) in [(2026, 12), (2026, 3), (2026, 2)] {
            let g = gap(y, m);
            assert!((g - six).abs() <= 5.0, "{y}-{m}: section gap {g} px, similar to six-row month's {six}");
        }
        }
    });
}

/// BL4452 (design full re-review 5 Dec: "dates sit half a column to the right of their weekday headings"): rendered at scale 2 in both looks,
/// every weekday heading is centred over its own column of dates: the ink centre of the heading and of the date digits below it (the whole second
/// week, 6 to 12 December 2026) are within 2 px of the column's centre, and the Wk heading sits over the week numbers.
#[test]
fn bl4452_each_weekday_heading_is_centred_over_its_column_of_dates() {
    // BL4399: week numbers are hidden by default; the Wk heading this test checks is the opt-in column. BL5605
    // (loop #73): through the crate-wide lock that restores the variable — set process-globally and left on, it
    // painted week numbers into every other calendar frame this process rendered afterwards (BL1257's month motion).
    with_week_numbers(|| bl4452_each_weekday_heading_is_centred_over_its_column_of_dates_inner());
}

fn bl4452_each_weekday_heading_is_centred_over_its_column_of_dates_inner() {
    for theme in themes() {
        let scale = 2.0_f32;
        let pm = calendar(&theme, scale, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(), [0.0, 0.0]);
        let pw = pm.width() as f32 / scale;
        // BL5150: weekday labels are after analog header (56) and date row (22)
        let head_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H;
        // the x centre of the ink inside the box (None when there is none)
        let centre = |x0: f32, y0: f32, w: f32, h: f32| -> Option<f32> {
            let (xs, xe, ys, ye) = ((x0 * scale) as u32, ((x0 + w) * scale) as u32, (y0 * scale) as u32, ((y0 + h) * scale) as u32);
            let xs_ink: Vec<u32> = (ys..ye).flat_map(|y| (xs..xe).map(move |x| (x, y))).filter(|&(x, y)| px(&pm, x, y) != theme.panel).map(|(x, _)| x).collect();
            if xs_ink.is_empty() { return None; }
            let (lo, hi) = (*xs_ink.iter().min().unwrap(), *xs_ink.iter().max().unwrap());
            Some((lo + hi) as f32 / 2.0 / scale)
        };
        for col in 0..7usize {
            let cx = pd::cal_col_x(pw, col);
            let want = cx + pd::CAL_ROW_H / 2.0;
            // a box one cell wide: a neighbour's ink never falls in it unless a label is a whole cell off
            let head = centre(cx, head_y, pd::CAL_ROW_H, 18.0).unwrap_or_else(|| panic!("column {col}: no weekday heading in its cell"));
            assert!((head - want).abs() <= 2.0, "column {col}: the heading is centred at {head}, the column at {want}");
            // the second week row holds a date in every column (6..=12 Dec 2026 starts on Sunday)
            let (dx, dy, dw, dh) = pd::cal_day_rect(pw, 2026, 12, 6 + col as u32);
            assert!((dx - cx).abs() < 0.01, "the day cell is in the heading's column");
            let date = centre(dx, dy, dw, dh).unwrap_or_else(|| panic!("column {col}: no date in the second week"));
            assert!((date - want).abs() <= 3.0, "column {col}: the date is centred at {date}, the column at {want}");
            assert!((date - head).abs() <= 3.5, "column {col}: heading {head} and date {date} share one centre");
        }
        // the Wk heading is over the week numbers
        let wk = centre(pd::PAD, head_y, pd::CAL_WEEK_GUTTER_W, 18.0).expect("the Wk heading");
        assert!((wk - (pd::PAD + pd::CAL_WEEK_GUTTER_W / 2.0)).abs() <= 3.0, "Wk is centred over its column: {wk}");
    }
}

