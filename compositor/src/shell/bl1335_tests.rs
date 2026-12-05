//! WN1: real SSD pixels carry controls, never standalone app/window labels.
use crate::state::{
    ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId, WindowState,
};

pub(crate) fn scene(dark: bool) -> (CompositorState, WindowId) {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (1280, 720),
        scale: 2.0,
        ..Default::default()
    });
    s.windows_dark = dark;
    s.display_modes.reduced_motion = true;
    s.cursor_position = (630.0, 350.0);
    let id = WindowId(1335);
    let geometry = Rect {
        x: 100,
        y: 90,
        width: 420,
        height: 180,
    };
    crate::windows::add_window(&mut s, id, String::new(), geometry, String::new());
    s.motion.active.clear();
    s.motion.ghosts.clear();
    let ws = s.windows.get_mut(&id).unwrap();
    ws.geometry = geometry;
    ws.maximized = false;
    ws.focus_t = None;
    ws.hover_t = None;
    ws.press_t = None;
    ws.client_pixels = Some(ClientBufferPixels {
        width: 840,
        height: 360,
        scale: 2,
        pixels: [40, 60, 80, 255].repeat(840 * 360),
    });
    (s, id)
}

fn bar(ws: &WindowState, scale: u32, look: &super::SsdLook) -> Vec<u8> {
    let tb = crate::ssd::titlebar_rect(ws);
    let (w, h) = (tb.width * scale, tb.height * scale);
    let mut pixels = [63, 73, 83, 255].repeat((w * h) as usize);
    super::draw_ssd_at(&mut pixels, w, h, ws, scale, (tb.x, tb.y), look);
    pixels
}

#[test]
fn bl1335_ssd_pixels_ignore_app_name_title_and_subtitle_in_every_window_state() {
    for dark in [true, false] {
        let (mut s, id) = scene(dark);
        for hc in [false, true] {
            s.display_modes.increased_contrast = hc;
            let look = super::SsdLook::for_state(&s);
            for focused in [false, true] {
                for maximized in [false, true] {
                    for scale in [1, 2] {
                        let ws = s.windows.get_mut(&id).unwrap();
                        ws.focused = focused;
                        ws.maximized = maximized;
                        ws.title.clear();
                        ws.app_id.clear();
                        let tb = crate::ssd::titlebar_rect(ws);
                        let empty = bar(ws, scale, &look);
                        // In the centre, each scanline is uninterrupted material: no title strokes.
                        let row = ws.geometry.width as usize * scale as usize * 4;
                        for y in 5 * scale..23 * scale {
                            let start = y as usize * row;
                            let reference = &empty[start + 170 * scale as usize * 4
                                ..start + 170 * scale as usize * 4 + 4];
                            // (BL3375: from 170 px, past the Always on top pin)
                            let pin = crate::ssd::pin_button_rect(ws);
                            let (pin_x, pin_w) = ((pin.x - tb.x) * scale as i32, pin.width as i32 * scale as i32);
                            for x in 170 * scale..280 * scale {
                                // the Always on top pin (BL3375) is control ink, not title text
                                if (x as i32) >= pin_x && (x as i32) < pin_x + pin_w {
                                    continue;
                                }
                                let at = start + x as usize * 4;
                                assert_eq!(
                                    &empty[at..at + 4],
                                    reference,
                                    "WN1 centre must have no text ink"
                                );
                            }
                        }

                        // Positive control: there is a real nonempty decoration and live controls.
                        assert!(empty.chunks_exact(4).any(|p| p != [63, 73, 83, 255]));
                        for title in [
                            "Files",
                            "Terminal",
                            "VERY LONG APP NAME AND DOCUMENT TITLE",
                            "App Name\nSubtitle must not appear",
                            "XWayland window title",
                        ] {
                            ws.title = title.into();
                            ws.app_id = "org.test.bl1335.OtherApp".into();
                            assert_eq!(bar(ws, scale, &look), empty,
                                "WN1: title/app identity changed SSD pixels, dark={dark} hc={hc} focused={focused} maximized={maximized} scale={scale}");
                            assert_eq!(
                                ws.title, title,
                                "metadata remains available to the top bar and switcher"
                            );
                        }
                        let tb = crate::ssd::titlebar_rect(ws);
                        let x = tb.x + tb.width as i32 / 2;
                        let y = tb.y + tb.height as i32 / 2;
                        assert!(
                            crate::ssd::hit_test_titlebar(ws, x, y),
                            "blank title area remains draggable"
                        );
                        for (i, r) in crate::ssd::button_rects(ws).iter().enumerate() {
                            assert_eq!(
                                crate::ssd::hit_test_button(
                                    ws,
                                    r.x + r.width as i32 / 2,
                                    r.y + r.height as i32 / 2
                                ),
                                Some(i),
                                "control hit targets survive"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn bl1335_title_free_cache_keys_retain_app_control_capabilities_and_tabs() {
    let (mut s, id) = scene(true);
    let look = super::SsdLook::for_state(&s);
    let ws = s.windows.get_mut(&id).unwrap();
    ws.hovered_button = Some(1);
    ws.hover_on = true;
    ws.app_id = "org.test.bl1335.Window".into();
    let keys = (
        crate::gpu::layers::deco_parts(ws, 2, &look),
        crate::gpu::layers::bar_parts(ws, 2, &look),
    );
    let normal = bar(ws, 2, &look);
    ws.title = "Terminal\nLong changing document title".into();
    ws.bound = !ws.bound;
    ws.icon_verified = !ws.icon_verified;
    assert_eq!(
        keys,
        (
            crate::gpu::layers::deco_parts(ws, 2, &look),
            crate::gpu::layers::bar_parts(ws, 2, &look)
        ),
        "title/verification metadata must not invalidate invisible SSD labels"
    );
    assert_eq!(normal, bar(ws, 2, &look));
    ws.app_id = "org.test.bl1335.OtherApp".into();
    assert_ne!(keys, (crate::gpu::layers::deco_parts(ws, 2, &look), crate::gpu::layers::bar_parts(ws, 2, &look)),
        "app changes must invalidate cached control capabilities without catalogue lookup per frame");
    assert_eq!(
        normal,
        bar(ws, 2, &look),
        "app names must still have no pixels"
    );
    // Identity can still affect the real maximize control through a window rule.
    ws.app_id = "sankasi-settings".into();
    assert!(!crate::windows::can_maximize(ws));
    assert_ne!(
        keys,
        (
            crate::gpu::layers::deco_parts(ws, 2, &look),
            crate::gpu::layers::bar_parts(ws, 2, &look)
        )
    );
    assert_ne!(
        normal,
        bar(ws, 2, &look),
        "fixed-size maximize must visibly disable, including the CPU cache"
    );
    ws.app_id.clear();
    ws.tabs = vec![
        (1, "First document".into(), true),
        (2, "Second document".into(), false),
    ];
    let tabs = bar(ws, 2, &look);
    assert_ne!(normal, tabs, "actionable tab labels must still paint");
    let tab_keys = crate::gpu::layers::bar_parts(ws, 2, &look);
    ws.tabs[0].1 = "Renamed document".into();
    assert_ne!(tab_keys, crate::gpu::layers::bar_parts(ws, 2, &look));
    assert_ne!(tabs, bar(ws, 2, &look), "visible tab rename must repaint");
}
