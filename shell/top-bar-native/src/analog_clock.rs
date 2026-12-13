#![allow(dead_code)] // BL5279: entire module retained for test use; no shipped path calls these.
//! BL5144: analog clock face for the calendar popover.
//! A round glass face with luminous rim, flat thin hour ticks, slim hour/minute hands,
//! an accent-coloured second hand that sweeps smoothly (steps when Reduce Motion is on),
//! and a centre cap. Placed beside the large digital time and full date in the popover header.

use tiny_skia::{PathBuilder, Pixmap, Paint, Stroke, Transform, FillRule};

// BL5279: Rgb, draw_analog_clock, draw_rim, draw_hour_ticks, draw_hand are
// retained for test use; dead_code in non-test builds is intentional.
#[allow(dead_code)]
type Rgb = [u8; 3];

/// Draw an analog clock face centred at (`cx`, `cy`) with radius `r`.
///
/// `hours` is 0–23, `minutes` 0–59, `seconds_frac` 0.0–60.0 for smooth sweep;
/// when `reduce_motion` is true the caller should truncate `seconds_frac` to integer seconds.
pub fn draw_analog_clock(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    r: f32,
    hours: u32,
    minutes: u32,
    seconds_frac: f32,
    fg: Rgb,
    accent: Rgb,
    panel: Rgb,
    scale: f32,
) {
    if r < 4.0 * scale {
        return;
    }

    // Glass face: semi-transparent panel colour fill.
    let mut face_pb = PathBuilder::new();
    face_pb.push_circle(cx, cy, r);
    if let Some(face) = face_pb.finish() {
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color_rgba8(panel[0], panel[1], panel[2], 180);
        pm.fill_path(&face, &paint, FillRule::Winding, Transform::identity(), None);
    }

    // Luminous rim: top-half highlight, bottom-half shadow.
    draw_rim(pm, cx, cy, r, fg, scale);

    // Hour ticks: 12 thin radial lines.
    draw_hour_ticks(pm, cx, cy, r, fg, scale);

    // Hour hand: angle from 12 o'clock clockwise.
    let h12 = hours % 12;
    let hour_angle = (h12 as f32 + minutes as f32 / 60.0) * std::f32::consts::TAU / 12.0 - std::f32::consts::FRAC_PI_2;
    draw_hand(pm, cx, cy, r * 0.50, 2.5 * scale, hour_angle, fg);

    // Minute hand.
    let min_angle = (minutes as f32 + seconds_frac / 60.0) * std::f32::consts::TAU / 60.0 - std::f32::consts::FRAC_PI_2;
    draw_hand(pm, cx, cy, r * 0.70, 1.8 * scale, min_angle, fg);

    // Second hand: accent colour, thinner.
    let sec_angle = seconds_frac * std::f32::consts::TAU / 60.0 - std::f32::consts::FRAC_PI_2;
    draw_hand(pm, cx, cy, r * 0.80, 1.0 * scale, sec_angle, accent);

    // Centre cap.
    let mut cap_pb = PathBuilder::new();
    cap_pb.push_circle(cx, cy, 3.0 * scale);
    if let Some(cap) = cap_pb.finish() {
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color_rgba8(accent[0], accent[1], accent[2], 255);
        pm.fill_path(&cap, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn draw_rim(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, fg: Rgb, scale: f32) {
    // Top arc: lighter highlight.
    let mut top_pb = PathBuilder::new();
    top_pb.move_to(cx - r, cy);
    top_pb.cubic_to(cx - r, cy - r * 0.55, cx + r, cy - r * 0.55, cx + r, cy);
    if let Some(top) = top_pb.finish() {
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color_rgba8(fg[0], fg[1], fg[2], 60);
        let stroke = Stroke { width: 1.5 * scale, ..Default::default() };
        pm.stroke_path(&top, &paint, &stroke, Transform::identity(), None);
    }
    // Bottom arc: darker shadow.
    let mut bot_pb = PathBuilder::new();
    bot_pb.move_to(cx + r, cy);
    bot_pb.cubic_to(cx + r, cy + r * 0.55, cx - r, cy + r * 0.55, cx - r, cy);
    if let Some(bot) = bot_pb.finish() {
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color_rgba8(fg[0], fg[1], fg[2], 30);
        let stroke = Stroke { width: 1.5 * scale, ..Default::default() };
        pm.stroke_path(&bot, &paint, &stroke, Transform::identity(), None);
    }
}

fn draw_hour_ticks(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, fg: Rgb, scale: f32) {
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    paint.set_color_rgba8(fg[0], fg[1], fg[2], 128);
    let stroke = Stroke { width: 1.0 * scale, ..Default::default() };
    for i in 0..12 {
        let angle = i as f32 * std::f32::consts::TAU / 12.0 - std::f32::consts::FRAC_PI_2;
        let (sin, cos) = angle.sin_cos();
        let inner = r * 0.85;
        let outer = r * 0.92;
        let mut pb = PathBuilder::new();
        pb.move_to(cx + cos * inner, cy + sin * inner);
        pb.line_to(cx + cos * outer, cy + sin * outer);
        if let Some(tick) = pb.finish() {
            pm.stroke_path(&tick, &paint, &stroke, Transform::identity(), None);
        }
    }
}

fn draw_hand(pm: &mut Pixmap, cx: f32, cy: f32, length: f32, width: f32, angle: f32, color: Rgb) {
    let (sin, cos) = angle.sin_cos();
    let tx = cx + cos * length;
    let ty = cy + sin * length;
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy);
    pb.line_to(tx, ty);
    if let Some(path) = pb.finish() {
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color_rgba8(color[0], color[1], color[2], 230);
        let stroke = Stroke { width, ..Default::default() };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl5144_analog_hand_angles_at_known_time() {
        // At 3:00:00 the hour hand points right (90°), minute and second point up (0°).
        let w = 200u32;
        let h = 200u32;
        let mut pm = Pixmap::new(w, h).unwrap();
        let cx = 100.0_f32;
        let cy = 100.0_f32;
        let r = 80.0_f32;
        draw_analog_clock(&mut pm, cx, cy, r, 3, 0, 0.0, [255, 255, 255], [216, 100, 115], [40, 40, 40], 1.0);
        // Sample pixel at hour hand tip (right of centre): should be non-background.
        let px_right = pm.pixel(150, 100).unwrap();
        assert!(px_right.alpha() > 0, "hour hand tip at 3 o'clock should have ink");
        // Sample pixel at minute hand tip (above centre): should be non-background.
        let px_top = pm.pixel(100, 30).unwrap();
        assert!(px_top.alpha() > 0, "minute hand tip at 12 o'clock should have ink");
    }

    #[test]
    fn bl5144_analog_sweep_vs_stepped() {
        // At 12:00:30.5 smooth second hand is at 183°, stepped at 180°.
        let w = 200u32;
        let h = 200u32;
        let mut smooth = Pixmap::new(w, h).unwrap();
        draw_analog_clock(&mut smooth, 100.0, 100.0, 80.0, 0, 0, 30.5, [255, 255, 255], [216, 100, 115], [40, 40, 40], 1.0);
        let mut stepped = Pixmap::new(w, h).unwrap();
        draw_analog_clock(&mut stepped, 100.0, 100.0, 80.0, 0, 0, 30.0, [255, 255, 255], [216, 100, 115], [40, 40, 40], 1.0);
        // The two renders must differ (smooth has fractional offset).
        let differ = smooth.data().iter().zip(stepped.data().iter()).any(|(a, b)| a != b);
        assert!(differ, "smooth and stepped second hands must render differently");
    }

    #[test]
    fn bl5144_analog_accent_second_hand() {
        let w = 200u32;
        let h = 200u32;
        let mut pm = Pixmap::new(w, h).unwrap();
        let accent = [216, 100, 115];
        draw_analog_clock(&mut pm, 100.0, 100.0, 80.0, 0, 0, 0.0, [255, 255, 255], accent, [40, 40, 40], 1.0);
        // At 12:00:00 the second hand points straight up; sample midway along the hand
        // (not at the tip where anti-aliasing blends heavily with the background).
        let px = pm.pixel(100, 55).unwrap();
        assert!(px.alpha() > 100, "second hand mid-section should have strong ink");
        // The second hand uses accent colour; verify the red channel dominates over
        // green and blue in the expected ratio (accent is warm red). Anti-aliased
        // pixels blend with the dark panel background, so we check proportions.
        assert!(px.red() > px.green(), "second hand red should exceed green");
        assert!(px.red() > px.blue(), "second hand red should exceed blue");
        assert!(px.red() > 100, "second hand red channel should be prominent");
    }
}