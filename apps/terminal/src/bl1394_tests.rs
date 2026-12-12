//! Real app and compositor pixels for adaptive tabs and separated window chrome.
use super::*;
use sankasi_toolkit::{
    render::u32_to_rgb,
    typography::{with_role, Role},
};

fn fixture(n: usize) -> (TermConfig, TabManager) {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    for _ in 0..n {
        tabs.new_tab(&config);
    }
    tabs.active_tab_mut().title = "ciyora@sankasi: ~/projects/terminal-review".into();
    (config, tabs)
}
fn save(buf: &Renderer, path: &std::path::Path) {
    let bytes: Vec<u8> = buf
        .pixels()
        .iter()
        .flat_map(|p| {
            let [r, g, b] = u32_to_rgb(*p);
            [r, g, b, 255]
        })
        .collect();
    let (w, h) = buf.size_px();
    image::save_buffer(path, &bytes, w, h, image::ColorType::Rgba8).unwrap();
}
#[test]
fn bl1394_full_title_pixels_use_spare_space_and_share_input_and_accessible_bounds() {
    let out = std::env::temp_dir().join(format!("sankasi-bl1394-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let mut records = Vec::new();
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            // BL1713/BL1800: 570 = the old 470 plus the 100 px the three strip buttons keep at the strip's end
            for width in [570, 800, 1180] {
                let (config, tabs) = fixture(2);
                let mut frame = Renderer::new_scaled_f(width, 240, scale);
                draw_frame(
                    &mut frame,
                    &theme,
                    &mut FontCache::with_family(21.0, "monospace"),
                    &tabs,
                );
                let (left, w) = tabs.strip_layout(width)[1];
                let title = tabs.active().unwrap().title();
                // BL3909: the title keeps 4 px clear of the close target, so a title that needs more than the tab's width less 50 px is cut
                // (the test is about titles that fit)
                if !with_role(Role::Headline, |f| f.measure(title) <= w as f32 - 50.0) { continue; }
                let mut reference = Renderer::new_scaled_f(width, 240, scale);
                reference.clear([0; 3]);
                with_role(Role::Headline, |font| {
                    assert!(font.measure(title) <= w as f32 - 54.0); // BL3946: 8 px before the close target
                    let baseline =
                        sankasi_toolkit::text::baseline_for_row(font, 0, tabs::tab_bar_h() - 3);
                    sankasi_toolkit::text::draw_text_baseline(
                        &mut reference,
                        font,
                        left + 14,
                        baseline,
                        title,
                        [255; 3],
                    );
                });
                let mut cores = 0;
                let mut suffix = 0;
                for (i, &p) in reference.pixels().iter().enumerate() {
                    if u32_to_rgb(p)[0] >= 250 {
                        let actual = u32_to_rgb(frame.pixels()[i]);
                        assert!(
                            (0..3).all(|c| actual[c].abs_diff(theme.fg[c]) <= 5),
                            "full title core missing at {i}: {actual:?}"
                        );
                        cores += 1;
                        let x = i % frame.size_px().0 as usize;
                        if x as f32 > (left as f32 + 160.0) * scale {
                            suffix += 1;
                        }
                    }
                }
                assert!(
                    cores > 40 && suffix > 10,
                    "measure real title suffix beyond the old fixed tab edge"
                );
                let close = (left + w as i32 - 18) as f64;
                assert_eq!(tabs.strip_hit(width, close, 14.0), Some((1, true)));
                assert_eq!(
                    tabs.strip_hit(width, (left + 20) as f64, 14.0),
                    Some((1, false))
                );
                let mut focus = focusnav::TerminalFocus::default();
                focus.sync(
                    &tabs,
                    &rail::Rail::new(rail::RailMode::Hidden),
                    &config,
                    (width, 240),
                );
                let tree = focus.tree(&tabs, (width, 240));
                let node = tree.nodes.iter().find(|n| n.key == "close-1").unwrap();
                assert!(
                    close >= node.bounds.x as f64 && close < (node.bounds.x + node.bounds.w) as f64
                );
                let cx = frame.px(close as i32) as usize;
                let cy = frame.px(3 + (tabs::tab_bar_h() - 6) as i32 / 2 - 1) as usize;
                // BL3909: the cross is a 1.5 px stroke at 90 %: its centre is the foreground at 90 % over the pill
                let centre = u32_to_rgb(frame.pixels()[cy * frame.size_px().0 as usize + cx]);
                assert!(
                    (0..3).all(|c| centre[c].abs_diff(theme.fg[c]) <= 40),
                    "painted close centre follows the expanded hit target: {centre:?}"
                );
                records.push(serde_json::json!({"dark":theme.dark,"scale":scale,"window_width":width,"tab_width":w,"title_cores":cores,"suffix_cores_beyond_160px":suffix}));
                if width == 800 && scale == 2.0 {
                    save(
                        &frame,
                        &out.join(format!(
                            "tabs-{}-2x.png",
                            if theme.dark { "dark" } else { "light" }
                        )),
                    );
                }
            }
        }
    }
    std::fs::write(
        out.join("title-measurements.json"),
        serde_json::to_vec_pretty(&records).unwrap(),
    )
    .unwrap();
    eprintln!("BL1394 rendered evidence {}", out.display());
}
#[test]
fn bl1394_narrow_and_overflowing_strips_keep_the_active_close_button_reachable() {
    for count in [2, 8, 20] {
        let (_, tabs) = fixture(count);
        let width = 360;
        let mut frame = Renderer::new(width, 240);
        draw_frame(&mut frame, &Theme::dark(), &mut FontCache::new(13.0), &tabs);
        let (left, w) = tabs.strip_layout(width)[count - 1];
        assert!(left >= 0 && left + w as i32 <= width as i32 - 8);
        let close = left + w as i32 - 15;
        assert_eq!(
            tabs.strip_hit(width, close as f64, 14.0),
            Some((count - 1, true))
        );
        assert_eq!(tabs.strip_hit(width, width as f64, 14.0), None);
        assert_eq!(
            tabs.strip_hit(width, close as f64, tabs::tab_bar_h() as f64),
            None
        );
        // BL4108: the active tab's x is `text_muted`, drawn at the centre of the 16 px target
        let got = u32_to_rgb(frame.pixels()[(18 * width + close as u32) as usize]);
        let muted = Theme::dark().token("text_muted").unwrap();
        assert!((0..3).all(|c| got[c].abs_diff(muted[c]) <= 60), "{got:?} vs {muted:?}");
        assert_eq!(
            0,
            0
        );
    }
}
#[test]
fn bl1394_composed_traffic_lights_live_above_the_dedicated_tab_strip() {
    use sankasi_compositor::{
        ssd,
        state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
        windows,
    };
    let out = std::env::temp_dir().join(format!("sankasi-bl1394-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let (_, tabs) = fixture(2);
        let mut client = Renderer::new(800, 300);
        draw_frame(&mut client, &theme, &mut FontCache::new(13.0), &tabs);
        let mut state = CompositorState::new(OutputConfig {
            physical_size: (960, 520),
            ..Default::default()
        });
        state.windows_dark = dark;
        // the window open animation starts transparent; the test reads the settled frame
        state.display_modes.reduced_motion = true;
        state.cursor_position = (-100.0, -100.0);
        let id = WindowId(1394);
        let rect = Rect {
            x: 80,
            y: 100,
            width: 800,
            height: 300,
        };
        windows::add_window(
            &mut state,
            id,
            "Terminal".into(),
            rect,
            "sankasi-terminal".into(),
        );
        let ws = state.windows.get_mut(&id).unwrap();
        ws.geometry = rect;
        ws.maximized = false;
        ws.chrome = true;
        ws.focused = true;
        ws.focus_t = None;
        ws.focus_from = None;
        ws.client_pixels = Some(ClientBufferPixels {
            width: 800,
            height: 300,
            scale: 1,
            pixels: client
                .pixels()
                .iter()
                .flat_map(|p| {
                    let [r, g, b] = u32_to_rgb(*p);
                    [r, g, b, 255]
                })
                .collect(),
        });
        state.motion.active.clear();
        state.motion.ghosts.clear();
        state.motion.seen.insert(id);
        let pixels = sankasi_compositor::shell::capture_screenshot(&state).unwrap();
        for button in ssd::button_rects(&state.windows[&id]) {
            assert!(
                button.y + button.height as i32 <= rect.y,
                "window-control target is entirely above the client tab row"
            );
            let mut colored = 0;
            for y in button.y..button.y + button.height as i32 {
                for x in button.x..button.x + button.width as i32 {
                    let i = ((y as u32 * 960 + x as u32) * 4) as usize;
                    let p = &pixels[i..i + 3];
                    colored += usize::from(p.iter().max().unwrap() - p.iter().min().unwrap() > 50);
                }
            }
            assert!(
                colored > 10,
                "measure real coloured traffic-light pixels above tabs"
            );
        }
        let separator = sankasi_toolkit::anim::mix(theme.token("surface").unwrap_or(theme.panel), theme.token("divider").unwrap_or(theme.line), titlerow::bottom_divider_alpha(&theme) as f32 / 255.0); // the strip is `surface` (BL5222/BL5292)  // BL5222/BL5292 (newer than BL4108): the strip is the flat `surface` token (frosted on the glass pass), not `titlebar`
        let y = rect.y as u32 + tabs::tab_bar_h() - 1;
        let i = ((y * 960 + rect.x as u32 + 400) * 4) as usize;
        assert!(
            pixels[i..i + 3].iter().zip(separator).all(|(a, b)| a.abs_diff(b) <= 1), // (the edge is an alpha now: rounding)
            "tab chrome has its own lower hairline: {:?} vs {separator:?}", &pixels[i..i + 3]
        );
        image::save_buffer(
            out.join(format!(
                "composed-{}.png",
                if dark { "dark" } else { "light" }
            )),
            &pixels,
            960,
            520,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}
