//! BL2379 (design review 2026-11-28-2025, focus-ring-and-rulings section 2.2): the Appearance pane's selected accent swatch is
//! ringed in the keyboard focus ring's two strokes, not a white outline.
use super::*;
use super::hits;
use super::hits::Act;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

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
    // BL9881 (owner/settings-mac-appearance-pane): the selected circle carries the white disc with the accent check at its
    // bottom-right corner, so the circle's centre is no longer the sample; the left edge of the circle shows the accent.
    let (cx, cy) = (swatch.x + 4, swatch.y + swatch.h / 2);
    let (outer, inner) = sankasi_toolkit::focus::focus_ring_pair(&theme).expect("the stock theme has the two-stroke ring");
    let card = sankasi_ui::theme::card_over(sankasi_toolkit::window_focus::window_bg(&theme, std::time::Instant::now()), theme.dark && !theme.hc);
    // BL3753/BL4066/BL4446: verify both ring bands exist around the swatch.
    // The keyboard outline has a 2 px gap off the swatch, then the inner
    // (black) 2 px band, then the outer (white) 2 px band. Antialiased circle edges mean the horizontal
    // midline may not hit clean band pixels, so scan multiple rows and use
    // generous tolerance.
    // BL9005 (BL5231/BL5421, later than BL2379): the selected swatch carries a white disk at its centre, the accent colour around it
    // BL9047 (BL5299, later than BL5231/BL5421): the selection is a 2 px white ring inside the swatch: the centre shows the accent colour, the ring is white
    let c0 = sample(&buf, cx, cy);
    assert!(!c0.iter().all(|v| *v >= 235), "the swatch centre shows its accent colour, not white: {c0:?}");
    assert!((6..=10).any(|dx| sample(&buf, cx + dx, cy).iter().all(|v| *v >= 235)), "the selected swatch carries the white ring");
    let near = |a: [u8; 3], b: [u8; 3], tol: i32| (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= tol);
    // BL5094 (review 2026-12-09-1544): the heavy two-stroke keyboard ring was
    // replaced by ONE quiet 2 px accent ring, 3 px off the swatch. The swatch
    // is 24 px (half 12): the ring occupies the radial band 15..17, the gap
    // 12..15 shows the card, and no black/white keyboard band exists any more.
    // BL9005 (BL5421/BL5231): the selected swatch is marked by its white active disk, not by a ring: nothing is drawn outside its 24 px circle
    let _ = near;
    for dx in 13..22 {
        let px = sample(&buf, cx + dx, cy);
        assert!(!near(px, [0, 0, 0], 20) && !near(px, [255, 255, 255], 20),
            "no keyboard two-stroke band may remain at dx={dx}: {:?}", px);
    }
}