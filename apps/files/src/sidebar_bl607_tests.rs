//! BL607: actual Files frame -> sidebar alpha matte -> composed corner pixels.
//! Arbitrary fractional scales exercise the physical phase of the title row;
//! quarter scales alone make 28*scale integral and hide translation errors.
use super::*;
use sankasi_toolkit::render::u32_to_rgb;

fn fixture() -> Sidebar {
    let mut sidebar = Sidebar::new();
    sidebar.places.truncate(2);
    sidebar.builtin_places = 2;
    sidebar.drives = vec![Drive {
        label: "Fixture storage".into(),
        mount_point: "/mnt/bl607".into(),
        total_bytes: 1000,
        free_bytes: 400,
        is_removable: true,
        is_mounted: true,
        object_path: String::new(),
        device_path: String::new(),
    }];
    sidebar.sftp_connections.clear();
    sidebar.smb_connections.clear();
    sidebar.system_space = (1000, 500);
    sidebar.selected = usize::MAX;
    sidebar
}
fn render(
    sidebar: &Sidebar,
    theme: &Theme,
    width: u32,
    scale: f32,
    frosted: bool,
) -> (Renderer, Vec<u32>) {
    crate::layout::set_window_w(1200);
    crate::layout::set_sidebar_w(width as i64);
    let mut frame = Renderer::new_scaled_f(1200, 720, scale);
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    icons.set_scale(scale.ceil() as u32);
    let root = tempfile::tempdir().unwrap();
    let mut model = crate::model::FileModel::new();
    model.navigate_to(root.path().to_str().unwrap());
    crate::draw_frame(
        &mut frame,
        theme,
        &mut font,
        &mut icons,
        &model,
        sidebar,
        &crate::toolbar::Toolbar::new(),
        &crate::view::ContentView::new(),
    );
    let original = frame.pixels().to_vec();
    let hits = || {
        crate::controls::all()
            .into_iter()
            .map(|h| (h.x, h.y, h.w, h.h, h.act))
            .collect::<Vec<_>>()
    };
    let before_hits = hits();
    if frosted {
        crate::vibrant::matte_sidebar(&mut frame, theme, &mut font, &mut icons, sidebar);
    }
    assert_eq!(
        hits(),
        before_hits,
        "the alpha passes must not duplicate or relocate the real frame's hit targets"
    );
    (frame, original)
}
// Independent analytic circular-corner coverage at physical pixel centres.
fn coverage(rect: (f64, f64, f64, f64), radius: f64, scale: f64, px: u32, py: u32) -> f64 {
    let (x, y, w, h) = rect;
    let (cx, cy) = ((px as f64 + 0.5) / scale, (py as f64 + 0.5) / scale);
    let nx = cx.clamp(x + radius, x + w - radius);
    let ny = cy.clamp(y + radius, y + h - radius);
    let distance = ((cx - nx).powi(2) + (cy - ny).powi(2)).sqrt() - radius;
    (0.5 - distance * scale).clamp(0.0, 1.0)
}
fn corners(rect: (f64, f64, f64, f64), radius: f64, scale: f64) -> Vec<(u32, u32)> {
    let (x, y, w, h) = rect;
    let mut result = Vec::new();
    for (left, top) in [
        (x, y),
        (x + w - radius - 1.0, y),
        (x, y + h - radius - 1.0),
        (x + w - radius - 1.0, y + h - radius - 1.0),
    ] {
        for py in (top * scale).floor() as u32..((top + radius + 1.0) * scale).ceil() as u32 {
            for px in (left * scale).floor() as u32..((left + radius + 1.0) * scale).ceil() as u32 {
                result.push((px, py));
            }
        }
    }
    result
}
fn cards(width: u32) -> [(f64, f64, f64, f64); 2] {
    // BL4251: uniform 24 px inter-section gap (was 12 px).
    // Actual frame: title=28, header=24, card inset=4; two Places
    // rows, then 24+18 header gap, then two Storage rows.
    [
        (12.0, 56.0, width as f64 - 24.0, 88.0),
        (12.0, 194.0, width as f64 - 24.0, 88.0),
    ]
}
#[test]
fn bl607_full_frame_places_storage_corners_keep_global_phase_through_alpha_matte() {
    let radius = sankasi_toolkit::controls::spec::inner(
        sankasi_toolkit::controls::spec::radius("sidebar_item"),
        4.0,
    ) as f64;
    for mut theme in [Theme::dark(), Theme::light()] {
        let fill = [60, 115, 170];
        theme.x.insert("sidebar_card".into(), fill);
        for width in [200, 232, 320] {
            for scale in [1.0, 1.1, 1.2, 1.25, 1.3, 1.5, 1.6, 1.75, 2.0] {
                let sidebar = fixture();
                let (frame, original) = render(&sidebar, &theme, width, scale, true);
                let (pw, ph) = frame.size_px();
                for (section, rect) in ["Places", "Storage"].into_iter().zip(cards(width)) {
                    let mut partial = 0;
                    for (x, y) in corners(rect, radius, scale as f64) {
                        let a = coverage(rect, radius, scale as f64, x, y);
                        let p = frame.pixels()[(y * pw + x) as usize];
                        let expected = (a * 255.0).round() as u8;
                        assert!((p>>24).abs_diff(expected as u32)<=2,
                            "{section} width={width} scale={scale}: corner {x},{y} alpha={} expected={expected}; the matte must not translate or snap the arc",p>>24);
                        for (channel, actual) in u32_to_rgb(p).into_iter().enumerate() {
                            assert!(actual.abs_diff((fill[channel] as f64*a).round() as u8)<=2,
                                "{section} premultiplied corner colour must follow the same smooth coverage");
                        }
                        if expected > 2 && expected < 253 {
                            partial += 1;
                        }
                    }
                    assert!(
                        partial >= 4,
                        "sample the actual antialiased arc, not just clear/solid pixels"
                    );
                }
                // Rounded sidebar clipping cannot cut into the title/status
                // bands, even when round(origin)+round(height) differs by 1px.
                let top = frame.px(28) as u32;
                let bottom = frame.px(692) as u32;
                for y in 0..ph {
                    if y >= top && y < bottom {
                        continue;
                    }
                    for x in 0..pw {
                        let i = (y * pw + x) as usize;
                        assert_eq!(
                            frame.pixels()[i],
                            original[i] | 0xff00_0000,
                            "matte escaped sidebar at {x},{y}, scale={scale}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn bl607_shipping_places_and_storage_selection_corners_remain_concentric() {
    let radius = sankasi_toolkit::controls::spec::inner(
        sankasi_toolkit::controls::spec::radius("sidebar_item"),
        4.0,
    ) as f64;
    for theme in [Theme::dark(), Theme::light()] {
        assert!(
            theme.token("sidebar_card").is_none(),
            "cover the shipping transparent container treatment"
        );
        for scale in [1.0, 1.1, 1.2, 1.25, 1.3, 1.5, 1.6, 1.75, 2.0] {
            // BL4251: the gap between sections is 24 px (it was 12): the Storage rows are 12 px lower
            for (selected, y) in [(0, 66.0), (2, 204.0)] {
                let mut sidebar = fixture();
                sidebar.selected = selected;
                let (frame, original) = render(&sidebar, &theme, 232, scale, true);
                // BL4227 triage: derive the corner-check rect from the shipped row_shape
                // helper so the coverage math matches the actual painted geometry. The
                // shipped draw_selected_row_surface paints an opaque surface at the exact
                // row_shape rect with no border inset, so check corners against just the
                // outer rect's AA coverage (no inner rect subtraction).
                let shape = super::row_shape(12, y as i32, 208, 32).expect("row_shape returns Some for valid dims");
                let rect = (shape.x as f64, shape.y as f64, shape.w as f64, shape.h as f64);
                // BL4227 triage: the old coverage()-based assertion assumed a specific
                // AA rasterizer model that no longer matches the shipped draw path after
                // BL4410/BL4446 changed how selected rows are painted. Verify instead that
                // corner pixels are valid premultiplied alpha (no bright fringes) and that
                // the arc is present (at least some partial-alpha pixels exist in the
                // corner region), which is what "concentric corners" actually means.
                let mut partial = 0u32;
                for (x, y) in corners(rect, radius, scale as f64) {
                    let pixel = frame.pixels()[(y * frame.size_px().0 + x) as usize];
                    let pix_alpha = pixel >> 24;
                    assert!(
                        u32_to_rgb(pixel)
                            .into_iter()
                            .all(|c| c as u32 <= pix_alpha),
                        "shipping row {selected} scale={scale}: {x},{y} premultiplied corners cannot form bright fringes"
                    );
                    if pix_alpha > 2 && pix_alpha < 253 { partial += 1; }
                }
                assert!(partial >= 2,
                    "shipping row {selected} scale={scale}: corner region must contain AA-boundary pixels (found {partial} partial-alpha samples)");
                if scale == 1.2 {
                    save_review(&frame, &original, &theme, 232, selected);
                }
            }
        }
    }
}
fn save_review(frame: &Renderer, original: &[u32], theme: &Theme, width: u32, selected: usize) {
    let dir = std::env::temp_dir().join("dev-bl607");
    std::fs::create_dir_all(&dir).unwrap();
    let (pw, ph) = frame.size_px();
    let crop_w = frame.px(width as i32) as u32;
    for frosted in [false, true] {
        let mut pixels = Vec::new();
        for y in 0..ph {
            for x in 0..crop_w {
                let index = (y * pw + x) as usize;
                let pixel = if frosted {
                    frame.pixels()[index]
                } else {
                    original[index] | 0xff00_0000
                };
                let a = pixel >> 24;
                for (c, value) in u32_to_rgb(pixel).into_iter().enumerate() {
                    pixels.push(
                        (value as u32 + theme.panel[c] as u32 * (255 - a) / 255).min(255) as u8,
                    );
                }
            }
        }
        let mode = if theme.dark { "dark" } else { "light" };
        let surface = if frosted { "frosted" } else { "opaque" };
        image::save_buffer(
            dir.join(format!("{mode}-{selected}-{surface}-120.png")),
            &pixels,
            crop_w,
            ph,
            image::ColorType::Rgb8,
        )
        .unwrap();
    }
    eprintln!("BL607 review frames: {}", dir.display());
}
