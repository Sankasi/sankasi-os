//! BL2666: headless tests for image viewer zoom, fit window, and status bar.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

/// Create a synthetic 4000×3000 RGBA test image with a known pattern.
fn make_test_image(w: u32, h: u32) -> Vec<u8> {
 let mut pixels = vec![0u8; (w * h * 4) as usize];
 for y in 0..h {
 for x in 0..w {
 let idx = ((y * w + x) * 4) as usize;
 // Checkerboard pattern: white on even tiles, dark grey on odd.
 let tile = ((x / 100) + (y / 100)) % 2 == 0;
 let v: u8 = if tile { 255 } else { 40 };
 pixels[idx] = v;
 pixels[idx + 1] = v;
 pixels[idx + 2] = v;
 pixels[idx + 3] = 255;
 }
 }
 pixels
}

#[test]
fn bl2666_zoom_in_out_clamps_to_10_and_800() {
 let iv = ImageViewer::new(make_test_image(100, 100), 100, 100);
 assert_eq!(iv.zoom_pct, 100);

 let mut iv = iv;
 // Zoom in repeatedly to max.
 for _ in 0..200 { // BL4658: ZOOM_MAX=1600 needs 150 steps from 100
 iv.zoom_in(None, 800, 600);
 }
 assert_eq!(iv.zoom_pct, ZOOM_MAX, "zoom must clamp at 800%");

 // Zoom out repeatedly to min.
 for _ in 0..200 { // BL4658: ZOOM_MAX=1600 needs 150 steps from 100
 iv.zoom_out(None, 800, 600);
 }
 assert_eq!(iv.zoom_pct, ZOOM_MIN, "zoom must clamp at 10%");
}

#[test]
fn bl2666_zoom_steps_are_exactly_10_percent() {
 let mut iv = ImageViewer::new(make_test_image(100, 100), 100, 100);
 assert_eq!(iv.zoom_pct, 100);

 iv.zoom_in(None, 800, 600);
 assert_eq!(iv.zoom_pct, 110);

 iv.zoom_in(None, 800, 600);
 assert_eq!(iv.zoom_pct, 120);

 iv.zoom_out(None, 800, 600);
 assert_eq!(iv.zoom_pct, 110);
}

#[test]
fn bl2666_zoom_to_200_percent_renders_pixel_perfect_at_scale_2() {
 let pixels = make_test_image(4000, 3000);
 let mut iv = ImageViewer::new(pixels.clone(), 4000, 3000);
 // Use pointer-position anchor at (0,0) so source (0,0) maps to dest (0,0).
 iv.set_zoom(200, Some((0.0, 0.0)), 800, 600);
 assert_eq!(iv.zoom_pct, 200);

 // Render into an 800×600 viewport.
 let mut buf = Renderer::new(800, 600);
 let theme = Theme::dark();
 iv.render(&mut buf, &theme);

 // At 200% zoom with anchor at (0,0), source pixel (0,0) maps to dest (0,0).
 // Checkerboard: tile (0,0) → (0/100+0/100)%2==0 → white (255).
 let px = |x: u32, y: u32| -> [u8; 3] {
 let p = buf.pixels()[(y * 800 + x) as usize];
 [(p >> 16) as u8, (p >> 8) as u8, p as u8]
 };
 assert_eq!(px(0, 0), [255, 255, 255], "pixel (0,0) must be white at 200% zoom");
 assert_eq!(px(1, 0), [255, 255, 255], "pixel (1,0) must be white at 200% zoom");
 assert_eq!(px(0, 1), [255, 255, 255], "pixel (0,1) must be white at 200% zoom");
 assert_eq!(px(1, 1), [255, 255, 255], "pixel (1,1) must be white at 200% zoom");

 // Source pixel (100,0): tile (1,0) → (1+0)%2==1 → dark grey (40).
 // At 200% zoom it maps to dest (200,0) and (201,0).
 assert_eq!(px(200, 0), [40, 40, 40], "pixel (200,0) must be dark grey at 200% zoom");
 assert_eq!(px(201, 0), [40, 40, 40], "pixel (201,0) must be dark grey at 200% zoom");
}

#[test]
fn bl2666_fit_window_calculates_correct_ratio_for_4000x3000() {
 let iv = ImageViewer::new(make_test_image(4000, 3000), 4000, 3000);

 // Fit Window in an 800×600 viewport: scale = min(800/4000, 600/3000) = min(0.2, 0.2) = 0.2 → 20%.
 let ratio = iv.fit_window_ratio(800, 600);
 assert_eq!(ratio, 20, "fit window ratio for 4000×3000 in 800×600 must be 20%");

 // Fit Window in a 1920×1080 viewport: scale = min(1920/4000, 1080/3000) = min(0.48, 0.36) = 0.36 → 36%.
 let ratio2 = iv.fit_window_ratio(1920, 1080);
 assert_eq!(ratio2, 36, "fit window ratio for 4000×3000 in 1920×1080 must be 36%");
}

#[test]
fn bl2666_fit_width_sets_zoom_to_fill_viewport_width() {
 let mut iv = ImageViewer::new(make_test_image(4000, 3000), 4000, 3000);
 iv.fit_width(800);
 // 800 / 4000 = 0.2 → 20%.
 assert_eq!(iv.zoom_pct, 20, "fit width for 4000px image in 800px viewport must be 20%");
}

#[test]
fn bl2666_fit_window_resets_scroll_offset() {
 let mut iv = ImageViewer::new(make_test_image(4000, 3000), 4000, 3000);
 iv.scroll_x = 500.0;
 iv.scroll_y = 300.0;
 iv.fit_window(800, 600);
 assert_eq!(iv.scroll_x, 0.0, "fit window must reset scroll_x");
 assert_eq!(iv.scroll_y, 0.0, "fit window must reset scroll_y");
}

#[test]
fn bl2666_status_bar_renders_zoom_percentage() {
 let mut iv = ImageViewer::new(make_test_image(100, 100), 100, 100);
 iv.set_zoom(200, None, 800, 600);

 let mut buf = Renderer::new(800, 600);
 let theme = Theme::dark();
 let mut font = FontCache::new(13.0);
 iv.draw_status_bar(&mut buf, &theme, &mut font);

 // The status bar is drawn at the bottom 28 px of the viewport.
 // Check that there are non-background pixels in the status bar region.
 let bar_y_start = 600 - 28;
 let mut text_pixels = 0u32;
 let bg = theme.token("surface").unwrap_or([30, 33, 40]);
 for y in bar_y_start..600 {
 for x in 0..800u32 {
 let p = buf.pixels()[(y * 800 + x) as usize];
 let r = (p >> 16) as u8;
 let g = (p >> 8) as u8;
 let b = p as u8;
 let diff = (r as i32 - bg[0] as i32).unsigned_abs()
 + (g as i32 - bg[1] as i32).unsigned_abs()
 + (b as i32 - bg[2] as i32).unsigned_abs();
 if diff > 30 {
 text_pixels += 1;
 }
 }
 }
 assert!(
 text_pixels > 10,
 "status bar must contain rendered text pixels for '200%', found {}",
 text_pixels
 );
}

#[test]
fn bl2666_keyboard_zoom_anchors_at_centre() {
 let mut iv = ImageViewer::new(make_test_image(4000, 3000), 4000, 3000);
 let vw: u32 = 800;
 let vh: u32 = 600;

 // Zoom in via keyboard (no anchor = centre).
 iv.zoom_in(None, vw, vh);
 assert_eq!(iv.zoom_pct, 110);

 // The centre of the viewport should map to the same image pixel before and after zoom.
 // At 100%: centre image pixel = scroll_x + 400/1.0 = 400.
 // At 110%: centre image pixel = scroll_x + 400/1.1.
 // These should be equal (centre anchor).
 let centre_img_x = iv.scroll_x + vw as f64 / 2.0 / (iv.zoom_pct as f64 / 100.0);
 // At 100% with scroll_x=0, centre was at 400. After zoom to 110%, scroll adjusts so centre stays at 400.
 assert!(
 (centre_img_x - 400.0).abs() < 1.0,
 "keyboard zoom must anchor at centre: image x under centre = {:.2}, expected ~400",
 centre_img_x
 );
}

// ---------------------------------------------------------------------------
// BL2668: Slideshow mode tests
// ---------------------------------------------------------------------------

/// Create a temporary directory with N synthetic PNG images for slideshow testing.
fn make_slideshow_dir(count: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("create temp dir");
    for i in 0..count {
        let path = dir.path().join(format!("img_{:03}.png", i));
        // Minimal valid 1×1 PNG (red pixel).
        let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([i as u8, 0, 0, 255]));
        img.save(&path).expect("save test png");
    }
    // Also create a non-image file that must be skipped silently.
    std::fs::write(dir.path().join("notes.txt"), b"not an image").unwrap();
    dir
}

#[test]
fn bl2668_slideshow_collects_only_image_files_sorted() {
    let dir = make_slideshow_dir(10);
    let images = super::collect_images(dir.path());
    assert_eq!(images.len(), 10, "must collect exactly 10 images, skipping notes.txt");
    // Verify sorted order.
    for w in images.windows(2) {
        assert!(w[0] < w[1], "images must be sorted by name");
    }
}

#[test]
fn bl2668_slideshow_5s_interval_within_100ms_tolerance() {
    let dir = make_slideshow_dir(10);
    let mut ss = super::SlideshowState::new(dir.path()).expect("slideshow from 10 images");
    assert_eq!(ss.current, 0);

    // Tick at exactly 4900 ms — should NOT advance (below 5000 ms threshold).
    assert!(!ss.tick(4900), "must not advance before 5000 ms");
    assert_eq!(ss.current, 0);

    // Tick another 100 ms → total elapsed 5000 ms → must advance.
    assert!(ss.tick(100), "must advance at exactly 5000 ms");
    assert_eq!(ss.current, 1);

    // The tolerance check: advancing between 4900 and 5100 ms is acceptable.
    // We already verified it advances at 5000 and doesn't at 4900.
    // Now verify it also advances if we overshoot slightly (5100 ms total).
    let mut ss2 = super::SlideshowState::new(dir.path()).unwrap();
    assert!(ss2.tick(5100), "must advance when elapsed exceeds 5000 ms");
    assert_eq!(ss2.current, 1);
}

#[test]
fn bl2668_pause_freezes_timer() {
    let dir = make_slideshow_dir(5);
    let mut ss = super::SlideshowState::new(dir.path()).unwrap();

    // Advance partway through the interval.
    ss.tick(3000);
    assert_eq!(ss.elapsed_ms, 3000);

    // Pause — tick must not accumulate time or advance.
    ss.toggle_pause();
    assert!(ss.paused);
    assert!(!ss.tick(5000), "paused slideshow must not advance");
    assert_eq!(ss.elapsed_ms, 3000, "elapsed must not change while paused");
    assert_eq!(ss.current, 0, "index must not change while paused");

    // Resume — tick resumes normally.
    ss.toggle_pause();
    assert!(!ss.paused);
    assert!(ss.tick(2000), "resumed slideshow must advance after reaching interval");
    assert_eq!(ss.current, 1);
}

#[test]
fn bl2668_esc_exits_slideshow_restores_normal_view() {
    let dir = make_slideshow_dir(5);
    let mut ss = super::SlideshowState::new(dir.path()).unwrap();
    assert!(ss.active);

    ss.tick(2000);
    ss.exit();
    assert!(!ss.active, "Esc must deactivate slideshow");
    assert!(!ss.paused, "Esc must clear pause state");
    assert_eq!(ss.elapsed_ms, 0, "Esc must reset elapsed timer");

    // Ticking after exit must be a no-op.
    assert!(!ss.tick(10000));
    assert_eq!(ss.current, 0, "index must not change after exit");
}

#[test]
fn bl2668_counter_wraps_correctly() {
    let dir = make_slideshow_dir(3);
    let mut ss = super::SlideshowState::new(dir.path()).unwrap();
    assert_eq!(ss.total(), 3);

    // Advance through all images and verify wrap-around.
    for expected in [1, 2, 0, 1, 2, 0] {
        assert!(ss.tick(super::SLIDESHOW_INTERVAL_MS));
        assert_eq!(ss.current, expected, "counter must wrap at total={}", ss.total());
    }
}

#[test]
fn bl2668_progress_overlay_renders_n_over_total() {
    let dir = make_slideshow_dir(10);
    let mut ss = super::SlideshowState::new(dir.path()).unwrap();
    // Advance to image 4 (index 3) so the overlay shows "4 / 10".
    for _ in 0..3 {
        ss.tick(super::SLIDESHOW_INTERVAL_MS);
    }
    assert_eq!(ss.current, 3);

    let mut buf = Renderer::new(800, 600);
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    ss.draw_progress(&mut buf, &theme, &mut font);

    // The progress pill is in the bottom-right corner. Check that there are
    // non-background pixels in the bottom-right quadrant indicating rendered text.
    let mut text_pixels = 0u32;
    let bg = theme.token("bg").unwrap_or([26, 29, 35]);
    for y in 560..600u32 {
        for x in 700..800u32 {
            let p = buf.pixels()[(y * 800 + x) as usize];
            let r = (p >> 16) as u8;
            let g = (p >> 8) as u8;
            let b = p as u8;
            let diff = (r as i32 - bg[0] as i32).unsigned_abs()
                + (g as i32 - bg[1] as i32).unsigned_abs()
                + (b as i32 - bg[2] as i32).unsigned_abs();
            if diff > 30 {
                text_pixels += 1;
            }
        }
    }
    assert!(
        text_pixels > 10,
        "BL2668: progress overlay must render '4 / 10' text in bottom-right, found {} text pixels",
        text_pixels
    );
}

#[test]
fn bl2668_crossfade_alphas_sum_to_one_during_transition() {
    let dir = make_slideshow_dir(5);
    let mut ss = super::SlideshowState::new(dir.path()).unwrap();

    // At t=0, outgoing alpha should be 1.0 and incoming 0.0 (just transitioned).
    ss.tick(0);
    let out = ss.crossfade_out_alpha();
    let inc = ss.crossfade_in_alpha();
    assert!((out + inc - 1.0).abs() < 0.01, "crossfade alphas must sum to ~1.0 at t=0: out={out}, in={inc}");

    // At t=150 ms (mid-crossfade), both should be ~0.5.
    ss.elapsed_ms = 150;
    let out_mid = ss.crossfade_out_alpha();
    let inc_mid = ss.crossfade_in_alpha();
    assert!((out_mid - 0.5).abs() < 0.01, "out alpha at mid-crossfade must be ~0.5, got {out_mid}");
    assert!((inc_mid - 0.5).abs() < 0.01, "in alpha at mid-crossfade must be ~0.5, got {inc_mid}");

    // After crossfade completes (t=300+), outgoing is 0 and incoming is 1.
    ss.elapsed_ms = 500;
    assert_eq!(ss.crossfade_out_alpha(), 0.0, "outgoing alpha must be 0 after crossfade");
    assert_eq!(ss.crossfade_in_alpha(), 1.0, "incoming alpha must be 1 after crossfade");
}

#[test]
fn bl2666_scroll_zoom_anchors_at_pointer_position() {
 let mut iv = ImageViewer::new(make_test_image(4000, 3000), 4000, 3000);
 let vw: u32 = 800;
 let vh: u32 = 600;

 // Zoom in via scroll at pointer position (100, 50).
 let anchor = Some((100.0, 50.0));
 iv.zoom_in(anchor, vw, vh);
 assert_eq!(iv.zoom_pct, 110);

 // The image pixel under (100, 50) should be the same before and after zoom.
 // Before: img_x = 0 + 100/1.0 = 100, img_y = 0 + 50/1.0 = 50.
 // After: img_x = scroll_x + 100/1.1, img_y = scroll_y + 50/1.1.
 let img_x = iv.scroll_x + 100.0 / 1.1;
 let img_y = iv.scroll_y + 50.0 / 1.1;
 assert!(
 (img_x - 100.0).abs() < 1.0,
 "scroll zoom must anchor at pointer: image x = {:.2}, expected ~100",
 img_x
 );
 assert!(
 (img_y - 50.0).abs() < 1.0,
 "scroll zoom must anchor at pointer: image y = {:.2}, expected ~50",
 img_y
 );
}