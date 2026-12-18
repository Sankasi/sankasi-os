//! BL586: spec pixels for the complete server-side title bar, independent of its look/geometry constants.
use sankasi_compositor::{
    shell::{self, ssd_paint::SsdLook},
    ssd,
    state::{CompositorState, OutputConfig, Rect, WindowId},
    theme::Theme,
    windows,
};

fn pixel(frame: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * width + x) * 4) as usize;
    frame[offset..offset + 4].try_into().unwrap()
}

#[test]
fn bl586_titlebar_surface_divider_and_control_pixels() {
    ssd::set_buttons_left(true);
    let mut state = CompositorState::new(OutputConfig::default());
    let id = WindowId(586);
    windows::add_window(
        &mut state,
        id,
        "Chrome fixture".into(),
        Rect {
            x: 71,
            y: 103,
            width: 400,
            height: 240,
        },
        "bl586.fixture".into(),
    );
    // Values come from the approved palettes and §3 of look-and-feel.md, not SsdLook.
    for (name, dark, surface, divider) in [
        ("obsidian-black", true, [25, 29, 35, 255], [48, 54, 64, 255]),
        (
            "sankasi-silver",
            false,
            [246, 247, 249, 255],
            [232, 235, 240, 255],
        ),
    ] {
        let mut theme = Theme::default();
        theme.id = name.into();
        theme.colours.error = "#123456".into();
        theme.colours.accent = "#654321".into();
        let look = SsdLook::for_windows(&theme, dark);
        for maximized in [false, true] {
            for focused in [false, true] {
                let mut window = state.windows[&id].clone();
                window.focused = focused;
                window.maximized = maximized;
                for scale in [1, 2] {
                    let bar = ssd::titlebar_rect(&window);
                    assert_eq!(bar.height, 28);
                    let width = 400 * scale;
                    let sentinel = [69, 81, 102, 255];
                    let mut frame = sentinel.repeat((width * 40 * scale) as usize);
                    shell::draw_ssd_at(
                        &mut frame,
                        width,
                        40 * scale,
                        &window,
                        scale,
                        (bar.x, bar.y),
                        &look,
                    );
                    if scale == 1 && !maximized {
                        let output = std::env::temp_dir().join("sankasi-bl586-chrome");
                        std::fs::create_dir_all(&output).unwrap();
                        image::save_buffer(
                            output.join(format!("{name}-focused-{focused}.png")),
                            &frame,
                            width,
                            40,
                            image::ColorType::Rgba8,
                        )
                        .unwrap();
                    }
                    let label =
                        format!("{name}, focused={focused}, maximized={maximized}, scale={scale}");
                    // The lower six rows must be title_bar too: catch the old thick separator band.
                    for y in 4 * scale..27 * scale {
                        assert_eq!(
                            pixel(&frame, width, 300 * scale, y),
                            surface,
                            "{label}: title_bar row {y}"
                        );
                    }
                    for y in 27 * scale..28 * scale {
                        assert_eq!(
                            pixel(&frame, width, 300 * scale, y),
                            if focused { divider } else { surface },
                            "{label}: divider row {y}"
                        );
                    }
                    assert_eq!(
                        pixel(&frame, width, 300 * scale, 28 * scale),
                        sentinel,
                        "{label}: chrome must not paint client content"
                    );
                    // BL5292 loop #99: the macOS metrics — centres at the 20 px hit
                    // insets' middles (30, 50, 70), identity colours #FF5F57/#FEBC2E/#28C840.
                    for (index, x, color) in [
                        (2, 30, [255, 95, 87]),
                        (0, 50, [254, 188, 46]),
                        (1, 70, [40, 200, 64]),
                    ] {
                        let actual = pixel(&frame, width, x * scale, 14 * scale);
                        if focused {
                            assert_eq!(&actual[..3], &color, "{label}: identity at x{x}");
                        } else {
                            let spread =
                                |rgb: &[u8]| rgb.iter().max().unwrap() - rgb.iter().min().unwrap();
                            assert!(
                                spread(&actual[..3]) < spread(&color),
                                "{label}: inactive control at x{x} must be desaturated"
                            );
                        }
                        assert_eq!(
                            ssd::hit_test_button(&window, bar.x + x as i32, bar.y + 14),
                            Some(index),
                            "{label}: hit target at x{x}"
                        );
                    }
                }
            }
        }
    }
}
