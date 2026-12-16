//! BL5009: the popover chrome's rim-light / inner-shadow arcs must never draw a
//! straight line across the panel's interior. The regression: ring_arc carried
//! `prev` through the un-drawn half-arc, so each drawn half's first segment was
//! a chord straight across the popover — two chords, the full diagonal X over
//! every popover (Control Centre, notifications, user, volume, Wi-Fi).

use super::*;

/// Count long straight runs of ink along both main diagonals of the interior:
/// a chord across the panel shows as many consecutive differing pixels along
/// a diagonal through the middle, which no legitimate arc ink produces there.
fn diagonal_crossing_pixels(pm: &tiny_skia::Pixmap, panel: [u8; 3], scale: f32, margin: u32) -> (u32, u32) {
    let w = pm.width();
    let h = pm.height();
    let ink = |x: u32, y: u32| {
        let p = pm.pixel(x, y).unwrap();
        (p.red() as i32 - panel[0] as i32).abs() + (p.green() as i32 - panel[1] as i32).abs() + (p.blue() as i32 - panel[2] as i32).abs() > 24
    };
    // the deep interior diagonals: inset by `margin` so the legitimate corner-arc ink
    // (BL5009DBG showed the top-right arc crossing the 1/6 sampling diagonals) is
    // excluded — only a chord straight across the panel is long enough to survive
    let (x0, x1) = ((w / 6 + margin).max(1), (w * 5 / 6).saturating_sub(margin).max(w / 6 + 1));
    let (y0, y1) = ((h / 6 + margin).max(1), (h * 5 / 6).saturating_sub(margin).max(h / 6 + 1));
    let mut main = 0u32;
    let mut anti = 0u32;
    let n = (x1 - x0).min(y1 - y0);
    let mut run_main = 0u32;
    let mut run_anti = 0u32;
    let mut main_at: Vec<(u32, u32)> = Vec::new();
    let mut anti_at: Vec<(u32, u32)> = Vec::new();
    for k in 0..n {
        let (x, y) = (x0 + k, y0 + k);
        if ink(x, y) { run_main += 1; if run_main > main { main = run_main; main_at = vec![(x, y)]; } else if run_main == main { main_at.push((x, y)); } } else { run_main = 0; }
        let (x, y) = (x1 - k, y0 + k);
        if ink(x, y) { run_anti += 1; if run_anti > anti { anti = run_anti; anti_at = vec![(x, y)]; } else if run_anti == anti { anti_at.push((x, y)); } } else { run_anti = 0; }
    }
    if main > 8 || anti > 8 { eprintln!("BL5009GEO w {w} h {h} scale {scale}"); }
    if anti > 8 {
        let mut pts = Vec::new();
        let mut run = 0u32;
        for k in 0..n {
            let (x, y) = (x1 - k, y0 + k);
            if ink(x, y) { run += 1; if run >= 6 { let q = pm.pixel(x, y).unwrap(); pts.push((x, y, q.red(), q.green(), q.blue())); } }
            else { run = 0; }
        }
        eprintln!("BL5009ANTI {pts:?}");
    }
    (main, anti)
}

#[test]
fn bl5009_no_line_crosses_the_popover_interior() {
    let theme = sankasi_ui::theme::Theme::dark();
    // the popovers the review flagged: Control Centre, notifications, user, volume, Wi-Fi
    for kind in [crate::popup::PopupKind::ControlCentre, crate::popup::PopupKind::Notifications, crate::popup::PopupKind::UserMenu, crate::popup::PopupKind::VolumeMenu, crate::popup::PopupKind::WifiMenu] {
        for scale in [1.0_f32, 2.0_f32] {
            let pw = kind.width();
            let ph = kind.height().max(200);
            let mut pm = Pixmap::new((pw as u32 * scale as u32).max(1), (ph as u32 * scale as u32).max(1)).unwrap();
            pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
            draw_popup_chrome_for(&mut pm, &theme, kind.radius(), scale, if kind == crate::popup::PopupKind::ControlCentre { "control_centre" } else { "popover" });
            // the panel's own colour as painted (BL9936: the Control Centre's body is dense, not the bare panel colour)
            let c = pm.pixel(pm.width() / 2, pm.height() / 3).unwrap();
            let panel = [c.red(), c.green(), c.blue()];
            // a real chord crosses any margin; the corner-arc ink stops within the radius
            let margin = kind.radius() as u32 + 8;
            let (main, anti) = diagonal_crossing_pixels(&pm, panel, scale, margin);
            // a chord across a ~460 px panel is hundreds of px long; legit arc ink
            // near (but not on) these sampled diagonals is at most a few px of run
            assert!(main <= 8 && anti <= 8, "BL5009: {kind:?} at scale {scale} has a line crossing the interior (main run {main}, anti run {anti} px)");
        }
    }
}

#[test]
fn bl5009_rim_and_shadow_arcs_still_draw() {
    // the fix must not remove the rim light: the top-left arc region keeps ink
    // the plain tint panel does not have
    let theme = sankasi_ui::theme::Theme::dark();
    let pw = crate::popup::PopupKind::VolumeMenu.width();
    let ph = 240u32;
    let paint = |with_lights: bool| {
        let mut pm = Pixmap::new(pw as u32 * 2, ph * 2).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
        fill_rounded_rect(&mut pm, 0.0, 0.0, pw as f32, ph as f32, crate::popup::PopupKind::VolumeMenu.radius(), popover_tint_colour_for(&theme, "popover"), material_value("popover", "tint_alpha", true, 0.68), 2.0);
        if with_lights {
            ring_arc(&mut pm, 1.0, 1.0, pw as f32 - 2.0, ph as f32 - 2.0, (crate::popup::PopupKind::VolumeMenu.radius() - 1.0).max(0.0), 1.5, [255, 255, 255], 0.5, 2.0, true);
        }
        pm
    };
    let base = paint(false);
    let lit = paint(true);
    let mut diff = 0u32;
    for y in 0..base.height() { for x in 0..base.width() {
        let a = base.pixel(x, y).unwrap();
        let b = lit.pixel(x, y).unwrap();
        if (a.red() as i32 - b.red() as i32).abs() + (a.green() as i32 - b.green() as i32).abs() + (a.blue() as i32 - b.blue() as i32).abs() > 12 { diff += 1; }
    }}
    assert!(diff > 50, "BL5009: the rim light arc must still paint ({diff} px differ)");
}
