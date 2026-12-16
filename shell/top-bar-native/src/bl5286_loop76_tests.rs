//! BL5286 (loop 2026-12-15-1741, defect/01-desktop 2/5): "Icon styles and weights vary" — the bar's pinned-app row mixes
//! photographic, glossy and flat marks of different optical weight. The bar's own treatment (app_icons::bar_artwork)
//! brings every resolved mark to ONE box (fit_bar_art: body fitted to the slot, supersampled) and ONE ink treatment
//! (deglossed for third-party artwork: no specular shine a neighbouring slot lacks), while our own tiles are drawn
//! exactly as they are (BL1521). Measured through the production cache (IconCache::get_bar) and the bar painter.
use super::*;
use crate::app_icons::IconCache;
use crate::text::TextRenderer;
const ACCENT: Rgb = [0x35, 0x69, 0xBD];
const WARN: Rgb = [0xE0, 0xA0, 0x20];

/// A unique temp file name per call (parallel tests share /tmp).
fn tmp(name: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("bl5286-loop76-{}-{name}-{n}", std::process::id()))
}

/// A glossy third-party mark, `size` px: a saturated blue body with a bright specular band over its top 40 %
/// (the BL4207 fixture), on a transparent canvas with `pad` px of padding on each side.
fn glossy_mark(size: u32, pad: u32) -> std::path::PathBuf {
    let p = tmp(&format!("glossy-{size}-{pad}"));
    let total = size + 2 * pad;
    let top = (size as f32 * 0.4).ceil() as u32;
    std::fs::write(&p, format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{total}" height="{total}"><g transform="translate({pad},{pad})"><rect width="{size}" height="{size}" fill="#1e5abe"/><rect width="{size}" height="{top}" fill="#bee1f5"/></g></svg>"##)).unwrap();
    p
}

/// A first-party-style full-colour mark (an opaque blue square with its own highlight), `size` px.
fn first_party_mark(size: u32) -> std::path::PathBuf {
    let p = tmp(&format!("first-{size}"));
    let top = (size as f32 * 0.4).ceil() as u32;
    std::fs::write(&p, format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}"><rect width="{size}" height="{size}" fill="#1e5abe"/><rect width="{size}" height="{top}" fill="#7fb2ff"/></svg>"##)).unwrap();
    p
}

fn lightness(p: tiny_skia::PremultipliedColorU8) -> f32 {
    let c = p.demultiply();
    (c.red().max(c.green()).max(c.blue()) as f32 + c.red().min(c.green()).min(c.blue()) as f32) / 510.0
}

/// The share (0..1) of the drawn pixels whose lightness exceeds 0.6 — a specular shine's footprint.
fn bright_share(pm: &Pixmap) -> f32 {
    let mut drawn = 0u32;
    let mut bright = 0u32;
    for p in pm.pixels() {
        if p.alpha() < 200 { continue; }
        drawn += 1;
        if lightness(*p) > 0.6 { bright += 1; }
    }
    if drawn == 0 { 0.0 } else { bright as f32 / drawn as f32 }
}

/// One optical box: whatever the source's size, padding or aspect, the mark's body fills the slot's box.
#[test]
fn bl5286_every_app_icon_fills_one_optical_box() {
    for scale in [1.0f32, 2.0] {
        let px = (BAR_APP_ICON_LOGICAL * scale).round() as u32;
        let cases = [("glossy 64 px, no pad", glossy_mark(64, 0), "third-party.glossy"),
                     ("glossy 512 px, 96 px pad", glossy_mark(512, 96), "third-party.padded"),
                     ("first-party 64 px", first_party_mark(64), "sankasi-own")];
        for (label, path, app_id) in cases {
            let mut icons = IconCache::default();
            let art = icons.get_bar(path.to_str().unwrap(), app_id, px)
                .unwrap_or_else(|| panic!("{label}: the bar resolved no artwork at {px} px"));
            assert_eq!((art.width(), art.height()), (px, px), "{label}: the slot's box at {px} px");
            let (x0, y0, x1, y1) = crate::app_icons::art_bounds(art).expect("{label}: nothing drawn");
            let (w, h) = (x1 - x0, y1 - y0);
            assert!(w >= px - 1 && h >= px - 1, "{label}: the body is {w}x{h} in {px}, it does not fill the box");
            assert!((w as f32 - h as f32).abs() <= 2.0, "{label}: the body is {w}x{h}, not square");
            let cx = (x0 + x1) as f32 / 2.0 - px as f32 / 2.0;
            let cy = (y0 + y1) as f32 / 2.0 - px as f32 / 2.0;
            assert!(cx.abs() <= 1.5 && cy.abs() <= 1.5, "{label}: the body is off-centre by ({cx:.1}, {cy:.1})");
        }
    }
}

/// One ink treatment: a third-party mark's specular band is pulled back in the cache the bar paints from, while our
/// own tile keeps its highlight (BL1521).
#[test]
fn bl5286_third_party_marks_lose_their_gloss_in_the_bar_cache() {
    for scale in [1.0f32, 2.0] {
        let px = (BAR_APP_ICON_LOGICAL * scale).round() as u32;
        let path = glossy_mark(64, 0);
        let name = path.to_str().unwrap();
        // the source itself is glossy (a fixture, not a claim about the file)
        let src = crate::app_icons::load(&path, px).expect("the mark decodes");
        assert!(bright_share(&src) > 0.25, "the fixture's shine is gone before the bar sees it");
        let mut icons = IconCache::default();
        let bar = icons.get_bar(name, "third-party.glossy", px).expect("resolved");
        let after = bright_share(bar);
        assert!(after < 0.10, "third-party bar icon keeps {:.0}% bright pixels (want < 10%) at {px} px", after * 100.0);
        let own = first_party_mark(64);
        let mut launcher = IconCache::default();
        let kept = launcher.get_bar(own.to_str().unwrap(), "sankasi-own", px).expect("our own mark");
        let before = bright_share(&crate::app_icons::load(&own, px).unwrap());
        assert!((bright_share(kept) - before).abs() < 0.02, "a first-party tile was changed ({before:.2} -> {:.2})", bright_share(kept));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&own);
    }
}

/// The bar's painter goes through the cache's treatment: a painted third-party slot shows no bright shine.
#[test]
fn bl5286_a_painted_third_party_slot_shows_no_shine() {
    let scale = 2.0f32;
    let px = (BAR_APP_ICON_LOGICAL * scale).round() as u32;
    let path = glossy_mark(512, 96);
    let mut icons = IconCache::default();
    let mut text = TextRenderer::new(13.0);
    let (w, h) = ((40.0 * scale) as u32, (crate::bar::BAR_HEIGHT as f32 * scale) as u32);
    let mut pm = Pixmap::new(w, h).unwrap();
    paint_app_icon(&mut icons, &mut text, ACCENT, WARN, &mut pm, 0.0, 0.0, w as f32, h as f32,
        "third-party.painted", "", path.to_str().unwrap(), false, false, false, scale);
    let share = bright_share(&pm);
    assert!(share < 0.10, "the painted slot keeps {:.0}% bright pixels", share * 100.0);
    let _ = std::fs::remove_file(&path);
}

/// The source pins the treatment in the cache the painter reads (a regression guard for get_bar).
#[test]
fn bl5286_bar_cache_routes_every_mark_through_the_shared_treatment() {
    let src = include_str!("app_icons.rs");
    let start = src.find("pub fn get_bar(").expect("get_bar");
    let body = &src[start..start + 1500];
    assert!(body.contains("resolve_icon_for_size") && body.contains("bar_artwork"), "get_bar resolves a name through the theme or an XPM, then the shared treatment: {body}");
    let t = src.find("pub fn bar_artwork(").expect("bar_artwork");
    let tb = &src[t..t + 400];
    assert!(tb.contains("is_first_party") && tb.contains("deglossed") && tb.contains("fit_bar_art"), "bar_artwork fits, then degenerlosses third-party marks only: {tb}");
    let t = src.find("pub fn bar_artwork(").expect("bar_artwork");
    let tb = &src[t..t + 400];
    assert!(tb.contains("fit_bar_art") && tb.contains("deglossed") && tb.contains("is_first_party"),
        "bar_artwork fits, then degenerlosses third-party marks only: {tb}");
}