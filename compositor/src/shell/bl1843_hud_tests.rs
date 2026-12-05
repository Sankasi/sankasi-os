//! BL1843 / BL1859 (docs/design/shell-micro-visuals.md section 2): the HUD pill's geometry, colours, motion and dwell, measured
//! on real frames at scale 1 and 2, in both themes.
use super::*;
use crate::state::{CompositorState, HudKind, HudOsd, LockKey, OutputConfig};
use std::time::{Duration, Instant};

fn state(dark: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "HUD".into(), physical_size: (1920, 1080), ..Default::default() });
    s.windows_dark = dark;
    s.display_modes.reduced_motion = false;
    s
}

fn at(ms: u64) -> Instant {
    Instant::now() - Duration::from_millis(ms)
}

fn show(s: &mut CompositorState, kind: HudKind, ms: u64) {
    s.hud_osd = Some(HudOsd { kind, at: at(ms), drawn: true });
}

fn frame(s: &CompositorState, scale: u32) -> (Vec<u8>, u32, u32) {
    let (w, h) = (1920 * scale, 1080 * scale);
    let mut p = vec![255u8; (w * h * 4) as usize];
    draw_hud(&mut p, w, h, scale, s);
    (p, w, h)
}

fn frame_at(s: &CompositorState, scale: u32, alpha: f32, k: f32) -> (Vec<u8>, u32, u32) {
    let (w, h) = (1920 * scale, 1080 * scale);
    let mut p = vec![255u8; (w * h * 4) as usize];
    draw_hud_at(&mut p, w, h, scale, s, alpha, k);
    (p, w, h)
}

fn pix(p: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [p[i], p[i + 1], p[i + 2]]
}

/// The pill's bounding box: where the frame is no longer the white it started as, ignoring the faint shadow (> 40 off white).
fn pill_box(p: &[u8], w: u32, h: u32) -> Option<(u32, u32, u32, u32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            let c = pix(p, w, x, y);
            if c.iter().map(|v| 255 - *v as i32).sum::<i32>() > 400 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    (x1 > x0).then_some((x0, y0, x1 - x0, y1 - y0))
}

fn close(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

#[test]
fn the_pill_is_48px_high_centred_and_64px_above_the_bottom_edge_at_both_scales() {
    for dark in [true, false] {
        for scale in [1u32, 2] {
            let mut s = state(dark);
            show(&mut s, HudKind::Layout("English (US)".into()), 300);
            let (p, w, h) = frame(&s, scale);
            let (x, y, bw, bh) = pill_box(&p, w, h).expect("a pill is drawn");
            assert!((bh as i32 - 48 * scale as i32).abs() <= 1, "dark={dark} @{scale}x height {bh}");
            assert!(((y + bh) as i32 - (h - 64 * scale) as i32).abs() <= 1, "bottom edge {} vs {}", y + bh, h - 64 * scale);
            assert!(((x * 2 + bw) as i32 - w as i32).abs() <= 2, "centred: x={x} w={bw}");
            assert!(bw >= 120 * scale && bw <= 280 * scale, "layout pill width {bw} within 120..280 logical");
            // a full pill: round ends (radius = half the height), so the box corner is empty and the middle of the end is not
            assert!(pix(&p, w, x, y).iter().map(|v| *v as u32).sum::<u32>() > 600, "the square corner of the box is not part of the pill (at most its shadow)");
            assert!(pix(&p, w, x + bh / 2, y + bh / 2) != [255, 255, 255]);
        }
    }
}

#[test]
fn the_fill_is_the_theme_surface_at_the_hud_tint_alpha_and_the_text_is_the_primary_colour() {
    for dark in [true, false] {
        let mut s = state(dark);
        show(&mut s, HudKind::Layout("English (US)".into()), 300);
        let (p, w, h) = frame(&s, 1);
        let (x, y, bw, bh) = pill_box(&p, w, h).unwrap();
        let theme = &s.active_theme.colours;
        let (surface, primary) = (hex3(&theme.surface), hex3(&theme.on_surface));
        let tint = if dark { 0.78 } else { 0.82 };
        // the frame under the pill is white, which the HUD material's adaptation pulls toward the theme before the tint goes over it
        let under = crate::shell::glass::prepared_luma(255.0, dark, "hud") as f32;
        let expect: [u8; 3] = std::array::from_fn(|i| (surface[i] as f32 * tint + under * (1.0 - tint)).round() as u8);
        // the empty right-hand padding of the pill
        let probe = pix(&p, w, x + bw - 6, y + bh / 2);
        assert!(close(probe, expect, 6), "dark={dark}: fill {probe:?}, want {expect:?} (surface {surface:?} at {tint})");
        // some text pixel is the primary colour
        let text_px = (0..bh).flat_map(|dy| (0..bw).map(move |dx| (dx, dy))).filter(|(dx, dy)| close(pix(&p, w, x + dx, y + dy), primary, 6)).count();
        assert!(text_px > 20, "dark={dark}: primary-colour text/icon pixels: {text_px}");
    }
}

#[test]
fn caps_lock_on_uses_accent_and_off_uses_the_muted_text_and_both_say_it_in_words() {
    let mut on = state(true);
    show(&mut on, HudKind::Lock { key: LockKey::Caps, on: true }, 300);
    let mut off = state(true);
    show(&mut off, HudKind::Lock { key: LockKey::Caps, on: false }, 300);
    let accent = hex3(&on.active_theme.colours.accent);
    for scale in [1u32, 2] {
        let (p_on, w, h) = frame(&on, scale);
        let (p_off, ..) = frame(&off, scale);
        let (x, y, bw, bh) = pill_box(&p_on, w, h).unwrap();
        assert!(bw >= 140 * scale, "lock pill is at least 140 wide: {bw}");
        let count = |p: &[u8], c: [u8; 3]| (0..bh).flat_map(|dy| (0..bw).map(move |dx| (dx, dy))).filter(|(dx, dy)| close(pix(p, w, x + dx, y + dy), c, 8)).count();
        assert!(count(&p_on, accent) > 10, "@{scale}x: the word On is in the accent colour");
        assert_eq!(count(&p_off, accent), 0, "@{scale}x: Off is never the accent colour");
        // the two states differ in the words (text pixels), not in colour alone
        assert_ne!(p_on, p_off);
        let (px_off, ..) = (pill_box(&p_off, w, h).unwrap(), 0);
        assert!(px_off.2 >= 140 * scale);
    }
}

#[test]
fn the_icon_slot_holds_a_16px_glyph_in_the_primary_colour() {
    for scale in [1u32, 2] {
        let mut s = state(true);
        show(&mut s, HudKind::Lock { key: LockKey::Num, on: true }, 300);
        let (p, w, h) = frame(&s, scale);
        let (x, y, _, bh) = pill_box(&p, w, h).unwrap();
        let primary = hex3(&s.active_theme.colours.on_surface);
        // the 20 px slot starts 12 px in
        let (sx, sy) = (x + 12 * scale, y);
        let mut ink = (u32::MAX, u32::MAX, 0, 0);
        // inside the pill's rounded end: the 20 px slot, +-11 px about the centre line
        for dy in (bh / 2 - 11 * scale)..(bh / 2 + 11 * scale) {
            for dx in 0..20 * scale {
                if close(pix(&p, w, sx + dx, sy + dy), primary, 40) {
                    ink = (ink.0.min(dx), ink.1.min(dy), ink.2.max(dx + 1), ink.3.max(dy + 1));
                }
            }
        }
        assert!(ink.2 > ink.0, "@{scale}x: the lock glyph is drawn");
        let side = ((ink.2 - ink.0).max(ink.3 - ink.1)) as f32 / scale as f32;
        assert!(side >= 12.0 && side <= 17.0, "@{scale}x: glyph is {side} px, want ~16");
    }
}

#[test]
fn enter_scales_from_96_percent_and_fades_in_exit_only_fades_and_reduced_motion_has_neither() {
    let mut s = state(true);
    let kind = HudKind::Layout("English (US)".into());
    show(&mut s, kind.clone(), 300);
    // the geometry of the enter: 96 % of the pill at the start, the whole pill at the end, centred both times
    let (p, w, h) = frame_at(&s, 2, 1.0, 1.0);
    let full = pill_box(&p, w, h).unwrap();
    let (p, w, h) = frame_at(&s, 2, 1.0, 0.96);
    let small = pill_box(&p, w, h).unwrap();
    let ratio = small.2 as f32 / full.2 as f32;
    assert!((ratio - 0.96).abs() < 0.015, "enter starts at 96 %: {ratio}");
    assert!(((small.0 * 2 + small.2) as i32 - (full.0 * 2 + full.2) as i32).abs() <= 2, "scaled about the centre");
    // fading in: half opacity is fainter than full
    let lum = |p: &[u8], w: u32, b: (u32, u32, u32, u32)| pix(p, w, b.0 + b.2 - 6, b.1 + b.3 / 2).iter().map(|v| *v as u32).sum::<u32>();
    let (half, w2, _) = frame_at(&s, 2, 0.5, 1.0);
    let (whole, ..) = frame_at(&s, 2, 1.0, 1.0);
    assert!(lum(&half, w2, full) > lum(&whole, w2, full), "half opacity is closer to the white behind it");
    // the clock: enter 140 ms, dwell 1200 ms, exit 80 ms with no scale-out
    let look = |ms: u64, reduced: bool| {
        let o = HudOsd { kind: kind.clone(), at: at(ms), drawn: true };
        o.look(reduced)
    };
    let (a, k) = look(70, false).unwrap();
    assert!(a > 0.3 && a < 0.7 && k > 0.96 && k < 1.0, "halfway through the enter: opacity {a}, scale {k}");
    let (a, k) = look(140 + 1200 + 40, false).unwrap();
    assert_eq!(k, 1.0, "no scale-out");
    assert!(a > 0.3 && a < 0.7, "halfway through the exit: {a}");
    assert_eq!(look(140 + 1199, false).map(|l| l.0), Some(1.0), "still dwelling at 1199 ms after the enter");
    assert!(look(140 + 1200 + 81, false).is_none(), "gone after the 80 ms exit");
    s.hud_osd.as_mut().unwrap().at = at(140 + 1200 + 200);
    assert_eq!(frame(&s, 1).0, vec![255u8; 1920 * 1080 * 4], "nothing is drawn once it has gone");
    // reduced motion: instant opacity-only, no scale
    for ms in [0u64, 50, 139, 700] {
        assert_eq!(look(ms, true), Some((1.0, 1.0)), "{ms} ms");
    }
    assert!(look(1500, true).is_none());
}

#[test]
fn a_repeat_restarts_the_dwell_without_entering_again() {
    let mut s = state(true);
    s.show_hud(HudKind::Lock { key: LockKey::Caps, on: true });
    let old = at(500);
    s.hud_osd.as_mut().unwrap().at = old; // well into its dwell
    s.show_hud(HudKind::Lock { key: LockKey::Caps, on: false });
    let osd = s.hud_osd.as_ref().unwrap();
    assert!(osd.at > old, "the dwell was restarted");
    let (a, k) = osd.look(false).unwrap();
    assert_eq!((a, k), (1.0, 1.0), "it does not enter again");
    assert_eq!(osd.kind, HudKind::Lock { key: LockKey::Caps, on: false });
}

#[test]
fn a_long_layout_name_is_cut_at_280px_with_an_ellipsis() {
    let mut s = state(true);
    show(&mut s, HudKind::Layout("A very long keyboard layout name that cannot possibly fit in the pill".into()), 300);
    let (p, w, h) = frame(&s, 1);
    let (_, _, bw, _) = pill_box(&p, w, h).unwrap();
    assert!(bw <= 282, "pill is {bw} px (280 plus the anti-aliased edge)");
    assert_eq!(hud_fit(&inter_font_weight(600.0), "short", 13.0, 400), "short");
    assert!(hud_fit(&inter_font_weight(600.0), "A very long keyboard layout name", 13.0, 100).ends_with('\u{2026}'));
}
