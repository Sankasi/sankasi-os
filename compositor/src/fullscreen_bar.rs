//! BL9954 (owner: "YouTube full-screen mode is not really full screen"): the top bar is off an output while a full-screen window is shown
//! there. `auto_hide_bars` said so since BL402, but nothing that draws or hits the bar read it. The bar comes back while the pointer rests
//! at the top edge for 600 ms (macOS), and stays while the pointer is on it, one of its popovers is open or it has the keyboard.

use crate::state::{CompositorState, ShellKind, WindowId};
use std::time::{Duration, Instant};

/// How long the pointer rests at the top edge before the bar shows.
pub const REVEAL_DWELL: Duration = Duration::from_millis(600);
/// The top edge, logical px.
const EDGE_PX: f64 = 2.0;

#[derive(Debug, Default)]
pub struct FullscreenBar {
    /// the outputs (index) whose bar is off now
    pub hidden: Vec<usize>,
    /// the output whose top edge the pointer is at, and since when
    edge: Option<(usize, Instant)>,
    /// the output whose bar is shown over its full-screen window
    shown: Option<usize>,
}

/// The full-screen window shown on output `index`.
pub fn covering(state: &CompositorState, index: usize) -> Option<WindowId> {
    state.windows.values()
        .filter(|w| w.fullscreen && !w.minimized && crate::windows::is_window_visible(state, w.id))
        .find(|w| crate::windows::output_for_window(state, w.id) == index)
        .map(|w| w.id)
}

/// Where the pointer is: (output, distance from that output's top).
fn pointer_at(state: &CompositorState) -> Option<(usize, f64)> {
    let (x, y) = state.cursor_position;
    if state.outputs.is_empty() {
        return Some((0, y));
    }
    state.outputs.iter().enumerate().filter(|(_, o)| o.active).find_map(|(i, o)| {
        let ((ox, oy), (w, h)) = ((o.position.0 as f64, o.position.1 as f64), o.config.logical_size());
        (x >= ox && x < ox + w as f64 && y >= oy && y < oy + h as f64).then_some((i, y - oy))
    })
}

/// Once a pass of the main loop. True when a bar went or came: every output is drawn again.
pub fn step(state: &mut CompositorState, now: Instant) -> bool {
    let covered: Vec<usize> = (0..state.outputs.len().max(1)).filter(|i| covering(state, *i).is_some()).collect();
    let mut bar = std::mem::take(&mut state.fullscreen_bar);
    let at = pointer_at(state).filter(|(i, _)| covered.contains(i));
    bar.edge = match (at, bar.edge) {
        (Some((i, y)), Some((was, since))) if y < EDGE_PX && was == i => Some((i, since)),
        (Some((i, y)), _) if y < EDGE_PX => Some((i, now)),
        _ => None,
    };
    if let Some((i, since)) = bar.edge {
        if now.saturating_duration_since(since) >= REVEAL_DWELL {
            bar.shown = Some(i);
        }
    }
    if let Some(i) = bar.shown {
        let height = state.shell_surfaces.values().filter(|s| s.kind == ShellKind::TopBar && s.visible)
            .map(|s| s.geometry.y.max(0) as f64 + s.geometry.height as f64).fold(crate::windows::TOP_BAR_HEIGHT as f64, f64::max);
        let on_it = at.is_some_and(|(o, y)| o == i && y <= height + 4.0);
        let popover = state.shell_surfaces.values().any(|s| s.kind == ShellKind::Launcher && s.visible && s.client_drawn);
        if !covered.contains(&i) || !(on_it || popover || state.top_bar_has_keyboard) {
            bar.shown = None;
        }
    } else if state.top_bar_has_keyboard {
        // Super+B, F10: the bar that has the keyboard is seen
        bar.shown = covered.first().copied();
    }
    let hidden: Vec<usize> = covered.into_iter().filter(|i| bar.shown != Some(*i)).collect();
    let changed = hidden != bar.hidden;
    bar.hidden = hidden;
    state.fullscreen_bar = bar;
    if changed {
        tracing::info!(hidden = ?state.fullscreen_bar.hidden, "BL9954: the top bar and a full-screen window");
        state.wayland_dirty = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{OutputConfig, Rect, ShellSurfaceId};

    const BAR: ShellSurfaceId = ShellSurfaceId(2);

    fn desk() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig { name: "A".into(), physical_size: (1280, 800), scale: 1.0, ..Default::default() });
        crate::layer_shell::register_layer_surface(&mut s, BAR, ShellKind::TopBar, Rect { x: 0, y: 0, width: 1280, height: 28 }, 20, 28, None, String::new());
        crate::windows::add_window(&mut s, WindowId(1), "v".into(), Rect { x: 100, y: 80, width: 800, height: 500 }, "google-chrome".into());
        s.cursor_position = (600.0, 400.0);
        s
    }

    /// The bar is drawn and takes the pointer.
    fn bar_there(s: &CompositorState) -> bool {
        let b = &s.shell_surfaces[&BAR];
        assert_eq!(s.bar_hidden_on_output(b, 0), !s.surface_in_view(b), "what is drawn is what is hit");
        s.surface_in_view(b)
    }

    #[test]
    fn bl9954_the_bar_is_off_the_screen_while_a_window_fills_it() {
        let mut s = desk();
        let t = Instant::now();
        assert!(!step(&mut s, t) && bar_there(&s));
        crate::windows::set_fullscreen(&mut s, WindowId(1), true).unwrap();
        assert!(step(&mut s, t), "everything is drawn again");
        assert!(!bar_there(&s) && !step(&mut s, t));
        crate::windows::set_fullscreen(&mut s, WindowId(1), false).unwrap();
        assert!(step(&mut s, t) && bar_there(&s));
    }

    #[test]
    fn bl9954_resting_at_the_top_edge_shows_it_until_the_pointer_leaves() {
        let mut s = desk();
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        crate::windows::set_fullscreen(&mut s, WindowId(1), true).unwrap();
        s.cursor_position = (600.0, 0.0);
        step(&mut s, ms(0));
        step(&mut s, ms(590));
        assert!(!bar_there(&s), "passing the edge does not bring it");
        assert!(step(&mut s, ms(600)) && bar_there(&s));
        s.cursor_position = (600.0, 20.0);
        step(&mut s, ms(900));
        assert!(bar_there(&s), "the pointer is on the bar");
        s.cursor_position = (600.0, 300.0);
        assert!(step(&mut s, ms(1000)) && !bar_there(&s));
    }

    #[test]
    fn bl9954_a_minimised_full_screen_window_hides_nothing() {
        let mut s = desk();
        crate::windows::set_fullscreen(&mut s, WindowId(1), true).unwrap();
        s.windows.get_mut(&WindowId(1)).unwrap().minimized = true;
        step(&mut s, Instant::now());
        assert!(bar_there(&s));
    }
}
