//! BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control a Settings pane registers reacts to the pointer. The pointer is
//! put at the centre of each visible registered control (as the window gives it: the pane's hit system and the renderer's pointer), under Reduce
//! motion, and the control's rectangle must differ from the frame with the pointer away. Controls under the Reset footer band are not visible.
use super::*;
use sankasi_toolkit::{icons::IconCache, render::Renderer, text::FontCache, window::WindowEvent};
use sankasi_ui::theme::Theme;

#[test]
fn bl4410_every_visible_settings_control_reacts_to_the_pointer() {
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let (w, h) = (1280u32, 1000u32);
    let mut state = SettingsState::new();
    let mut dead: Vec<String> = Vec::new();
    let mut total = 0;
    for i in 0..state.panel_labels().len() {
        state.jump_to_panel(i);
        let draw = |state: &SettingsState, at: Option<(i32, i32)>| {
            crate::panels::hits::reset_pointer();
            sankasi_toolkit::hover::reset();
            let mut img = Renderer::new(w, h);
            if let Some((x, y)) = at {
                crate::panels::hits::pointer_move(x, y);
                img.press.event(&WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
            }
            let mut fm = FocusManager::new();
            crate::draw_frame(&mut img, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), state, &mut fm);
            img
        };
        let rest = draw(&state, None);
        let label = state.panel_labels()[i].to_string();
        let footer_top = if crate::pane_reset::has_reset(crate::state::PANELS[i].label()) { h as i32 - crate::panels::links_ui::FOOTER_H } else { h as i32 };
        let mut seen = std::collections::HashSet::new();
        for hit in crate::panels::hits::all() {
            if hit.w <= 0 || hit.h <= 0 || hit.x < 0 || hit.y < 0 || hit.x + hit.w > w as i32 || hit.y + hit.h > footer_top {
                continue;
            }
            if !seen.insert((hit.x, hit.y, hit.w, hit.h)) {
                continue;
            }
            total += 1;
            let img = draw(&state, Some((hit.x + hit.w / 2, hit.y + hit.h / 2)));
            let changed = (hit.y..hit.y + hit.h).any(|y| (hit.x..hit.x + hit.w).any(|x| {
                let k = (y as u32 * w + x as u32) as usize;
                img.pixels()[k] != rest.pixels()[k]
            }));
            if !changed {
                dead.push(format!("{label} :: {:?}", hit.act));
            }
        }
    }
    assert!(total > 250, "the panes registered their controls: {total}");
    assert!(dead.is_empty(), "{} of {total} visible controls show no hover: {:?}", dead.len(), &dead[..dead.len().min(10)]);
}
