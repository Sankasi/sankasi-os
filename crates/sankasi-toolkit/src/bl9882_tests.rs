//! BL9882 (owner/settings-mac-controls): the macOS control looks the Settings panes draw — the 38 x 22 switch, the thin-track
//! slider with its white knob, tick marks and end glyphs, and the popup button's up/down chevron capsule with its right-aligned
//! secondary value. These tests pin the toolkit primitives; the panes' own tests pin that every pane routes through them.

use crate::controls::*;
use crate::render::{Renderer, u32_to_rgb};
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;
use crate::controls_skia as skia;

/// The physical pixel at logical (x, y) of a buffer drawn at `scale` (the buffer stores round(logical x scale) px each way).
fn rgb_at(buf: &Renderer, scale: f32, x: i32, y: i32) -> [u8; 3] {
    let (stride, _) = buf.size_px();
    let (bx, by) = buf.size_px();
    let (px, py) = ((x as f32 * scale).round() as u32, (y as f32 * scale).round() as u32);
    if px >= bx || py >= by {
        return [0, 0, 0];
    }
    u32_to_rgb(buf.pixels()[(py * stride + px) as usize])
}

fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let p = pm.pixel(x, y).unwrap();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= tol)
}

fn bl9882_lum(c: [u8; 3]) -> f32 {
    0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32
}

/// The switch is the macOS 38 x 22 at every scale, the knob is the spec's 18 px white centred on the value's end, and the track
/// is the accent when on and the standard neutral when off, in both themes and on both renderers.
#[test]
fn bl9882_switch_is_macos_38x22_in_both_themes_and_renderers() {
    for theme in [Theme::dark(), Theme::light()] {
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let off = crate::standard::switch_track(false, true, theme.dark);
        let knob_want = crate::standard::switch_knob(true, true, theme.dark);
        for scale in [1.0f32, 1.25, 2.0] {
            for (t, track) in [(1.0f32, accent), (0.0, off)] {
                let (x, y) = (10, 8);
                let mut buf = Renderer::new_scaled_f(60, 40, scale);
                buf.clear(theme.panel);
                draw_switch(&mut buf, &theme, x, y, t, false);
                let (w, h, knob, inset) = (spec::switch_width() as i32, spec::switch_height() as i32, spec::switch_knob() as i32, spec::switch_inset() as i32);
                assert_eq!((w, h), (38, 22), "the macOS switch is 38 x 22");
                let cy = y + h / 2;
                // where the track shows (away from the knob): off-state the knob sits left, on-state right
                let sample = if t > 0.5 { x + 5 } else { x + w - 5 };
                // the track's right edge is painted, the px beyond it the panel: 38 px wide, not the old 40
                assert!(near(rgb_at(&buf, scale, sample, cy), track, 3), "scale {scale} t {t}: track at {sample} {:?} != {track:?}", rgb_at(&buf, scale, sample, cy));
                assert_eq!(rgb_at(&buf, scale, x + w + 1, cy), theme.panel, "scale {scale}: nothing beyond the 38 px track");
                // the track's bottom edge is painted, the px below it the panel: 22 px tall
                assert!(near(rgb_at(&buf, scale, x + w / 2, y + h - 1), track, 3) || near(rgb_at(&buf, scale, x + w / 2, y + h - 1), knob_want, 2),
                    "scale {scale} t {t}: track bottom {:?}", rgb_at(&buf, scale, x + w / 2, y + h - 1));
                assert_eq!(rgb_at(&buf, scale, x + w / 2, y + h + 1), theme.panel, "scale {scale}: nothing below the 22 px track");
                // the knob: the value's end, its centre at inset + knob/2 + travel x t
                let kx = switch_knob_x(x, t);
                let want_cx = x as f32 + inset as f32 + knob as f32 / 2.0 + (w as f32 - knob as f32 - 2.0 * inset as f32) * t;
                assert!((kx - want_cx).abs() <= 0.01, "scale {scale} t {t}: knob centre {kx} != {want_cx} (16 px of travel)");
                assert!(near(rgb_at(&buf, scale, kx.round() as i32, cy), [255, 255, 255], 2), "scale {scale} t {t}: knob white at {kx}");
                // the knob's vertical extent is the spec's 18 px
                let col = kx.round() as i32;
                let rows: Vec<i32> = (y..y + h).filter(|&yy| near(rgb_at(&buf, scale, col, yy), [255, 255, 255], 2)).collect();
                let dia = rows.last().unwrap() - rows.first().unwrap() + 1;
                assert!((dia - knob).abs() <= 2, "scale {scale}: knob diameter {dia} != {knob}");
                // the same on tiny-skia: the track end and the knob centre
                let mut pm = Pixmap::new((60.0 * scale).round() as u32, (40.0 * scale).round() as u32).unwrap();
                pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
                skia::draw_switch(&mut pm, scale, &theme, x as f32, y as f32, t);
                let c = px(&pm, ((x + w - 1) as f32 * scale).round() as u32, (cy as f32 * scale).round() as u32);
                assert!(near([c[0], c[1], c[2]], track, 3) && c[3] == 255, "scale {scale} skia t {t}: {c:?}");
            }
        }
    }
}

/// The macOS slider: a 6 px track in the caller's tint, the accent fill from the track's start to the knob centre, a 20 px white
/// knob with a soft shadow ring (the track pulled to black, never a white ring), in both themes, CPU and Skia, at 0/50/100 %.
#[test]
fn bl9882_mac_slider_thin_track_white_knob_shadow() {
    for theme in [Theme::dark(), Theme::light()] {
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let track = crate::controls::raised(&theme);
        // a measurable shadow ring needs a track that stands off the panel in both themes
        assert!(bl9882_lum(track) != bl9882_lum(theme.panel), "{:?}: the track tint equals the panel", theme.dark);
        let th = spec::slider_mac_track();
        let thumb = spec::slider_mac_thumb();
        assert_eq!((th, thumb), (6.0, 20.0));
        let (x, y, w) = (10i32, 10i32, 100i32);
        for scale in [1.0f32, 2.0] {
            // the knob's centre stays knob/2 + 1 (the shadow ring's outer edge) from the track's end
            let end = thumb as f32 / 2.0 + 1.0;
            for (v, want_cx) in [(0.0f32, x as f32 + end), (0.5, x as f32 + w as f32 / 2.0), (1.0, (x + w) as f32 - end)] {
                let bw = (x + w + 40) as u32;
                let bh = (y + 40) as u32;
                let mut buf = Renderer::new_scaled_f(bw, bh, scale);
                buf.clear(theme.panel);
                let cx = draw_slider_mac(&mut buf, &theme, x, y, w, track, v);
                assert!((cx - want_cx).abs() <= 0.01, "scale {scale} v {v}: knob {cx} != {want_cx}");
                let cy = y as f32 + th / 2.0;
                // the knob is white and its shadow ring is darker than the track
                assert!(near(rgb_at(&buf, scale, cx.round() as i32, cy.round() as i32), [255, 255, 255], 1), "v {v}: knob white");
                // the shadow ring: on the knob's shadow side (cy + knob/2 + 0.3, between the knob's edge and the ring's edge)
                // the shadow (the track pulled to black), darker than the track; the white knob does not reach it
                let ring = rgb_at(&buf, scale, cx.round() as i32, (cy + thumb / 2.0 + 0.3) as i32);
                assert!(bl9882_lum(ring) < bl9882_lum(track) - 3.0 && bl9882_lum(ring) > 0.0, "v {v}: shadow ring {ring:?} darker than track {track:?}");
                let ring2 = rgb_at(&buf, scale, (cx + thumb / 2.0 + 0.3) as i32, cy.round() as i32);
                assert!(bl9882_lum(ring2) < bl9882_lum(track) - 3.0 && bl9882_lum(ring2) > 0.0, "v {v}: shadow ring {ring2:?} darker than track {track:?}");
                // the knob never leaves the track: its centre and its white disc stay inside the track's ends at every value
                assert!(cx - thumb / 2.0 >= x as f32 - 0.01 && cx + thumb / 2.0 <= (x + w) as f32 + 0.01,
                    "v {v}: the knob [{}, {}] leaves the track [{x}, {}]", cx - thumb / 2.0, cx + thumb / 2.0, x + w);
                // the thin track: 4 px above its top (y - 4) is no brighter than the panel everywhere except where the knob's
                // own round crown stands over it (the crown's top is thumb / 2 + 1 above the track centre, so at y - 4 it
                // covers |x - cx| < sqrt((thumb/2+1)^2 - (track/2+4)^2)). The knob's shadow ring (centre track / 2, ends
                // thumb / 2 + 1 below it) never reaches y - 4; the old 20 px track's ring reached 8 px above its top.
                let crown = (((thumb / 2.0 + 1.0).powi(2) - (th / 2.0 + 4.0).powi(2)).max(0.0)).sqrt();
                for sx in x..x + w {
                    if (sx as f32 - cx).abs() <= crown + 1.5 {
                        continue;
                    }
                    let c = rgb_at(&buf, scale, sx, y - 4);
                    assert!(bl9882_lum(c) <= bl9882_lum(theme.panel) + 3.0, "v {v} scale {scale}: nothing brighter than the panel above the thin track at {sx}: {c:?} vs {:?}", theme.panel);
                }
                // the knob's ring is inside the 6 px track band: 2 px below its top the ring's own colour shows beside the knob
                if (cx + thumb / 2.0 + 1.0) < (x + w) as f32 {
                    let ring = rgb_at(&buf, scale, (cx + thumb / 2.0 + 0.5) as i32, (y + th as i32 - 1));
                    assert!(bl9882_lum(ring) < bl9882_lum(track) - 3.0, "v {v} scale {scale}: the shadow ring sits within the track's band: {ring:?} vs track {track:?}");
                }
                if v == 0.0 {
                    // the knob's crown is round: it stands above the track's top where it is full height (x + thumb / 2, the
                    // knob's centre at 0 %)
                    assert!(near(rgb_at(&buf, scale, x + thumb as i32 / 2, y - 3), [255, 255, 255], 1), "v {v} scale {scale}: the knob's crown stands above the thin track: {:?}", rgb_at(&buf, scale, x + thumb as i32 / 2, y - 3));
                }
                // the accent fill reaches the knob's left edge and stops there
                if cx - thumb / 2.0 > x as f32 + 3.0 {
                    assert!(near(rgb_at(&buf, scale, x + 2, (cy - 1.0) as i32), accent, 3), "v {v}: fill accent");
                }
                // right of the knob the track is its tint (not the accent)
                if (cx + thumb / 2.0 + 3.0) < (x + w) as f32 {
                    assert!(near(rgb_at(&buf, scale, (cx + thumb / 2.0 + 3.0) as i32, (cy - 1.0) as i32), track, 3), "v {v}: right of the knob the track is its tint");
                }
                // the same draw on a scaled buffer (the renderer's scaled path): the knob is still white at the same centre
                let mut scaled = Renderer::new_scaled_f(bw, bh, scale);
                scaled.clear(theme.panel);
                let cx2 = draw_slider_mac_ticks(&mut scaled, &theme, x, y, w, track, v, 0);
                assert!((cx2 - cx).abs() <= 0.01, "scaled v {v}: {cx2} != {cx}");
                let c = rgb_at(&scaled, scale, cx.round() as i32, cy.round() as i32);
                assert!(near(c, [255, 255, 255], 1), "scaled v {v}: {c:?}");
            }
        }
    }
}

/// The stepped slider's tick marks: n dots under the track at equal fractions, in text_secondary, and the reach the caller must
/// reserve covers the ticks and the knob.
#[test]
fn bl9882_stepped_slider_tick_marks() {
    let theme = Theme::dark();
    let tick = theme.token("text_secondary").unwrap_or(theme.mut_);
    let track = crate::controls::raised(&theme);
    let mut buf = Renderer::new(260, 60);
    buf.clear(theme.bg);
    let (x, y, w) = (20, 10, 200);
    let th_i = spec::slider_mac_track() as i32;
    draw_slider_ticks(&mut buf, &theme, x, y, w, 4);
    // each tick is a 2 px disc; the tick row is the two rows just below the track
    let tick_row = (y + th_i + spec::slider_mac_tick_gap() as i32)..(y + th_i + spec::slider_mac_tick_gap() as i32 + spec::slider_mac_tick() as i32 + 1);
    // the tick's ink: a tick pixel is at least 30 luma above the backdrop (the ticks sit under the track's own tint at x + w - 1)
    let inked = |c: [u8; 3]| bl9882_lum(c) - bl9882_lum(theme.bg) >= 30.0 && !near(c, track, 6);
    let ticked: Vec<i32> = (x..x + w).filter(|&cx| tick_row.clone().any(|cy| inked(rgb_at(&buf, 1.0, cx, cy)))).collect();
    // the four groups are separated by stretches of at least 20 px of non-tick (the ticks sit at 0, 66, 133, 200)
    let mut groups: Vec<(i32, i32)> = Vec::new();
    for &cx in &ticked {
        match groups.last_mut() {
            Some(g) if cx - g.1 <= 1 => g.1 = cx,
            _ => groups.push((cx, cx)),
        }
    }
    assert_eq!(groups.len(), 4, "four tick groups in text_secondary (ink {tick:?}): {groups:?}");
    let centres: Vec<i32> = groups.iter().map(|&(a, b)| (a + b) / 2).collect();
    for (i, &c) in centres.iter().enumerate() {
        let want = x + (w * i as i32 / 3);
        assert!((c - want).abs() <= 1, "tick {i} at {c}, expected {want}");
    }
    // the reach is measured from the track's top: the knob's shadow ring ends track + thumb / 2 + 1 = 14 px below it, the tick
    // row ends track + tick_gap + tick = 12 px below it, so the knob rules at both — the ring is the room to reserve
    assert_eq!(slider_mac_reach(4), (th_i as f32 + spec::slider_mac_thumb() / 2.0 + 1.0).ceil() as i32, "ticks reach");
    assert_eq!(slider_mac_reach(0), slider_mac_reach(4), "the knob's shadow ring is the lowest part with or without ticks");
    // n < 2 draws nothing
    let mut buf2 = Renderer::new(260, 60);
    buf2.clear(theme.bg);
    draw_slider_ticks(&mut buf2, &theme, x, y, w, 1);
    let tick_row2 = (y + th_i + spec::slider_mac_tick_gap() as i32)..(y + th_i + spec::slider_mac_tick_gap() as i32 + spec::slider_mac_tick() as i32 + 1);
    let empty = (x..x + w).all(|cx| tick_row2.clone().all(|cy| rgb_at(&buf2, 1.0, cx, cy) == rgb_at(&buf, 1.0, cx, cy) || !inked(rgb_at(&buf2, 1.0, cx, cy))));
    assert!(empty, "n < 2 draws no ticks");
}

/// The popup capsule: a pill with an up chevron above a down chevron, the ink contrasting with the face in both themes, and
/// nothing (transparent) outside it on the Skia surface.
#[test]
fn bl9882_popup_capsule_up_and_down_chevrons() {
    for theme in [Theme::dark(), Theme::light()] {
        let face = capsule_face(&theme);
        let ink = capsule_ink(face, &theme);
        // the ink stands out from the face in both themes (at least 1.5:1 on the WCAG scale)
        let ratio = crate::standard::contrast(face, ink);
        assert!(ratio >= 1.5, "{:?}: face {face:?} ink {ink:?} ratio {ratio}", theme.dark);
        let (x, y, w, h) = (10i32, 10i32, 18i32, 18i32);
        let mut buf = Renderer::new(60, 50);
        buf.clear(theme.panel);
        draw_popup_capsule(&mut buf, &theme, x, y, w, h);
        // the pill's body carries the face or the ink (never the panel), its very corner is the panel (the pill is round)
        let mid = rgb_at(&buf, 1.0, x + w / 2, y + h / 2);
        assert!(near(mid, face, 6) || near(mid, ink, 10), "pill body {mid:?} is face or ink");
        assert_eq!(rgb_at(&buf, 1.0, x, y), theme.panel, "pill corner");
        // the up chevron carries ink on its arm at 30 % of h, the down chevron at 70 %: two chevrons, not one down arrow
        for (frac, label) in [(0.30f32, "up"), (0.70, "down")] {
            let cy = (y as f32 + h as f32 * frac).round() as i32;
            let arm_x = (x as f32 + w as f32 / 2.0 - (w as f32 / 4.5).min(4.0)).round() as i32;
            let mut inked = 0;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if near(rgb_at(&buf, 1.0, arm_x + dx, cy + dy), ink, 10) {
                        inked += 1;
                    }
                }
            }
            assert!(inked >= 1, "{label} chevron at {frac} must carry ink");
        }
        // Skia: the same pixels, and transparent outside the pill
        let mut pm = Pixmap::new(60, 50).unwrap();
        draw_popup_capsule_skia(&mut pm, 1.0, &theme, x as f32, y as f32, w as f32, h as f32);
        assert_eq!(px(&pm, 0, 0), [0, 0, 0, 0], "nothing outside the capsule");
        assert_eq!(px(&pm, x as u32, y as u32), [0, 0, 0, 0], "corner");
        let c = px(&pm, (x + w / 2) as u32, (y + h / 2) as u32);
        assert_eq!(c[3], 255, "the face is opaque");
        assert!(near([c[0], c[1], c[2]], face, 6) || near([c[0], c[1], c[2]], ink, 10), "skia body {c:?}");
    }
}

/// The popup row: the value right-aligned in text_secondary ending the capsule's reserve from the row's right edge, and the
/// capsule there; a long value is cut with an ellipsis and never touches the capsule.
#[test]
fn bl9882_popup_row_value_right_aligned_before_the_capsule() {
    crate::text::text_run_log_start();
    let theme = Theme::dark();
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    let face = capsule_face(&theme);
    let mut font = crate::text::FontCache::new(11.0);
    let (x, y, w, h) = (10i32, 10i32, 200i32, 28i32);
    let reserve = dropdown_chevron_left();
    let cw = spec::popup_capsule_w();
    let capsule_left = x + w - spec::popup_capsule_margin() - cw;
    let value = "Pro";
    let mut buf = Renderer::new(240, 50);
    buf.clear(theme.bg);
    // the row draws its value exactly once (the run log says where)
    crate::text::text_run_log_start();
    draw_popup_row(&mut buf, &theme, &mut font, x, y, w, h, value, false);
    let runs = crate::text::text_run_log_take();
    assert_eq!(runs.len(), 1, "the row draws the value once: {runs:?}");
    // (text, x, top, width, height) in logical px
    let (text, run_x, _top, width, _h) = &runs[0];
    assert_eq!(text, value, "the run is the value");
    // the value's right edge is the value column's right edge (x + w - the capsule's reserve), within the glyph's own advance
    let right_edge = x + w - reserve;
    let right = run_x + width;
    assert!((right - right_edge).abs() <= 1, "value right edge {right} != column right edge {right_edge}");
    // the value is painted in text_secondary: some px in the value's span carry that ink
    let mut secondary = 0;
    for cx in x..right_edge {
        for cy in y..y + h {
            if near(rgb_at(&buf, 1.0, cx, cy), muted, 6) {
                secondary += 1;
            }
        }
    }
    assert!(secondary > 0, "the value is painted in text_secondary {muted:?}");
    // the capsule is painted at the right margin: its body carries the face or the ink where the row's mid-height is
    let ch = spec::popup_capsule_h(h);
    let body = rgb_at(&buf, 1.0, capsule_left + cw / 2, y + (h - ch) / 2 + ch / 2);
    assert!(near(body, face, 6) || near(body, capsule_ink(face, &theme), 10), "capsule body {body:?}");
    // a dimmed row: the value is still drawn once, in its own ink
    crate::text::text_run_log_start();
    let mut dimmed = Renderer::new(240, 50);
    dimmed.clear(theme.bg);
    draw_popup_row(&mut dimmed, &theme, &mut font, x, y, w, h, value, true);
    let runs = crate::text::text_run_log_take();
    assert_eq!(runs.len(), 1, "the dimmed row draws the value once: {runs:?}");
    assert_eq!(&runs[0].0, value);
    // a long value is cut with an ellipsis and fits the value column (never runs into the capsule)
    let long = "1920 x 1080 @ 60 Hz (some very long name)";
    let shown = dropdown_value_fit(&mut font, long, w);
    assert!(shown.ends_with('\u{2026}'), "{shown}");
    assert!(font.measure(&shown) as i32 <= w - reserve, "{shown:?} must fit the value column");
}

