//! BL3253 (docs/design/store-page-camera-mute-glyphs.md Part 1): the carousel's geometry, the cross-fade, the viewer's motion and keys.

use crate::state::{StoreState, ViewerHit};
use crate::ui_gallery::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

fn seeded(n: usize) -> (StoreState, Vec<[u8; 3]>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let cache = crate::screenshot_cache::ScreenshotCache::with_root(dir.path().join("cache"));
    let mut s = StoreState::new_for_test();
    let pkg = s.browse_apps()[0].package_name.clone();
    s.open_app_page(&pkg);
    let mut app = s.selected_app.clone().unwrap();
    let colors: Vec<[u8; 3]> = (0..n).map(|i| [30 + 25 * i as u8, 200 - 20 * i as u8, 90 + 10 * i as u8]).collect();
    app.screenshots.items.clear();
    for (i, c) in colors.iter().enumerate() {
        let url = format!("https://example.test/shot-{i}.png");
        let path = dir.path().join(format!("f{i}.png"));
        let mut enc = png::Encoder::new(std::fs::File::create(&path).unwrap(), 640, 360);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&c.repeat(640 * 360)).unwrap();
        cache.seed_fixture(&url, &path).unwrap();
        app.screenshots.items.push(crate::store_core::appstream::Screenshot { url, caption: format!("Window {i}") });
    }
    s.selected_app = Some(app);
    s.screenshot_cache = Some(cache);
    (s, colors, dir)
}

fn frame(s: &StoreState, theme: &Theme) -> Renderer {
    let mut b = Renderer::new(1200, 800);
    b.clear(theme.token("bg").unwrap_or(theme.bg));
    crate::ui_app_page::draw(&mut b, theme, &mut FontCache::new(13.0), 0, 0, 1200, 772, s);
    b
}

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

#[test]
fn geometry_main_800_by_450_thumbnails_that_fit_and_the_ones_around_the_selection() {
    assert_eq!(main_size(900), (800, 450));
    assert_eq!(main_size(400), (400, 225), "a narrow window scales it down in proportion");
    assert_eq!(thumbs_fit(800), 6, "6 x 120 + 5 x 8 = 760 fit; seven need 888");
    assert_eq!((THUMB_W, THUMB_H, THUMB_GAP, STRIP_H), (120, 68, 8, 84));
    assert_eq!(thumb_first(5, 4, 6), 0, "all fit");
    assert_eq!(thumb_first(8, 0, 6), 0);
    assert_eq!(thumb_first(8, 7, 6), 2, "the last is in view");
    for sel in 0..8 {
        let f = thumb_first(8, sel, 6);
        assert!(sel >= f && sel < f + 6, "selection {sel} is within {f}..{}", f + 6);
    }
    assert!((ease(0.5) - 0.9).abs() < 0.1 && ease(0.0) == 0.0 && ease(1.0) == 1.0);
}

#[test]
fn changing_the_selection_cross_fades_the_main_image_over_140_ms() {
    let theme = Theme::dark();
    let (mut s, colors, _d) = seeded(3);
    let _ = frame(&s, &theme);
    let main = s.shot_rects.borrow()[0].0;
    let (cx, cy) = (main.0 + main.2 / 2, main.1 + main.3 / 2);
    s.select_shot(1);
    // 35 ms in (BL3980: not 70, so a loaded host that takes 70 ms to paint the frame still paints it mid-fade): the new picture with the old one partly faded over it: a colour between the two
    s.shot_prev.set(Some((0, Instant::now() - Duration::from_millis(35))));
    let mid = px(&frame(&s, &theme), cx, cy);
    let between = (0..3).all(|c| mid[c] >= colors[0][c].min(colors[1][c]).saturating_sub(2) && mid[c] <= colors[0][c].max(colors[1][c]) + 2);
    assert!(between && mid != colors[0] && mid != colors[1], "{mid:?} between {:?} and {:?}", colors[0], colors[1]);
    // after 140 ms only the new one
    s.shot_prev.set(Some((0, Instant::now() - Duration::from_millis(150))));
    assert_eq!(px(&frame(&s, &theme), cx, cy), colors[1]);
    // Reduce Motion: no cross-fade
    let mut rm = theme.clone();
    rm.reduce_motion = true;
    s.shot_prev.set(Some((0, Instant::now())));
    assert_eq!(px(&frame(&s, &rm), cx, cy), colors[1]);
}

#[test]
fn the_viewer_opens_over_360_ms_from_96_percent_closes_in_80_and_tab_walks_close_prev_next_image() {
    let (mut s, _c, _d) = seeded(4);
    s.open_lightbox(1);
    let t0 = s.lightbox_opened.get().unwrap();
    let at = |ms: u64| viewer_scale(&s, t0 + Duration::from_millis(ms), false).unwrap();
    assert!((at(0) - 0.96).abs() < 1e-4, "starts at 0.96");
    assert!(at(180) > 0.98 && at(180) < 1.0, "the standard ease is front-loaded: {}", at(180));
    assert!((at(360) - 1.0).abs() < 1e-4 && (at(1000) - 1.0).abs() < 1e-4);
    // Tab: close, previous, next, image; focus shows after the first Tab
    assert!(!s.viewer_focus_shown.get());
    s.viewer_key(15, false);
    assert_eq!((s.viewer_focus.get(), s.viewer_focus_shown.get()), (ViewerHit::Close, true), "image was focused on open, Tab wraps to close");
    s.viewer_key(15, false);
    assert_eq!(s.viewer_focus.get(), ViewerHit::Prev);
    s.viewer_key(15, false);
    assert_eq!(s.viewer_focus.get(), ViewerHit::Next);
    s.viewer_key(15, false);
    assert_eq!(s.viewer_focus.get(), ViewerHit::Image);
    // Enter on Next steps; the carousel follows
    s.viewer_key(15, true);
    assert_eq!(s.viewer_focus.get(), ViewerHit::Next);
    s.viewer_key(28, false);
    assert_eq!((s.lightbox_index, s.shot_selected), (Some(2), 2));
    // Left and Right step, never past the ends
    s.viewer_key(106, false);
    s.viewer_key(106, false);
    assert_eq!(s.lightbox_index, Some(3), "no wrap");
    // closing: 80 ms, then it is gone
    s.close_lightbox();
    assert_eq!(s.lightbox_index, None);
    let c0 = s.lightbox_closing.get().unwrap().1;
    assert!(viewer_scale(&s, c0 + Duration::from_millis(40), false).unwrap() < 1.0);
    assert!(viewer_scale(&s, c0 + Duration::from_millis(81), false).is_none(), "gone after 80 ms");
}

#[test]
fn the_viewer_is_the_surface_at_92_percent_with_the_image_inside_a_64_px_margin_and_controls_at_the_edges() {
    let theme = Theme::dark();
    let (mut s, colors, _d) = seeded(3);
    let _ = frame(&s, &theme);
    s.open_lightbox(1);
    s.lightbox_opened.set(Some(Instant::now() - Duration::from_secs(2)));
    let mut b = frame(&s, &theme);
    draw_viewer(&mut b, &theme, &mut FontCache::new(13.0), &s, 1200, 800);
    // the image: 640 x 360 fits inside the margin and is not enlarged; centred
    assert_eq!(px(&b, 600, 380), colors[1]);
    assert_ne!(px(&b, 600 - 330, 380), colors[1], "narrower than the screen: the margin shows the overlay");
    let hits = s.viewer_hits.borrow().clone();
    let r = |h: ViewerHit| hits.iter().find(|(_, x)| *x == h).map(|(r, _)| *r);
    let prev = r(ViewerHit::Prev).unwrap();
    let next = r(ViewerHit::Next).unwrap();
    assert_eq!((prev.0, prev.2, prev.3), (16, 32, 32));
    assert_eq!(1200 - (next.0 + next.2), 16, "arrows at the overlay edges");
    // at the first screenshot no previous arrow
    s.lightbox_index = Some(0);
    let mut b = frame(&s, &theme);
    draw_viewer(&mut b, &theme, &mut FontCache::new(13.0), &s, 1200, 800);
    assert!(!s.viewer_hits.borrow().iter().any(|(_, h)| *h == ViewerHit::Prev));
    // a click off the image and the controls closes it; on the image it stays
    s.lightbox_index = Some(1);
    let mut b = frame(&s, &theme);
    draw_viewer(&mut b, &theme, &mut FontCache::new(13.0), &s, 1200, 800);
    s.handle_click(600, 380, 1200);
    assert_eq!(s.lightbox_index, Some(1), "a click on the picture keeps it open");
    s.handle_click(300, 100, 1200);
    assert_eq!(s.lightbox_index, None, "a click on the overlay closes it");
}

/// Frames for looking at: written as PPM when /tmp/sk-store-shots exists (nothing otherwise).
#[test]
fn screenshots_when_the_folder_exists() {
    let dir = std::path::Path::new("/tmp/sk-store-shots");
    if !dir.is_dir() {
        return;
    }
    let save = |name: &str, b: &Renderer| {
        let (w, h) = b.size_px();
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        for p in b.pixels() {
            out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
        std::fs::write(dir.join(name), out).unwrap();
    };
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let (mut s, _c, _d) = seeded(8);
    let _ = frame(&s, &theme);
    save("1-top.ppm", &frame(&s, &theme));
    s.shot_selected = 5;
    s.scroll_page(300);
    let _ = frame(&s, &theme);
    s.page_scroll_at.set(Some(Instant::now()));
    save("2-scrolled.ppm", &frame(&s, &theme));
    s.open_lightbox(5);
    s.lightbox_opened.set(Some(Instant::now() - Duration::from_secs(2)));
    s.viewer_focus.set(ViewerHit::Next);
    s.viewer_focus_shown.set(true);
    let mut b = frame(&s, &theme);
    draw_viewer(&mut b, &theme, &mut FontCache::new(13.0), &s, 1200, 800);
    save("3-viewer.ppm", &b);
}

#[test]
fn the_overlay_is_the_surface_at_92_percent_over_the_page_and_opaque_with_reduce_transparency() {
    let (mut s, _c, _d) = seeded(2);
    s.open_lightbox(0);
    s.lightbox_opened.set(Some(Instant::now() - Duration::from_secs(2)));
    for (rt, want_a) in [(false, 0.92f32), (true, 1.0)] {
        let mut theme = Theme::dark();
        theme.reduce_transparency = rt;
        let mut b = Renderer::new(1200, 800);
        b.clear([255, 255, 255]);
        draw_viewer(&mut b, &theme, &mut FontCache::new(13.0), &s, 1200, 800);
        let surface = theme.token("surface").unwrap_or(theme.panel);
        let want = sankasi_toolkit::anim::mix([255, 255, 255], surface, want_a);
        let got = px(&b, 20, 780);
        assert!((0..3).all(|c| (got[c] as i32 - want[c] as i32).abs() <= 2), "reduce_transparency={rt}: {got:?} vs {want:?}");
    }
}

#[test]
fn under_reduce_motion_the_viewer_is_there_at_full_size_at_once_and_gone_at_once() {
    let (mut s, _c, _d) = seeded(3);
    s.open_lightbox(1);
    let t0 = s.lightbox_opened.get().unwrap();
    assert_eq!(viewer_scale(&s, t0, true), Some(1.0), "no 0.96 start");
    assert!(viewer_scale(&s, t0, false).unwrap() < 0.97, "with motion it does start at 0.96");
    s.close_lightbox();
    let c0 = s.lightbox_closing.get().unwrap().1;
    assert!(viewer_scale(&s, c0, true).is_none(), "gone at once: no 80 ms exit");
    assert!(viewer_scale(&s, c0, false).is_some());
}
