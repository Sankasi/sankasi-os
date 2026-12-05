//! §3.1 acceptance from composed window pixels, independent of SSD constants.
use sankasi_compositor::{
    ssd,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    windows::{self, motion},
};
use std::collections::{HashMap, HashSet};

const FRAME: (u32, u32) = (640, 400);
const CLIENT: [u8; 4] = [31, 51, 73, 255];
// Approved identities from look-and-feel.md, not palette or geometry helpers.
const IDENTITIES: [[u8; 3]; 3] = [[232, 100, 90], [232, 180, 74], [90, 186, 168]];

fn pixel(frame: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * width + x) * 4) as usize;
    frame[at..at + 4].try_into().unwrap()
}

fn matches(pixel: [u8; 4], identity: [u8; 3], background: [u8; 4]) -> bool {
    // Recover coverage against the rendered background on this same row.
    // Keeping edges above 10% coverage catches fractional-size growth that
    // measuring only nearly-solid identity pixels could hide.
    let direction = [0, 1, 2].map(|c| identity[c] as i64 - background[c] as i64);
    let delta = [0, 1, 2].map(|c| pixel[c] as i64 - background[c] as i64);
    let norm: i64 = direction.iter().map(|v| v * v).sum();
    let dot: i64 = (0..3).map(|c| direction[c] * delta[c]).sum();
    norm > 0
        && dot * 10 > norm
        && dot * 100 <= norm * 105
        && (0..3).all(|c| (delta[c] * norm - direction[c] * dot).abs() <= 6 * norm)
}

fn render(dark: bool, unified: bool, scale: u32) -> (CompositorState, Vec<u8>, WindowId) {
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (FRAME.0 * scale, FRAME.1 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    state.windows_dark = dark;
    state.active_theme.id = if dark {
        "obsidian-black"
    } else {
        "sankasi-silver"
    }
    .into();
    state.active_theme.variant = if dark { "dark" } else { "light" }.into();
    // Deliberately unrelated theme status colours must not recolour identities.
    state.active_theme.colours.error = "#112233".into();
    state.active_theme.colours.accent = "#554477".into();
    state.display_modes.reduced_motion = true;
    let id = WindowId(1340);
    windows::add_window(
        &mut state,
        id,
        "Rendered conformance fixture".into(),
        Rect {
            x: 96,
            y: 112,
            width: 320,
            height: 180,
        },
        "bl1340.fixture".into(),
    );
    windows::set_focus(&mut state, Some(id));
    state.motion.active.clear();
    let window = state.windows.get_mut(&id).unwrap();
    window.focus_t = None;
    window.focus_from = None;
    window.chrome = !unified;
    window.unified_title = unified.then_some(80);
    window.client_pixels = Some(ClientBufferPixels {
        width: window.geometry.width,
        height: window.geometry.height,
        scale: 1,
        pixels: CLIENT.repeat((window.geometry.width * window.geometry.height) as usize),
    });
    let mut frame = [13, 17, 27, 255].repeat((FRAME.0 * FRAME.1 * scale * scale) as usize);
    motion::draw_windows(
        &mut frame,
        FRAME.0 * scale,
        FRAME.1 * scale,
        &state,
        scale,
        true,
    );
    (state, frame, id)
}

#[test]
fn bl1340_composed_discs_and_pointer_targets_match_section_3_1() {
    struct Side(bool);
    impl Drop for Side {
        fn drop(&mut self) {
            ssd::set_buttons_left(self.0);
        }
    }
    let _side = Side(ssd::buttons_left());
    ssd::set_buttons_left(true);
    let evidence = std::env::var_os("BL1340_EVIDENCE_DIR").map(std::path::PathBuf::from);
    if let Some(path) = &evidence {
        std::fs::create_dir_all(path).unwrap();
    }
    let mut measurements = Vec::new();
    for dark in [true, false] {
        for unified in [false, true] {
            for scale in [1, 2, 3] {
                let (state, frame, id) = render(dark, unified, scale);
                let width = FRAME.0 * scale;
                let height = FRAME.1 * scale;
                let window = &state.windows[&id];
                let label = format!(
                    "{}-{}-{scale}x",
                    if dark { "dark" } else { "light" },
                    if unified { "unified" } else { "conventional" }
                );
                // Locate the rendered client edge, rather than deriving the
                // controls' padding from button_rects or geometry constants.
                let client_row = (window.geometry.y as u32 + window.geometry.height / 2) * scale;
                let client_left = (0..width)
                    .find(|&x| pixel(&frame, width, x, client_row) == CLIENT)
                    .expect("actual client pixels");
                let background_x = client_left + 180 * scale;
                let mut bounds = Vec::new();
                let mut rendered_colours = Vec::new();
                let mut hit_rectangles = Vec::new();
                for (identity_index, identity) in IDENTITIES.into_iter().enumerate() {
                    // Follow the component containing a solid identity pixel,
                    // excluding unrelated faint frame edges of similar hue.
                    let seed = (0..height)
                        .flat_map(|y| (client_left..client_left + 80 * scale).map(move |x| (x, y)))
                        .find(|&(x, y)| {
                            pixel(&frame, width, x, y)
                                == [identity[0], identity[1], identity[2], 255]
                        })
                        .expect("rendered solid identity pixel");
                    let mut points = Vec::new();
                    let mut seen = HashSet::new();
                    let mut pending = vec![seed];
                    while let Some((x, y)) = pending.pop() {
                        if !seen.insert((x, y))
                            || !matches(
                                pixel(&frame, width, x, y),
                                identity,
                                pixel(&frame, width, background_x, y),
                            )
                        {
                            continue;
                        }
                        points.push((x, y));
                        if x > 0 {
                            pending.push((x - 1, y));
                        }
                        if y > 0 {
                            pending.push((x, y - 1));
                        }
                        if x + 1 < width {
                            pending.push((x + 1, y));
                        }
                        if y + 1 < height {
                            pending.push((x, y + 1));
                        }
                    }
                    assert!(!points.is_empty(), "{label}: missing identity {identity:?}");
                    let left = points.iter().map(|p| p.0).min().unwrap();
                    let right = points.iter().map(|p| p.0).max().unwrap() + 1;
                    let top = points.iter().map(|p| p.1).min().unwrap();
                    let bottom = points.iter().map(|p| p.1).max().unwrap() + 1;
                    assert_eq!(
                        (right - left, bottom - top),
                        (12 * scale, 12 * scale),
                        "{label}: painted diameter, identity {identity_index}"
                    );
                    let center = ((left + right) as f64 / 2., (top + bottom) as f64 / 2.);
                    let radius = (right - left) as f64 / 2.;
                    // Check the two-dimensional silhouette against a circle.
                    // A square/diamond with the same bounding box must fail.
                    for y in top..bottom {
                        for x in left..right {
                            let distance = ((x as f64 + 0.5 - center.0).powi(2)
                                + (y as f64 + 0.5 - center.1).powi(2))
                            .sqrt();
                            let ink = matches(
                                pixel(&frame, width, x, y),
                                identity,
                                pixel(&frame, width, background_x, y),
                            );
                            if distance < radius - 0.75 {
                                assert!(ink, "{label}: missing circle interior at {x},{y}");
                            }
                            if distance > radius + 0.75 {
                                assert!(!ink, "{label}: non-round corner at {x},{y}");
                            }
                        }
                    }
                    let mut colours = HashMap::new();
                    for &(x, y) in &points {
                        *colours.entry(pixel(&frame, width, x, y)).or_insert(0usize) += 1;
                    }
                    let dominant = colours
                        .into_iter()
                        .max_by_key(|(_, count)| *count)
                        .unwrap()
                        .0;
                    assert_eq!(
                        dominant,
                        [identity[0], identity[1], identity[2], 255],
                        "{label}: fixed resting identity"
                    );
                    rendered_colours.push(dominant);
                    // Measure target geometry against the painted centre, then
                    // probe pointer routing outside the visible 12px circle.
                    let index = [2, 0, 1][identity_index];
                    let target = ssd::button_rects(window)[index];
                    hit_rectangles.push((target.x, target.y, target.width, target.height));
                    assert_eq!(
                        (target.width, target.height),
                        (28, 28),
                        "{label}: actual hit rectangle (look-and-feel 3.1: 28 x 28)"
                    );
                    assert_eq!(
                        (target.x as f64 + 14., target.y as f64 + 14.),
                        (center.0 / scale as f64, center.1 / scale as f64),
                        "{label}: target centred on painted disc"
                    );
                    for dy in -14..14 {
                        for dx in -14..14 {
                            let x = center.0 as i32 / scale as i32 + dx;
                            let y = center.1 as i32 / scale as i32 + dy;
                            let hit = ssd::hit_test_button(window, x, y)
                                .expect("entire 28x28 target routes to a button");
                            // Each target is its own: 28 px apart, none shares a column.
                            assert_eq!(hit, index, "{label}: every point of a target routes to its own button");
                        }
                    }
                    let cx = center.0 as i32 / scale as i32;
                    let cy = center.1 as i32 / scale as i32;
                    assert_eq!(ssd::hit_test_button(window, cx, cy - 15), None);
                    assert_eq!(ssd::hit_test_button(window, cx, cy + 14), None);
                    bounds.push((left, right, top, bottom));
                }
                assert_eq!(
                    bounds[0].0 - client_left,
                    8 * scale,
                    "{label}: painted left padding"
                );
                for pair in bounds.windows(2) {
                    assert_eq!(
                        pair[1].0 - pair[0].0,
                        28 * scale,
                        "{label}: measured centre spacing"
                    );
                    assert_eq!(
                        pair[1].0 - pair[0].1,
                        16 * scale,
                        "{label}: measured clearance"
                    );
                    assert_eq!(
                        (pair[0].2, pair[0].3),
                        (pair[1].2, pair[1].3),
                        "{label}: aligned centres"
                    );
                }
                measurements.push(serde_json::json!({"case":label,"scale":scale,"client_left":client_left,"painted_bounds":bounds,"rendered_identity_rgba":rendered_colours,"hit_rectangles_logical":hit_rectangles,"pointer_probes_per_target":400}));
                if let Some(path) = &evidence {
                    if scale == 1 {
                        image::save_buffer(
                            path.join(format!("{label}.png")),
                            &frame,
                            width,
                            height,
                            image::ColorType::Rgba8,
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
    if let Some(path) = &evidence {
        std::fs::write(
            path.join("measurements.json"),
            serde_json::to_vec_pretty(&measurements).unwrap(),
        )
        .unwrap();
    }
}
