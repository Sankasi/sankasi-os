//! BL1589: every pane reflows at three detail widths: nothing is drawn or registered outside the detail area (no clipped or
//! absolutely positioned content), and no pane registers an Apply control (values are written when changed).
use crate::panels::hits;
use crate::state::{SettingsState, PANELS};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn bl1589_every_pane_keeps_its_controls_inside_the_detail_area_at_three_widths() {
    let theme = Theme::dark();
    let (x0, y0) = (272i32, 16i32);
    let mut problems = vec![];
    for width in [520u32, 760, 1040] {
        for index in 0..PANELS.len() {
            let mut state = SettingsState::new();
            state.jump_to_panel(index);
            let mut font = FontCache::new(13.0);
            let mut buf = Renderer::new(x0 as u32 + width + 64, 2400);
            buf.clear(theme.token("bg").unwrap_or(theme.bg));
            state.draw_active_panel(&mut buf, &theme, &mut font, x0, y0, width);
            let label = state.panel_labels()[index];
            for h in hits::all() {
                if h.x < x0 - 8 || h.x + h.w > x0 + width as i32 + 8 {
                    problems.push(format!("{label} @{width}: {:?} at x={} w={} leaves the detail area", h.act, h.x, h.w));
                }
                let name = format!("{:?}", h.act).to_lowercase();
                if name.contains("apply") {
                    problems.push(format!("{label} @{width}: {name} is an Apply control"));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
