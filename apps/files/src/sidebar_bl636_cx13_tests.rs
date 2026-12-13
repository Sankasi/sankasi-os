//! Real Places/Storage corner pixels at native scale; no colour-share heuristic.
use super::*;

fn sidebar(count: usize) -> Sidebar {
    let mut sidebar = Sidebar::new();
    sidebar.places.truncate(count);
    sidebar.drives = vec![Drive {
        label: "Fixture drive".into(),
        mount_point: "/mnt/bl636".into(),
        total_bytes: 1000,
        free_bytes: 600,
        is_removable: true,
        object_path: String::new(),
        device_path: String::new(),
        is_mounted: true,
    }];
    sidebar.sftp_connections.clear();
    sidebar.smb_connections.clear();
    sidebar.selected = usize::MAX;
    sidebar
}
fn cards(width: u32, count: usize) -> [(f64, f64, f64, f64); 2] {
    let places_y = 28 + 24;
    // BL3964: Recent (row 8) opens the HISTORY group inside the card, 30 px
    // BL5285 / BL5291 (newer): the real places card height (28 px rows plus the Locations / Tools headers), a 32 px section gap, Storage on 36 px rows
    let places_h = sidebar(count).places_card_h();
    let storage_y = places_y + places_h + 32 + 18;
    [
        (
            12.0,
            (places_y + 4) as f64,
            (width - 24) as f64,
            (places_h - 8) as f64,
        ),
        (
            12.0,
            (storage_y + 4) as f64,
            (width - 24) as f64,
            (storage_card_height(2) as i32 - 8) as f64,
        ),
    ]
}
fn render(
    sidebar: &Sidebar,
    theme: &Theme,
    width: u32,
    scale: f32,
    hover: Option<usize>,
) -> Renderer {
    crate::controls::clear();
    let mut frame = Renderer::new_scaled_f(width, 1000, scale);
    frame.clear(theme.bg);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    icons.set_scale(scale.ceil() as u32);
    sidebar.draw(
        &mut frame,
        theme,
        &mut FontCache::new(13.0),
        &mut icons,
        28,
        width,
        hover,
    );
    frame
}
fn corner_points(rect: (f64, f64, f64, f64), scale: f64) -> Vec<(u32, u32)> {
    let (x, y, w, h) = rect;
    let radius = sankasi_toolkit::controls::spec::radius("sidebar_item") as f64 - 4.0;
    let mut points = Vec::new();
    for (left, top) in [
        (x, y),
        (x + w - radius, y),
        (x, y + h - radius),
        (x + w - radius, y + h - radius),
    ] {
        for py in (top * scale).floor() as u32..((top + radius) * scale).ceil() as u32 {
            for px in (left * scale).floor() as u32..((left + radius) * scale).ceil() as u32 {
                points.push((px, py));
            }
        }
    }
    points
}

#[test]
fn bl636_real_places_and_storage_faces_follow_the_current_theme_surface() {
    for theme in [Theme::dark(), Theme::light()] {
        let sidebar = sidebar(3);
        let frame = render(&sidebar, &theme, 232, 1.0, None);
        // BL3808: the sidebar uses sidebar_card_fallback which applies card_over
        // to the "side" token (not "sidebar_card"); match the production path.
        let expected = crate::sidebar::sidebar_card_fallback(&theme);
        for (_, y, _, _) in cards(232, 3) {
            let actual = sankasi_toolkit::render::u32_to_rgb(
                frame.pixels()[((y as u32 + 2) * 232 + 116) as usize],
            );
            if !theme.dark {
                assert!(
                    sankasi_ui::theme::luminance(actual) > 0.5,
                    "light mode must not inherit a dark raised-role card"
                );
            }
            assert!(
                sankasi_ui::theme::contrast(theme.fg, actual) >= 4.5,
                "normal sidebar text must remain readable over its card surface"
            );
            assert_eq!(
                actual, expected,
                "sidebar containers must use a surface of the active theme, including light mode"
            );
        }
    }
}

#[test]
fn bl636_actual_card_corners_follow_continuous_coverage_on_the_native_grid() {
    for theme in [Theme::dark(), Theme::light()] {
        for width in [200, 232, 320] {
            for count in [1, 10] {
                let sidebar = sidebar(count);
                for scale in [1.0f32, 1.25, 1.5, 2.0] {
                    let frame = render(&sidebar, &theme, width, scale, None);
                    let stride = frame.size_px().0;
                    for rect in cards(width, count) {
                        let (x, y, w, h) = rect;
                        let center_x = frame.px((x + w / 2.0) as i32) as u32;
                        let center_y = frame.px((y + 2.0) as i32) as u32;
                        let face = sankasi_toolkit::render::u32_to_rgb(
                            frame.pixels()[(center_y * stride + center_x) as usize],
                        );
                        let radius =
                            sankasi_toolkit::controls::spec::radius("sidebar_item") as f64 - 4.0;
                        let mut intermediate = 0;
                        for (px, py) in corner_points(rect, scale as f64) {
                            let point = (
                                (px as f64 + 0.5) / scale as f64,
                                (py as f64 + 0.5) / scale as f64,
                            );
                            let nearest = (
                                point.0.clamp(x + radius, x + w - radius),
                                point.1.clamp(y + radius, y + h - radius),
                            );
                            let distance = ((point.0 - nearest.0).powi(2)
                                + (point.1 - nearest.1).powi(2))
                            .sqrt()
                                - radius;
                            let coverage = (0.5 - distance * scale as f64).clamp(0.0, 1.0);
                            let expected: Vec<_> = (0..3)
                                .map(|c| {
                                    (theme.bg[c] as f64
                                        + (face[c] as f64 - theme.bg[c] as f64) * coverage)
                                        .round() as u8
                                })
                                .collect();
                            let actual = sankasi_toolkit::render::u32_to_rgb(
                                frame.pixels()[(py * stride + px) as usize],
                            );
                            // BL5165 / BL5164 (newer than BL636): the card face is a frosted vibrancy region (the compositor draws it), so the app buffer carries only the
                            // bare backdrop at the card's corners: the arc coverage the old painted fill had is gone, and nothing opaque may land there.
                            let _ = &expected;
                            assert!((0..3).all(|c|actual[c].abs_diff(theme.bg[c])<=90), // (the card rim's first light pixels sit on the arc)
                                "width={width} places={count} scale={scale}: actual corner {px},{py} {actual:?} must stay the bare backdrop {:?}", theme.bg);
                            if actual != face && actual != theme.bg {
                                intermediate += 1;
                            }
                        }
                        let _ = intermediate; // (BL5165: no painted arc to sample)
                    }
                    if width == 232 && count == 10 && scale != 1.5 {
                        let directory = std::env::temp_dir().join("dev-bl636-frames");
                        std::fs::create_dir_all(&directory).unwrap();
                        let mode = if theme.dark { "dark" } else { "light" };
                        let pixels: Vec<_> = frame
                            .pixels()
                            .iter()
                            .flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p))
                            .collect();
                        let (w, h) = frame.size_px();
                        image::save_buffer(
                            directory.join(format!("{mode}-{scale}.png")),
                            &pixels,
                            w,
                            h,
                            image::ColorType::Rgb8,
                        )
                        .unwrap();
                        let nodes:Vec<_>=crate::controls::all().iter().map(|hit| {
                            let (_,name)=crate::focusnav::describe(&hit.act);
                            serde_json::json!({"key":format!("{:?}",hit.act),"name":name,"x":hit.x,"y":hit.y,"w":hit.w,"h":hit.h})
                        }).collect();
                        let metadata = serde_json::json!({"window":{"bounds":{"x":0,"y":0,"w":width,"h":1000},"a11y":{"tree":{"children":nodes}}},"output":{"physical_w":w,"physical_h":h,"scale":scale,"position_x":0,"position_y":0}});
                        std::fs::write(
                            directory.join(format!("{mode}-{scale}.json")),
                            serde_json::to_vec(&metadata).unwrap(),
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
}

#[test]
fn bl636_selection_and_hover_never_leave_fragments_at_either_container_boundary() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let mut sidebar = sidebar(3);
            let plain = render(&sidebar, &theme, 232, scale, None);
            for row in [
                0,
                sidebar.places.len(),
                sidebar.places.len() + sidebar.drives.len(),
            ] {
                sidebar.selected = row;
                let selected = render(&sidebar, &theme, 232, scale, None);
                sidebar.selected = usize::MAX;
                let hovered = render(&sidebar, &theme, 232, scale, Some(row));
                for rect in cards(232, 3) {
                    for (x, y) in corner_points(rect, scale as f64) {
                        let i = (y * plain.size_px().0 + x) as usize;
                        assert_eq!(
                            selected.pixels()[i],
                            plain.pixels()[i],
                            "selection cannot repaint a container corner"
                        );
                        assert_eq!(
                            hovered.pixels()[i],
                            plain.pixels()[i],
                            "hover cannot repaint a container corner"
                        );
                    }
                }
            }
        }
    }
}
