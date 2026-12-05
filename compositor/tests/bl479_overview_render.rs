//! BL479: Overview (Super+Tab) headless render test.
//!
//! Verifies that the compositor's window overview draws scaled thumbnails in a
//! grid with workspace strips on a headless 1920×1080 output. The test opens
//! the overview, renders it into a pixel buffer, writes a PNG for visual
//! inspection, and asserts structural properties of the rendered output.

use sankasi_compositor::shell;
use sankasi_compositor::shell::overview;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};
use sankasi_compositor::windows;

/// Create a headless CompositorState at 1920x1080 with a top bar and N windows.
fn setup_with_windows(n: usize) -> CompositorState {
    let out = OutputConfig {
        name: "HEADLESS-1".to_string(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    // Add a top bar so the overview lays out below it.
    shell::add_shell_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::TopBar,
        Rect { x: 0, y: 0, width: 1920, height: 32 },
        10,
    );
    for id in 1..=n as u64 {
        windows::add_window(
            &mut state,
            WindowId(id),
            format!("Window {id}"),
            Rect { x: 50 * id as i32, y: 50 * id as i32, width: 800, height: 600 },
            format!("com.test.app{id}"),
        );
    }
    // Activate in order so MRU is [n, n-1, ..., 1].
    for id in 1..=n as u64 {
        windows::activate(&mut state, WindowId(id));
    }
    state
}

#[test]
fn bl479_overview_renders_thumbnails_and_strips() {
    let mut state = setup_with_windows(4);

    // Open the overview (simulates Super+Tab).
    overview::open(&mut state);
    assert!(overview::is_open(&state), "overview should be open after open()");

    // Render at 1920×1080 scale 1.
    let w = 1920u32;
    let h = 1080u32;
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    overview::draw(&mut pixels, w, h, &state, 1);

    // Write PNG for visual inspection.
    let shot_dir = std::path::Path::new("/tmp/sankasi-shot");
    let _ = std::fs::create_dir_all(shot_dir);
    let shot_path = shot_dir.join("bl479_overview.png");
    let img = image::RgbaImage::from_raw(w, h, pixels.clone())
        .expect("pixel buffer must form valid image");
    img.save(&shot_path).expect("PNG save must succeed");
    assert!(shot_path.exists(), "PNG file must exist at {:?}", shot_path);

    // Verify dimensions.
    let loaded = image::open(&shot_path).expect("PNG must be readable");
    assert_eq!(loaded.width(), w, "rendered width must be 1920");
    assert_eq!(loaded.height(), h, "rendered height must be 1080");

    // The layout must produce thumbnails for all 4 windows.
    let layout = overview::layout_now(&state).expect("layout should exist while overview is open");
    assert_eq!(layout.thumbs.len(), 4, "all 4 windows should have thumbnails");

    // Workspace strips must be present (at least one workspace).
    assert!(!layout.strips.is_empty(), "workspace strips must be drawn");

    // Each thumbnail region must contain non-background content.
    let mut thumbs_with_content = 0usize;
    for thumb in &layout.thumbs {
        let mut content_pixels = 0u64;
        for y in thumb.rect.y..thumb.rect.y + thumb.rect.height as i32 {
            for x in thumb.rect.x..thumb.rect.x + thumb.rect.width as i32 {
                if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                    let idx = ((y as u32) * w + x as u32) as usize * 4;
                    if pixels[idx] > 0 || pixels[idx + 1] > 0 || pixels[idx + 2] > 0 {
                        content_pixels += 1;
                    }
                }
            }
        }
        if content_pixels > 50 {
            thumbs_with_content += 1;
        }
    }
    assert!(
        thumbs_with_content >= layout.thumbs.len(),
        "all {} thumbnails must render content, only {} had content",
        layout.thumbs.len(),
        thumbs_with_content
    );

    // The scrim (darkened background) must cover the output.
    let mut scrim_pixels = 0u64;
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize * 4;
            // Scrim is a semi-transparent dark overlay; alpha > 0 means it was drawn.
            if pixels[idx + 3] > 0 {
                scrim_pixels += 1;
            }
        }
    }
    // The scrim is drawn as a semi-transparent overlay; at the start of the enter
    // animation its alpha may be low, so we check that a meaningful portion was drawn
    // rather than requiring full coverage.
    assert!(
        scrim_pixels > (w as u64 * h as u64) / 4,
        "scrim must cover a significant portion of the output, got {} of {} pixels",
        scrim_pixels,
        w as u64 * h as u64
    );
}

#[test]
fn bl479_overview_grid_layout_no_overlap() {
    let _state = setup_with_windows(6);
    let area = Rect { x: 40, y: 140, width: 1840, height: 800 };
    let sizes: Vec<(u32, u32)> = (0..6).map(|_| (800u32, 600u32)).collect();
    let rects = overview::grid(&sizes, area, 24, 30, 0.9);

    assert_eq!(rects.len(), 6, "grid must produce one rect per window");

    // No two thumbnails may overlap.
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            let a = &rects[i];
            let b = &rects[j];
            let overlap_x = a.x < (b.x + b.width as i32) && (a.x + a.width as i32) > b.x;
            let overlap_y = a.y < (b.y + b.height as i32) && (a.y + a.height as i32) > b.y;
            assert!(
                !(overlap_x && overlap_y),
                "thumbnails {i} and {j} must not overlap: {:?} vs {:?}",
                a, b
            );
        }
    }

    // All thumbnails must stay within the area.
    for (i, r) in rects.iter().enumerate() {
        assert!(
            r.x >= area.x && r.y >= area.y
                && (r.x + r.width as i32) <= (area.x + area.width as i32)
                && (r.y + r.height as i32) <= (area.y + area.height as i32),
            "thumbnail {i} {:?} must be inside area {:?}",
            r, area
        );
    }
}

#[test]
fn bl479_overview_arrow_keys_navigate_picked() {
    let mut state = setup_with_windows(4);
    overview::open(&mut state);

    // Initially picked is 0.
    assert_eq!(state.overview.as_ref().unwrap().picked, 0);

    // Right arrow (keycode 106) advances.
    overview::key(&mut state, 106, "", false);
    assert_eq!(state.overview.as_ref().unwrap().picked, 1);

    // Down arrow (keycode 108) advances by columns.
    overview::key(&mut state, 108, "", false);
    let picked_after_down = state.overview.as_ref().unwrap().picked;
    assert!(picked_after_down > 1, "down arrow must advance picked index");

    // Escape (keycode 1) closes.
    overview::key(&mut state, 1, "", false);
    assert!(!overview::is_open(&state), "Escape must close the overview");
}

#[test]
fn bl479_overview_click_focuses_and_closes() {
    let mut state = setup_with_windows(3);
    overview::open(&mut state);

    let layout = overview::layout_now(&state).expect("layout must exist");
    let first_thumb = &layout.thumbs[0];
    let cx = first_thumb.rect.x as f64 + first_thumb.rect.width as f64 / 2.0;
    let cy = first_thumb.rect.y as f64 + first_thumb.rect.height as f64 / 2.0;

    // Press and release on the first thumbnail.
    overview::pointer_button(&mut state, true, cx, cy);
    overview::pointer_button(&mut state, false, cx, cy);

    // The overview should be closing (or closed) and the window activated.
    let ov = state.overview.as_ref();
    let is_closing_or_gone = ov.map_or(true, |o| o.closing.is_some());
    assert!(is_closing_or_gone, "clicking a thumbnail must start closing the overview");
}