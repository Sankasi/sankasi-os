//! BL1150: real VT input and the terminal's actual full-frame painter.
use crate::{config::TermConfig, draw_frame_hover, tabs::TabManager};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::time::Instant;
fn fixture() -> (TermConfig, TabManager) {
    let cfg = TermConfig {
        width: 640,
        height: 400,
        cursor_blink: false,
        ..Default::default()
    };
    let mut tabs = TabManager::new_with_size(&cfg, cfg.width, cfg.height);
    tabs.new_tab(&cfg);
    tabs.set_window(cfg.width, cfg.height);
    tabs.active_tab_mut().state.cursor_visible = false;
    tabs.active_tab_mut()
        .state
        .feed_bytes(b"VISIBLE bell text 123\r\nsecond line");
    (cfg, tabs)
}
fn render(tabs: &TabManager, theme: &Theme, scale: f32) -> Renderer {
    let mut r = Renderer::new_scaled_f(640, 400, scale);
    let mut font = FontCache::new(13.);
    draw_frame_hover(&mut r, theme, &mut font, tabs, None, Instant::now());
    r
}
fn region(r: &Renderer, rect: (i32, i32, u32, u32)) -> Vec<u32> {
    let s = r.scale_f();
    let (pw, ph) = r.size_px();
    let (x, y, w, h) = rect;
    let (x0, y0) = (
        ((x as f32 * s).round() as i32).clamp(0, pw as i32) as u32,
        ((y as f32 * s).round() as i32).clamp(0, ph as i32) as u32,
    );
    let (x1, y1) = (
        (((x as i64 + w as i64) as f32 * s).round() as i32).clamp(0, pw as i32) as u32,
        (((y as i64 + h as i64) as f32 * s).round() as i32).clamp(0, ph as i32) as u32,
    );
    (y0..y1)
        .flat_map(|y| {
            r.pixels()[(y * pw + x0) as usize..(y * pw + x1) as usize]
                .iter()
                .copied()
        })
        .collect()
}
#[test]
fn bl1150_actual_bell_frame_preserves_text_instead_of_erasing_the_grid() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 1.5, 2.] {
            let (_, mut tabs) = fixture();
            let rect = tabs.pane_rects_in((640, 400))[0];
            let before = render(&tabs, &theme, scale);
            tabs.active_tab_mut().state.feed_bytes(b"\x07");
            let after = render(&tabs, &theme, scale);
            let a = region(&before, rect);
            let b = region(&after, rect);
            assert!(a != b, "BEL must visibly affect the actual frame");
            let distinct: std::collections::HashSet<_> = b.iter().copied().collect();
            assert!(
                distinct.len() > 8,
                "BEL must retain glyph/background contrast, not paint one opaque slab: {} colours",
                distinct.len()
            );
        }
    }
}
#[test]
fn bl1150_bell_in_a_split_pane_is_visible_and_does_not_touch_its_neighbour() {
    for vertical in [false, true] {
        for scale in [1., 1.25, 1.5, 2.] {
            let (cfg, mut tabs) = fixture();
            if vertical {
                tabs.split_vertical(&cfg);
            } else {
                tabs.split_horizontal(&cfg);
            }
            tabs.focus_pane(1);
            let rects = tabs.pane_rects_in((640, 400));
            let before = render(&tabs, &Theme::dark(), scale);
            tabs.active_pane_mut().unwrap().state.feed_bytes(b"\x07");
            let after = render(&tabs, &Theme::dark(), scale);
            assert!(
                region(&before, rects[1]) != region(&after, rects[1]),
                "BEL from an actual split pane must flash that pane"
            );
            assert!(
                region(&before, rects[0]) == region(&after, rects[0]),
                "neighbouring terminal must not flash"
            );
            let top = (0, 0, 640, crate::tabs::grid_top());
            let footer = (
                0,
                400 - crate::tabs::STATUS_H as i32,
                640,
                crate::tabs::STATUS_H,
            );
            assert!(
                region(&before, top) == region(&after, top)
                    && region(&before, footer) == region(&after, footer),
                "BEL cannot alter window chrome or status"
            );
        }
    }
}

fn save(name: &str, r: &Renderer) {
    if let Ok(dir) = std::env::var("SANKASI_BL1150_EVIDENCE") {
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = r.size_px();
        let bytes: Vec<u8> = r
            .pixels()
            .iter()
            .flat_map(|p| {
                [
                    ((p >> 16) & 255) as u8,
                    ((p >> 8) & 255) as u8,
                    (p & 255) as u8,
                    255,
                ]
            })
            .collect();
        image::save_buffer(
            std::path::Path::new(&dir).join(format!("{name}.png")),
            &bytes,
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}
#[test]
fn bl1150_elapsed_pulse_schedules_the_final_clear_frame_with_cursor_blink_disabled() {
    use std::time::Duration;
    let (cfg, mut tabs) = fixture();
    assert!(!cfg.cursor_blink);
    let before = render(&tabs, &Theme::dark(), 1.);
    let rect = tabs.pane_rects_in((640, 400))[0];
    tabs.active_tab_mut().state.feed_bytes(b"\x07");
    let start = tabs.active().unwrap().state.last_bell_time.unwrap();
    assert!(
        tabs.bell_animating(),
        "the actual event-loop animation condition must wake for BEL"
    );
    let (redraw, notifications) = tabs.advance_bells(start);
    assert!(redraw);
    assert!(notifications.is_empty());
    assert!(!tabs.active().unwrap().state.bell_pending);
    let flash = render(&tabs, &Theme::dark(), 1.);
    assert!(region(&before, rect) != region(&flash, rect));
    for ms in [20, 60, 100, 160] {
        let old = tabs.active().unwrap().state.bell_flash;
        let (redraw, notifications) = tabs.advance_bells(start + Duration::from_millis(ms));
        assert!(redraw && notifications.is_empty());
        assert!(tabs.active().unwrap().state.bell_flash < old);
        assert!(tabs.bell_animating());
    }
    let (redraw, notifications) = tabs.advance_bells(start + Duration::from_millis(170));
    assert!(redraw, "the expiry pass must repaint the clean grid");
    assert!(notifications.is_empty());
    assert!(!tabs.bell_animating());
    assert_eq!(tabs.active().unwrap().state.bell_flash, 0.);
    let clear = render(&tabs, &Theme::dark(), 1.);
    assert!(
        region(&clear, rect) == region(&before, rect),
        "the pulse leaves no pixels behind"
    );
    assert_eq!(
        tabs.advance_bells(start + Duration::from_secs(2)),
        (false, vec![]),
        "idle does no bell work"
    );
    save("before", &before);
    save("flash", &flash);
    save("clear", &clear);
}
fn background_bel(tabs: &mut TabManager, at: Instant) {
    tabs.set_active(1);
    tabs.active_tab_mut().title = "background task".into();
    tabs.active_tab_mut().state.feed_bytes(b"\x07");
    tabs.active_tab_mut().state.last_bell_time = Some(at);
    tabs.set_active(0);
}
#[test]
fn bl1150_background_bell_notifies_immediately_once_and_throttles_new_events_only() {
    use std::time::Duration;
    let (cfg, mut tabs) = fixture();
    tabs.new_tab(&cfg);
    tabs.set_active(0);
    let start = Instant::now();
    background_bel(&mut tabs, start);
    assert_eq!(
        tabs.advance_bells(start),
        (false, vec!["background task".to_string()]),
        "first background BEL is immediate"
    );
    assert!(
        !tabs.bell_animating(),
        "a background pulse cannot keep the visible frame busy"
    );
    background_bel(&mut tabs, start + Duration::from_millis(500));
    assert!(
        tabs.advance_bells(start + Duration::from_millis(500))
            .1
            .is_empty(),
        "burst BEL is throttled"
    );
    assert!(
        tabs.advance_bells(start + Duration::from_millis(1500))
            .1
            .is_empty(),
        "no delayed repeat without another BEL"
    );
    background_bel(&mut tabs, start + Duration::from_millis(1600));
    assert_eq!(
        tabs.advance_bells(start + Duration::from_millis(1600)).1,
        ["background task"]
    );
    tabs.set_active(1);
    assert!(!tabs.active().unwrap().state.bell_pending);
    tabs.advance_bells(start + Duration::from_secs(3));
    assert!(
        !tabs.bell_animating(),
        "an aged background pulse cannot flash on later activation"
    );
}
#[test]
fn bl1150_background_split_bells_are_consumed_and_coalesced_per_tab() {
    let (cfg, mut tabs) = fixture();
    tabs.new_tab(&cfg);
    tabs.split_vertical(&cfg);
    tabs.focus_pane(1);
    tabs.active_tab_mut().title = "split task".into();
    tabs.active_tab_mut().state.feed_bytes(b"\x07");
    tabs.active_pane_mut().unwrap().state.feed_bytes(b"\x07");
    let start = tabs.active_pane(1).unwrap().state.last_bell_time.unwrap();
    tabs.set_active(0);
    assert_eq!(tabs.advance_bells(start).1, ["split task"]);
    assert!(tabs.advance_bells(start).1.is_empty());
    tabs.set_active(1);
    assert!(
        !tabs.active().unwrap().state.bell_pending
            && !tabs.active_pane(1).unwrap().state.bell_pending
    );
}
#[test]
fn bl1150_osc_bel_terminator_does_not_ring_the_terminal() {
    let (_, mut tabs) = fixture();
    tabs.active_tab_mut()
        .state
        .feed_bytes(b"\x1b]0;title\x07\x1b]7;file://localhost/tmp\x07");
    assert!(!tabs.active().unwrap().state.bell_pending);
    assert_eq!(tabs.active().unwrap().state.bell_flash, 0.);
    assert_eq!(tabs.advance_bells(Instant::now()), (false, vec![]));
}
#[test]
fn bl1150_real_pty_bel_reaches_the_parser_scheduler_and_actual_painter() {
    use std::time::Duration;
    let (_, mut tabs) = fixture();
    assert!(tabs.active_tab_mut().spawn_program(
        "/bin/sh",
        &["-c".into(), "printf 'PTY bell\\007'; read answer".into()],
        "BEL fixture"
    ));
    let until = Instant::now() + Duration::from_secs(3);
    while !tabs.active().unwrap().state.bell_pending {
        tabs.poll_output();
        assert!(Instant::now() < until, "real PTY must deliver BEL");
        std::thread::sleep(Duration::from_millis(2));
    }
    let start = tabs.active().unwrap().state.last_bell_time.unwrap();
    assert!(tabs.bell_animating());
    assert!(tabs.advance_bells(start).1.is_empty());
    let flash = render(&tabs, &Theme::dark(), 1.);
    assert!(tabs.advance_bells(start + Duration::from_millis(170)).0);
    let clear = render(&tabs, &Theme::dark(), 1.);
    let rect = tabs.pane_rects_in((640, 400))[0];
    let a = region(&flash, rect);
    let b = region(&clear, rect);
    assert!(a != b, "actual PTY BEL visibly flashes");
    for (a, b) in a.into_iter().zip(b) {
        for shift in [16, 8, 0] {
            assert!(
                ((a >> shift) & 255) >= ((b >> shift) & 255),
                "white pulse blends over content instead of erasing it"
            );
        }
    }
    assert!(!tabs.bell_animating() && !tabs.active().unwrap().state.bell_pending);
}
