//! BL2379 (design review 2026-11-28-2025, focus-ring-and-rulings section 2.2): the Appearance pane's selected accent swatch is
//! ringed in the keyboard focus ring's two strokes, not a white outline.
use super::*;

fn sample(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[y as usize * buf.size_px().0 as usize + x as usize])
}

#[test]
fn bl2379_the_selected_accent_swatch_is_ringed_in_the_two_stroke_focus_ring() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(960, 1400);
    buf.clear(theme.bg);
    hits::clear();
    draw_appearance(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 640);
    let cfg = crate::desktop_config::load();
    let swatch = hits::all().into_iter().find(|h| matches!(&h.act, Act::Accent(hex) if *hex == cfg.accent_colour)).expect("the selected swatch");
    let (cx, cy) = (swatch.x + swatch.w / 2, swatch.y + swatch.h / 2);
    let (outer, inner) = sankasi_toolkit::focus::focus_ring_pair(&theme).expect("the stock theme has the two-stroke ring");
    let card = sankasi_ui::theme::card_over(sankasi_toolkit::window_focus::window_bg(&theme, std::time::Instant::now()), theme.dark && !theme.hc);
    // BL3753/BL4066/BL4446: verify both ring bands exist around the swatch.
    // The keyboard outline has a 2 px gap off the swatch, then the inner
    // (black) 2 px band, then the outer (white) 2 px band. Antialiased circle edges mean the horizontal
    // midline may not hit clean band pixels, so scan multiple rows and use
    // generous tolerance.
    assert_eq!(sample(&buf, cx + 6, cy), parse_hex_colour(&cfg.accent_colour), "the swatch");
    let near = |a: [u8; 3], b: [u8; 3], tol: i32| (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= tol);
    // Collect all pixels in the ring region for diagnostics
    let mut ring_pixels: Vec<(i32, i32, [u8; 3])> = Vec::new();
    for dy in -3i32..=3 {
        for dx in 8..22 {
            ring_pixels.push((dx, dy, sample(&buf, cx + dx, cy + dy)));
        }
    }
    // Find outer band (bright, near white) anywhere in the scan region
    let outer_hit = ring_pixels.iter().find(|(_, _, px)| near(*px, outer, 12));
    assert!(outer_hit.is_some(), "outer ring band must be present; scanned pixels: {:?}",
        ring_pixels.iter().filter(|(dx, _, _)| *dx >= 12 && *dx <= 18).collect::<Vec<_>>());
    let (odx, ody, _) = *outer_hit.unwrap();
    // Find inner band (black) near the outer hit
    let inner_hit = ring_pixels.iter().find(|(dx, dy, px)| {
        (*dx - odx).abs() <= 3 && (*dy - ody).abs() <= 2 && near(*px, inner, 12)
    });
    assert!(inner_hit.is_some(), "inner ring band must be near outer band at ({},{}); nearby pixels: {:?}",
        odx, ody, ring_pixels.iter().filter(|(dx, dy, _)| (*dx - odx).abs() <= 3 && (*dy - ody).abs() <= 2).collect::<Vec<_>>());
    // Verify card background resumes beyond the ring
    let (_, _, past) = ring_pixels.iter().find(|(dx, dy, _)| *dx == odx + 4 && *dy == ody)
        .unwrap_or_else(|| panic!("scan region extends far enough"));
    assert_eq!(*past, card, "card background resumes past the ring");
}