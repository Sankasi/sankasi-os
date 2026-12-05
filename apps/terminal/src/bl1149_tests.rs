//! Actual terminal frames and the production Ctrl+pointer dispatcher.
use super::*;
use std::time::Instant;
const URL: &str = "https://example.test/a(b)?q=1&x=2";
fn state(t: &TabManager, i: usize) -> &TerminalState {
    if i == 0 {
        &t.active().unwrap().state
    } else {
        &t.active_pane(i).unwrap().state
    }
}
fn render(t: &TabManager, theme: &Theme, scale: f32, now: Instant) -> Renderer {
    let mut r = Renderer::new_scaled_f(1040, 760, scale);
    draw_frame_hover(&mut r, theme, &mut FontCache::new(13.), t, None, now);
    r
}
fn save(r: &Renderer, name: &str) {
    let Ok(dir) = std::env::var("BL1149_RENDER_DIR") else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = r.size_px();
    let mut enc = png::Encoder::new(
        std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap(),
        w,
        h,
    );
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let bytes: Vec<u8> = r
        .pixels()
        .iter()
        .flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p))
        .collect();
    enc.write_header()
        .unwrap()
        .write_image_data(&bytes)
        .unwrap();
}
#[test]
fn bl1149_real_underlines_and_ctrl_click_route_to_the_visible_pane_with_inset() {
    let mut records = Vec::new();
    for dark in [true, false] {
        for scale in [1., 1.25, 2.] {
            for split in [0, 1, 2] {
                for rail in [0, 160] {
                    let config = TermConfig {
                        width: 1040,
                        height: 760,
                        ..Default::default()
                    };
                    let mut tabs = TabManager::new_with_size(&config, 1040, 760);
                    tabs.new_tab(&config);
                    tabs.set_window(1040, 760);
                    tabs.set_rail_width(rail, &config);
                    if split == 1 {
                        tabs.split_vertical(&config);
                    } else if split == 2 {
                        tabs.split_horizontal(&config);
                    }
                    for i in 0..tabs.active_pane_count() {
                        let s = tabs.pane_state_mut(i).unwrap();
                        s.feed_bytes(format!("\x1b[2J\x1b[HSee ({URL}). done").as_bytes());
                        s.cursor_visible = false;
                    }
                    let theme = if dark { Theme::dark() } else { Theme::light() };
                    // BL3041: a new pane fades in over 220 ms; wait it out so that the frames compared are of the same time
                    std::thread::sleep(std::time::Duration::from_millis(260));
                    let now = Instant::now();
                    for pane in 0..tabs.active_pane_count() {
                        tabs.focus_pane(pane);
                        urls::clear(&mut tabs);
                        let before = render(&tabs, &theme, scale, now);
                        let (rx, ry, _, _) = tabs.pane_rects_in((1040, 760))[pane];
                        let s = state(&tabs, pane);
                        let (cw, ch) = (s.cell_w, s.cell_h);
                        let x = rx as f64
                            + (TerminalState::LEFT_INSET_CELLS as f64 + 12.) * cw as f64
                            + 0.5;
                        let y = ry as f64 + ch as f64 / 2.;
                        urls::hover(&mut tabs, (1040, 760), x, y);
                        let (row, start, end) = state(&tabs, pane)
                            .hovered_url
                            .expect("real pointer enters URL");
                        assert_eq!(row, 0);
                        assert_eq!(state(&tabs, pane).url_at(row, start).as_deref(), Some(URL));
                        urls::settle_hover(&mut tabs); // BL3496: the finished underline
                        let after = render(&tabs, &theme, scale, now);
                        let left = rx
                            + (TerminalState::LEFT_INSET_CELLS as i32 + start as i32) * cw as i32;
                        let top = ry + ch as i32 - 2;
                        let (x0, x1) = (
                            after.px(left),
                            after.px(left + (end - start) as i32 * cw as i32),
                        );
                        let (y0, y1) = (after.px(top), after.px(top + 1));
                        let (pw, ph) = after.size_px();
                        let accent = sankasi_toolkit::render::rgb_to_u32(theme.token("accent_underline").unwrap_or(theme.accent));
                        let mut ink = 0;
                        for yy in 0..ph {
                            for xx in 0..pw {
                                let i = (yy * pw + xx) as usize;
                                if xx as i32 >= x0
                                    && (xx as i32) < x1
                                    && yy as i32 >= y0
                                    && (yy as i32) < y1
                                {
                                    assert_eq!(
                                        after.pixels()[i],
                                        accent,
                                        "real underline uses accent over its complete span"
                                    );
                                    if after.pixels()[i] != before.pixels()[i] {
                                        ink += 1;
                                    }
                                } else if (yy as u32) < ph.saturating_sub(after.px(crate::tabs::STATUS_H as i32) as u32) {
                                    // (BL2211: the status strip below the grid names the hovered link's target: chrome, not the grid)
                                    assert_eq!(
                                        after.pixels()[i],
                                        before.pixels()[i],
                                        "URL hover must only alter its one-row underline"
                                    );
                                }
                            }
                        }
                        assert_eq!(ink, (x1 - x0) * (y1 - y0));
                        let mut opened = Vec::new();
                        assert!(
                            !urls::press(&tabs, (1040, 760), x, y, 0x110, true, false, |u| opened
                                .push(u.to_string())),
                            "plain click must never navigate"
                        );
                        assert!(!urls::press(
                            &tabs,
                            (1040, 760),
                            x,
                            y,
                            0x110,
                            false,
                            true,
                            |u| opened.push(u.to_string())
                        ));
                        assert!(!urls::press(
                            &tabs,
                            (1040, 760),
                            x,
                            y,
                            0x111,
                            true,
                            true,
                            |u| opened.push(u.to_string())
                        ));
                        assert!(opened.is_empty());
                        assert!(urls::press(
                            &tabs,
                            (1040, 760),
                            x,
                            y,
                            0x110,
                            true,
                            true,
                            |u| opened.push(u.to_string())
                        ));
                        assert_eq!(opened, [URL]);
                        // Ctrl double clicks remain link activations, never selection interception.
                        assert!(urls::press(
                            &tabs,
                            (1040, 760),
                            x,
                            y,
                            0x110,
                            true,
                            true,
                            |u| opened.push(u.to_string())
                        ));
                        assert_eq!(opened, [URL, URL]);
                        assert!(!urls::press(
                            &tabs,
                            (1040, 760),
                            rx as f64,
                            ry as f64 + 1.,
                            0x110,
                            true,
                            true,
                            |_| panic!("inset cannot launch")
                        ));
                        urls::clear(&mut tabs);
                        assert!(
                            render(&tabs, &theme, scale, now).pixels() == before.pixels(),
                            "pointer leave clears the actual underline"
                        );
                        records.push(serde_json::json!({"dark":dark,"scale":scale,"split":split,"rail":rail,"pane":pane,"underline_physical_pixels":ink,"url":URL}));
                        if scale == 1.25 && rail == 160 && pane == tabs.active_pane_count() - 1 {
                            save(
                                &after,
                                &format!(
                                    "{}-split-{split}-hover",
                                    if dark { "dark" } else { "light" }
                                ),
                            );
                        }
                    }
                }
            }
        }
    }
    if let Ok(dir) = std::env::var("BL1149_RENDER_DIR") {
        std::fs::write(
            std::path::Path::new(&dir).join("measurements.json"),
            serde_json::to_vec_pretty(&records).unwrap(),
        )
        .unwrap();
    }
}
#[test]
fn bl1149_url_span_uses_visible_history_and_excludes_delimiters_and_trailing_space() {
    let mut s = TerminalState::new(100, 4, 100);
    s.feed_bytes(b"See (https://example.test/a(b)?q=1+2&x=$ok). end");
    assert_eq!(
        s.url_at(0, 10).as_deref(),
        Some("https://example.test/a(b)?q=1+2&x=$ok")
    );
    let last = s.grid[0].iter().position(|c| c.ch == ' ').unwrap();
    assert!(s.url_at(0, last).is_none());
    s.update_hovered_url(0, 12);
    let (_, start, end) = s.hovered_url.unwrap();
    assert!(s.url_at(0, end).is_none());
    assert!(s.url_at(0, start - 1).is_none());
    s.feed_bytes(b"\r\nlive line\r\nnext\r\nlast\r\nnew");
    s.scroll_offset = s.scrollback.len();
    assert_eq!(
        s.url_at(0, 10).as_deref(),
        Some("https://example.test/a(b)?q=1+2&x=$ok")
    );
    s.scroll_offset = 0;
    assert!(s.url_at(0, 10).is_none());
    let mut s = TerminalState::new(80, 4, 100);
    s.feed_bytes(b"www.example.test/path plain");
    assert_eq!(s.url_at(0, 8).as_deref(), Some("www.example.test/path"));
    assert!(s.url_at(0, 21).is_none());
    let mut file = TerminalState::new(80, 4, 100);
    file.feed_bytes(b"file:///tmp/report%20one.txt");
    assert_eq!(
        file.url_at(0, 10).as_deref(),
        Some("file:///tmp/report%20one.txt")
    );
    let mut s = TerminalState::new(80, 4, 100);
    s.feed_bytes(b"\x1b]8;;https://example.test/hidden\x1b\\Docs\x1b]8;;\x1b\\ plain");
    s.update_hovered_url(0, 2);
    assert_eq!(
        s.url_at(0, 2).as_deref(),
        Some("https://example.test/hidden")
    );
    assert_eq!(s.hovered_url, Some((0, 0, 4)));
    assert!(s.url_at(0, 4).is_none());
    s.feed_bytes(b"\x1b[2J\x1b[H\x1b]8;;--help\x1b\\Docs\x1b]8;;\x1b\\");
    assert!(
        s.url_at(0, 1).is_none(),
        "OSC 8 activation requires an actual URI"
    );
}
#[test]
fn bl1149_www_click_normalizes_target_without_shell_interpretation() {
    let config = TermConfig::default();
    let mut t = TabManager::new(&config);
    t.new_tab(&config);
    t.set_window(1040, 760);
    t.active_tab_mut()
        .state
        .feed_bytes(b"www.example.test/path?a=1&b=2");
    let s = &t.active().unwrap().state;
    let x = (TerminalState::LEFT_INSET_CELLS as f64 + 3.) * s.cell_w as f64;
    let y = tabs::grid_top() as f64 + 5.;
    let mut targets = Vec::new();
    assert!(urls::press(
        &t,
        (1040, 760),
        x,
        y,
        0x110,
        true,
        true,
        |url| targets.push(url.to_owned())
    ));
    assert_eq!(targets, ["https://www.example.test/path?a=1&b=2"]);
}

#[test]
fn bl1149_visible_history_and_osc8_labels_render_and_activate_the_same_target() {
    let cfg = TermConfig {
        width: 1040,
        height: 760,
        ..Default::default()
    };
    let mut t = TabManager::new_with_size(&cfg, 1040, 760);
    t.new_tab(&cfg);
    t.set_window(1040, 760);
    let s = &mut t.active_tab_mut().state;
    s.resize(80, 4);
    s.feed_bytes(format!("{URL}\r\none\r\ntwo\r\nthree\r\nfour").as_bytes());
    s.scroll_offset = s.scrollback.len();
    s.cursor_visible = false;
    let (cw, ch) = (s.cell_w, s.cell_h);
    let y = tabs::grid_top() as f64 + ch as f64 / 2.;
    let x = (TerminalState::LEFT_INSET_CELLS as f64 + 10.) * cw as f64;
    let theme = Theme::dark();
    let now = Instant::now();
    urls::hover(&mut t, (1040, 760), x, y);
    assert_eq!(
        t.active().unwrap().state.hovered_url,
        Some((0, 0, URL.len()))
    );
    urls::settle_hover(&mut t); // BL3496: read the finished underline, not the fade
    let r = render(&t, &theme, 1., now);
    let yy = tabs::grid_top() + ch - 2;
    let xx = (TerminalState::LEFT_INSET_CELLS as u32 + 10) * cw;
    assert_eq!(
        r.pixels()[(yy * r.size_px().0 + xx) as usize],
        sankasi_toolkit::render::rgb_to_u32(theme.accent)
    );
    let mut opened = Vec::new();
    assert!(urls::press(&t, (1040, 760), x, y, 0x110, true, true, |u| {
        opened.push(u.to_string())
    }));
    assert_eq!(opened, [URL]);
    t.active_tab_mut().state.scroll_offset = 0;
    assert!(!urls::press(
        &t,
        (1040, 760),
        x,
        y,
        0x110,
        true,
        true,
        |_| panic!("must not open an invisible historical URL")
    ));
    let stale = render(&t, &theme, 1., now);
    urls::clear(&mut t);
    assert!(
        stale.pixels() == render(&t, &theme, 1., now).pixels(),
        "stale hover cannot underline live text after viewport changes"
    );
    t.active_tab_mut().state.feed_bytes(
        b"\x1b[2J\x1b[H\x1b]8;;https://example.test/docs\x1b\\Docs\x1b]8;;\x1b\\ plain",
    );
    let x = (TerminalState::LEFT_INSET_CELLS as f64 + 1.) * cw as f64;
    urls::hover(&mut t, (1040, 760), x, y);
    assert_eq!(t.active().unwrap().state.hovered_url, Some((0, 0, 4)));
    assert!(urls::press(&t, (1040, 760), x, y, 0x110, true, true, |u| {
        opened.push(u.to_string())
    }));
    assert_eq!(opened.last().unwrap(), "https://example.test/docs");
    urls::settle_hover(&mut t); // BL3496: the finished underline
    let label = render(&t, &theme, 1., now);
    let xx = (TerminalState::LEFT_INSET_CELLS as u32 + 1) * cw;
    assert_eq!(
        label.pixels()[(yy * label.size_px().0 + xx) as usize],
        sankasi_toolkit::render::rgb_to_u32(theme.accent)
    );
}

#[test]
fn bl1149_covered_search_and_context_menu_do_not_activate_background_urls() {
    let cfg = TermConfig {
        width: 1040,
        height: 760,
        ..Default::default()
    };
    let mut t = TabManager::new_with_size(&cfg, 1040, 760);
    t.new_tab(&cfg);
    t.set_window(1040, 760);
    let s = &mut t.active_tab_mut().state;
    let (cw, ch) = (s.cell_w, s.cell_h);
    s.cursor_visible = false;
    // BL3495: the search bar is at the top now: the covered link is in the first rows, under the bar (36 + 32 px from the top)
    let y = tabs::tab_bar_h() + 14;
    let row = (y.saturating_sub(tabs::grid_top())) / ch;
    s.feed_bytes(format!("\x1b[{};1H{URL}", row + 1).as_bytes());
    s.search_active = true;
    let x = (TerminalState::LEFT_INSET_CELLS as f64 + 2.) * cw as f64;
    let theme = Theme::dark();
    let now = Instant::now();
    let before = render(&t, &theme, 1., now);
    urls::hover(&mut t, (1040, 760), x, y as f64);
    assert!(t.active().unwrap().state.hovered_url.is_none());
    assert!(before.pixels() == render(&t, &theme, 1., now).pixels());
    assert!(!urls::press(
        &t,
        (1040, 760),
        x,
        y as f64,
        0x110,
        true,
        true,
        |_| panic!("covered URL cannot launch")
    ));
    t.active_tab_mut().state.search_active = false;
    assert!(urls::press(
        &t,
        (1040, 760),
        x,
        y as f64,
        0x110,
        true,
        true,
        |u| assert_eq!(u, URL)
    ));
    t.active_tab_mut().state.open_context_menu(30, 30);
    assert!(!urls::press(
        &t,
        (1040, 760),
        x,
        y as f64,
        0x110,
        true,
        true,
        |_| panic!("context menu owns pointer activation")
    ));
}

#[test]
fn bl1149_ordered_key_snapshots_keep_ctrl_click_correct_with_batched_releases() {
    use sankasi_toolkit::window::{Modifiers, WindowEvent};
    let cfg = TermConfig::default();
    let mut t = TabManager::new(&cfg);
    t.new_tab(&cfg);
    t.set_window(1040, 760);
    t.active_tab_mut().state.feed_bytes(URL.as_bytes());
    let s = &t.active().unwrap().state;
    let x = (TerminalState::LEFT_INSET_CELLS as f64 + 2.) * s.cell_w as f64;
    let y = tabs::grid_top() as f64 + 5.;
    let down = || WindowEvent::Key {
        keycode: 29,
        pressed: true,
        modifiers: Modifiers {
            ctrl: true,
            ..Default::default()
        },
    };
    let up = || WindowEvent::Key {
        keycode: 29,
        pressed: false,
        modifiers: Modifiers::default(),
    };
    let click = || WindowEvent::PointerButton {
        button: 0x110,
        pressed: true,
    };
    for (events, final_ctrl, expected) in [
        (vec![down(), click(), up()], false, 1),
        (vec![click(), up()], false, 1),
        (vec![click(), down()], true, 0),
        (vec![click()], true, 1),
        (vec![up(), click()], false, 0),
    ] {
        let mut ctrl = urls::ctrl_at_batch_start(&events, final_ctrl);
        let mut targets = Vec::new();
        for event in events {
            match event {
                WindowEvent::Key { modifiers, .. } => ctrl = modifiers.ctrl(),
                WindowEvent::PointerButton { button, pressed } => {
                    urls::press(&t, (1040, 760), x, y, button, pressed, ctrl, |url| {
                        targets.push(url.to_owned())
                    });
                }
                _ => {}
            }
        }
        assert_eq!(
            targets.len(),
            expected,
            "pointer uses Ctrl at its ordered event, not the batch's final keyboard state"
        );
        assert!(targets.iter().all(|u| u == URL));
    }
}
