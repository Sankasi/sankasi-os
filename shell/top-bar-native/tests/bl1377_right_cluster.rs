//! BL1377: production target pixels, real launch-socket command, and simulated Super+D.
use sankasi_top_bar_native::{
    bar::{BarLayout, ClockFormat, Element},
    glyphs,
    text::TextRenderer,
};
use std::cell::RefCell;
use tiny_skia::Pixmap;

fn painted_span(pm: &Pixmap) -> (f32, f32) {
    let y = pm.height() / 2;
    let covered: Vec<_> = (0..pm.width())
        .filter(|x| pm.pixel(*x, y).unwrap().alpha() > 0)
        .collect();
    let first = *covered.first().expect("target paints pixels");
    let last = *covered.last().unwrap();
    (
        first as f32 + 1.0 - pm.pixel(first, y).unwrap().alpha() as f32 / 255.0,
        last as f32 + pm.pixel(last, y).unwrap().alpha() as f32 / 255.0,
    )
}

#[test]
fn bl1377_real_target_pixels_measure_28px_four_pixel_gaps_and_eight_pixel_edge() {
    let text = RefCell::new(TextRenderer::new(13.0));
    let clock = RefCell::new(TextRenderer::new(13.0));
    for width in [520.0, 900.0, 1920.0] {
        for trays in [0, 2, 14, 48] {
            let apps: Vec<_> = (0..trays)
                .map(|i| Element::TrayIcon {
                    bus_name: format!("org.bl1377.Tray{i}"),
                    icon_name: "folder".into(),
                    title: format!("Tray {i}"),
                })
                .collect();
            let mut layout = BarLayout::new();
            layout.compute_with_clock_measure(
                width,
                28.0,
                &apps,
                "",
                &|s| text.borrow_mut().measure_width(s),
                &|s| clock.borrow_mut().measure_line(s),
                3,
                "us",
                &["us".into(), "de".into()],
                ClockFormat::TwentyFour,
            );
            let mut targets: Vec<_> = layout
                .elements
                .iter()
                .filter(|(e, ..)| {
                    !matches!(
                        e,
                        Element::AppGrid
                            | Element::AppMenu
                            | Element::AppIcon { .. }
                            | Element::CentreTitle { .. }
                    )
                })
                .collect();
            targets.sort_by(|a, b| a.1.total_cmp(&b.1));
            assert!(targets.len() >= 6);
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let mut spans = Vec::new();
                let mut sheet = Pixmap::new((width * scale) as u32, (28.0 * scale) as u32).unwrap();
                for (e, x, y, w) in &targets {
                    let mut pm = sheet.clone();
                    pm.fill(tiny_skia::Color::TRANSPARENT);
                    glyphs::draw_button_states(
                        &mut pm,
                        *x,
                        *y,
                        *w,
                        28.0,
                        glyphs::ButtonState {
                            hover: 1.0,
                            ..Default::default()
                        },
                        [255; 3],
                        [255; 3],
                        [255; 3],
                        scale,
                    );
                    let (left, right) = painted_span(&pm);
                    if !matches!(e, Element::DateTime(_) | Element::KeyboardLayout(_)) {
                        assert!(
                            ((right - left) / scale - 28.0).abs() < 0.03,
                            "{e:?} painted width at {scale}: {}",
                            (right - left) / scale
                        );
                    }
                    let cx = ((left + right) / 2.0) as u32;
                    assert_eq!(
                        (0..pm.height())
                            .filter(|y| pm.pixel(cx, *y).unwrap().alpha() > 0)
                            .count(),
                        (28.0 * scale) as usize,
                        "painted target height"
                    );
                    spans.push((left / scale, right / scale));
                    glyphs::draw_button_states(
                        &mut sheet,
                        *x,
                        *y,
                        *w,
                        28.0,
                        glyphs::ButtonState {
                            hover: 1.0,
                            ..Default::default()
                        },
                        [255; 3],
                        [255; 3],
                        [255; 3],
                        scale,
                    );
                }
                for pair in spans.windows(2) {
                    assert!((pair[1].0 - pair[0].1 - 4.0).abs() < 0.03,
                        "actual target pixels must have 4 px gaps: width={width}, trays={trays}, scale={scale}, {pair:?}");
                }
                assert!(
                    (width - spans.last().unwrap().1 - 8.0).abs() < 0.03,
                    "painted outer inset"
                );
                if width == 900.0 && trays == 2 && (scale == 1.0 || scale == 2.0) {
                    let dir = std::env::temp_dir().join("bl1377-dev");
                    std::fs::create_dir_all(&dir).unwrap();
                    sheet
                        .save_png(dir.join(format!("right-cluster-targets-{scale}x.png")))
                        .unwrap();
                }
            }
        }
    }
}

#[test]
fn bl1377_bar_socket_and_super_d_alternate_minimize_all_and_restore() {
    use sankasi_compositor::{
        input::{InputSeat, KeyAction, KeyModifiers},
        launch_socket,
        state::{CompositorState, OutputConfig, Rect, WindowId},
        windows,
    };
    use std::time::{Duration, Instant};
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    assert!(
        launch_socket::start(),
        "real private compositor command socket"
    );
    let mut state = CompositorState::new(OutputConfig {
        name: "BL1377-HEADLESS".into(),
        physical_size: (1280, 720),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    for id in 1..=3 {
        windows::add_window(
            &mut state,
            WindowId(id),
            format!("BL1377 {id}"),
            Rect {
                x: 20,
                y: 60,
                width: 400,
                height: 300,
            },
            format!("org.bl1377.App{id}"),
        );
    }
    windows::minimize(&mut state, WindowId(3)); // Must never restore a previously hidden window.
    let seat = InputSeat::new(1280, 720).unwrap();
    let super_d = KeyModifiers {
        super_key: true,
        ..Default::default()
    };
    for (via_bar, hidden) in [(true, true), (false, false), (false, true), (true, false)] {
        if via_bar {
            // This is the sender used by the production bar click/Enter handlers.
            sankasi_top_bar_native::activation::request_show_desktop().unwrap();
            let start = Instant::now();
            while !launch_socket::apply_show_desktop_request(&mut state) {
                assert!(
                    start.elapsed() < Duration::from_secs(3),
                    "bar command reached compositor"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(
                !launch_socket::apply_show_desktop_request(&mut state),
                "consume each command once"
            );
        } else {
            assert!(matches!(
                seat.simulate_key_with_modifiers(32, super_d, &mut state),
                KeyAction::Dispatched(_)
            ));
        }
        // BL2529: Show Desktop staggers the minimizing (20 ms a window), so let the queue run out before looking at the windows
        let settle = Instant::now();
        while !state.show_desktop_stagger_queue.is_empty() && settle.elapsed() < Duration::from_secs(2) {
            sankasi_compositor::windows::drain_show_desktop_stagger(&mut state);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(state.show_desktop, hidden);
        for id in [WindowId(1), WindowId(2)] {
            assert_eq!(
                state.windows[&id].minimized, hidden,
                "actual window {id:?} after bar={via_bar}"
            );
        }
        assert!(
            state.windows[&WindowId(3)].minimized,
            "preserve pre-existing minimized state"
        );
    }
}
