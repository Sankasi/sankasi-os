//! BL9917: the one speaker of the system: the bar, its Sound popover and the volume display all draw this (they had three, one of them a
//! hollow outline whose waves broke into dots). As SF Symbols' speaker.wave.N.fill: a solid body, up to three concentric arcs with round
//! caps, a slash through it when muted. Every level is drawn in the same box with the body in the same place, so nothing moves as the
//! volume changes.

use tiny_skia::{BlendMode, Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

/// The design box, in units of a sixteenth of the glyph's height.
pub const BOX: (f32, f32) = (21.0, 16.0);
/// The stroke's weight where a pixel is fine enough for it (1.5x and up) and on a coarser output: the weights of the bar's glyphs.
const STROKE: (f32, f32) = (2.25, 1.5);
/// The arcs' common centre and their radii.
const CENTRE: (f32, f32) = (6.6, 8.0);
const RADII: [f32; 3] = [5.4, 9.2, 13.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaker {
    Muted,
    /// 0 to 3 arcs.
    Waves(u8),
}

impl Speaker {
    /// 0 %: the body alone; a third of the range for each arc.
    pub fn of(level: u8, muted: bool) -> Self {
        match (muted, level) {
            (true, _) => Speaker::Muted,
            (_, 0) => Speaker::Waves(0),
            (_, 1..=33) => Speaker::Waves(1),
            (_, 34..=66) => Speaker::Waves(2),
            _ => Speaker::Waves(3),
        }
    }
}

/// The width of a speaker `h` px tall, the same at every level.
pub fn width(h: f32) -> f32 {
    BOX.0 / BOX.1 * h
}

/// The box and the cone in one outline, half a corner radius inside their edge (it is filled and stroked). BL9950: the cone is as tall as
/// the box: below 67 % the widest arc, the only part that was, is not drawn, and the speaker was 20 % shorter than its neighbours.
fn body() -> Option<Path> {
    let mut p = PathBuilder::new();
    p.move_to(1.0, 5.5);
    for (x, y) in [(3.4, 5.5), (8.0, 1.25), (8.0, 14.75), (3.4, 10.5), (1.0, 10.5)] {
        p.line_to(x, y);
    }
    p.close();
    p.finish()
}

/// All arcs span the same angle: the one at which the widest, `weight` thick, is as tall as the box.
fn arc(r: f32, weight: f32) -> Option<Path> {
    let a = ((CENTRE.1 - 0.1 - weight / 2.0) / RADII[2]).asin();
    // one cubic: exact to a thousandth of the radius at this angle
    let k = 4.0 / 3.0 * (a / 2.0).tan() * r;
    let (s, c) = a.sin_cos();
    let (cx, cy) = CENTRE;
    let mut p = PathBuilder::new();
    p.move_to(cx + r * c, cy - r * s);
    p.cubic_to(cx + r * c + k * s, cy - r * s + k * c, cx + r * c + k * s, cy + r * s - k * c, cx + r * c, cy + r * s);
    p.finish()
}

fn line(a: (f32, f32), b: (f32, f32)) -> Option<Path> {
    let mut p = PathBuilder::new();
    p.move_to(a.0, a.1);
    p.line_to(b.0, b.1);
    p.finish()
}

/// The speaker alone on a transparent pixmap of its box, `h` logical px tall at `scale`.
pub fn render(speaker: Speaker, h: f32, color: [u8; 3], scale: f32) -> Option<Pixmap> {
    let k = h * scale / BOX.1;
    let mut pm = Pixmap::new((BOX.0 * k).ceil() as u32, (BOX.1 * k).ceil() as u32)?;
    let t = Transform::from_scale(k, k);
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    paint.set_color(Color::from_rgba8(color[0], color[1], color[2], 255));
    let weight = if scale >= 1.5 { STROKE.0 } else { STROKE.1 };
    let round = |width: f32| Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    let body = body()?;
    pm.fill_path(&body, &paint, FillRule::Winding, t, None);
    pm.stroke_path(&body, &paint, &round(2.0), t, None);
    match speaker {
        Speaker::Waves(n) => {
            for r in RADII.iter().take(n as usize) {
                pm.stroke_path(&arc(*r, weight)?, &paint, &round(weight), t, None);
            }
        }
        Speaker::Muted => {
            let end = weight / 2.0 + 0.1;
            let slash = line((end + 1.4, end), (BOX.1 - end + 1.4, BOX.1 - end))?;
            // a clear margin around the slash, cut out of the body
            let clear = Paint { blend_mode: BlendMode::Clear, anti_alias: true, ..Default::default() };
            pm.stroke_path(&slash, &clear, &round(weight + 2.2), t, None);
            pm.stroke_path(&slash, &paint, &round(weight), t, None);
        }
    }
    Some(pm)
}

/// Draw it `h` logical px tall with its box centred on (cx, cy), on whole pixels.
#[allow(clippy::too_many_arguments)]
pub fn draw(pm: &mut Pixmap, speaker: Speaker, cx: f32, cy: f32, h: f32, color: [u8; 3], opacity: f32, scale: f32) {
    let Some(art) = render(speaker, h, color, scale) else { return };
    let at = |c: f32, size: f32| ((c - size / 2.0) * scale).round() as i32;
    let paint = PixmapPaint { opacity, ..Default::default() };
    pm.draw_pixmap(at(cx, width(h)), at(cy, h), art.as_ref(), &paint, Transform::identity(), None);
}

#[cfg(test)]
#[path = "speaker_tests.rs"]
mod tests;
