//! BL9006 (regression/store-window-blank, loop 63 capture 12-store.png): the production frame, drawn through the same two-pass glass path the
//! window presents (`vibrancy::glass_argb`, then the plain frame), draws the sidebar, the hero and at least one card: it is never blank, at
//! 1920, 1280 and the small sizes a user can resize to, in both themes.
use crate::browse_model as bm;
use crate::state::StoreState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn home_state() -> StoreState {
    let mut s = StoreState::new_for_test();
    s.discover_all = false;
    s.catalog_status.fetched_at = Some(std::time::SystemTime::now());
    s
}

/// Pixels in `(x, y, w, h)` of `frame` (u32 per pixel, `stride` wide) that differ from the frame's most common colour there: ink.
fn ink_in(frame: &[u32], stride: u32, (x, y, w, h): (i32, i32, i32, i32)) -> usize {
    let mut counts: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    let mut total = 0usize;
    for py in y.max(0)..(y + h) {
        for px in x.max(0)..(x + w) {
            let i = (py as u32 * stride + px as u32) as usize;
            if i < frame.len() {
                *counts.entry(frame[i] & 0x00ff_ffff).or_default() += 1;
                total += 1;
            }
        }
    }
    let most = counts.values().copied().max().unwrap_or(0);
    total - most
}

#[test]
fn bl9006_the_production_frame_draws_sidebar_hero_and_cards_at_every_size_in_both_themes() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800), (900, 600), (800, 500)] {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let state = home_state();
            let mut font = FontCache::new(14.0);
            // (1) the plain frame (the fallback path, and what the tests read)
            let mut plain = Renderer::new(w, h);
            crate::draw_frame(&mut plain, &theme, &mut font, &state);
            // (2) the glass frame the window presents on the compositor: two passes with a root key
            let mut black = Renderer::new(w, h);
            let mut white = Renderer::new(w, h);
            let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
                crate::draw_frame(b, t, &mut font, &state);
            });
            let (hx, hy, hw, hh) = bm::v3_hero_rect(w, 0);
            let regions = [
                ("sidebar", (0, 0, bm::SIDEBAR_W as i32, h as i32 - 28)),
                ("hero", (hx, hy, hw, hh)),
                ("cards", (hx, hy + hh + 16, hw, 160)),
            ];
            for (name, r) in regions {
                if r.0 + r.2 > w as i32 || r.1 + r.3 > h as i32 { continue; }
                let n = ink_in(plain.pixels(), w, r);
                assert!(n > 400, "{w}x{h} dark={dark}: the plain frame's {name} is blank ({n} ink pixels)");
                // the glass frame: the same region carries opaque pixels with ink (the sidebar's bare background is alpha 0 by design, its text is not)
                let opaque: Vec<u32> = (r.1.max(0)..(r.1 + r.3)).flat_map(|y| (r.0.max(0)..(r.0 + r.2)).map(move |x| (x, y)))
                    .filter_map(|(x, y)| argb.get((y as u32 * w + x as u32) as usize).copied())
                    .filter(|p| (p >> 24) > 200)
                    .collect();
                assert!(opaque.len() > 400, "{w}x{h} dark={dark}: the glass frame's {name} is blank ({} opaque pixels)", opaque.len());
            }
        }
    }
}

/// The decode of a big catalogue screenshot never runs on the calling (draw) thread: the first ask returns at once with nothing, the picture
/// arrives from the worker, and the loop is told to redraw. (A 3000 x 2000 noise PNG stands in for the real 2 to 4 MB originals.)
#[test]
fn bl9006_a_big_screenshot_decodes_off_the_draw_thread() {
    let dir = std::env::temp_dir().join(format!("bl9006-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("big.png");
    {
        let (w, h) = (3000u32, 2000u32);
        let mut data = vec![0u8; (w * h * 4) as usize];
        let mut x = 12345u32;
        for b in data.iter_mut() { x = x.wrapping_mul(1664525).wrapping_add(1013904223); *b = (x >> 24) as u8; }
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&data).unwrap();
    }
    let _ = crate::ui_gallery::take_decoded();
    let t0 = std::time::Instant::now();
    let first = crate::ui_gallery::decoded_for(path.clone(), 420);
    let asked = t0.elapsed();
    assert!(first.is_none(), "the first ask does not wait for the decode");
    assert!(asked < std::time::Duration::from_millis(100), "the draw thread is not held by the decode ({asked:?})");
    let mut got = None;
    for _ in 0..400 {
        got = crate::ui_gallery::decoded_for(path.clone(), 420);
        if got.is_some() { break; }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let got = got.expect("the worker decoded the picture");
    assert_eq!((got.0, got.1), (3000, 2000));
    assert!(crate::ui_gallery::take_decoded(), "the loop is told to redraw when the picture lands");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The home page's hero and shelf cards never call the synchronous decoding image_of (it held the first frame back).
#[test]
fn bl9006_the_home_page_has_no_synchronous_screenshot_decode() {
    let src = include_str!("v3_discover.rs");
    assert!(!src.contains("ui_gallery::image_of("), "v3_discover must use image_of_background, not the draw-thread decode");
}
