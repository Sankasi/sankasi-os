//! Exercise the same section renderer as draw_popup with data from a real
//! private D-Bus EDS fixture, including a UTF-8 truncation boundary.
use super::*;
#[path = "../tests/fixtures/eds.rs"]
mod eds;

#[tokio::test]
async fn bl575_mock_eds_events_and_configured_world_clocks_render_at_both_scales() {
    let now = chrono::Utc::now();
    let title = "1234567890123456789é planning 東京 and a long title";
    let object = format!("BEGIN:VEVENT\r\nUID:unicode\r\nDTSTART:{}\r\nDTEND:{}\r\nSUMMARY:{title}\r\nEND:VEVENT\r\n", (now + chrono::Duration::hours(1)).format("%Y%m%dT%H%M%SZ"), (now + chrono::Duration::hours(2)).format("%Y%m%dT%H%M%SZ"));
    let fixture = eds::Eds::start(vec![object]).await;
    let connection = zbus::connection::Builder::address(fixture.address.as_str())
        .unwrap()
        .build()
        .await
        .unwrap();
    let events = crate::calendar_data::query_eds(&connection, now, true)
        .await
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].title, title);
    assert_eq!(fixture.seen.queries.lock().unwrap().len(), 1);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop.json");
    std::fs::write(&path, r#"{"world_clocks":["São Paulo","Asia/Kolkata","Pacific/Chatham"],"clock_format_24h":false}"#).unwrap();
    let clocks = crate::calendar_data::clocks_at(&path, now);
    assert_eq!(clocks.len(), 3);
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        let mut unscaled_ink = None;
        for scale in [1u32, 2] {
            let mut pm = Pixmap::new(320 * scale, 200 * scale).unwrap();
            pm.fill(tiny_skia::Color::from_rgba8(
                theme.bg[0],
                theme.bg[1],
                theme.bg[2],
                255,
            ));
            let blank = pm.clone();
            let mut text = crate::text::TextRenderer::new(13.0);
            let end = draw_calendar_sections(
                &mut pm,
                &mut text,
                320.0,
                16.0,
                &clocks,
                &events,
                theme.fg,
                theme.mut_,
                theme.token("line").unwrap_or(theme.mut_),
                scale as f32,
            );
            // BL5431: calendar glass groups use the 8 px CALENDAR_SECTION_GAP (was the 12 px SECTION_GAP)
            assert_eq!(end, 16.0 + 2.0 * (crate::popover_data::CALENDAR_SECTION_GAP + 20.0) + 4.0 * 22.0);
            // Every data row must paint real text on both sides of its row.
            for y in [44, 66, 88, 138] {
                for (left, right) in [(24, 152), (160, 296)] {
                    let changed = (y * scale..(y + 22) * scale)
                        .flat_map(|row| (left * scale..right * scale).map(move |x| (row, x)))
                        .filter(|&(y, x)| pm.pixel(x, y) != blank.pixel(x, y))
                        .count();
                    assert!(
                        changed > 10,
                        "empty row at {y}, column {left}, scale {scale}"
                    );
                }
            }
            let points: Vec<_> = (44 * scale..66 * scale)
                .flat_map(|y| (24 * scale..152 * scale).map(move |x| (x, y)))
                .filter(|&(x, y)| pm.pixel(x, y) != blank.pixel(x, y))
                .collect();
            let width = points.iter().map(|p| p.0).max().unwrap()
                - points.iter().map(|p| p.0).min().unwrap()
                + 1;
            let height = points.iter().map(|p| p.1).max().unwrap()
                - points.iter().map(|p| p.1).min().unwrap()
                + 1;
            if let Some((base_w, base_h)) = unscaled_ink {
                assert!(width.abs_diff(base_w*scale)<=4 && height.abs_diff(base_h*scale)<=4,
                    "calendar text must keep its logical size: 1x {base_w}x{base_h}, {scale}x {width}x{height}");
            } else {
                unscaled_ink = Some((width, height));
            }
            for y in 0..pm.height() {
                for x in (0..16 * scale).chain(304 * scale..320 * scale) {
                    // BL9003: only INK counts; the soft text shadow (alpha <= TEXT_SHADOW_MAX_ALPHA) may reach the gutter
                    assert!(
                        !crate::text::differs_by_ink(pm.pixel(x, y), blank.pixel(x, y)),
                        "calendar text crosses the 16px side gutter"
                    );
                }
            }
        }
    }
}

/// BL1239: calendar_height excludes notification section height after deduplication.
/// With no clocks or events, the height should be header + weekdays + grid + date + separator + padding only.
#[test]
fn bl1239_calendar_height_excludes_notifications() {
    use crate::popover_data::{calendar_height, PopupContent, PAD, ROW_H, CAL_ROW_H, SECTION_GAP, SETTINGS_LINK_H};

    // No notifications, no clocks, no events — just calendar grid + date + separator.
    let content = PopupContent {
        cal_weeks: 5,
        cal_notifs: 0,
        cal_clocks: 0,
        cal_events: 0,
        ..Default::default()
    };
    let h = calendar_height(&content);

    // BL1257: reserve six rows even when this month needs only five.
    // BL5150: analog clock header (56 px) and dedicated date row (22 px) sit between
    // the nav row and the weekday labels; the expected height must include them.
    // Expected: PAD + ROW_H(nav) + 4(gap) + CAL_ANALOG_HEADER_H + CAL_DATE_ROW_H
    //         + 22(weekdays) + 6*CAL_ROW_H(grid) + SPACE_STEP + CAL_DATE_LINE_H
    //         + SECTION_GAP + 20(upcoming heading) + 22(empty message)
    //         + BL4932: SETTINGS_LINK_H + PAD
    let expected = (PAD + ROW_H + 4.0 + crate::popover_data::CAL_ANALOG_HEADER_H + crate::popover_data::CAL_DATE_ROW_H + 22.0 + 6.0 * CAL_ROW_H + crate::popover_data::SPACE_STEP + crate::popover_data::CAL_DATE_LINE_H + crate::popover_data::CALENDAR_SECTION_GAP + 20.0 + 22.0 + crate::popover_data::SECTION_GAP + crate::popover_data::SETTINGS_LINK_H + PAD).ceil() as u32;
    assert_eq!(
        h, expected,
        "BL1239: calendar height {} must equal {} (no notification section)",
        h, expected
    );

    // Adding notifications to the content must NOT increase height (they're removed from the popover).
    let content_with_notifs = PopupContent {
        cal_notifs: 3,
        ..content
    };
    let h_with = calendar_height(&content_with_notifs);
    assert_eq!(
        h_with, h,
        "BL1239: calendar height must not change when cal_notifs increases (notifications removed from popover)"
    );
}

/// BL1239: draw_calendar_sections with empty clocks and events produces no painted content,
/// confirming notification text is not rendered through this path after deduplication.
#[test]
fn bl1239_no_notification_text_in_calendar_sections() {
    let theme = sankasi_ui::theme::Theme::dark();
    let border = theme.token("line").unwrap_or(theme.mut_);
    let pw = 320u32;
    let ph = 200u32;
    let mut pm = Pixmap::new(pw, ph).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.bg[0], theme.bg[1], theme.bg[2], 255));
    let blank = pm.clone();

    let mut text = crate::text::TextRenderer::new(13.0);
    let end_y = crate::draw::draw_calendar_sections(
        &mut pm,
        &mut text,
        pw as f32,
        16.0,
        &[], // no world clocks
        &[], // no events
        theme.fg,
        theme.mut_,
        border,
        1.0,
    );

    // With empty clocks and events, draw_calendar_sections should return the
    // starting y unchanged (no content drawn).
    assert!(
        (end_y - 16.0).abs() < 1.0,
        "BL1239: draw_calendar_sections returned y={} for empty content (expected ~16.0)",
        end_y
    );

    // Verify zero pixels were painted — no notification text leaks through.
    let painted = (0..ph)
        .flat_map(|y| (0..pw).map(move |x| (x, y)))
        .filter(|&(x, y)| pm.pixel(x, y) != blank.pixel(x, y))
        .count();
    assert_eq!(
        painted, 0,
        "BL1239: {} pixels painted by draw_calendar_sections with empty content (expected 0)",
        painted
    );
}
