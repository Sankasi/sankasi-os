//! The sheaf painters of the compositor shell, reused as they are.
//!
//! `compositor/src/shell/{sheaf_tablet,sheaf_card,sheaf_focus}.rs` (A7: tablet, card, focus ring) are plain painting
//! modules with no compositor dependencies except two helpers of their parent module, `inter_font_weight` and `draw_aa_text`.
//! They are included here by path, with those two helpers provided (copied verbatim from compositor/src/shell/mod.rs), so the
//! desktop client does not link the compositor (which would pull the whole Wayland server stack into its package).

#[path = "../../../compositor/src/shell/sheaf_tablet.rs"]
pub mod sheaf_tablet;
#[path = "../../../compositor/src/shell/sheaf_card.rs"]
pub mod sheaf_card;
#[path = "../../../compositor/src/shell/sheaf_focus.rs"]
pub mod sheaf_focus;

static INTER_VARIABLE: &[u8] = include_bytes!("../../../crates/sankasi-toolkit/fonts/InterVariable.ttf");

/// The embedded Inter at a weight: under 450 Regular (400), under 550 Medium (500), else SemiBold (600).
pub(crate) fn inter_font_weight(weight: f32) -> ab_glyph::FontRef<'static> {
    use ab_glyph::VariableFont;
    let wght = if weight < 450.0 {
        400.0
    } else if weight < 550.0 {
        500.0
    } else {
        600.0
    };
    let mut font = ab_glyph::FontRef::try_from_slice(INTER_VARIABLE).expect("the embedded InterVariable.ttf must be a valid font");
    font.set_variation(b"wght", wght);
    font
}

/// Anti-aliased text onto an RGBA pixel buffer (compositor/src/shell/mod.rs `draw_aa_text`).
// This function mirrors the compositor's draw_aa_text signature; reducing arguments would break the shared API contract.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_aa_text(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    x: u32,
    y: u32,
    text: &str,
    color: [u8; 4],
    font: &ab_glyph::FontRef<'_>,
    px_size: f32,
) {
    use ab_glyph::{Font, ScaleFont};
    let scaled = font.as_scaled(px_size);
    let mut pen_x = x as f32;
    let baseline = y as f32 + scaled.ascent();
    for ch in text.chars() {
        let glyph_id = scaled.glyph_id(ch);
        let positioned =
            glyph_id.with_scale_and_position(px_size, ab_glyph::point(pen_x, baseline));
        if let Some(outline) = scaled.outline_glyph(positioned.clone()) {
            let bounds = outline.px_bounds();
            let ox = bounds.min.x as i32;
            let oy = bounds.min.y as i32;
            outline.draw(|gx, gy, coverage| {
                let px = ox + gx as i32;
                let py = oy + gy as i32;
                if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h {
                    let off = ((py as u32 * w + px as u32) * 4) as usize;
                    if off + 3 < pixels.len() {
                        // Variable-font contours can overlap: raster coverage
                        // above one must not overbrighten a foreground glyph or
                        // subtract its premultiplied backdrop at the edge.
                        let a = coverage.clamp(0.0, 1.0) * (color[3] as f32 / 255.0);
                        pixels[off] =
                            ((color[0] as f32 * a) + (pixels[off] as f32 * (1.0 - a))) as u8;
                        pixels[off + 1] =
                            ((color[1] as f32 * a) + (pixels[off + 1] as f32 * (1.0 - a))) as u8;
                        pixels[off + 2] =
                            ((color[2] as f32 * a) + (pixels[off + 2] as f32 * (1.0 - a))) as u8;
                        // premultiplied "over": 255 on an opaque frame, the coverage on a transparent overlay image
                        pixels[off + 3] = (255.0 * a + pixels[off + 3] as f32 * (1.0 - a)).round() as u8;
                    }
                }
            });
        }
        pen_x += scaled.h_advance(glyph_id);
    }
}

