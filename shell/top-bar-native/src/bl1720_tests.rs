//! BL1720: the focused-app indicator width is one clearly marked placeholder constant (size pending design spec).
use super::*;
use crate::app_icons::IconCache;

const ACCENT: Rgb = [0x3A, 0x7B, 0xD5];
const WARN: Rgb = [0xE0, 0xA0, 0x20];

/// A file of its own for every call. The tests of this module run on parallel threads of one process: a name made from the process id alone was
/// one file two threads rewrote while a third was reading it, so an icon sometimes loaded half written (the flake in the full run).
fn art() -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let p = std::env::temp_dir().join(format!("bl1720-{}-{n}.svg", std::process::id()));
    std::fs::write(&p, r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><rect x="4" y="4" width="56" height="56" rx="10" fill="#c62828"/></svg>"##).unwrap();
    p.to_str().unwrap().to_string()
}

fn slot(active: bool, running: bool, scale: f32) -> Pixmap {
    let mut icons = IconCache::default();
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut pm = Pixmap::new((28.0 * scale).ceil() as u32, (28.0 * scale).ceil() as u32).unwrap();
    paint_app_icon(&mut icons, &mut text, ACCENT, WARN, &mut pm, 0.0, 0.0, 28.0, 28.0, "bl1720-app", "", &art(), active, running, false, scale);
    pm
}

/// (leftmost, rightmost) device column and the pixel count of accent-coloured pixels in the strip under the icon.
fn accent_extent(pm: &Pixmap, scale: f32) -> (u32, u32, usize) {
    let y0 = ((28.0 - 6.0) * scale) as u32;
    let (mut l, mut r, mut n) = (u32::MAX, 0, 0);
    for y in y0..pm.height() {
        for x in 0..pm.width() {
            let p = pm.pixel(x, y).unwrap();
            // BL5253: the running dot is white (the focused bar is still the accent)
            if p.alpha() > 200 && ([p.red(), p.green(), p.blue()] == ACCENT || [p.red(), p.green(), p.blue()] == [255, 255, 255]) {
                l = l.min(x);
                r = r.max(x);
                n += 1;
            }
        }
    }
    (l, r, n)
}

#[test]
fn bl1720_focused_indicator_is_centred_and_longer_than_the_running_dot_at_1_1_5_and_2x() {
    for scale in [1.0f32, 1.5, 2.0] {
        let (dl, dr, dn) = accent_extent(&slot(false, true, scale), scale);
        let (fl, fr, fnn) = accent_extent(&slot(true, true, scale), scale);
        assert!(dn > 0 && fnn > dn, "{scale}x: focused indicator has more ink than the dot ({fnn} vs {dn})");
        let (dot_w, bar_w) = (dr - dl + 1, fr - fl + 1);
        assert!(bar_w > dot_w + 2, "{scale}x: indicator {bar_w}px is visibly longer than the dot {dot_w}px");
        // centred under the 28 px slot: the middle of the ink is the middle of the slot, within one device pixel
        let slot_mid = 28.0 * scale / 2.0;
        let mid = (fl + fr + 1) as f32 / 2.0;
        assert!((mid - slot_mid).abs() <= 1.0, "{scale}x: indicator centre {mid} vs slot centre {slot_mid}");
        let dot_mid = (dl + dr + 1) as f32 / 2.0;
        assert!((dot_mid - slot_mid).abs() <= 1.0, "{scale}x: dot centre {dot_mid}");
        // logical width tracks the placeholder constant
        let logical = bar_w as f32 / scale;
        assert!((logical - FOCUS_BAR_WIDTH).abs() <= 1.5 / scale + 0.5, "{scale}x: {logical} vs {FOCUS_BAR_WIDTH}");
    }
}

#[test]
fn bl1720_the_indicator_is_16_by_2_with_its_bottom_edge_4px_above_the_hit_target_bottom() {
    assert_eq!((FOCUS_BAR_WIDTH, FOCUS_BAR_HEIGHT, FOCUS_BAR_RADIUS, FOCUS_BAR_BOTTOM_GAP), (16.0, 2.0, 1.0, 4.0));
    for scale in [1.0f32, 2.0] {
        let pm = slot(true, true, scale);
        // accent-coloured pixels of the bar, away from the icon art
        let mut rows = std::collections::BTreeSet::new();
        let mut cols = std::collections::BTreeSet::new();
        for y in ((20.0 * scale) as u32)..pm.height() {
            for x in 0..pm.width() {
                let p = pm.pixel(x, y).unwrap();
                if p.alpha() > 200 && [p.red(), p.green(), p.blue()] == ACCENT {
                    rows.insert(y);
                    cols.insert(x);
                }
            }
        }
        let (top, bottom) = (*rows.first().unwrap() as f32 / scale, (*rows.last().unwrap() + 1) as f32 / scale);
        assert!((bottom - 24.0).abs() <= 0.5 && (bottom - top - 2.0).abs() <= 0.5, "{scale}x: rows {top}..{bottom}");
        let w = (*cols.last().unwrap() + 1 - *cols.first().unwrap()) as f32 / scale;
        assert!((w - 16.0).abs() <= 2.5, "{scale}x: width {w} (the rounded ends blend)");
    }
}

#[test]
fn bl1720_the_spec_values_have_one_source_in_the_drawing_code() {
    let src = include_str!("draw.rs");
    assert!(!src.contains("PLACEHOLDER"), "the placeholder is gone");
    assert!(!src.lines().any(|l| l.contains("FOCUS_INDICATOR_WIDTH")), "the old constant name is gone");
    // BL1720: ASTRA_SPEC_FOCUS_BAR_WIDTH is the single swap point; FOCUS_BAR_WIDTH derives from it.
    assert_eq!(src.lines().filter(|l| l.contains("const ASTRA_SPEC_FOCUS_BAR_WIDTH")).count(), 1, "one design-spec swap point");
    assert_eq!(src.lines().filter(|l| l.contains("const FOCUS_BAR_WIDTH")).count(), 1, "one derived width constant");
    assert!(src.contains("size pending design spec"), "placeholder comment documents the pending spec");
    let body_start = src.find("pub(crate) fn draw_app_state_indicator").unwrap();
    let body = &src[body_start..body_start + src[body_start..].find("\n}\n").unwrap()];
    for name in ["FOCUS_BAR_WIDTH", "FOCUS_BAR_HEIGHT", "FOCUS_BAR_RADIUS", "FOCUS_BAR_BOTTOM_GAP"] {
        assert!(body.contains(name), "{name} drives the bar");
    }
    // no numeric literal other than scale and alpha in the bar's drawing statement
    assert!(!body.contains("12.0") && !body.contains("16.0"), "{body}");
}
