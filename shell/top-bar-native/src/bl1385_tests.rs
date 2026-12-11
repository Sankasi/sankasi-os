//! Measure production status-row pixels and the same rectangles used for clicks.
#[allow(unused_imports)] // BL4845 warnings sweep
use super::*;
use crate::draw::{draw_popup_chrome, draw_status_switch, draw_status_toggle_row};
use tiny_skia::{Pixmap, Transform};

fn rgb(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 3] {
    let p = pm
        .pixel((x * scale).floor() as u32, (y * scale).floor() as u32)
        .unwrap();
    [p.red(), p.green(), p.blue()]
}

#[test]
fn bl1385_real_rows_measure_track_thumb_icon_label_and_hit_targets() {
    use crate::control_center as cc;
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        let mut text = crate::text::TextRenderer::new(13.0);
        for scale in [1., 1.25, 1.5, 2.] {
            for on in [false, true] {
                let layout = cc::layout(false);
                let mut frame = Pixmap::new((340. * scale) as u32, (150. * scale) as u32).unwrap();
                // BL3771: each tile's glyph and its icon_palette category.
                for (i, (icon, cat, label)) in [
                    ("wifi", "network", "Wi-Fi"),
                    ("bluetooth", "network", "Bluetooth"),
                    ("bell", "notifications", "Do Not Disturb"),
                ]
                .into_iter()
                .enumerate()
                {
                    let row = layout.tiles[i];
                    draw_status_toggle_row(
                        &mut frame,
                        &mut text,
                        &theme,
                        row.x,
                        row.y,
                        row.w,
                        icon,
                        cat,
                        label,
                        if on { 1. } else { 0. },
                        cc::has_detail(cc::TILES[i]),
                        true,
                        scale,
                    );
                    // Real click behaviour: the 36px row includes its lower edge
                    // up to (but not including) the following gap.
                    assert!(row.contains(row.x + 1., row.y + 35.9));
                    assert!(!row.contains(row.x + 1., row.y + 36.));
                    let (sx, sy, _, _) = crate::status_menu::toggle_rect(row.x, row.y, row.w);
                    let width = frame.width();
                    let points: Vec<_> = frame
                        .pixels()
                        .iter()
                        .enumerate()
                        .filter(|(n, p)| {
                            let x = (*n as u32 % width) as f32 / scale;
                            let y = (*n as u32 / width) as f32 / scale;
                            p.alpha() > 0 && x >= sx - 1. && y >= row.y && y < row.y + 36.
                        })
                        .map(|(n, _)| (n as u32 % width, n as u32 / width))
                        .collect();
                    let bounds = |ps: &[(u32, u32)]| {
                        (
                            ps.iter().map(|p| p.0).min().unwrap(),
                            ps.iter().map(|p| p.1).min().unwrap(),
                            ps.iter().map(|p| p.0).max().unwrap() + 1,
                            ps.iter().map(|p| p.1).max().unwrap() + 1,
                        )
                    };
                    let (x0, y0, x1, y1) = bounds(&points);
                    assert!(
                        ((x1 - x0) as f32 / scale - 36.).abs() <= 1.,
                        "real track width {x0}..{x1} at {scale}"
                    );
                    assert!(
                        ((y1 - y0) as f32 / scale - 20.).abs() <= 1.,
                        "real track height {y0}..{y1} at {scale}"
                    );
                    // BL1711: the knob is white on and off, as in Settings
                    let thumb = [255; 3];
                    // BL4916/BL5137: compute expected track from the same source the renderer uses
                    // (draw_status_switch mixes switch_track(false,...) toward theme.accent).
                    let off_track = sankasi_toolkit::standard::switch_track(false, true, theme.dark);
                    let expected_track = if on { theme.accent } else { off_track };
                    assert_eq!(
                        rgb(&frame, sx + if on { 6. } else { 30. }, sy + 10., scale),
                        expected_track,
                        "exact track role"
                    );
                    assert_eq!(
                        rgb(&frame, sx + if on { 26. } else { 10. }, sy + 10., scale),
                        thumb,
                        "exact thumb role"
                    );
                    let thumb_points: Vec<_> = points
                        .into_iter()
                        .filter(|&(x, y)| {
                            let p = frame.pixel(x, y).unwrap();
                            [p.red(), p.green(), p.blue()] == thumb && p.alpha() == 255
                        })
                        .collect();
                    let (tx0, ty0, tx1, ty1) = bounds(&thumb_points);
                    assert!(
                        ((tx1 - tx0) as f32 / scale - 16.).abs() <= 2.
                            && ((ty1 - ty0) as f32 / scale - 16.).abs() <= 2.,
                        "real thumb is 16px: {tx0},{ty0}..{tx1},{ty1}"
                    );
                    let ink_in = |left: f32, right: f32| {
                        frame
                            .pixels()
                            .iter()
                            .enumerate()
                            .filter(|(n, p)| {
                                let x = (*n as u32 % width) as f32 / scale;
                                let y = (*n as u32 / width) as f32 / scale;
                                p.alpha() > 0
                                    && x >= left
                                    && x < right
                                    && y >= row.y
                                    && y < row.y + 36.
                            })
                            .count()
                    };
                    assert!(
                        ink_in(row.x, row.x + 22.) > 10,
                        "leading {icon} must actually render"
                    );
                    assert!(
                        ink_in(row.x + 28., sx - 40.) > 20,
                        "{label} text must actually render"
                    );
                    if cc::has_detail(cc::TILES[i]) {
                        let ch = cc::chevron_rect(&row);
                        assert!(
                            !ch.contains(sx + 18., sy + 10.),
                            "clicking switch must not expand details"
                        );
                        assert!(row.contains(sx + 18., sy + 10.));
                    }
                    println!("BL1385 {label} dark={} on={on} scale={scale}: track={},{},{}x{} thumb={}x{} row hit=36",theme.dark,x0,y0,x1-x0,y1-y0,tx1-tx0,ty1-ty0);
                }
                if scale == 1. {
                    if let Some(dir) = std::env::var_os("BL1385_EVIDENCE_DIR") {
                        let dir = std::path::PathBuf::from(dir);
                        std::fs::create_dir_all(&dir).unwrap();
                        let mut preview = Pixmap::new(frame.width(), frame.height()).unwrap();
                        preview.fill(tiny_skia::Color::from_rgba8(
                            theme.panel[0],
                            theme.panel[1],
                            theme.panel[2],
                            255,
                        ));
                        draw_popup_chrome(&mut preview, &theme, 12.0, scale);
                        preview.draw_pixmap(
                            0,
                            0,
                            frame.as_ref(),
                            &tiny_skia::PixmapPaint::default(),
                            Transform::identity(),
                            None,
                        );
                        preview
                            .save_png(dir.join(format!(
                                "menu-{}-{}.png",
                                if theme.dark { "dark" } else { "light" },
                                if on { "on" } else { "off" }
                            )))
                            .unwrap();
                        // Preserve alpha so these are the real row buffers.
                        frame
                            .save_png(dir.join(format!(
                                "{}-{}.png",
                                if theme.dark { "dark" } else { "light" },
                                if on { "on" } else { "off" }
                            )))
                            .unwrap();
                    }
                }
            }
        }
    }
}

#[test]
fn bl1385_wifi_hit_rect_matches_painted_switch_and_dnd_animation_endpoints() {
    let theme = sankasi_ui::theme::Theme::dark();
    let (x, y, w, h) = crate::popover_data::wifi_switch_rect(320.);
    let expected = crate::status_menu::toggle_rect(
        crate::popover_data::PAD,
        crate::popover_data::PAD,
        320. - 2. * crate::popover_data::PAD,
    );
    assert_eq!((x, y, w, h), expected);
    for t in [0., 0.5, 1.] {
        let mut pm = Pixmap::new(320, 80).unwrap();
        draw_status_switch(&mut pm, x, y, t, &theme, 1.);
        let thumb = rgb(&pm, x + 10. + 16. * t, y + 10., 1.);
        let want = [255u8; 3]; // BL1711: a white knob at every point of the slide
        assert_eq!(
            thumb, want,
            "DND slide keeps the same thumb palette and 16px travel"
        );
    }
}
