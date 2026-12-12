//! Shell -> PTY -> VT -> actual app renderer -> compositor focus presentation.
use super::*;
use sankasi_compositor::{
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    windows,
};
#[test]
fn bl582_real_shell_content_stays_visible_when_switching_files_and_terminal() {
    let config = TermConfig {
        width: 640,
        height: 360,
        ..TermConfig::default()
    };
    let mut tabs = TabManager::new_with_size(&config, 640, 360);
    tabs.new_tab(&config);
    let started = tabs.active_tab_mut().spawn_program("/bin/sh", &[
        "-c".into(), r#"printf '\033[2J\033[HBL582 Terminal visible\r\n'; read answer; printf 'COMMAND:%s\r\n' "$answer"; read finish"#.into(),
    ], "Terminal");
    assert!(started, "{}", tabs.active_tab_mut().state.all_text());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !tabs
        .active_tab_mut()
        .state
        .all_text()
        .contains("BL582 Terminal visible")
    {
        tabs.poll_output();
        assert!(
            std::time::Instant::now() < deadline,
            "real shell output did not reach the terminal grid"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // Input is actually executed by the shell; it is not feed_line test data.
    tabs.active_tab_mut()
        .pty
        .as_ref()
        .unwrap()
        .write_input(b"hello\n");
    while !tabs
        .active_tab_mut()
        .state
        .all_text()
        .contains("COMMAND:hello")
    {
        tabs.poll_output();
        assert!(
            std::time::Instant::now() < deadline,
            "shell did not execute input"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    tabs.active_tab_mut().state.cursor_visible = false;
    let theme = Theme::dark();
    let mut image = Renderer::new(640, 360);
    draw_frame(&mut image, &theme, &mut FontCache::new(13.0), &tabs);
    // Count ink only in the first actual grid row, excluding chrome/tabs/cursor.
    let top = crate::tabs::grid_top() as usize;
    let ink: Vec<_> = (top..top + 18)
        .flat_map(|y| (16..210).map(move |x| y * 640 + x))
        .filter(|i| image.pixels()[*i] != sankasi_toolkit::render::rgb_to_u32(theme.bg))
        .collect();
    assert!(
        ink.len() > 100,
        "the real prompt row must contain visible glyphs"
    );
    let rgba: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255])
        .collect();
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (800, 600),
        scale: 1.0,
        ..Default::default()
    });
    // Windows open with an animation (they start transparent); this test reads the settled frame, so the animation is off
    state.display_modes.reduced_motion = true;
    let terminal = WindowId(5821);
    let files = WindowId(5822);
    let rect = Rect {
        x: 60,
        y: 100,
        width: 640,
        height: 360,
    };
    for (id, title, app, pixels) in [
        (terminal, "Terminal", "sankasi-terminal", rgba.clone()),
        (
            files,
            "Files",
            "sankasi-files",
            [30, 70, 110, 255].repeat(640 * 360),
        ),
    ] {
        windows::add_window(&mut state, id, title.into(), rect, app.into());
        let win = state.windows.get_mut(&id).unwrap();
        win.geometry = rect;
        win.maximized = false;
        win.client_pixels = Some(ClientBufferPixels {
            width: 640,
            height: 360,
            scale: 1,
            pixels,
        });
    }
    for id in [files, terminal, files, terminal] {
        windows::activate(&mut state, id);
        let focused = &state.windows[&state.focused_window.unwrap()];
        assert_eq!(
            (focused.title.as_str(), focused.app_id.as_str()),
            if id == terminal {
                ("Terminal", "sankasi-terminal")
            } else {
                ("Files", "sankasi-files")
            }
        );
        let frame = sankasi_compositor::shell::capture_screenshot(&state).unwrap();
        if id == terminal {
            image::save_buffer(
                "/tmp/bl582-terminal-dev.png",
                &frame,
                800,
                600,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
        // Every real glyph pixel must be this window's buffer, never Files underneath.
        for i in &ink {
            let dst = (((rect.y as usize + i / 640) * 800) + rect.x as usize + i % 640) * 4;
            let expected = if id == terminal {
                &rgba[i * 4..i * 4 + 3]
            } else {
                &[30, 70, 110]
            };
            assert_eq!(
                &frame[dst..dst + 3],
                expected,
                "focused identity must match its displayed client pixels"
            );
        }
    }
}
