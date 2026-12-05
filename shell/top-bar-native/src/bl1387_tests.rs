//! Measure the production calendar painter rather than geometry constants.
use super::*;

#[test]
fn bl1387_rendered_cells_today_and_headline_match_the_spec() {
    let now = NaiveDate::from_ymd_opt(2026, 11, 15).unwrap();
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1.0, 1.5, 2.0] {
            let selected_color = theme.token("selected").unwrap();
            let mut previous = None;
            for day in 1..=30 {
                let selected = NaiveDate::from_ymd_opt(2026, 11, day).unwrap();
                let mut pm = Pixmap::new((320.0 * scale) as u32, (320.0 * scale) as u32).unwrap();
                pm.fill(Color::from_rgba8(
                    theme.panel[0],
                    theme.panel[1],
                    theme.panel[2],
                    255,
                ));
                let mut text = crate::text::TextRenderer::new(13.0);
                draw(
                    &mut pm,
                    &mut text,
                    320.0,
                    now,
                    0,
                    Some(selected),
                    &theme,
                    &[],
                    &[],
                    scale,
                );
                let bounds = |color: Rgb| {
                    let mut xs = Vec::new();
                    let mut ys = Vec::new();
                    // the grid's rows, measured from the production geometry (the header row is 32 px since BL1413, so the grid
                    // starts at y=74, not 78): five 28 px rows with 2 px of margin either side
                    let grid_top = pd::cal_day_rect(320.0, 2026, 11, 1).1 - 2.0;
                    for y in (grid_top * scale) as u32..((grid_top + 144.0) * scale) as u32 {
                        for x in 0..pm.width() {
                            let p = pm.pixel(x, y).unwrap();
                            if [p.red(), p.green(), p.blue()] == color {
                                xs.push(x);
                                ys.push(y);
                            }
                        }
                    }
                    (
                        *xs.iter().min().unwrap(),
                        *ys.iter().min().unwrap(),
                        *xs.iter().max().unwrap() + 1,
                        *ys.iter().max().unwrap() + 1,
                    )
                };
                let (x, y, right, bottom) = bounds(selected_color);
                assert_eq!(
                    (right - x, bottom - y),
                    ((28.0 * scale) as u32, (28.0 * scale) as u32),
                    "day {day}: painted selection cell"
                );
                let hit = pd::cal_day_hit(
                    320.0,
                    2026,
                    11,
                    (x + right) as f32 / (2.0 * scale),
                    (y + bottom) as f32 / (2.0 * scale),
                );
                assert_eq!(
                    hit,
                    Some(selected),
                    "painted cell and pointer selection agree"
                );
                if let Some((px, py)) = previous {
                    if y == py {
                        assert_eq!(x - px, (28.0 * scale) as u32, "rendered column pitch");
                    } else {
                        assert_eq!(y - py, (28.0 * scale) as u32, "rendered row pitch");
                    }
                }
                previous = Some((x, y));
                let (ax, ay, ar, ab) = bounds(theme.accent);
                assert_eq!(
                    (ar - ax, ab - ay),
                    ((24.0 * scale) as u32, (24.0 * scale) as u32),
                    "today is a filled accent circle"
                );
                let corner = pm.pixel(ax, ay).unwrap();
                assert_ne!(
                    [corner.red(), corner.green(), corner.blue()],
                    theme.accent,
                    "today marker has circular corners"
                );
                assert_eq!(
                    text.metrics.font_size, 13.0,
                    "headline does not leak metrics"
                );
                // Independent canonical headline raster (13/20, Inter Semibold),
                // compared with the actual month/year header on the popup.
                let mut expected = Pixmap::new(pm.width(), pm.height()).unwrap();
                expected.fill(Color::from_rgba8(
                    theme.panel[0],
                    theme.panel[1],
                    theme.panel[2],
                    255,
                ));
                text.metrics = cosmic_text::Metrics::new(13.0, 20.0);
                let buf = text.shape_line_weight("November 2026", cosmic_text::Weight::SEMIBOLD);
                let width = buf.layout_runs().map(|r| r.line_w).fold(0.0_f32, f32::max);
                text.draw_buffer_scaled(
                    &mut expected,
                    &buf,
                    ((320.0 - width) / 2.0 * scale).round() as i32,
                    (33.9 * scale).round() as i32,
                    theme.fg,
                    scale,
                );
                let mut ink = 0;
                for y in (16.0 * scale) as u32..(44.0 * scale) as u32 {
                    for x in (52.0 * scale) as u32..(268.0 * scale) as u32 {
                        assert_eq!(
                            pm.pixel(x, y),
                            expected.pixel(x, y),
                            "headline raster at {x},{y}"
                        );
                        let p = pm.pixel(x, y).unwrap();
                        ink += usize::from([p.red(), p.green(), p.blue()] != theme.panel);
                    }
                }
                assert!(ink > 80, "visible headline ink");
            }
        }
    }
}
