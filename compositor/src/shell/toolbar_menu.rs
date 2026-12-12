//! The title bar toolbar's "..." menu (DG-TB): the actions of a window that did not fit in its title bar, one row each, hanging from
//! the button. The layout is Pane's (`sankasi_pane::toolbar::menu`); this draws it, and a press on a row is routed in input/mod.rs.

use super::{draw_aa_text, fill_rect_blend, glass, inter_font};
use crate::state::{CompositorState, WindowId};

/// The menu for the window that opened it, in logical pixels, kept inside the usable area; None when its "..." button is not there any
/// more (the window got wider, or closed).
pub fn layout(state: &CompositorState, id: WindowId) -> Option<sankasi_pane::toolbar::Menu> {
    let ws = state.windows.get(&id)?;
    let l = crate::ssd::toolbar_layout(ws);
    let anchor = l.overflow?;
    let (ux, uy, uw, uh) = crate::windows::usable_area(state);
    Some(sankasi_pane::toolbar::menu(
        &l.hidden,
        anchor,
        sankasi_pane::Rect {
            x: ux,
            y: uy,
            width: uw,
            height: uh,
        },
    ))
}

fn hex(s: &str, fallback: [u8; 3]) -> [u8; 3] {
    let h = s.trim_start_matches('#');
    if h.len() < 6 {
        return fallback;
    }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    match (p(0), p(2), p(4)) {
        (Some(r), Some(g), Some(b)) => [r, g, b],
        _ => fallback,
    }
}

pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    let Some(id) = state.toolbar_menu else { return };
    // menu.context: fade in over its event duration. The menu is drawn as always, into the frame, then the region it
    // touched (menu and shadow) is mixed back towards what was there before by (1 - progress).
    let p = crate::windows::motion::menu_progress(state);
    if p < 1.0 {
        if let Some(menu) = layout(state, id) {
            let s = scale.max(1) as i32;
            let pad = super::shadow_reach(super::elevation_geometry(2),s as u32);
            let (x0, y0) = ((menu.rect.x * s - pad).max(0), (menu.rect.y * s - pad).max(0));
            let (x1, y1) = (((menu.rect.x + menu.rect.width as i32) * s + pad).min(w as i32), ((menu.rect.y + menu.rect.height as i32) * s + pad).min(h as i32));
            if x1 > x0 && y1 > y0 {
                let before: Vec<Vec<u8>> = (y0..y1).map(|y| pixels[((y as u32 * w + x0 as u32) * 4) as usize..((y as u32 * w + x1 as u32) * 4) as usize].to_vec()).collect();
                draw_menu(pixels, w, h, state, scale, id);
                let a = (p.clamp(0.0, 1.0) * 256.0) as u32;
                for (i, y) in (y0..y1).enumerate() {
                    let row = &mut pixels[((y as u32 * w + x0 as u32) * 4) as usize..((y as u32 * w + x1 as u32) * 4) as usize];
                    for (k, px) in row.iter_mut().enumerate() {
                        if k % 4 == 3 {
                            continue;
                        }
                        *px = ((before[i][k] as u32 * (256 - a) + *px as u32 * a) >> 8) as u8;
                    }
                }
            }
            return;
        }
    }
    draw_menu(pixels, w, h, state, scale, id);
}

fn draw_menu(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32, id: WindowId) {
    let Some(menu) = layout(state, id) else {
        return;
    };
    let Some(ws) = state.windows.get(&id) else {
        return;
    };
    let s = scale.max(1) as i32;
    let c = &state.active_theme.colours;
    let (surface, accent, outline, on) = (
        hex(&c.surface, [24, 26, 32]),
        hex(&c.accent, [0, 102, 204]),
        hex(&c.outline, [90, 90, 100]),
        hex(&c.on_surface, [235, 235, 240]),
    );
    let sc = |r: sankasi_pane::Rect| (r.x * s, r.y * s, r.width * s as u32, r.height * s as u32);
    let (x, y, mw, mh) = sc(menu.rect);
    if !state.display_modes.reduced_transparency {
        let clip_r = crate::state::Rect {
            x,
            y,
            width: mw,
            height: mh,
        };
        // BL601: configurable backdrop blur radius from desktop.json glass tokens.
        let blur_r = state.active_theme.colours.glass_blur_radius.max(1) * s as u32;
        let (clip, blurred) = glass::blurred_region(pixels, w, h, clip_r, blur_r);
        for yy in 0..clip.height {
            let row = ((clip.y as u32 + yy) * w + clip.x as u32) as usize * 4;
            let src = (yy * clip.width) as usize * 4;
            let n = clip.width as usize * 4;
            pixels[row..row + n].copy_from_slice(&blurred[src..src + n]);
        }
    }
    if !state.display_modes.reduced_transparency {
        super::elevation::draw_for(pixels,w,h,crate::windows::motion::FRect {
            x:x as f64,y:y as f64,w:mw as f64,h:mh as f64,
        },0.0,2,state.windows_dark,s as f64,super::SsdLook::for_state(state).shadow_tint,1.0);
    }
    let a = if state.display_modes.reduced_transparency {
        255
    } else {
        225
    };
    fill_rect_blend(
        pixels,
        w,
        h,
        x,
        y,
        mw,
        mh,
        [surface[0], surface[1], surface[2], a],
    );
    // BL5590: the shared Liquid Glass edge (specular upper rim + lower inner
    // shadow) replaces the old rectangular outline border so menus read as
    // glass surfaces consistent with dialogs, popovers and the bar.
    if !state.display_modes.reduced_transparency {
        super::glass::liquid_edge_rrect(
            pixels, w, h,
            (x, y, mw, mh),
            8.0 * s as f32,
            "popover",
            state.windows_dark,
            1.0,
        );
    } else {
        // Reduced transparency: keep a simple outline for visibility.
        for (bx, by, bw, bh) in [
            (x, y, mw, s as u32),
            (x, y + mh as i32 - s, mw, s as u32),
            (x, y, s as u32, mh),
            (x + mw as i32 - s, y, s as u32, mh),
        ] {
            fill_rect_blend(
                pixels,
                w,
                h,
                bx,
                by,
                bw,
                bh,
                [outline[0], outline[1], outline[2], 255],
            );
        }
    }
    let hover = (
        state.cursor_position.0 as i32,
        state.cursor_position.1 as i32,
    );
    // BL3578: times the Interface Font Size setting over 13 px
    let px = (state.active_theme.typography.body_size.clamp(8.0, 32.0) as f32) * sankasi_ui::font_scale::ui_scale() * s as f32;
    let font = inter_font();
    for (i, row) in &menu.rows {
        let (rx, ry, rw, rh) = sc(*row);
        let a = &ws.toolbar[*i];
        if a.enabled
            && hover.0 >= row.x
            && hover.0 < row.x + row.width as i32
            && hover.1 >= row.y
            && hover.1 < row.y + row.height as i32
        {
            fill_rect_blend(
                pixels,
                w,
                h,
                rx,
                ry,
                rw,
                rh,
                [accent[0], accent[1], accent[2], 110],
            );
        }
        let text = if a.label.is_empty() {
            a.icon.as_str()
        } else {
            a.label.as_str()
        };
        let text = super::switcher::fit(text, (rw as f32) - 16.0 * s as f32, px);
        let alpha = if a.enabled { 255 } else { 110 };
        draw_aa_text(
            pixels,
            w,
            h,
            (rx + 8 * s).max(0) as u32,
            (ry + (rh as i32 - px as i32) / 2).max(0) as u32,
            &text,
            [on[0], on[1], on[2], alpha],
            &font,
            px,
        );
    }
}
