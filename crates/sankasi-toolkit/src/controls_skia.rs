//! The shared controls (switch, slider, selected/hover row, disabled veil) drawn into a tiny-skia `Pixmap`: for surfaces with an alpha
//! channel and a transparent backdrop (the bar's popovers, glass panels), where the opaque `Renderer` of `controls` cannot draw. The
//! shapes and every number come from the same spec (`controls::spec`, design/tokens.json `controls`/`radius`), so a switch or a slider
//! looks the same here as in Settings. Coordinates are logical px; `scale` is physical px per logical px.

use crate::controls::spec;
use sankasi_ui::theme::Theme;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

fn paint(c: [u8; 3], alpha: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], (alpha.clamp(0.0, 1.0) * 255.0).round() as u8);
    p.anti_alias = true;
    p
}

/// Fill a rounded rectangle (logical px, radius clamped to half the short side) at constant opacity `alpha`.
pub fn fill_round_rect(pm: &mut Pixmap, scale: f32, x: f32, y: f32, w: f32, h: f32, r: f32, c: [u8; 3], alpha: f32) {
    if let Some(path) = round_rect_path(scale, x, y, w, h, r) {
        pm.fill_path(&path, &paint(c, alpha), FillRule::Winding, Transform::identity(), None);
    }
}

/// The circular corner path shared by fills, concentric borders and inset rings.
pub fn round_rect_path(scale: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let (x, y, w, h) = (x * scale, y * scale, w * scale, h * scale);
    let r = (r * scale).min(w / 2.0).min(h / 2.0).max(0.0);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn fill_circle(pm: &mut Pixmap, scale: f32, cx: f32, cy: f32, r: f32, c: [u8; 3], alpha: f32) {
    fill_round_rect(pm, scale, cx - r, cy - r, r * 2.0, r * 2.0, r, c, alpha);
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    crate::anim::mix(a, b, t)
}

/// The switch (40 x 22 from the spec): `t` 0 (off) .. 1 (on). BL4967: the off track is the BL4726 standard neutral (the same colour the
/// CPU renderer's draw_switch paints), the on track the accent, and the knob follows the standard in both themes.
pub fn draw_switch(pm: &mut Pixmap, scale: f32, theme: &Theme, x: f32, y: f32, t: f32) {
    let t = t.clamp(0.0, 1.0);
    let off = crate::standard::switch_track(false, true, theme.dark);
    let on = theme.token("accent").unwrap_or([53, 105, 189]);
    let knob_off = crate::standard::switch_knob(false, true, theme.dark);
    let knob_on = crate::standard::switch_knob(true, true, theme.dark);
    let (w, h, knob, inset) = (spec::switch_width(), spec::switch_height(), spec::switch_knob(), spec::switch_inset());
    fill_round_rect(pm, scale, x, y, w, h, spec::radius("switch"), mix(off, on, t), 1.0);
    let travel = w - knob - 2.0 * inset;
    fill_circle(pm, scale, x + inset + knob / 2.0 + travel * t, y + h / 2.0, knob / 2.0, mix(knob_off, knob_on, t), 1.0);
}

/// BL9882: the slider (track `w` wide at `(x, y)`, `spec::slider_track` high; thumb `spec::slider_thumb`), `value` 0..1. Returns the thumb centre x.
pub fn draw_slider(pm: &mut Pixmap, scale: f32, theme: &Theme, x: f32, y: f32, w: f32, value: f32) -> f32 {
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let track = if theme.dark { [255, 255, 255] } else { [0, 0, 0] };
    let (th, thumb) = (spec::slider_track(), spec::slider_thumb());
    let v = value.clamp(0.0, 1.0);
    fill_round_rect(pm, scale, x, y, w, th, spec::radius("slider"), track, 1.0);
    let end = th.max(thumb) / 2.0; // the thumb rests on the track's end cap (see controls::draw_slider)
    let cx = (x + w * v).clamp(x + end, x + w - end);
    // BL1526: the accent fill ends at the thumb centre, and the shadow ring is concentric with the thumb (no half-pixel offset)
    fill_round_rect(pm, scale, x, y, (cx - x).max(th), th, spec::radius("slider"), accent, 1.0);
    fill_circle(pm, scale, cx, y + th / 2.0, thumb / 2.0 + 1.0, mix(track, [0, 0, 0], 0.35), 1.0);
    fill_circle(pm, scale, cx, y + th / 2.0, thumb / 2.0, [255, 255, 255], 1.0);
    cx
}

/// BL10026 Control Centre/top-bar slider: 28 pt capsule, white fill, no knob.
pub fn draw_slider_capsule(pm: &mut Pixmap, scale: f32, theme: &Theme, x: f32, y: f32, w: f32, value: f32) {
    let v = value.clamp(0.0, 1.0);
    let track = if theme.dark { [255, 255, 255] } else { [0, 0, 0] };
    fill_round_rect(pm, scale, x, y, w, 28.0, 14.0, track, if theme.dark { 0.18 } else { 0.12 });
    fill_round_rect(pm, scale, x, y, (w * v).max(1.0), 28.0, 14.0, [255, 255, 255], 1.0);
}

/// Paint one idle disabled control over the real backdrop, preserving alpha on
/// glass surfaces. Include all ink in the logical bounds; omit hover/focus ink.
pub fn paint_disabled<R>(
    pm: &mut Pixmap,
    scale: f32,
    (x, y, w, h): (f32, f32, f32, f32),
    paint: impl FnOnce(&mut Pixmap) -> R,
) -> R {
    let edge = |v: f32, max: u32| v.clamp(0.0, max as f32) as usize;
    let x0 = edge((x * scale).floor(), pm.width());
    let y0 = edge((y * scale).floor(), pm.height());
    let x1 = edge(((x + w.max(0.0)) * scale).ceil(), pm.width());
    let y1 = edge(((y + h.max(0.0)) * scale).ceil(), pm.height());
    let stride = pm.width() as usize * 4;
    let before: Vec<u8> = (y0..y1)
        .flat_map(|y| {
            pm.data()[y * stride + x0 * 4..y * stride + x1 * 4]
                .iter()
                .copied()
        })
        .collect();
    let result = paint(pm);
    let keep = spec::disabled_veil();
    let pixels = pm.data_mut();
    for y in y0..y1 {
        for x in x0..x1 {
            for c in 0..4 {
                let at = y * stride + x * 4 + c;
                let old = before[((y - y0) * (x1 - x0) + x - x0) * 4 + c] as f32;
                pixels[at] = (old + (pixels[at] as f32 - old) * keep).round() as u8;
            }
        }
    }
    result
}

pub fn draw_switch_disabled(pm: &mut Pixmap, scale: f32, theme: &Theme, x: f32, y: f32, on: bool) {
    if !theme.hc {
        // BL4446 (design B5): the neutral disabled track and knob, the knob where the value puts it (as controls::draw_switch_disabled)
        let (w, h, knob, inset) = (spec::switch_width(), spec::switch_height(), spec::switch_knob(), spec::switch_inset());
        fill_round_rect(pm, scale, x, y, w, h, h / 2.0, crate::standard::switch_track(on, false, theme.dark), 1.0);
        let travel = w - knob - 2.0 * inset;
        fill_circle(pm, scale, x + inset + knob / 2.0 + if on { travel } else { 0.0 }, y + h / 2.0, knob / 2.0, crate::standard::switch_knob(on, false, theme.dark), 1.0);
        return;
    }
    paint_disabled(
        pm,
        scale,
        (
            x - 1.0,
            y - 1.0,
            spec::switch_width() + 2.0,
            spec::switch_height() + 2.0,
        ),
        |pm| draw_switch(pm, scale, theme, x, y, if on { 1.0 } else { 0.0 }),
    );
}
pub fn draw_slider_disabled(
    pm: &mut Pixmap,
    scale: f32,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    value: f32,
) {
    let pad = spec::slider_thumb() / 2.0 + 2.0;
    let height = spec::slider_track() + pad * 2.0;
    paint_disabled(pm, scale, (x - 2.0, y - pad, w + 4.0, height), |pm| {
        draw_slider(pm, scale, theme, x, y, w, value);
    });
}

/// Legacy veil for a known uniform raised-card backdrop; prefer `paint_disabled` on glass or patterned surfaces.
/// Over a control's rectangle (draw the control, then this): the surface colour leaving `spec::disabled_veil` control opacity.
pub fn draw_disabled_veil(pm: &mut Pixmap, scale: f32, theme: &Theme, x: f32, y: f32, w: f32, h: f32, radius: f32) {
    fill_round_rect(pm, scale, x, y, w, h, radius, crate::controls::raised(theme), 1.0 - spec::disabled_veil());
}

/// The selected row on opaque or glass surfaces: the accent wash at the `selection` radius, plus the accent bar with `bar`.
pub fn draw_selected_row(pm: &mut Pixmap, scale: f32, theme: &Theme, x: f32, y: f32, w: f32, h: f32, bar: bool) {
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    fill_round_rect(pm, scale, x, y, w, h, spec::radius("selection"), accent, spec::selection_wash());
    if bar {
        let (bw, bi, bp) = (spec::selection_bar_width(), spec::selection_bar_inset(), spec::selection_bar_pad());
        fill_round_rect(pm, scale, x + bi, y + bp, bw, (h - 2.0 * bp).max(4.0), bw / 2.0, accent, 1.0);
    }
}

/// Persistent selection uses the same selected-role fill, edge and accent marker
/// as the CPU controls, while retaining an opaque backing on frosted material.
pub fn draw_selected_row_solid(pm: &mut Pixmap, scale: f32, theme: &Theme, x: f32, y: f32, w: f32, h: f32) {
    draw_selected_row_colors(pm, scale, (x, y, w, h), crate::controls::selected_row_solid_bg(theme),
        crate::controls::selected_row_solid_edge(theme), crate::controls::selection_indicator_color(theme));
}

/// Outline-free persistent selection; keyboard focus is a separate ring.
pub fn draw_selected_row_surface(pm: &mut Pixmap, scale: f32, theme: &Theme, x: f32, y: f32, w: f32, h: f32, radius: f32) {
    fill_round_rect(pm, scale, x, y, w, h, radius.max(0.0), crate::controls::selected_row_solid_bg(theme), 1.0);
    let (bw, bi, bp) = (spec::selection_bar_width(), spec::selection_bar_inset(), spec::selection_bar_pad());
    fill_round_rect(pm, scale, x + bi, y + bp, bw, (h - 2.0 * bp).max(4.0), bw / 2.0, crate::controls::selection_indicator_color(theme), 1.0);
}

/// Same paint with role colours retained by a shell render context.
pub fn draw_selected_row_colors(pm: &mut Pixmap, scale: f32, rect: (f32, f32, f32, f32), fill: [u8; 3], edge: [u8; 3], accent: [u8; 3]) {
    draw_selected_row_colors_with_radius(pm, scale, rect, fill, edge, accent, spec::radius("selection"));
}

/// Selected row whose corner follows its enclosing surface inset geometry.
pub fn draw_selected_row_solid_with_radius(pm: &mut Pixmap, scale: f32, theme: &Theme, x: f32, y: f32, w: f32, h: f32, radius: f32) {
    draw_selected_row_colors_with_radius(pm, scale, (x, y, w, h), crate::controls::selected_row_solid_bg(theme),
        crate::controls::selected_row_solid_edge(theme), crate::controls::selection_indicator_color(theme), radius);
}

/// Selected-row palette snapshot with a corner derived from its containing surface.
pub fn draw_selected_row_colors_with_radius(pm: &mut Pixmap, scale: f32, rect: (f32, f32, f32, f32), fill: [u8; 3], edge: [u8; 3], accent: [u8; 3], r: f32) {
    let (x, y, w, h) = rect;
    let r = r.max(0.0).min(w / 2.0).min(h / 2.0);
    fill_round_rect(pm, scale, x, y, w, h, r, edge, 1.0);
    fill_round_rect(pm, scale, x + 1.0, y + 1.0, w - 2.0, h - 2.0, spec::inner(r, 1.0), fill, 1.0);
    let (bw, bi, bp) = (spec::selection_bar_width(), spec::selection_bar_inset(), spec::selection_bar_pad());
    fill_round_rect(pm, scale, x + bi, y + bp, bw, (h - 2.0 * bp).max(4.0), bw / 2.0, accent, 1.0);
}

/// The hover wash at eased `level` 0..1.
pub fn draw_hover_row(pm: &mut Pixmap, scale: f32, theme: &Theme, x: f32, y: f32, w: f32, h: f32, level: f32) {
    draw_hover_row_with_radius(pm, scale, theme, x, y, w, h, level, spec::radius("selection"));
}

/// Hover row with the same inset corner as its selected state.
pub fn draw_hover_row_with_radius(pm: &mut Pixmap, scale: f32, theme: &Theme, x: f32, y: f32, w: f32, h: f32, level: f32, radius: f32) {
    if level <= 0.0 { return; }
    let hov = theme.token("hover").unwrap_or([37, 42, 50]);
    fill_round_rect(pm, scale, x, y, w, h, radius, hov, spec::hover_wash() * level.clamp(0.0, 1.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL1526: the white thumb is centred on the track centre line and the accent fill ends at the thumb, at 0/50/100 percent, 1x and 2x.
    #[test]
    fn bl1526_thumb_centred_on_track_and_accent_fills_up_to_thumb() {
        let t = Theme::dark();
        let accent = t.token("accent").unwrap();
        let (th, thumb) = (spec::slider_track(), spec::slider_thumb());
        for scale in [1.0f32, 2.0] {
            for value in [0.0f32, 0.5, 1.0] {
                let (x, y, w) = (20.0f32, 30.0f32, 200.0f32);
                let mut pm = Pixmap::new((260.0 * scale) as u32, (90.0 * scale) as u32).unwrap();
                let cx = draw_slider(&mut pm, scale, &t, x, y, w, value);
                let white = |xx: u32, yy: u32| px(&pm, xx, yy)[..3] == [255, 255, 255];
                // thumb rows measured down the column of the thumb centre
                let col = (cx * scale) as u32;
                let rows: Vec<u32> = (0..pm.height()).filter(|&r| white(col, r)).collect();
                let (top, bot) = (*rows.first().unwrap(), *rows.last().unwrap());
                let thumb_mid = (top + bot + 1) as f32 / 2.0;
                let track_mid = (y + th / 2.0) * scale;
                assert!((thumb_mid - track_mid).abs() <= 0.5, "scale {scale} value {value}: thumb centre row {thumb_mid} != track centre row {track_mid}");
                assert!(((bot - top + 1) as f32 - thumb * scale).abs() <= 2.0, "thumb height {} at scale {scale}", bot - top + 1);
                // accent fills the centre row from the track start to the thumb edge, and nothing accent lies beyond the thumb
                let row = track_mid as u32;
                let thumb_l = ((cx - thumb / 2.0 - 1.0) * scale).floor() as u32; // 1 px shadow ring
                let thumb_r = ((cx + thumb / 2.0 + 1.0) * scale).ceil() as u32;
                for xx in ((x + th / 2.0) * scale) as u32..thumb_l.saturating_sub(1) {
                    assert_eq!(px(&pm, xx, row)[..3], accent, "scale {scale} value {value}: x {xx} left of thumb must be accent");
                }
                for xx in (thumb_r + 2)..(((x + w) * scale) as u32 - 1) {
                    assert_ne!(px(&pm, xx, row)[..3], accent, "scale {scale} value {value}: x {xx} right of thumb must not be accent");
                }
            }
        }
    }

    fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let p = pm.pixel(x, y).unwrap();
        [p.red(), p.green(), p.blue(), p.alpha()]
    }

    #[test]
    fn switch_is_a_pill_on_a_transparent_backdrop_with_the_spec_knob() {
        let t = Theme::dark();
        let mut pm = Pixmap::new(80, 40).unwrap();
        draw_switch(&mut pm, 1.0, &t, 10.0, 8.0, 1.0);
        assert_eq!(px(&pm, 10, 8)[3], 0, "the box corner is transparent (round end)");
        let accent = t.token("accent").unwrap();
        let track = px(&pm, 14, 19);
        assert_eq!(track[3], 255);
        assert!((0..3).all(|k| (track[k] as i32 - accent[k] as i32).abs() <= 2), "accent track {track:?}");
        assert_eq!(px(&pm, 10 + 2 + 18 + 9, 19), [255, 255, 255, 255], "knob at the right end when on");
        let mut off = Pixmap::new(80, 40).unwrap();
        draw_switch(&mut off, 1.0, &t, 10.0, 8.0, 0.0);
        assert_eq!(px(&off, 10 + 2 + 9, 19), [255, 255, 255, 255], "knob at the left when off");
        // outside the switch nothing is drawn: the backdrop stays transparent
        assert_eq!(px(&off, 60, 19)[3], 0);
    }

    #[test]
    fn bl4967_skia_switch_off_track_is_the_standard_neutral_in_both_themes() {
        for dark in [true, false] {
            let mut t = Theme::dark();
            if !dark { t = Theme::light(); }
            let mut pm = Pixmap::new(80, 40).unwrap();
            draw_switch(&mut pm, 1.0, &t, 10.0, 8.0, 0.0);
            // the off track is the BL4726 standard neutral, the same colour the CPU renderer paints:
            // count matching pixels inside the 40x22 box (the knob covers most of the off track)
            let want = crate::standard::switch_track(false, true, dark);
            let track_count = (10..50).flat_map(|xx| (8..30).map(move |yy| (xx, yy)))
                .filter(|&(xx, yy)| { let p = px(&pm, xx, yy); p[3] == 255 && (0..3).all(|k| (p[k] as i32 - want[k] as i32).abs() <= 2) })
                .count();
            assert!(track_count > 20, "dark={dark} off track pixels matching standard {want:?}: {track_count}");
            // and the knob colour follows the standard too
            let knob = px(&pm, 10 + 2 + 9, 19);
            let kwant = crate::standard::switch_knob(false, true, dark);
            assert!((0..3).all(|k| (knob[k] as i32 - kwant[k] as i32).abs() <= 2), "dark={dark} knob {knob:?} != standard {kwant:?}");
        }
    }

    #[test]
    fn slider_thumb_follows_the_value_and_scales() {
        let t = Theme::dark();
        let mut pm = Pixmap::new(300, 60).unwrap();
        let cx = draw_slider(&mut pm, 1.0, &t, 20.0, 20.0, 200.0, 0.5);
        assert!((cx - 120.0).abs() < 1.0);
        assert_eq!(px(&pm, 120, 23), [255, 255, 255, 255], "thumb in the middle");
        let accent = t.token("accent").unwrap();
        let f = px(&pm, 60, 23);
        assert!((0..3).all(|k| (f[k] as i32 - accent[k] as i32).abs() <= 2), "filled part is accent {f:?}");
        // 2x: the same slider is twice as many pixels
        let mut pm2 = Pixmap::new(600, 120).unwrap();
        let cx2 = draw_slider(&mut pm2, 2.0, &t, 20.0, 20.0, 200.0, 0.5);
        assert_eq!(cx2, cx, "logical thumb position is independent of the scale");
        assert_eq!(px(&pm2, 240, 46), [255, 255, 255, 255], "thumb at physical (240, 46)");
    }

    #[test]
    fn selected_row_hover_and_veil_use_the_spec() {
        let t = Theme::dark();
        let accent = t.token("accent").unwrap();
        let mut pm = Pixmap::new(220, 60).unwrap();
        draw_selected_row(&mut pm, 1.0, &t, 10.0, 10.0, 200.0, 36.0, true);
        let wash = px(&pm, 150, 28);
        assert!((wash[3] as i32 - (spec::selection_wash() * 255.0).round() as i32).abs() <= 2, "wash alpha {wash:?}");
        assert_eq!(px(&pm, 10 + 4 + 1, 28), [accent[0], accent[1], accent[2], 255], "the accent bar");
        assert_eq!(px(&pm, 10, 10)[3], 0, "rounded corner");
        let mut solid = Pixmap::new(220, 60).unwrap();
        draw_selected_row_solid(&mut solid, 1.0, &t, 10.0, 10.0, 200.0, 36.0);
        assert_eq!(px(&solid, 100, 28)[3], 255, "solid pill is opaque");
        let mut h = Pixmap::new(220, 60).unwrap();
        draw_hover_row(&mut h, 1.0, &t, 10.0, 10.0, 200.0, 36.0, 0.0);
        assert_eq!(px(&h, 100, 28)[3], 0, "no hover, nothing");
        draw_hover_row(&mut h, 1.0, &t, 10.0, 10.0, 200.0, 36.0, 1.0);
        assert!(px(&h, 100, 28)[3] > 100);
        let mut v = Pixmap::new(80, 40).unwrap();
        draw_switch(&mut v, 1.0, &t, 10.0, 8.0, 1.0);
        let before = px(&v, 14, 19);
        draw_disabled_veil(&mut v, 1.0, &t, 9.0, 7.0, 42.0, 24.0, 12.0);
        assert_ne!(px(&v, 14, 19), before, "the veil changes the control");
    }
}

#[cfg(test)]
mod bl1221_tests {
    use super::*;
    use crate::{controls, render::{Renderer, u32_to_rgb}};

    fn cpu_pixel(buffer: &Renderer, x: f32, y: f32) -> [u8; 3] {
        let scale = buffer.scale_f();
        let (width, _) = buffer.size_px();
        u32_to_rgb(buffer.pixels()[((y * scale) as u32 * width + (x * scale) as u32) as usize])
    }

    #[test]
    fn bl1221_selection_uses_a_different_fill_from_primary_actions_in_both_renderers() {
        for theme in [Theme::dark(), Theme::light(), Theme::named("obsidian-black"), Theme::named("sankasi-silver")] {
            for scale in [1.0, 1.25, 2.0] {
                let mut cpu = Renderer::new_scaled_f(240, 64, scale);
                cpu.clear(theme.panel);
                controls::draw_selected_row_solid(&mut cpu, &theme, 10, 10, 200, 36);
                let selected = cpu_pixel(&cpu, 150.0, 28.0);
                assert_ne!(selected, theme.accent, "persistent selection must not use a primary-action fill");
                assert_eq!(selected, controls::selected_row_solid_bg(&theme), "selection follows the shared selected role (BL4883 may deepen a token that collides with the idle face)");
                assert!(sankasi_ui::theme::contrast(selected, controls::selected_row_solid_fg(&theme)) >= 4.5);
                let (w, h) = cpu.size_px();
                let mut skia = Pixmap::new(w, h).unwrap();
                draw_selected_row_solid(&mut skia, scale, &theme, 10.0, 10.0, 200.0, 36.0);
                let pixel = skia.pixel((150.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
                assert_eq!([pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()],
                    [selected[0], selected[1], selected[2], 255], "CPU and Skia must share the opaque selection treatment");
            }
        }
    }

    #[test]
    fn bl1221_disabled_controls_have_identical_opacity_on_cpu_and_skia() {
        // BL4446: the 40 % veil is high contrast's disabled treatment; the standard looks: bl4446_a_disabled_switch_is_the_neutral_face_on_cpu_and_skia
        let hc = |mut t: Theme| { t.hc = true; t };
        for theme in [hc(Theme::dark()), hc(Theme::light())] {
            for scale in [1.0, 1.25, 2.0] {
                let card = controls::raised(&theme);
                let mut cpu = Renderer::new_scaled_f(80, 40, scale);
                cpu.clear(card);
                controls::draw_switch_disabled(&mut cpu, &theme, 10, 8, true);
                let (w, h) = cpu.size_px();
                let mut skia = Pixmap::new(w, h).unwrap();
                skia.fill(tiny_skia::Color::from_rgba8(card[0], card[1], card[2], 255));
                draw_switch(&mut skia, scale, &theme, 10.0, 8.0, 1.0);
                draw_disabled_veil(&mut skia, scale, &theme, 9.0, 7.0, 42.0, 24.0, 12.0);
                let expected = cpu_pixel(&cpu, 14.0, 19.0);
                let actual = skia.pixel((14.0 * scale) as u32, (19.0 * scale) as u32).unwrap();
                let actual = [actual.red(), actual.green(), actual.blue()];
                assert!((0..3).all(|i| actual[i].abs_diff(expected[i]) <= 2),
                    "scale={scale}: disabled CPU {expected:?} and Skia {actual:?} must keep the same 40% control opacity");
                assert_ne!(actual, theme.accent, "disabled controls must lose their active accent");
                assert_ne!(actual, card, "the disabled control must remain visible");
            }
        }
    }
    /// BL4446 (design B4/B5): in the standard looks a disabled switch is the opaque neutral face with its 2.0-3.0:1 knob where the value puts it,
    /// the same on the CPU and in Skia, never the accent.
    #[test]
    fn bl4446_a_disabled_switch_is_the_neutral_face_on_cpu_and_skia() {
        for theme in [Theme::dark(), Theme::light()] {
            for on in [false, true] {
                let card = controls::raised(&theme);
                let mut cpu = Renderer::new_scaled_f(80, 40, 1.0);
                cpu.clear(card);
                controls::draw_switch_disabled(&mut cpu, &theme, 10, 8, on);
                let mut skia = Pixmap::new(80, 40).unwrap();
                skia.fill(tiny_skia::Color::from_rgba8(card[0], card[1], card[2], 255));
                draw_switch_disabled(&mut skia, 1.0, &theme, 10.0, 8.0, on);
                let face = crate::standard::disabled_face(theme.dark);
                let knob_x = 10.0 + crate::standard::switch_knob_x(on) as f32;
                let off_x = 10.0 + crate::standard::switch_knob_x(!on) as f32;
                for (x, want) in [(off_x, face), (knob_x, crate::standard::disabled_fg(theme.dark))] {
                    let c = cpu_pixel(&cpu, x, 19.0);
                    let p = skia.pixel(x as u32, 19).unwrap();
                    let s = [p.red(), p.green(), p.blue()];
                    assert!((0..3).all(|i| c[i].abs_diff(want[i]) <= 2 && s[i].abs_diff(want[i]) <= 2), "dark={} on={on} at {x}: CPU {c:?} Skia {s:?}, want {want:?}", theme.dark);
                }
            }
        }
    }

    #[test]
    fn bl1221_disabled_fractional_edges_use_the_same_coverage_on_both_renderers() {
        let theme = Theme::dark();
        let scale = 1.25;
        let mut cpu = Renderer::new_scaled_f(100, 64, scale);
        cpu.clear(theme.accent);
        controls::draw_disabled_veil(&mut cpu, &theme, 9, 8, 60, 36, 8.0);
        let (w, h) = cpu.size_px();
        let mut skia = Pixmap::new(w, h).unwrap();
        skia.fill(tiny_skia::Color::from_rgba8(theme.accent[0], theme.accent[1], theme.accent[2], 255));
        draw_disabled_veil(&mut skia, scale, &theme, 9.0, 8.0, 60.0, 36.0, 8.0);
        let actual = cpu_pixel(&cpu, 9.0, 26.0);
        let skia_pixel = skia.pixel(11, 32).unwrap();
        let skia_pixel = [skia_pixel.red(), skia_pixel.green(), skia_pixel.blue()];
        let card = controls::raised(&theme);
        // The left edge is at physical x=11.25, covering 75% of pixel 11.
        // A 60%-opaque veil there leaves 55% of the original control colour.
        for channel in 0..3 {
            let expected = (card[channel] as f32 + (theme.accent[channel] as f32 - card[channel] as f32) * 0.55).round() as u8;
            assert!(actual[channel].abs_diff(expected) <= 1, "fractional disabled edge must blend coverage instead of multiplying the kept opacity twice");
            assert!(actual[channel].abs_diff(skia_pixel[channel]) <= 2);
        }
        assert_eq!(cpu_pixel(&cpu, 5.0, 26.0), theme.accent, "pixels outside the veil stay untouched");
    }

    #[test]
    fn bl1221_panel_coloured_accents_keep_selection_distinct_in_both_renderers() {
        for mut theme in [Theme::dark(), Theme::light()] {
            // Apps may override any role, and the accent chooser permits the panel colour.
            theme.set_accent(theme.panel);
            for selected_role in [None, Some(theme.accent)] {
                match selected_role {
                    Some(fill) => { theme.x.insert("selected".into(), fill); }
                    None => { theme.x.remove("selected"); }
                }
                for scale in [1.0, 1.25, 2.0] {
                    let mut cpu = Renderer::new_scaled_f(240, 64, scale);
                    cpu.clear(theme.panel);
                    controls::draw_selected_row_solid(&mut cpu, &theme, 10, 10, 200, 36);
                    let fill = cpu_pixel(&cpu, 150.0, 28.0);
                    assert_ne!(fill, theme.accent, "selection must differ from the primary fill when accent equals panel");
                    assert_ne!(fill, theme.panel, "selection body must remain visible against its panel");
                    assert!(sankasi_ui::theme::contrast(fill, controls::selected_row_solid_fg(&theme)) >= 4.5);
                    let (w, h) = cpu.size_px();
                    let mut skia = Pixmap::new(w, h).unwrap();
                    draw_selected_row_solid(&mut skia, scale, &theme, 10.0, 10.0, 200.0, 36.0);
                    let p = skia.pixel((150.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
                    assert_eq!([p.red(), p.green(), p.blue(), p.alpha()], [fill[0], fill[1], fill[2], 255]);
                }
            }
        }
    }

}
