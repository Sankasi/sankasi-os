//! BL1852: the window context menu opened by Alt+Space or right-click on the title bar.
//! Offers Move to workspace, Move to monitor, Always on top, Minimise, Maximise and Close,
//! with the current state ticked. Follows the toolbar_menu overlay pattern.

use super::{draw_aa_text, fill_rect_blend, glass, inter_font};
use crate::state::{CompositorState, WindowId};

/// The actions the window context menu offers, in display order.
pub const MENU_ITEMS: &[(&str, MenuAction)] = &[
    ("Move to workspace", MenuAction::MoveToWorkspace),
    ("Move to monitor", MenuAction::MoveToMonitor),
    ("Always on top", MenuAction::ToggleAlwaysOnTop),
    ("Minimise", MenuAction::Minimize),
    ("Maximise", MenuAction::Maximize),
    ("Close", MenuAction::Close),
];

/// What a click on a menu row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    MoveToWorkspace,
    MoveToMonitor,
    ToggleAlwaysOnTop,
    Minimize,
    Maximize,
    Close,
}

/// Height of each menu row in logical pixels.
const ROW_H: u32 = 28;
/// Width of the menu in logical pixels.
const MENU_W: u32 = 180;

/// The menu rect for the given window, anchored at (ax, ay) and clipped to the usable area.
pub fn layout(state: &CompositorState, _id: WindowId, ax: i32, ay: i32) -> Option<crate::state::Rect> {
    let (ux, uy, uw, uh) = crate::windows::usable_area(state);
    let rows = MENU_ITEMS.len() as u32;
    let mh = rows * ROW_H;
    // Anchor below the trigger point; clamp inside usable area.
    let x = ax.clamp(ux, ux + uw as i32 - MENU_W as i32);
    let y = if ay + mh as i32 <= uy + uh as i32 {
        ay
    } else {
        (uy + uh as i32 - mh as i32).max(uy)
    };
    Some(crate::state::Rect {
        x,
        y,
        width: MENU_W,
        height: mh,
    })
}

/// Whether the given menu action should show a tick for this window's current state.
pub fn tick_state(ws: &crate::state::WindowState, action: MenuAction) -> bool {
    match action {
        MenuAction::ToggleAlwaysOnTop => ws.always_on_top,
        MenuAction::Maximize => ws.maximized,
        MenuAction::Minimize => ws.minimized,
        _ => false,
    }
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

/// Draw the window context menu into the frame buffer.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    let Some(menu) = &state.window_menu else {
        return;
    };
    // BL4270: do not draw the context-menu panel while the menu is closing or
    // in a non-Menu mode (Moving, Resizing, Displays). Those modes have their
    // own overlays; drawing the panel here paints text at the cursor position,
    // which can be (0, 0) during transient states and leaks glyphs over the
    // top-bar icons.
    if menu.closing.is_some() {
        return;
    }
    if !matches!(menu.mode, crate::window_menu::Mode::Menu | crate::window_menu::Mode::Workspaces(_)) {
        return;
    }
    // BL1852/BL2222: anchor at cursor position when in Menu mode.
    let (ax, ay) = (state.cursor_position.0 as i32, state.cursor_position.1 as i32);
    let Some(rect) = layout(state, menu.window, ax, ay) else {
        return;
    };
    let Some(ws) = state.windows.get(&menu.window) else {
        return;
    };
    let id = menu.window;
    let s = scale.max(1) as i32;
    let c = &state.active_theme.colours;
    let (surface, accent, outline, on) = (
        hex(&c.surface, [24, 26, 32]),
        hex(&c.accent, [0, 102, 204]),
        hex(&c.outline, [90, 90, 100]),
        hex(&c.on_surface, [235, 235, 240]),
    );
    let mx = rect.x * s;
    let my = rect.y * s;
    let mw = rect.width * s as u32;
    let mh = rect.height * s as u32;

    // Glass backdrop blur.
    if !state.display_modes.reduced_transparency {
        let clip_r = crate::state::Rect {
            x: mx,
            y: my,
            width: mw,
            height: mh,
        };
        let blur_r = state.active_theme.colours.glass_blur_radius.max(1) * s as u32;
        let (clip, blurred) = glass::blurred_region(pixels, w, h, clip_r, blur_r);
        for yy in 0..clip.height {
            let row = ((clip.y as u32 + yy) * w + clip.x as u32) as usize * 4;
            let src = (yy * clip.width) as usize * 4;
            let n = clip.width as usize * 4;
            pixels[row..row + n].copy_from_slice(&blurred[src..src + n]);
        }
    }

    // Elevation shadow.
    if !state.display_modes.reduced_transparency {
        super::elevation::draw_for(
            pixels,
            w,
            h,
            crate::windows::motion::FRect {
                x: mx as f64,
                y: my as f64,
                w: mw as f64,
                h: mh as f64,
            },
            0.0,
            2,
            state.windows_dark,
            s as f64,
            super::SsdLook::for_state(state).shadow_tint,
            1.0,
        );
    }

    // Surface fill.
    let a = if state.display_modes.reduced_transparency {
        255
    } else {
        225
    };
    fill_rect_blend(pixels, w, h, mx, my, mw, mh, [surface[0], surface[1], surface[2], a]);

    // Outline border.
    for (bx, by, bw, bh) in [
        (mx, my, mw, s as u32),
        (mx, my + mh as i32 - s, mw, s as u32),
        (mx, my, s as u32, mh),
        (mx + mw as i32 - s, my, s as u32, mh),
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

    // Rows with hover highlight and tick marks.
    let hover = (
        state.cursor_position.0 as i32,
        state.cursor_position.1 as i32,
    );
    let px = (state.active_theme.typography.body_size.clamp(8.0, 32.0) as f32) * s as f32;
    let font = inter_font();
    for (i, (label, action)) in MENU_ITEMS.iter().enumerate() {
        let rx = mx;
        let ry = my + (i as i32 * ROW_H as i32 * s);
        let rw = mw;
        let rh = ROW_H * s as u32;

        // Hover highlight.
        if hover.0 >= rx
            && hover.0 < rx + rw as i32
            && hover.1 >= ry
            && hover.1 < ry + rh as i32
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

        // Tick mark for active state.
        let text = if tick_state(ws, *action) {
            format!("✓ {}", label)
        } else {
            (*label).to_string()
        };
        let text = super::switcher::fit(&text, (rw as f32) - 16.0 * s as f32, px);
        draw_aa_text(
            pixels,
            w,
            h,
            (rx + 8 * s).max(0) as u32,
            (ry + (rh as i32 - px as i32) / 2).max(0) as u32,
            &text,
            [on[0], on[1], on[2], 255],
            &font,
            px,
        );
    }
}

/// Which menu row index the pointer is over, if any.
pub fn hit_test(state: &CompositorState, id: WindowId, ax: i32, ay: i32, px: i32, py: i32) -> Option<usize> {
    let rect = layout(state, id, ax, ay)?;
    if px < rect.x || px >= rect.x + rect.width as i32 || py < rect.y || py >= rect.y + rect.height as i32 {
        return None;
    }
    let row = ((py - rect.y) as u32) / ROW_H;
    if (row as usize) < MENU_ITEMS.len() {
        Some(row as usize)
    } else {
        None
    }
}
#[cfg(test)]
mod bl4270_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::windows::add_window;

    fn test_state() -> (CompositorState, WindowId) {
        let mut state = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Test".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 },
            String::new(),
        );
        crate::windows::set_focus(&mut state, Some(id));
        (state, id)
    }

    /// BL4270: window_menu::draw must not paint any pixels when the menu is in
    /// Moving mode (or closing), even if the cursor is at (0, 0). Previously
    /// the draw path ran unconditionally whenever state.window_menu was Some,
    /// leaking glyphs at the screen origin over the top-bar icons.
    #[test]
    fn bl4270_no_pixels_drawn_in_moving_mode_with_cursor_at_origin() {
        let (mut state, id) = test_state();
        // Set up a window menu in Moving mode with cursor at (0, 0).
        state.window_menu = Some(crate::window_menu::WindowMenu {
            window: id,
            index: 0,
            mode: crate::window_menu::Mode::Moving(Rect { x: 100, y: 100, width: 800, height: 600 }),
            opened: std::time::Instant::now(),
            closing: None,
        });
        state.cursor_position = (0.0, 0.0);

        let w = 1920u32;
        let h = 1080u32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        // Fill with a known non-zero background so we can detect draws.
        for chunk in pixels.as_chunks_mut::<4>().0 {
            *chunk = [30, 30, 30, 255];
        }
        let bg = [30u8, 30, 30, 255];

        super::draw(&mut pixels, w, h, &state, 1);

        // No pixel should differ from the background — the draw must be a no-op.
        let mut changed = 0u64;
        for chunk in pixels.as_chunks::<4>().0 {
            if *chunk != bg {
                changed += 1;
            }
        }
        assert_eq!(
            changed, 0,
            "BL4270: window_menu::draw must not paint any pixels in Moving mode (got {} changed pixels)",
            changed
        );
    }

    /// BL4270: window_menu::draw must not paint any pixels during close animation.
    #[test]
    fn bl4270_no_pixels_drawn_during_close_animation() {
        let (mut state, id) = test_state();
        state.window_menu = Some(crate::window_menu::WindowMenu {
            window: id,
            index: 0,
            mode: crate::window_menu::Mode::Menu,
            opened: std::time::Instant::now(),
            closing: Some(std::time::Instant::now()),
        });
        state.cursor_position = (400.0, 300.0);

        let w = 1920u32;
        let h = 1080u32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        for chunk in pixels.as_chunks_mut::<4>().0 {
            *chunk = [30, 30, 30, 255];
        }
        let bg = [30u8, 30, 30, 255];

        super::draw(&mut pixels, w, h, &state, 1);

        let mut changed = 0u64;
        for chunk in pixels.as_chunks::<4>().0 {
            if *chunk != bg {
                changed += 1;
            }
        }
        assert_eq!(
            changed, 0,
            "BL4270: window_menu::draw must not paint any pixels during close animation (got {} changed pixels)",
            changed
        );
    }
}
