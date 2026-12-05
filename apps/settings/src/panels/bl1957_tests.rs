//! BL1957: scroll discoverability. Display and Keyboard are longer than a 900 px window: `has_more_below` is true until the offset
//! reaches the end and then false, the cue (the bottom edge fade) follows it, and at the end the last row is clear of the edge by at
//! least one spacing step.
use super::*;
use crate::state::SettingsState;

#[test]
fn bl1957_has_more_below_is_true_until_the_scroll_end_and_the_last_row_clears_the_edge_by_a_spacing_step() {
    // BL2399: Night Light off is one summary row, which makes the Display pane shorter than a 900 px window; with it on the pane is long
    crate::desktop_config::set_night_light(true).unwrap();
    for label in ["Display", "Keyboard"] {
        let mut s = SettingsState::new();
        s.jump_to_panel(SettingsState::panel_from_env(Some(label)).unwrap());
        let theme = Theme::dark();
        let draw = |s: &SettingsState| {
            let mut buf = Renderer::new(1040, 900);
            buf.clear(theme.bg);
            s.draw_active_panel(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 700);
        };
        draw(&s);
        let max = s.max_scroll();
        assert!(max > 0, "{label} is longer than a 900 px window ({max})");
        assert!(s.has_more_below(), "{label}: content continues below at the top");
        // BL4388: the cue is the scrollbar, not a fade over the content
        assert!(s.scrollbar_shown() && s.edge_fade().is_none(), "{label}: the scrollbar is the cue while there is more, with no fade");
        // every step on the way: still more below until the offset reaches the end
        let step = (max / 4).max(1);
        let mut offset = 0;
        while offset + step < max {
            s.scroll_by(step);
            offset += step;
            draw(&s);
            assert!(s.has_more_below(), "{label}: more below at offset {offset} of {max}");
        }
        s.scroll_by(max);
        draw(&s);
        assert!(!s.has_more_below(), "{label}: nothing more below at the end");
        assert!(s.edge_fade().is_none(), "{label}: the cue is gone at the end");
        let clearance = 900 - crate::panels::content_bottom();
        assert!(clearance >= sankasi_toolkit::spacing::S4 as i32, "{label}: the final row is {clearance} px above the viewport edge at maximum scroll");
    }
    crate::desktop_config::set_night_light(false).unwrap();
}
