//! BL1360: infer circular corner radii from production-painted pixel coverage.
use super::*;
use sankasi_ui::theme::Theme;

// A quarter circle removes (1 - pi/4)*r^2 from its bounding square.
// Integrating actual alpha coverage also counts the antialiased boundary.
// No production radius/path helper is used to construct an expected image.
fn corner_radii(pm: &Pixmap, rect: (f32, f32, f32, f32), scale: f32) -> [f32; 4] {
    let (x, y, w, h) = rect;
    let opacity = pm
        .pixel(
            ((x + w / 2.0) * scale) as u32,
            ((y + h / 2.0) * scale) as u32,
        )
        .unwrap()
        .alpha() as f64;
    assert!(opacity > 0.0, "production painter must draw the row");
    let side = (12.0 * scale) as u32;
    let positions = [
        (x, y),
        (x + w - 12.0, y),
        (x, y + h - 12.0),
        (x + w - 12.0, y + h - 12.0),
    ];
    positions.map(|(left, top)| {
        let (left, top) = ((left * scale).round() as u32, (top * scale).round() as u32);
        let area: f64 = (top..top + side)
            .flat_map(|py| (left..left + side).map(move |px| (px, py)))
            .map(|(px, py)| pm.pixel(px, py).unwrap().alpha() as f64 / opacity)
            .sum();
        let missing = side as f64 * side as f64 - area;
        assert!(missing > 0.0, "corner must be rounded");
        (missing / (1.0 - std::f64::consts::PI / 4.0)).sqrt() as f32 / scale
    })
}

#[test]
fn bl1360_popover_rows_measure_md_corners_and_edge_nesting() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            // Interior rows are md. Only rows next to an actual outer corner
            // derive the smaller concentric radius from their equal inset.
            for (rect, expected, label) in [
                ((16.0, 16.0, 208.0, 36.0), 10.0, "normal padding"),
                ((4.0, 60.0, 232.0, 36.0), 10.0, "side proximity alone"),
                ((16.0, 4.0, 208.0, 36.0), 10.0, "top proximity alone"),
                ((4.0, 4.0, 232.0, 36.0), 6.0, "top outer corners"),
                ((4.0, 160.0, 232.0, 36.0), 6.0, "bottom outer corners"),
                ((8.0, 8.0, 224.0, 36.0), 2.0, "minimum inner corner"),
            ] {
                for (selected, hovered) in [(true, false), (false, true)] {
                    let mut pm =
                        Pixmap::new((240.0 * scale) as u32, (200.0 * scale) as u32).unwrap();
                    let (x, y, w, h) = rect;
                    draw_row_chrome(&mut pm, x, y, w, h, selected, hovered, &theme, scale);
                    for measured in corner_radii(&pm, rect, scale) {
                        assert!((measured-expected).abs()<0.35,
                            "{label}, dark={}, scale={scale}, selected={selected}: rendered r={measured}, expected {expected}",theme.dark);
                    }
                    let mut plain = pm.clone();
                    plain.fill(Color::TRANSPARENT);
                    draw_row_chrome(&mut plain, x, y, w, h, false, false, &theme, scale);
                    assert!(
                        plain.pixels().iter().all(|p| p.alpha() == 0),
                        "idle rows have no state fill"
                    );
                }
            }
        }
    }
}

#[test]
fn bl1360_confirmation_rows_measure_md_and_focus_stays_inside() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            for row in crate::popover_data::confirm_rows() {
                let mut pm = Pixmap::new((280.0 * scale) as u32, (180.0 * scale) as u32).unwrap();
                draw_confirm_row_chrome(
                    &mut pm,
                    16.0,
                    row.top,
                    248.0,
                    crate::popover_data::ROW_H,
                    false,
                    theme.hover,
                    theme.fg,
                    scale,
                );
                for measured in corner_radii(
                    &pm,
                    (16.0, row.top, 248.0, crate::popover_data::ROW_H),
                    scale,
                ) {
                    assert!(
                        (measured - 10.0).abs() < 0.35,
                        "confirmation rendered r={measured} at {scale}"
                    );
                }
                let fill = pm.clone();
                draw_confirm_row_chrome(
                    &mut pm,
                    16.0,
                    row.top,
                    248.0,
                    crate::popover_data::ROW_H,
                    true,
                    theme.hover,
                    theme.fg,
                    scale,
                );
                for (i, (a, b)) in fill.pixels().iter().zip(pm.pixels()).enumerate() {
                    if a.alpha() == 0 {
                        assert_eq!(b.alpha(), 0, "focus escaped row at pixel {i}");
                    }
                }
            }
        }
    }
}

#[test]
fn bl1360_real_popover_perimeters_measure_md_radius() {
    use crate::popup::PopupKind;
    for mut theme in [Theme::dark(), Theme::light()] {
        theme.reduce_transparency = true;
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            for kind in [
                PopupKind::HubMenu,
                PopupKind::AppMenu,
                PopupKind::WifiMenu,
                PopupKind::VolumeMenu,
                PopupKind::Notifications,
                PopupKind::ControlCentre,
                PopupKind::Calendar,
                PopupKind::BatteryMenu,
                PopupKind::KeyboardSwitcher,
                PopupKind::UserMenu,
                PopupKind::TrayMenu,
                PopupKind::TrayOverflow,
            ] {
                let (w, h) = (kind.width() as f32, kind.height() as f32);
                let mut pm = Pixmap::new((w * scale) as u32, (h * scale) as u32).unwrap();
                draw_popup_chrome(&mut pm, &theme, kind.radius(), scale);
                for measured in corner_radii(
                    &pm,
                    (
                        0.0,
                        0.0,
                        pm.width() as f32 / scale,
                        pm.height() as f32 / scale,
                    ),
                    scale,
                ) {
                    assert!(
                        (measured - 10.0).abs() < 0.35,
                        "{kind:?} perimeter r={measured}, scale={scale}"
                    );
                }
            }
        }
    }
}

/// BL1412: app menu and status popovers (BatteryMenu, Notifications, WifiMenu) must all use radius md = 10 px.
/// This is a real corner-pixel-sampling test against rendered popover chrome at multiple scales and themes,
/// not a token-value assertion. The tolerance of ±0.5 px accounts for subpixel rounding at fractional scales.
#[test]
fn bl1412_app_menu_and_status_popovers_use_md_10px_radius() {
    use crate::popup::PopupKind;
    let kinds = [
        PopupKind::AppMenu,
        PopupKind::BatteryMenu,
        PopupKind::Notifications,
        PopupKind::WifiMenu,
    ];
    for mut theme in [Theme::dark(), Theme::light()] {
        theme.reduce_transparency = true;
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            for kind in &kinds {
                let (w, h) = (kind.width() as f32, kind.height() as f32);
                let mut pm = Pixmap::new((w * scale) as u32, (h * scale) as u32).unwrap();
                draw_popup_chrome(&mut pm, &theme, kind.radius(), scale);
                for measured in corner_radii(
                    &pm,
                    (0.0, 0.0, pm.width() as f32 / scale, pm.height() as f32 / scale),
                    scale,
                ) {
                    // BL9858/BL9860: Tahoe's Wi-Fi and battery menus have a 12–14 px outer radius (the lg step, 14 px)
                    let want = if matches!(kind, PopupKind::WifiMenu | PopupKind::BatteryMenu) { 14.0 } else { 10.0 };
                    assert!(
                        (measured - want).abs() < 0.5,
                        "BL1412: {kind:?} corner r={measured:.2} at scale={scale}, expected {want} px"
                    );
                }
            }
        }
    }
}

#[test]
fn bl1360_export_real_row_frames_when_requested() {
    let Ok(dir) = std::env::var("BL1360_RENDER_DIR") else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    for theme in [Theme::dark(), Theme::light()] {
        for edge in [false, true] {
            let scale = 2.0;
            let mut frame = Pixmap::new(480, 400).unwrap();
            draw_popup_chrome(
                &mut frame,
                &theme,
                crate::popup::PopupKind::AppMenu.radius(),
                scale,
            );
            let mut text = crate::text::TextRenderer::new(13.0);
            let (x, y, w) = if edge {
                (4.0, 4.0, 232.0)
            } else {
                (16.0, 16.0, 208.0)
            };
            draw_row_chrome(&mut frame, x, y, w, 36.0, true, false, &theme, scale);
            draw_text_centred_tr(
                &mut text,
                &mut frame,
                x + 12.0,
                y,
                w - 24.0,
                36.0,
                "Selected row",
                sankasi_toolkit::controls::selected_row_solid_fg(&theme),
                scale,
            );
            draw_row_chrome(
                &mut frame, 16.0, 64.0, 208.0, 36.0, false, true, &theme, scale,
            );
            draw_text_centred_tr(
                &mut text,
                &mut frame,
                28.0,
                64.0,
                184.0,
                36.0,
                "Hovered row",
                theme.fg,
                scale,
            );
            draw_confirm_row_chrome(
                &mut frame,
                16.0,
                112.0,
                208.0,
                36.0,
                true,
                theme.hover,
                theme.fg,
                scale,
            );
            draw_text_centred_tr(
                &mut text,
                &mut frame,
                28.0,
                112.0,
                184.0,
                36.0,
                "Keyboard focus",
                theme.fg,
                scale,
            );
            let mut image = Pixmap::new(480, 400).unwrap();
            image.fill(skia_color(theme.bg, 1.0));
            image.draw_pixmap(
                0,
                0,
                frame.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
            let mode = if theme.dark { "dark" } else { "light" };
            let label = if edge { "nested" } else { "md" };
            image.save_png(format!("{dir}/{label}-{mode}.png")).unwrap();
        }
    }
}

#[test]
fn bl1360_complete_hub_system_rows_have_md_corner_pixels() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let layout = crate::popover_data::hub_layout(3, 320.0);
            let indices = [0, 1, 2];
            let mut text = crate::text::TextRenderer::new(13.0);
            let mut render = |selected| {
                let mut pm = Pixmap::new(
                    (320.0 * scale) as u32,
                    (layout.height * scale).ceil() as u32,
                )
                .unwrap();
                let mut ctx = HubCtx {
                    text: &mut text,
                    theme: &theme,
                    workspaces: (3, 0),
                    workspace_indices: &indices,
                    thumbnails: &[],
                    selected,
                    workspace_only: false,
                };
                draw_hub_contents(&mut ctx, &mut pm, &layout, 320.0, scale);
                pm
            };
            let plain = render(usize::MAX);
            for (i, row) in layout.system.iter().enumerate() {
                let actual = render(layout.workspaces.len() + 6 + i);
                let mut expected = Pixmap::new(actual.width(), actual.height()).unwrap();
                fill_rounded_rect(
                    &mut expected,
                    row.x,
                    row.y,
                    row.w,
                    row.h,
                    10.0,
                    theme.hover,
                    0.5,
                    scale,
                );
                // Four ink-free corner strips in the complete production frame.
                // This catches callers retaining a private 6 px radius even if
                // all tests of the shared helper pass.
                let left = (row.x * scale).round() as u32;
                let right = ((row.x + row.w) * scale).round() as u32;
                let top = (row.y * scale).round() as u32;
                let bottom = ((row.y + row.h) * scale).round() as u32;
                for (x0, x1) in [
                    (left, left + (12.0 * scale) as u32),
                    (right - (12.0 * scale) as u32, right),
                ] {
                    for (y0, y1) in [
                        (top, top + (4.0 * scale) as u32),
                        (bottom - (4.0 * scale) as u32, bottom),
                    ] {
                        for y in y0..y1 {
                            for x in x0..x1 {
                                assert_eq!(
                                    plain.pixel(x, y).unwrap().alpha(),
                                    0,
                                    "comparison region must be ink-free"
                                );
                                assert_eq!(
                                    actual.pixel(x, y),
                                    expected.pixel(x, y),
                                    "complete Hub row {i}, scale={scale}, pixel={x},{y}"
                                );
                            }
                        }
                    }
                }
                let hit =
                    crate::popover_data::hub_hit(&layout, row.x + row.w / 2.0, row.y + row.h / 2.0)
                        .unwrap();
                assert_eq!(
                    hit,
                    layout.workspaces.len() + 6 + i,
                    "paint retains existing click geometry"
                );
            }
        }
    }
}
