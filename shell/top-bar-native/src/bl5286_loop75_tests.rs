//! BL5286 (loop 2026-12-15-1615, defect/01-desktop 2/5): "grey app-button plates lack the reference's rounded glass thickness
//! and soft suspension" and "the colourful logo looks less refined than the surrounding glyphs".
//!
//! - The pinned-app slots no longer carry a grey plate: the bar's own artwork transmits the island's glass like the tray and
//!   status glyphs' flat-at-rest treatment, and only an open app keeps its accent fill.
//! - The launcher's brand mark is filtered from the master 256 px mark instead of being nearest-neighbour resampled from the
//!   32 px PNG, so its edge is as smooth as the vector glyphs beside it.
use super::*;
use crate::app_icons::IconCache;

/// A full-bleed artwork file (an opaque red square), the shape every resolved app icon has after `IconCache::load`.
fn full_bleed_art(tag: &str) -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let p = std::env::temp_dir().join(format!("bl5286-loop75-{tag}-{n}-{}.svg", std::process::id()));
    std::fs::write(&p, r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><rect width="64" height="64" fill="#c62828"/></svg>"##).unwrap();
    p.to_str().unwrap().to_string()
}

/// The canvas a slot is painted into: 80 px wide, twice the bar tall, transparent.
fn slot_canvas(scale: f32) -> Pixmap {
    let (cw, ch) = ((80.0 * scale).ceil() as u32, (2.0 * crate::bar::BAR_HEIGHT as f32 * scale).ceil() as u32);
    Pixmap::new(cw, ch).unwrap()
}

/// Alpha-weighted mean colour and the share of pixels that are reddish (r > g + 30 and r > b + 30) in `pm`.
fn redness(pm: &Pixmap) -> (f32, f32) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let mut mass = 0.0f32;
    let mut red = 0.0f32;
    for y in 0..h {
        for x in 0..w {
            let p = pm.pixel(x as u32, y as u32).unwrap();
            let a = p.alpha() as f32 / 255.0;
            mass += a;
            if p.red() as f32 > p.green() as f32 + 30.0 && p.red() as f32 > p.blue() as f32 + 30.0 {
                red += a;
            }
        }
    }
    if mass == 0.0 { (0.0, 0.0) } else { (red / mass, mass) }
}

fn painted_slot(icons: &mut IconCache, icon: &str, active: bool, scale: f32) -> Pixmap {
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut pm = slot_canvas(scale);
    paint_app_icon(icons, &mut text, ACCENT, WARN, &mut pm, 40.0, 0.0, 40.0, crate::bar::BAR_HEIGHT as f32,
        "bl5286-loop75-app", "", icon, active, false, false, scale);
    pm
}

/// At rest a pinned app's slot transmits the bar: no grey plate is painted behind the artwork (the loop-75 "grey app-button
/// plates"). The artwork itself is still drawn in full.
#[test]
fn bl5286_rest_app_slot_has_no_grey_plate() {
    for scale in [1.0f32, 1.5, 2.0] {
        let mut icons = IconCache::default();
        let icon = full_bleed_art("rest");
        let pm = painted_slot(&mut icons, &icon, false, scale);
        let (red, mass) = redness(&pm);
        let side = (20.0 * scale).round() as u32;
        let art = (side * side) as f32;
        // every painted pixel is the artwork's: a plate would add ink outside or a grey cast inside
        assert!(mass > art * 0.9, "@{scale}x: only {mass} of the {art} px artwork painted");
        assert!(red > 0.9, "@{scale}x: {red} of the painted mass is reddish, a grey plate is painted");
    }
}

/// An open app keeps its one mark: the accent fill of BL4703 behind the artwork, at the same weight as before.
#[test]
fn bl5286_active_app_slot_keeps_its_accent_fill() {
    let src = include_str!("draw.rs");
    let at = src.find("fn draw_app_slot_sized").expect("draw_app_slot_sized exists");
    let body = &src[at..src.find("fn paint_app_icon(").unwrap_or(at + 6_000)];
    assert!(body.contains("fill_rounded_rect(pm, x, y, w, h, glyphs::BUTTON_RADIUS, accent, ACTIVE_FILL_ALPHA, scale);"),
        "the open app's accent fill (BL4703) must stay");
    assert!(!body.contains("rim_color"), "the grey plate fill must be gone from draw_app_slot_sized");
    assert!(ACTIVE_FILL_ALPHA > 0.0);
}

/// A pinned app whose artwork cannot be read still gets the fallback initial tile (BL1703): no slot is left empty.
#[test]
fn bl5286_unresolved_app_still_gets_the_fallback_tile() {
    for scale in [1.0f32, 2.0] {
        let mut icons = IconCache::default();
        let pm = painted_slot(&mut icons, "/nonexistent/bl5286-loop75/no-such-icon.svg", false, scale);
        let (red, mass) = redness(&pm);
        assert!(mass > 0.0 && red > 0.5, "@{scale}x: the fallback tile (accent) is not drawn (red {red}, mass {mass})");
    }
}

/// Edge pixels of `pm` with alpha at least 128 that have a neighbour with alpha below 8 (a hard step), over its ink.
fn hard_steps(pm: &Pixmap) -> (u32, u32) {
    let (w, h) = (pm.width(), pm.height());
    let a = |x: i64, y: i64| -> u8 {
        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 { 0 } else { pm.pixel(x as u32, y as u32).unwrap().alpha() }
    };
    let (mut ink, mut hard) = (0u32, 0u32);
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            if a(x, y) < 128 { continue; }
            ink += 1;
            if [a(x - 1, y), a(x + 1, y), a(x, y - 1), a(x, y + 1)].iter().any(|n| *n < 8) { hard += 1; }
        }
    }
    (ink, hard)
}

/// The launcher's brand mark is filtered, not blocky: its edge is antialiased at every bar scale (the loop-75 "less refined
/// than the surrounding glyphs").
#[test]
fn bl5286_logo_edge_is_antialiased_at_every_scale() {
    for size in [24.0f32, glyphs::BAR_ICON_PX] {
        for scale in [1.0f32, 1.25, 1.5, 2.0, 3.0] {
            let px = (size * scale).round() as u32;
            let mut pm = Pixmap::new(px, px).unwrap();
            glyphs::draw_sankasi_logo(&mut pm, px as f32 / 2.0, px as f32 / 2.0, size, scale, 0.0);
            let (ink, hard) = hard_steps(&pm);
            let what = format!("{size} px @{scale}x");
            assert!(ink > px * px / 8, "{what}: only {ink} px of the {px}x{px} mark drawn");
            let share = hard as f32 / ink as f32;
            assert!(share < 0.1, "{what}: {hard} of {ink} edge px are a hard step to transparent ({:.1}%)", share * 100.0);
        }
    }
}

/// The logo is resampled from the master 256 px mark, never from a source smaller than the target (the old code nearest-
/// neighbour resampled the 32 px PNG).
#[test]
fn bl5286_logo_resamples_the_master_mark() {
    let src = include_str!("glyphs.rs");
    assert!(src.contains("include_bytes!(\"../../../design/brand/logo/sankasi-logo-256.png\")"),
        "the launcher logo must include the master mark");
    assert!(!src.contains("sankasi-logo-32.png"), "the 32 px source must not be decoded any more");
    let at = src.find("pub(crate) fn logo_pixmap").expect("logo_pixmap exists");
    let body = &src[at..src.find("pub fn draw_sankasi_logo").unwrap()];
    assert!(body.contains("FilterQuality::Bicubic"), "the mark must be filtered (Bicubic), not nearest-neighbour");
}

/// The launcher button's mark is the brand logo, unchanged in colour (the brand README: never recolour it).
#[test]
fn bl5286_launcher_button_draws_the_brand_mark() {
    let src = include_str!("draw.rs");
    let at = src.find("fn draw_launcher_trigger_for_monitor").expect("launcher trigger exists");
    let body = &src[at..at + 1_200];
    assert!(body.contains("glyphs::draw_sankasi_logo(pm, x + w / 2.0, y + h / 2.0, 24.0, scale, hover);"),
        "the launcher button must keep drawing the brand mark at 24 px");
}

/// BL5286: the bar's own icons are BAR_APP_ICON_LOGICAL (20 px) and the dock's are DOCK_APP_ICON_LOGICAL (48 px); the
/// magnification (1.6x) and the slot treatment are pinned by bl5557_dock_* in draw.rs's test module and bl5286_rest_* above.
#[test]
fn bl5286_app_icon_sizes_match_the_shipped_code() {
    assert_eq!(BAR_APP_ICON_LOGICAL, 20.0);
    assert_eq!(DOCK_APP_ICON_LOGICAL, 48.0);
}

const ACCENT: Rgb = [0x3A, 0x7B, 0xD5];
const WARN: Rgb = [0xE0, 0xA0, 0x20];