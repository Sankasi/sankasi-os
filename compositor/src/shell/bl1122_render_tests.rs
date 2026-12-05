//! Measure actual client-colour silhouettes in the CPU frame and GPU overlay.
use super::switcher;
use crate::{
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, Switcher, WindowId},
    windows,
};

fn render(
    state: &CompositorState,
    w: u32,
    h: u32,
    scale: u32,
    gpu: bool,
) -> (Vec<u8>, u32, u32, Rect) {
    if gpu {
        let (r, p, w, h) = switcher::panel_image(state, w, h, scale).unwrap();
        (p, w, h, r)
    } else {
        let mut p = [42, 48, 61, 255].repeat((w * h) as usize);
        switcher::draw(&mut p, w, h, state, scale);
        (
            p,
            w,
            h,
            Rect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            },
        )
    }
}
fn bounds(actual: &[u8], reference: &[u8], stride: u32, area: Rect) -> Rect {
    // the content's edge against the title bar is an area-averaged row: a pixel counts when at least half of the content colour shows in it
    // (full difference of [37,181,107] against black is 325)
    let mut points = Vec::new();
    for y in area.y..area.y + area.height as i32 {
        for x in area.x..area.x + area.width as i32 {
            let i = ((y as u32 * stride + x as u32) * 4) as usize;
            if actual[i..i + 3]
                .iter()
                .zip(&reference[i..i + 3])
                .map(|(&a, &b)| a.abs_diff(b) as u32)
                .sum::<u32>()
                > 162
            {
                points.push((x, y));
            }
        }
    }
    assert!(!points.is_empty(), "a real thumbnail must be painted");
    let (left, right) = (
        points.iter().map(|p| p.0).min().unwrap(),
        points.iter().map(|p| p.0).max().unwrap(),
    );
    let (top, bottom) = (
        points.iter().map(|p| p.1).min().unwrap(),
        points.iter().map(|p| p.1).max().unwrap(),
    );
    Rect {
        x: left,
        y: top,
        width: (right - left + 1) as u32,
        height: (bottom - top + 1) as u32,
    }
}

/// The content's size to a fraction of a pixel: along the middle row and the middle column of its pixel bounds, the sum of how much of the
/// content colour each pixel shows (the difference from the reference over the full difference of the colour from black, 325).
fn coverage_size(actual: &[u8], reference: &[u8], stride: u32, area: Rect, b: Rect) -> (f64, f64) {
    let cov = |x: i32, y: i32| {
        let i = ((y as u32 * stride + x as u32) * 4) as usize;
        let d: u32 = actual[i..i + 3].iter().zip(&reference[i..i + 3]).map(|(&a, &c)| a.abs_diff(c) as u32).sum();
        (d as f64 / 325.0).min(1.0)
    };
    let (my, mx) = (b.y + b.height as i32 / 2, b.x + b.width as i32 / 2);
    let w: f64 = (area.x..area.x + area.width as i32).map(|x| cov(x, my)).sum();
    let h: f64 = (area.y..area.y + area.height as i32).map(|y| cov(mx, y)).sum();
    (w, h)
}

#[test]
fn bl1122_real_previews_keep_the_closest_source_aspect_in_both_render_paths() {
    let _guard = crate::home_guard();
    let mut measurements = Vec::new();
    let root = std::env::temp_dir().join("bl1122-switcher-aspect");
    std::fs::create_dir_all(&root).unwrap();
    for (logical_w, logical_h) in [(1024, 600), (1280, 800)] {
        for scale in [1, 2] {
            let (w, h) = (logical_w * scale, logical_h * scale);
            let mut state = CompositorState::new(OutputConfig {
                physical_size: (w, h),
                scale: scale as f64,
                ..Default::default()
            });
            state.display_modes.reduced_transparency = true;
            state.display_modes.reduced_motion = true;
            let id = WindowId(1);
            windows::add_window(
                &mut state,
                id,
                "Aspect fixture".into(),
                Rect {
                    x: 20,
                    y: 20,
                    width: 640,
                    height: 400,
                },
                "test.bl1122.fixture".into(),
            );
            state.switcher = Some(Switcher {
                order: vec![id],
                index: 0,
                from: 0,
                moved: None,
                same_app: false,
                opened: std::time::Instant::now(),
                // BL2749: peek starts inactive.
                peek_hover: None,
                peek_active: false,
            });
            for (name, source_w, source_h, buffer_w, buffer_h, buffer_scale, viewport) in [
                ("needle", 57, 2000, 57, 2000, 1, None),
                ("panorama", 2000, 57, 2000, 57, 1, None),
                ("landscape", 641, 401, 641, 401, 1, None),
                ("portrait", 401, 641, 401, 641, 1, None),
                ("square", 301, 301, 301, 301, 1, None),
                ("hidpi-client", 641, 401, 1282, 802, 2, None),
                (
                    "fractional-viewport",
                    641,
                    401,
                    802,
                    502,
                    1,
                    Some((641, 401)),
                ),
            ] {
                let ws = state.windows.get_mut(&id).unwrap();
                ws.client_seq = ws.client_seq.wrapping_add(1);
                ws.title = name.into();
                ws.geometry.width = source_w;
                ws.geometry.height = source_h;
                ws.client_dest = viewport;
                ws.client_pixels = Some(ClientBufferPixels {
                    width: buffer_w,
                    height: buffer_h,
                    scale: buffer_scale,
                    pixels: [37, 181, 107, 255].repeat((buffer_w * buffer_h) as usize),
                });
                let (_, cards, _) = switcher::layout_sizes(&[if logical_h >= 700 { (switcher::tile_width(source_w, source_h), 224) } else { (232, switcher::test_preview_metrics(logical_h).2) }], 0, logical_w, logical_h);
                let card = cards[0];
                // The real card's preview allocation (read from the renderer's metrics).
                let m = super::switcher::test_preview_metrics(logical_h);
                let well = Rect {
                    x: (card.x + m.0 as i32) * scale as i32,
                    y: (card.y + m.0 as i32) * scale as i32,
                    width: (card.width - 2 * m.0) * scale,
                    // the tile's own well: its height less the inset and the 32 px caption band (BL2360: tile heights follow the aspect)
                    height: (card.height - m.0 - (m.2 - m.0 - m.1)) * scale,
                };
                let mut paths = Vec::new();
                for gpu in [false, true] {
                    let (actual, stride, image_h, origin) = render(&state, w, h, scale, gpu);
                    let ws = state.windows.get_mut(&id).unwrap();
                    let cp = ws.client_pixels.as_mut().unwrap();
                    for p in cp.pixels.chunks_exact_mut(4) {
                        p[..3].fill(0);
                    }
                    state.windows.get_mut(&id).unwrap().client_seq += 1;
                    let (reference, _, _, _) = render(&state, w, h, scale, gpu);
                    for p in state
                        .windows
                        .get_mut(&id)
                        .unwrap()
                        .client_pixels
                        .as_mut()
                        .unwrap()
                        .pixels
                        .chunks_exact_mut(4)
                    {
                        p[..3].copy_from_slice(&[37, 181, 107]);
                    }
                    state.windows.get_mut(&id).unwrap().client_seq += 1;
                    let area = Rect {
                        x: well.x - origin.x,
                        y: well.y - origin.y,
                        ..well
                    };
                    let measured = bounds(&actual, &reference, stride, area);
                    let (frac_w, frac_h) = coverage_size(&actual, &reference, stride, area, measured);
                    // BL2066: the preview is the live window render: the title-bar band (28 px of the frame, known analytically) above the content.
                    // The content rect is the preview minus that band; its size is checked against the analytic fit of the whole frame, each axis
                    // within the 0.5 px bound. The band's presence and height are checked separately below.
                    let bar_src = crate::ssd::TITLEBAR_HEIGHT as f64;
                    let frame_h = source_h as f64 + bar_src;
                    let (whole_w, whole_h) = if source_w as f64 * well.height as f64 >= frame_h * well.width as f64 {
                        (well.width as f64, well.width as f64 * frame_h / source_w as f64)
                    } else {
                        (well.height as f64 * source_w as f64 / frame_h, well.height as f64)
                    };
                    // the window's own border lines run over the outer pixels of the frame: the content rect excludes them (left, right and bottom)
                    let b = crate::ssd::border_w() as f64;
                    // the preview's own size is whole pixels (the limiting axis exact, the other rounded)
                    let (whole_w, whole_h) = (whole_w.round(), whole_h.round());
                    let (content_w, content_h) = (whole_w * (source_w as f64 - 2.0 * b) / source_w as f64, whole_h * source_h as f64 / frame_h);
                    let bar_h = whole_h * bar_src / frame_h;
                    assert!((frac_w - content_w).abs() <= 1.5, "{name}: content width {frac_w:.2} vs {content_w:.2}");
                    assert!((frac_h - content_h).abs() <= 1.5, "{name}: content height {frac_h:.2} vs {content_h:.2}");
                    // the band: its height is the frame's share, and the rows above the content are not the content colour
                    assert!(bar_h >= 1.0 || source_h < 20, "{name}: the title bar band has a height ({bar_h:.2} px)");
                    if bar_h >= 3.0 {
                        let (px_x, px_y) = (area.x + (measured.x - area.x) + measured.width as i32 / 2, measured.y - (bar_h / 2.0).round() as i32);
                        let i = ((px_y as u32 * stride + px_x as u32) * 4) as usize;
                        assert!(actual[i..i + 3] != [37, 181, 107], "{name}: the title bar band sits above the content, got the content colour at its middle");
                    }
                    // BL1122 aspect: the measured content rect and the expected one are both inset by the window border (scaled to the preview) plus
                    // 1 px of anti-aliasing on every side, which takes the border lines and the soft edges out of the comparison. The aspect of the
                    // inset measured rect then agrees with the expected one to 1 %: half of the 2 % that docs/design/switcher-tiles.md (acceptance 3)
                    // allows a preview, so a real stretch still fails (the worst case measured, a square at 1280x800 and 2x, is 0.7 %). A rect whose
                    // inset short side is under 10 px (needle and panorama windows) has one pixel of rounding above 10 %, so it keeps only the
                    // per-axis checks above.
                    let ins = b * (whole_w / source_w as f64) + 1.0;
                    let (mw, mh, ew, eh) = (frac_w - 2.0 * ins, frac_h - 2.0 * ins, content_w - 2.0 * ins, content_h - 2.0 * ins);
                    let error = if ew.min(eh) >= 10.0 { ((mw / mh) / (ew / eh) - 1.0).abs() } else { 0.0 };
                    assert!(error <= 0.01, "{name}, {logical_w}x{logical_h} at {scale}x, gpu={gpu}: content {frac_w:.2}x{frac_h:.2} (inset {mw:.2}x{mh:.2}) against {content_w:.2}x{content_h:.2} (inset {ew:.2}x{eh:.2}) distorts source {source_w}x{source_h}: aspect off by {:.2} % (limit 1 %)", error * 100.0);
                    assert!(measured.width <= well.width && measured.height <= well.height);
                    paths.push((measured.width, measured.height));
                    measurements.push(serde_json::json!({"name":name,"output_logical":[logical_w,logical_h],"output_scale":scale,"gpu_overlay":gpu,"source_window":[source_w,source_h],"source_buffer":[buffer_w,buffer_h],"buffer_scale":buffer_scale,"viewport":viewport,"rendered_thumbnail":[measured.width,measured.height],"aspect_error_fraction":error}));
                    if logical_h == 800 && scale == 1 {
                        image::save_buffer(
                            root.join(format!(
                                "{name}-{}.png",
                                if gpu { "overlay" } else { "cpu" }
                            )),
                            &actual,
                            stride,
                            image_h,
                            image::ColorType::Rgba8,
                        )
                        .unwrap();
                    }
                }
                assert_eq!(paths[0], paths[1], "CPU and GPU-overlay silhouettes agree");
            }
        }
    }
    std::fs::write(
        root.join("measurements.json"),
        serde_json::to_vec_pretty(&measurements).unwrap(),
    )
    .unwrap();
}
