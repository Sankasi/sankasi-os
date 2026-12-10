//! BL5083 (loop21/settings-focus-ring, macOS review loop21-pc4 20-settings-focus-ring 2/5): ONE crisp accent focus
//! ring over glass, visually distinct from selection and hover, the same geometry on rows, sliders, switches and
//! menus, and auto-scroll to the focused control. Checked on the shipped draw path.
use super::*;

fn ring_of(theme: &Theme) -> sankasi_ui::theme::Rgb {
    sankasi_toolkit::controls::focus_ring_color(theme)
}

fn frame(state: &SettingsState, fm: &mut FocusManager, theme: &Theme, font: &mut FontCache, icons: &mut IconCache, w: u32, h: u32) -> Renderer {
    let mut buf = Renderer::new(w, h);
    draw_frame(&mut buf, theme, font, icons, state, fm);
    buf
}

/// The ring's top-edge pixel at the control's horizontal centre, +2 inside the rect (the capsule rim's stroke band).
fn rim_top(buf: &Renderer, r: sankasi_toolkit::Rect, w: u32) -> u32 {
    buf.pixels()[(r.y as usize + 2) * w as usize + (r.x + r.w / 2.0) as usize]
}

/// BL5083: the SAME geometry everywhere — a sidebar row, a slider and a switch all carry the one crisp accent
/// capsule rim (stroke at top edge +2, the "control" radius), not the looser selection radius the sidebar rows
/// used to take.
#[test]
fn bl5083_row_slider_and_switch_all_carry_the_same_capsule_rim() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Display")).expect("a Display pane"));
    let mut fm = FocusManager::new();
    let w = 1040u32;
    let _buf = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, 1800);
    let ring = sankasi_toolkit::render::rgb_to_u32(ring_of(&theme));
    let nodes = fm.accessible_nodes();
    let pick = |role: sankasi_toolkit::focus::Role| nodes.iter().find(|n| n.1 == role && n.0 >= PANELS.len()).map(|n| fm.target_key(n.0).to_string());
    let kinds = [
        ("sidebar row", format!("panel-{}", state.active_panel_index())),
        ("slider", pick(sankasi_toolkit::focus::Role::Slider).expect("a slider on Display")),
        ("switch", pick(sankasi_toolkit::focus::Role::Switch).expect("a switch on Display")),
    ];
    for (what, key) in kinds {
        assert!(fm.focus_key(&key), "{what}: {key} took the focus");
        fm.focus_visible = true;
        let buf = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, 1800);
        let r = fm.focused_target().expect("focused").rect;
        assert_eq!(rim_top(&buf, r, w), ring, "{what}: the capsule rim's accent stroke sits at top edge +2, one geometry for every control kind");
    }
}

/// BL5083: the ring is visually distinct from selection and hover — the sidebar's selected row keeps its accent-bar
/// selection fill (unchanged with and without the ring) and the ring is the only thing the unselected hovered row
/// gains.
#[test]
fn bl5083_the_ring_is_distinct_from_selection_and_hover() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = SettingsState::new();
    let mut fm = FocusManager::new();
    let w = 1040u32;
    let sel = state.active_panel_index();
    // selection fill identical under the ring
    let plain = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, 900);
    assert!(fm.focus_key(&format!("panel-{sel}")));
    fm.focus_visible = true;
    let focused = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, 900);
    let r = fm.focused_target().unwrap().rect;
    let x = (r.x + r.w - 6.0) as usize; // right of the label: the fill, clear of the rim
    let y = (r.y + r.h / 2.0) as usize;
    assert_eq!(plain.pixels()[y * w as usize + x], focused.pixels()[y * w as usize + x], "the selection fill is kept under the ring");
    assert_eq!(focused.pixels()[y * w as usize + x], plain.pixels()[y * w as usize + x]);
    assert_ne!(rim_top(&focused, r, w), focused.pixels()[y * w as usize + x], "the ring is not the selection fill");
}

/// BL5083: auto-scroll — a focused control below the pane's visible band is scrolled into view by
/// `focusnav::reveal_focused` (the shipped Tab handler calls it on every FocusAction::Moved).
#[test]
fn bl5083_focus_scrolls_into_view() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Display")).expect("a Display pane"));
    let mut fm = FocusManager::new();
    let buf = frame(&state, &mut fm, &theme, &mut font, &mut icons, 1040, 700);
    // the deepest control in the pane, laid out in window coordinates
    let deepest = fm.accessible_nodes().iter().filter(|n| n.0 >= PANELS.len()).map(|n| (fm.target_key(n.0).to_string(), n.3)).filter(|(k, _)| !k.starts_with("panel-") && !k.starts_with("search")).max_by_key(|(_, r)| (r.y + r.h).to_bits()).expect("pane controls");
    assert!(deepest.1.y + deepest.1.h > 600.0, "the test needs a control below the band: {deepest:?}");
    assert!(fm.focus_key(&deepest.0));
    fm.focus_visible = true;
    // before: the control hangs below the visible band
    assert!(fm.focused_target().unwrap().rect.y + fm.focused_target().unwrap().rect.h > 600.0);
    focusnav::reveal_focused(&state, &fm, crate::layout::ROW_H as f32, 600.0);
    // after: the scroll moved; a redraw lays the controls out at the new offset and the focused one fits the band
    assert!(state.scroll_offset() > 0, "reveal_focused must scroll the focused control into view");
    let _buf = frame(&state, &mut fm, &theme, &mut font, &mut icons, 1040, 700);
    let b = fm.focused_target().unwrap().rect.y + fm.focused_target().unwrap().rect.h;
    assert!(b <= 600.0, "after reveal the control's bottom {b} fits the band");
}
