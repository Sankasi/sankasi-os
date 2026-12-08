//! BL4799: draws the input-source popover (Super+K) — an anchored menu under the
//! top bar's right cluster showing the active keyboard source, the other enabled
//! sources and a Settings action. The model lives in compositor's
//! input_source_menu module; this paints its rows with the popover glass.

use crate::input_source_menu::{menu_rect, rows, RowKind};
use crate::shell::glass;
use crate::shell::ssd_paint::SsdLook;
use crate::shell::switcher::{fill_rr, hex, rr_sdf, shadow_rr_for, stroke_rr};
use crate::state::{CompositorState, Rect};

const R_PANEL: f32 = 10.0;

/// Draw the popover onto `pixels` (`w` × `h` RGBA, physical). Nothing when closed.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    let Some(rows) = rows(state) else { return };
    let s = scale.max(1);
    let sf = s as f32;
    let dark = state.windows_dark;
    let reduced = state.display_modes.reduced_transparency;

    let si = s as i32;
    let mr = menu_rect(w / s, h / s, rows.len());
    let panel = Rect { x: mr.x * si, y: mr.y * si, width: mr.width * s, height: mr.height * s };

    // Elevation (e2, popover level).
    if !reduced {
        let tint = SsdLook::for_state(state).shadow_tint;
        shadow_rr_for(pixels, w, h, panel, R_PANEL * sf, tint, dark, sf);
    }

    // Frosted backdrop blur (material.popover).
    if !reduced {
        let blur_r = glass::material_blur("popover") * s;
        let (clip, blurred) = glass::blurred_region(pixels, w, h, panel, blur_r);
        let mut blurred = blurred.to_vec();
        glass::grain_and_saturate(&mut blurred, clip.width, dark, "popover");
        for y in 0..clip.height {
            for x in 0..clip.width {
                let (gx, gy) = (clip.x + x as i32, clip.y + y as i32);
                let cov = (0.5 - rr_sdf(gx, gy, panel.x as f32, panel.y as f32, panel.width as f32, panel.height as f32, R_PANEL * sf)).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let i = (gy as usize * w as usize + gx as usize) * 4;
                    let b = (y * clip.width + x) as usize * 4;
                    for k in 0..3 {
                        pixels[i + k] = (blurred[b + k] as f32 * cov + pixels[i + k] as f32 * (1.0 - cov)).round() as u8;
                    }
                }
            }
        }
    }

    let colours = &state.active_theme.colours;
    let surface = hex(&colours.surface, [24, 26, 32]);
    let tint_alpha = glass::material_mode_num("popover", "tint_alpha", dark).unwrap_or(if dark { 0.68 } else { 0.74 });
    fill_rr(pixels, w, h, panel, R_PANEL * sf, surface, if reduced { 255 } else { (tint_alpha * 255.0).round() as u8 });

    if !reduced {
        let edge = (glass::edge_definition("popover", dark) * 255.0).round() as u8;
        stroke_rr(pixels, w, h, panel, R_PANEL * sf, 1.0, hex(&colours.outline, [41, 46, 54]), edge);
    }

    let on = hex(&colours.on_surface, [241, 243, 244]);
    let accent = hex(&colours.accent, [53, 105, 189]);
    // A step down from the ink: half of it towards the panel colour, so non-active,
    // non-selected rows read as secondary (no pixel blend helper needed).
    let muted = [on[0] / 2 + surface[0] / 4 + 64, on[1] / 2 + surface[1] / 4 + 64, on[2] / 2 + surface[2] / 4 + 64].map(|v| v.min(255));
    let font = inter_font();

    // Row fills: the highlighted row and the active source's check.
    let row_h = (crate::input_source_menu::ROW_H * s) as i32;
    for (i, row) in rows.iter().enumerate() {
        let ry = panel.y + (crate::input_source_menu::PAD_Y as u32 * s) as i32 + (i as i32) * row_h;
        let selected = i == state.input_source_menu.as_ref().map_or(usize::MAX, |m| m.index);
        if selected {
            fill_rr(pixels, w, h, Rect { x: panel.x + 4 * si, y: ry + 2 * si, width: panel.width - 8 * s, height: (row_h - 4 * si) as u32 }, 6.0 * sf, accent, if dark { 60 } else { 50 });
        }
        let label_colour = if row.kind == RowKind::Active || selected { on } else { muted };
        crate::shell::draw_aa_text(pixels, w, h, (panel.x + 12 * si).max(0) as u32, (ry + 10 * si).max(0) as u32, &row.label, [label_colour[0], label_colour[1], label_colour[2], 255], &font, 12.0 * sf);
        if row.kind == RowKind::Active {
            draw_check(pixels, w, h, panel.x + panel.width as i32 - 24 * si, ry + 12 * si, si, accent);
        }
    }
}

fn draw_check(pixels: &mut [u8], w: u32, h: u32, x: i32, y: i32, s: i32, c: [u8; 3]) {
    let pts = [(0, 3), (1, 4), (2, 5), (3, 4), (4, 3), (5, 2), (6, 1), (7, 0)];
    for (dx, dy) in pts {
        for t in 0..2 {
            let px = x + (dx + t) * s;
            let py = y + dy * s;
            if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h {
                let i = (py as usize * w as usize + px as usize) * 4;
                pixels[i] = c[0];
                pixels[i + 1] = c[1];
                pixels[i + 2] = c[2];
                pixels[i + 3] = 255;
            }
        }
    }
}

fn inter_font() -> ab_glyph::FontRef<'static> {
    crate::shell::inter_font_weight(400.0)
}
