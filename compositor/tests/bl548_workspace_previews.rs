//! BL548: actual client content in workspace previews, including GPU cache keys.
use sankasi_compositor::{
    shell::overview,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    windows,
};
use std::time::{Duration, Instant};

fn desk(scale: u32) -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (1280 * scale, 720 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    for (id, workspace, color) in [(1, 0, [210, 40, 60]), (2, 1, [30, 200, 80])] {
        windows::add_window(
            &mut state,
            WindowId(id),
            format!("client {id}"),
            Rect {
                x: 160,
                y: 100,
                width: 640,
                height: 360,
            },
            "test.preview".into(),
        );
        windows::move_window_to_workspace(&mut state, WindowId(id), workspace);
        let ws = state.windows.get_mut(&WindowId(id)).unwrap();
        ws.chrome = false;
        ws.geometry = Rect {
            x: 160,
            y: 100,
            width: 640,
            height: 360,
        };
        ws.client_pixels = Some(ClientBufferPixels {
            width: 64,
            height: 36,
            scale: 1,
            pixels: color
                .into_iter()
                .chain([255])
                .collect::<Vec<_>>()
                .repeat(64 * 36),
        });
        ws.client_seq = id;
    }
    overview::open(&mut state);
    state.overview.as_mut().unwrap().opened = Instant::now() - Duration::from_secs(1);
    state
}

fn strip_piece(state: &CompositorState, scale: u32) -> overview::Piece {
    overview::pieces(state, 1280 * scale, 720 * scale, scale)
        .into_iter()
        .find(|p| p.part == overview::Part::Strips)
        .unwrap()
}

fn sample(piece: &overview::Piece, strip: Rect, scale: u32) -> [u8; 3] {
    // Inside the window at logical (480, 220), away from labels and borders.
    let x = (strip.x + strip.width as i32 * 480 / 1280) * scale as i32 - piece.rect.x;
    let y = (strip.y + strip.height as i32 * 220 / 720) * scale as i32 - piece.rect.y;
    let i = (y as usize * piece.rect.width as usize + x as usize) * 4;
    piece.px[i..i + 3].try_into().unwrap()
}

#[test]
fn previews_show_each_workspaces_client_and_refresh_on_damage() {
    for scale in [1, 2] {
        let mut state = desk(scale);
        let layout = overview::layout_now(&state).unwrap();
        let before = strip_piece(&state, scale);
        assert_eq!(sample(&before, layout.strips[0], scale), [210, 40, 60]);
        assert_eq!(sample(&before, layout.strips[1], scale), [30, 200, 80]);
        assert_eq!(
            before.key,
            strip_piece(&state, scale).key,
            "unchanged frame reuses GPU cache"
        );
        let ws = state.windows.get_mut(&WindowId(2)).unwrap();
        ws.client_pixels.as_mut().unwrap().pixels = [40, 70, 220, 255].repeat(64 * 36);
        ws.client_prev = ws.client_seq;
        ws.client_seq += 1;
        ws.client_rows = Some((0, 36));
        let after = strip_piece(&state, scale);
        assert_eq!(sample(&after, layout.strips[0], scale), [210, 40, 60]);
        assert_eq!(sample(&after, layout.strips[1], scale), [40, 70, 220]);
        assert_ne!(
            before.key, after.key,
            "damage must invalidate GPU strip upload"
        );
        let mut cpu = vec![0; (1280 * scale * 720 * scale * 4) as usize];
        overview::draw(&mut cpu, 1280 * scale, 720 * scale, &state, scale);
        let full = overview::Piece {
            part: overview::Part::All,
            rect: Rect {
                x: 0,
                y: 0,
                width: 1280 * scale,
                height: 720 * scale,
            },
            px: cpu,
            key: 0,
        };
        assert_eq!(
            sample(&full, layout.strips[1], scale),
            [40, 70, 220],
            "CPU and GPU piece use live content"
        );
    }
}

#[test]
fn previews_follow_stacking_hide_minimized_windows_and_clip_to_their_strip() {
    let scale = 1;
    let mut state = desk(scale);
    windows::move_window_to_workspace(&mut state, WindowId(2), 0);
    state.windows.get_mut(&WindowId(2)).unwrap().geometry = state.windows[&WindowId(1)].geometry;
    windows::activate(&mut state, WindowId(2));
    let layout = overview::layout_now(&state).unwrap();
    let green = strip_piece(&state, scale);
    assert_eq!(sample(&green, layout.strips[0], scale), [30, 200, 80]);
    windows::activate(&mut state, WindowId(1));
    let red = strip_piece(&state, scale);
    assert_eq!(sample(&red, layout.strips[0], scale), [210, 40, 60]);
    assert_ne!(
        green.key, red.key,
        "raising a window refreshes the GPU preview"
    );
    state.windows.get_mut(&WindowId(1)).unwrap().minimized = true;
    assert_eq!(
        sample(&strip_piece(&state, scale), layout.strips[0], scale),
        [30, 200, 80]
    );
    // A window far outside the workspace must not paint across neighbouring tiles or labels.
    state.windows.get_mut(&WindowId(2)).unwrap().geometry = Rect {
        x: -1280,
        y: -720,
        width: 3840,
        height: 2160,
    };
    let oversized = strip_piece(&state, scale);
    let strip = layout.strips[0];
    let mut changed = 0;
    for y in 0..oversized.rect.height {
        for x in 0..oversized.rect.width {
            let p = ((y * oversized.rect.width + x) * 4) as usize;
            if oversized.px[p..p + 4] == red.px[p..p + 4] {
                continue;
            }
            changed += 1;
            let (gx, gy) = (x as i32 + oversized.rect.x, y as i32 + oversized.rect.y);
            assert!(
                gx >= strip.x + 4
                    && gx < strip.x + strip.width as i32 - 4
                    && gy >= strip.y + 4
                    && gy < strip.y + strip.height as i32 - 4,
                "preview leaked at ({gx}, {gy}) outside its strip interior"
            );
        }
    }
    assert!(
        changed > 100,
        "oversized window must still draw visible cropped content"
    );
}

#[test]
fn protected_client_content_is_not_exposed_in_workspace_previews() {
    let mut state = desk(1);
    let layout = overview::layout_now(&state).unwrap();
    let visible = strip_piece(&state, 1);
    state.windows.get_mut(&WindowId(2)).unwrap().protection =
        sankasi_compositor::or10::Protection::Protected;
    let protected = strip_piece(&state, 1);
    assert_eq!(sample(&protected, layout.strips[1], 1), [0, 0, 0]);
    assert_eq!(sample(&protected, layout.strips[0], 1), [210, 40, 60]);
    assert_ne!(
        visible.key, protected.key,
        "protection invalidates uploaded preview pixels"
    );
}

fn preview_pixel(piece: &overview::Piece, strip: Rect, scale: u32) -> [u8; 4] {
    let x = (strip.x + strip.width as i32 * 480 / 1280) * scale as i32 - piece.rect.x;
    let y = (strip.y + strip.height as i32 * 220 / 720) * scale as i32 - piece.rect.y;
    let i = (y as usize * piece.rect.width as usize + x as usize) * 4;
    piece.px[i..i + 4].try_into().unwrap()
}

fn preview_buffer(state: &mut CompositorState, width: u32, height: u32, rgba: [u8; 4]) {
    let window = state.windows.get_mut(&WindowId(2)).unwrap();
    window.client_pixels = Some(ClientBufferPixels {
        width, height, scale: 1, pixels: rgba.repeat((width * height) as usize),
    });
    window.client_prev = window.client_seq;
    window.client_seq += 1;
    window.client_rows = Some((0, height));
}

fn assert_preview_over(actual: [u8; 4], background: [u8; 4], source: [u8; 4]) {
    let inverse = 1.0 - source[3] as f32 / 255.0;
    for channel in 0..4 {
        let expected = (source[channel] as f32 + background[channel] as f32 * inverse).round() as u8;
        assert!(actual[channel].abs_diff(expected) <= 1,
            "premultiplied preview source {source:?} over {background:?}: got {actual:?}, expected channel {channel}={expected}");
    }
}

#[test]
fn bl548_client_alpha_damage_composites_over_the_workspace_preview() {
    for scale in [1, 2] {
        // Exercise both ordinary sampling and the four-sample downscale path.
        for (width, height) in [(64, 36), (640, 360)] {
            let mut state = desk(scale);
            let layout = overview::layout_now(&state).unwrap();
            state.windows.get_mut(&WindowId(2)).unwrap().client_pixels = None;
            let placeholder = strip_piece(&state, scale);
            let background = preview_pixel(&placeholder, layout.strips[1], scale);
            preview_buffer(&mut state, width, height, [0, 0, 0, 0]);
            let transparent = strip_piece(&state, scale);
            assert_eq!(preview_pixel(&transparent, layout.strips[1], scale), background,
                "transparent client damage must reveal the preview backing instead of painting black");
            // BL3706: since BL3918 (design spec 5b) a preview is suspended on its e4 shadow, and a fully transparent client lets the shadow
            // show where the opaque placeholder covered it, by a few alpha units: so the two strips are visibly identical (within 12 per
            // channel everywhere) but no longer byte-identical, and need not share one GPU upload key.
            assert_eq!(transparent.px.len(), placeholder.px.len());
            let worst = transparent.px.iter().zip(&placeholder.px).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            assert!(worst <= 12, "a transparent client must look like the placeholder backing: worst channel difference {worst}");

            let source = [20, 70, 100, 128];
            preview_buffer(&mut state, width, height, source);
            let partial = strip_piece(&state, scale);
            assert_preview_over(preview_pixel(&partial, layout.strips[1], scale), background, source);
            assert_ne!(partial.key, transparent.key, "alpha damage refreshes the GPU strip image");
            assert_eq!(sample(&partial, layout.strips[0], scale), [210, 40, 60], "damage stays on its workspace");
        }
    }
}

#[test]
fn bl548_workspace_preview_tracks_surface_alpha_and_window_opacity_rules() {
    for scale in [1, 2] {
        let mut state = desk(scale);
        state.windows.get_mut(&WindowId(2)).unwrap().app_id = "test.preview.opacity".into();
        let layout = overview::layout_now(&state).unwrap();
        state.windows.get_mut(&WindowId(2)).unwrap().client_pixels = None;
        let backing = strip_piece(&state, scale);
        let background = preview_pixel(&backing, layout.strips[1], scale);
        preview_buffer(&mut state, 640, 360, [30, 200, 80, 255]);
        let opaque = strip_piece(&state, scale);
        assert!(sankasi_compositor::window_opacity::set_surface_alpha(&mut state, WindowId(2), 0.0));
        let hidden = strip_piece(&state, scale);
        assert_eq!(preview_pixel(&hidden, layout.strips[1], scale), background,
            "a surface alpha change must update the workspace miniature too");
        assert_ne!(opaque.key, hidden.key, "surface alpha changes invalidate the GPU preview cache");
        assert!(sankasi_compositor::window_opacity::set_surface_alpha(&mut state, WindowId(2), 0.5));
        let half = strip_piece(&state, scale);
        assert_preview_over(preview_pixel(&half, layout.strips[1], scale), background, [15, 100, 40, 128]);
        state.window_opacity_per_app.insert("test.preview.opacity".into(), 0.5);
        let quarter = strip_piece(&state, scale);
        assert_preview_over(preview_pixel(&quarter, layout.strips[1], scale), background, [8, 50, 20, 64]);
        assert_ne!(half.key, quarter.key, "opacity rules also refresh uploaded preview pixels");
        assert_eq!(sample(&quarter, layout.strips[0], scale), [210, 40, 60]);
    }
}

/// BL3706: a fully transparent client shows the preview backing at the sampled point (the shadow of BL3918 may tint the rest a little).
#[test]
fn bl3706_a_transparent_client_reveals_the_preview_backing() {
    let mut state = desk(1);
    let layout = overview::layout_now(&state).unwrap();
    state.windows.get_mut(&WindowId(2)).unwrap().client_pixels = None;
    let backing = strip_piece(&state, 1);
    let background = preview_pixel(&backing, layout.strips[1], 1);
    preview_buffer(&mut state, 64, 36, [0, 0, 0, 0]);
    let transparent = strip_piece(&state, 1);
    assert_eq!(preview_pixel(&transparent, layout.strips[1], 1), background);
}
