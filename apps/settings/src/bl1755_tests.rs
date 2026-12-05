//! BL1755: the Settings sidebar selection: the tint fades on light.fade (120 ms) and the bar travels on geometry.quick,
//! retargeting without a velocity jump when the selection moves again mid-move.
use crate::{layout, sidebar_motion, state::SettingsState, IconCache};
use sankasi_toolkit::{focus::FocusManager, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

fn paint(state: &SettingsState, theme: &Theme, now: Instant) {
    layout::set_unified(true);
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut fm = FocusManager::new();
    let mut buf = Renderer::new_scaled_f(1040, 800, 1.0);
    let mut scratch = Renderer::new_scaled_f(1040, 800 - layout::ROW_H as u32, 1.0);
    crate::paint_unified(&mut buf, &mut scratch, theme, &mut font, &mut icons, state, &mut fm, None, now);
    layout::set_unified(false);
}

fn bar_target(row: usize) -> f64 {
    layout::set_unified(true);
    let y = layout::sidebar_top() + row as i32 * 36 + 2;
    layout::set_unified(false);
    y as f64
}

#[test]
fn bl1755_moving_the_selection_down_three_rows_fast_is_continuous_and_lands_exactly() {
    sidebar_motion::reset();
    let theme = Theme::dark();
    let mut state = SettingsState::new();
    state.set_active_panel(0);
    let t0 = Instant::now();
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    paint(&state, &theme, at(0));
    assert_eq!(sidebar_motion::bar_y(), Some(bar_target(0)), "the first frame shows the selection at rest");
    assert!(sidebar_motion::tint(0) > 0.999);

    // rows 1, 2 and 3 at 0, 40 and 80 ms: each press lands while the bar is still moving
    let presses = [(16u64, 1usize), (56, 2), (96, 3)];
    let mut ys = vec![];
    let mut vs = vec![];
    let mut last_change = 0;
    for ms in (16..=1600u64).step_by(8) {
        if let Some(&(_, row)) = presses.iter().find(|p| p.0 == ms) {
            state.set_active_panel(row);
            last_change = ms;
        }
        paint(&state, &theme, at(ms));
        ys.push(sidebar_motion::bar_y().unwrap());
        vs.push(sidebar_motion::bar_velocity());
        if ms == last_change + 120 && last_change == 96 {
            assert!((sidebar_motion::tint(3) - 1.0).abs() < 1e-6, "the selected tint reaches its value in 120 ms ({})", sidebar_motion::tint(3));
            assert!(sidebar_motion::tint(2) < 1e-6 && sidebar_motion::tint(1) < 1e-6 && sidebar_motion::tint(0) < 1e-6);
        }
    }
    // continuity: the bar never jumps (a frame moves it less than a row), and its velocity never steps
    let peak = vs.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    assert!(peak > 0.0);
    for w in ys.windows(2) {
        assert!((w[1] - w[0]).abs() < 36.0, "no jump: {} -> {}", w[0], w[1]);
    }
    for (i, w) in vs.windows(2).enumerate() {
        assert!((w[1] - w[0]).abs() <= 0.5 * peak, "frame {i}: velocity {} -> {} steps by more than half the peak {peak}", w[0], w[1]);
    }
    assert!(ys.iter().all(|&y| y <= bar_target(3) + 1e-9), "no overshoot past the last row");
    assert_eq!(*ys.last().unwrap(), bar_target(3), "the bar ends exactly on the selected row");
    assert!(!sidebar_motion::animating());
}

#[test]
fn bl1755_reduced_motion_puts_the_bar_on_the_row_and_cross_fades_the_tint() {
    sidebar_motion::reset();
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut state = SettingsState::new();
    let t0 = Instant::now();
    paint(&state, &theme, t0);
    state.set_active_panel(4);
    paint(&state, &theme, t0 + Duration::from_millis(16));
    assert_eq!(sidebar_motion::bar_y(), Some(bar_target(4)), "no travel");
    paint(&state, &theme, t0 + Duration::from_millis(16 + 60));
    let (new, old) = (sidebar_motion::tint(4), sidebar_motion::tint(0));
    assert!(new > 0.05 && new < 0.99 && old > 0.01 && old < 0.99, "the tint cross-fades: new {new}, old {old}");
}
