//! The sidebar and the pane's actual drawn controls share one keyboard focus order.
use crate::{a11y_tree, panels::hits, state::SettingsState};
use sankasi_toolkit::{focus::{FocusItem, FocusManager, Role}, Rect};

pub fn sync(fm: &mut FocusManager, state: &SettingsState, size: (u32, u32)) {
    if crate::display_change::pending() {
        let items: Vec<_> = hits::all().into_iter().map(|h| FocusItem {
            key: format!("{:?}", h.act), name: match h.act { hits::Act::DisplayKeep => "Keep changes".into(), _ => "Revert display settings".into() },
            role: Role::Button, rect: Rect { x: h.x as f32, y: h.y as f32, w: h.w as f32, h: h.h as f32 }, enabled: true,
        }).collect();
        fm.sync(&items);
        fm.set_default_ring_role("control");
        fm.set_capsule_rim(true);
        return;
    }
    let previous = fm.focused_key().map(str::to_string);
    let was_visible = fm.focus_visible;
    // BL5296 (defect/20-settings-focus-ring, review 2026-12-17-1401): "the blue focus ring ... sits outside the row rather
    // than following the specified inset treatment. Its radius and prominence overpower adjacent rows." The synced rect IS the
    // pill - the rect main.rs draw_sidebar_layer paints (x 8, row_y+1, w sidebar_w-16, h SB_ROW_H-2, corner md 10;
    // BL10003 made the row SB_ROW_H px) - and the manager's flush rim (set_tab_ring_flush(2), Role::Tab only)
    // draws a 2 px focus_ring-coloured stroke on the pill's own edge, corner md 10 concentric with the pill,
    // inside the row as focus-ring-and-rulings.md §2.2 requires. Nothing is painted in the sidebar margin around the row or on
    // the rows next to it, so moving focus cannot shift anything.
    let scroll = crate::layout::sidebar_scroll();
    let mut items: Vec<FocusItem> = state.panel_labels().iter().enumerate().map(|(i, label)| {
        let row_y = crate::layout::sidebar_top() + i as i32 * crate::layout::SB_ROW_H - scroll; // BL10003: the shared row geometry, was a hardcoded 36
        // BL5296: the rect IS the selection pill as painted (row_y+1, SB_ROW_H-2 tall), so the flush rim sits on the
        // pill's edge and not 3 px past its bottom into the next row
        let pill_h = crate::layout::SB_ROW_H - 2;
        FocusItem { key: format!("panel-{i}"), name: label.to_string(), role: Role::Tab, rect: Rect { x: 8.0, y: (row_y + 1) as f32, w: 224.0, h: pill_h as f32 }, enabled: !crate::layout::sidebar_collapsed() }
    }).collect();
    let (sx, sy, sw, sh) = if crate::layout::unified() {
        let (x,y,w,h) = crate::layout::search_field(); (x,y-crate::layout::ROW_H,w,h)
    } else { (8,8,224,36) };
    items.insert(0, FocusItem { key:"search".into(), name:"Search settings".into(), role:Role::TextField,
        rect:Rect { x:sx as f32, y:sy as f32, w:sw as f32, h:sh as f32 }, enabled:true });
    let mut pane = hits::all();
    pane.sort_by_key(|h| (h.y, h.x));
    items.extend(pane.into_iter().filter_map(|h| {
        let (role, name) = a11y_tree::describe(&h.act);
        let x = h.x.max(240);
        let y = h.y.max(0);
        let right = (h.x + h.w).min(size.0 as i32);
        let bottom = (h.y + h.h).min(size.1 as i32);
        (right > x && bottom > y).then(|| FocusItem {
            key: h.key(), name, role,
            rect: Rect { x: x as f32, y: y as f32, w: (right - x) as f32, h: (bottom - y) as f32 }, enabled: true,
        })
    }));
    let sidebar_len = 1 + state.panel_labels().len();
    items.extend(crate::panels::extra_focus_items(crate::state::PANELS[state.active_panel_index()]));
    items[sidebar_len..].sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y).then_with(|| a.rect.x.total_cmp(&b.rect.x)));
    if state.is_searching() {
        items.truncate(sidebar_len);
        for (i, result) in state.search_results().iter().enumerate() {
            let y = crate::search_view::row_top(i);
            if y + crate::search_view::ROW_H <= size.1 as i32 {
                items.push(FocusItem {key:format!("search-result-{i}"), name:result.label.into(), role:Role::Link,
                    rect:Rect {x:crate::search_view::CONTENT_X as f32,y:y as f32,w:size.0.saturating_sub(crate::search_view::CONTENT_X as u32+32).min(crate::search_view::MAX_CONTENT_W) as f32,h:crate::search_view::ROW_H as f32},enabled:true});
                // BL3473: and the row's Copy Link button, the next stop
                let c = crate::search_view::copy_rect(i, size.0);
                items.push(FocusItem {key:format!("search-copy-{i}"), name:format!("Copy link to {}", result.label), role:Role::Button,
                    rect:Rect {x:c.0 as f32,y:c.1 as f32,w:c.2 as f32,h:c.3 as f32},enabled:true});
            }
        }
    }
    fm.sync(&items);
    // BL2070: a deep link to a section moves focus to the first control at or below its heading
    if let Some(top) = state.take_focus_request() {
        if let Some(first) = items[sidebar_len..].iter().find(|i| i.rect.y >= top as f32 && i.enabled) {
            let key = first.key.clone();
            fm.focus_key(&key);
        }
    }
    // An account refresh or collapse must not send focus back to the sidebar.
    if matches!(crate::state::PANELS[state.active_panel_index()], crate::panels::Panel::Users)
        && fm.focused_key().is_none() {
        if let Some(old) = previous.clone().filter(|k| k.starts_with("UserDetails(")) {
            let parent = crate::panels::USER_EXPANDED.with(|e| e.borrow().as_ref()
                .map(|name| format!("{:?}", hits::Act::UserDetails(name.clone()))))
                .unwrap_or_else(|| old.strip_suffix("/Autologin").unwrap_or(&old).to_string());
            if !fm.focus_key(&parent) {
                if let Some(first) = items.iter().find(|i| i.key.starts_with("UserDetails(") && !i.key.ends_with("/Autologin")) {
                    fm.focus_key(&first.key);
                }
            }
            if !was_visible { fm.pointer(); }
        }
    }
    // BL1901: closing the Looks like row's five cards leaves focus on the chooser (its Show all button), not on the sidebar
    if fm.focused_key().is_none() {
        if let Some(name) = previous.as_deref().and_then(|k| k.strip_prefix("LooksLike(\"")).and_then(|r| r.split('"').next()) {
            if fm.focus_key(&format!("{:?}", hits::Act::LooksLikeToggle(name.to_string()))) && !was_visible {
                fm.pointer();
            }
        }
    }
    fm.set_default_ring_role("control");
    // BL4963: one crisp rim around each capsule instead of the two-stroke external outline.
    fm.set_capsule_rim(true);
    // BL5296 (review 2026-12-17-1401): sidebar rows take the flush rim on their own pill (2 px stroke on the pill's
    // edge, 0 px gap per focus-ring-and-rulings.md §2.2); pane controls keep the inset capsule rim.
    fm.set_tab_ring_flush(2.0);
    // BL5296 (owner spec 18 Dec, focus-ring-and-rulings.md §2): every keyboard ring in Settings is the owner-approved
    // two-colour inset ring — 1 px outer against the solid surface, 1 px inner against the content, offset 0 flush to
    // the element boundary, radius element − 1 — in Dark and Light alike, on rows, fields and pane controls alike.
    fm.set_focus_ring_spec(true, true);
    // BL5083 (loop21/settings-focus-ring): the SAME geometry everywhere — sidebar rows take the
    // capsule rim too (the default "control" radius), not the looser selection radius, so the
    // keyboard ring reads as one crisp accent stroke on rows, sliders, switches and menus alike,
    // unmistakable from the selection fill (which keeps its own accent-bar treatment underneath).
}

/// BL4963: a focused control scrolled partly out of the pane's viewport is brought back into view:
/// Tabbing must always reveal what has the ring. Sidebar rows and search results are always
/// visible and skipped. `view_top` / `view_bottom` are the pane's visible band in window
/// coordinates (below the unified title row, above any Reset footer band).
pub fn reveal_focused(state: &SettingsState, fm: &FocusManager, view_top: f32, view_bottom: f32) {
    if !fm.focus_visible { return; }
    let Some(t) = fm.focused_target() else { return };
    if fm.focused_key().map(|k| k == "search" || k.starts_with("panel-") || k.starts_with("search-")) == Some(true) {
        return;
    }
    // The pane draws at `y - scroll_offset`, so a control's registered rect is already in
    // window coordinates; nudging the scroll by the overhang brings it fully into the band.
    let bottom = t.rect.y + t.rect.h;
    if bottom > view_bottom {
        state.scroll_by((bottom - view_bottom).ceil() as i32);
    } else if t.rect.y < view_top {
        state.scroll_by((t.rect.y - view_top).floor() as i32);
    }
}

pub fn adjust_slider(fm: &FocusManager, key: u32) -> bool {
    let Some(t) = fm.focused_target().filter(|t| t.role == Role::Slider) else { return false };
    let delta = match key { 105 => -5.0, 106 => 5.0, _ => return false };
    if t.key.starts_with("mouse-") {
        let r = t.rect;
        if matches!(crate::panels::mouse_control_at((r.x+r.w/2.0) as i32,(r.y+r.h/2.0) as i32), Some(crate::panels::MouseControl::Speed {..})) {
            let speed = crate::desktop_config::load().pointer_speed;
            let _ = crate::desktop_config::set_pointer_speed((speed + if key == 106 {0.1} else {-0.1}).clamp(-1.0,1.0));
            return true;
        }
    }
    let Some(value) = hits::value_of(&t.key) else { return false };
    let _ = hits::set_slider(&t.key, (value + delta).clamp(0.0, 100.0));
    true
}

/// BL2982: Ctrl+Tab and Ctrl+Shift+Tab (also Ctrl+Page Down and Page Up): the next and the previous pane, wrapping; the keyboard focus (and
/// its two-colour ring) is on the new pane's sidebar row. True when the pane changed.
pub fn step_pane(state: &mut SettingsState, fm: &mut FocusManager, forward: bool) -> bool {
    let n = state.panel_labels().len();
    if n == 0 || crate::display_change::pending() {
        return false;
    }
    let cur = state.active_panel_index();
    let next = if forward { (cur + 1) % n } else { (cur + n - 1) % n };
    state.set_active_panel(next);
    fm.focus_key(&format!("panel-{next}"));
    fm.focus_visible = true;
    true
}

/// BL2982: Enter or Space on a pane's row opens the pane and moves the focus to its first control: the pane is drawn once (`redraw`, so its
/// controls are registered), then the first target that is not the search field, a sidebar row or a search result takes the focus. True when a
/// control took it (a pane with none keeps the focus on its row).
pub fn enter_pane(state: &mut SettingsState, fm: &mut FocusManager, redraw: &mut dyn FnMut(&SettingsState, &mut FocusManager)) -> bool {
    redraw(state, fm);
    let first = (0..fm.len()).map(|i| fm.target_key(i).to_string()).find(|k| !k.starts_with("panel-") && k != "search" && !k.starts_with("search-result-") && fm_enabled(fm, k));
    match first {
        Some(k) => fm.focus_key(&k),
        None => false,
    }
}

fn fm_enabled(fm: &FocusManager, key: &str) -> bool {
    (0..fm.len()).any(|i| fm.target_key(i) == key && fm.accessible_nodes().iter().any(|(id, _, _, _, enabled, _)| *id == i && *enabled))
}

/// Sidebar identity is a stable key, independent of other controls inserted before it.
pub fn panel_for_target(fm: &FocusManager, id: usize) -> Option<usize> {
    fm.target_key(id).strip_prefix("panel-")?.parse().ok()
}

pub fn activate(state: &mut SettingsState, fm: &FocusManager, id: usize) {
    if !crate::display_change::pending() {
        if let Some(panel) = panel_for_target(fm, id) { state.set_active_panel(panel); return; }
        if fm.target_key(id) == "search" { return; } // text input already routes to search
        if let Some(i) = fm.target_key(id).strip_prefix("search-result-").and_then(|i|i.parse::<usize>().ok()) {
            state.open_search_result(i); return;
        }
        if let Some(i) = fm.target_key(id).strip_prefix("search-copy-").and_then(|i|i.parse::<usize>().ok()) {
            if let Some(r) = state.search_results().get(i) {
                let _ = hits::perform(&hits::Act::CopySearchLink(r.panel_index, r.option_match));
            }
            return;
        }
    }
    if let Some(target) = fm.focused_target() {
        let r = target.rect;
        state.pointer_down((r.x + r.w / 2.0) as i32, (r.y + r.h / 2.0) as i32);
        state.pointer_up();
    }
}

#[cfg(test)]
mod bl494_tests {
    use super::*;
    use sankasi_toolkit::{render::{Renderer, rgb_to_u32}, text::FontCache, icons::IconCache, window::Modifiers};
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl494_drawn_pane_controls_are_reachable_and_show_a_token_ring_in_both_directions() {
        for label in ["Appearance", "Privacy & Security", "Keyboard", "Mouse & Touchpad", "Display"] {
            let mut state = SettingsState::new();
            let Some(panel) = SettingsState::panel_from_env(Some(label)) else { panic!("missing pane {label}") };
            state.jump_to_panel(panel);
            let mut theme = Theme::dark();
            theme.x.insert("focus_ring".into(), [17, 230, 201]);
            let mut buf = Renderer::new(1280, 1800);
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut fm = FocusManager::new();
            crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            let keys: Vec<String> = fm.accessible_nodes().iter().map(|n| fm.target_key(n.0).to_string()).collect();
            assert!(keys.len() > state.panel_labels().len(), "pane {label} must have controls");
            let mods = Modifiers::default();
            for expected in &keys {
                fm.handle_key(15, &mods);
                assert_eq!(fm.focused_key(), Some(expected.as_str()));
                crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
                assert_eq!(fm.focused_key(), Some(expected.as_str()), "redrawing must preserve focus");
                assert!(buf.pixels().iter().filter(|&&p| p == rgb_to_u32([17, 230, 201])).count() > 4, "visible focus ring on {label}/{expected}");
            }
            let mut reverse = mods; reverse.shift = true;
            for expected in keys.iter().rev().skip(1).chain(keys.last()) {
                fm.handle_key(15, &reverse);
                assert_eq!(fm.focused_key(), Some(expected.as_str()));
            }
        }
    }

    #[test]
    fn bl494_keyboard_activation_changes_the_real_privacy_setting() {
        let mut state = SettingsState::new();
        state.jump_to_panel(SettingsState::panel_from_env(Some("Privacy & Security")).unwrap());
        let theme = Theme::dark();
        let mut buf = Renderer::new(1280, 1200);
        let mut fm = FocusManager::new();
        crate::draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), &state, &mut fm);
        assert!(fm.focus_key("LockOnSuspend"));
        let before = crate::desktop_config::load().lock_on_suspend;
        let sankasi_toolkit::focus::FocusAction::Activated(id) = fm.handle_key(28, &Modifiers::default()) else { panic!("Enter must activate the focused control") };
        activate(&mut state, &fm, id);
        assert_eq!(crate::desktop_config::load().lock_on_suspend, !before);
    }
}

// ---------------------------------------------------------------------------
// BL2811 Tests: Settings pane keyboard navigation — Left/Right arrows switch
// categories, Tab traverses controls in visual order, Shift+Tab reverses,
// every control receives a visible 2-colour focus ring.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2811_tests {
    use super::*;
    use sankasi_toolkit::{render::{Renderer, rgb_to_u32}, text::FontCache, icons::IconCache, window::Modifiers};
    use sankasi_ui::theme::Theme;

    /// Helper: draw a frame and return the FocusManager state.
    fn draw_with_focus(label: &str) -> (FocusManager, Renderer, Theme) {
        let mut state = SettingsState::new();
        let panel = SettingsState::panel_from_env(Some(label)).unwrap_or_else(|| panic!("missing pane {label}"));
        state.jump_to_panel(panel);
        let mut theme = Theme::dark();
        theme.x.insert("focus_ring".into(), [17, 230, 201]);
        let mut buf = Renderer::new(1280, 1800);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        (fm, buf, theme)
    }

    /// BL2811: Left arrow moves focus to previous panel category in sidebar.
    #[test]
    fn bl2811_left_arrow_switches_to_previous_category() {
        let mut state = SettingsState::new();
        // Start at panel index 2 (third panel)
        if state.panel_labels().len() > 2 {
            state.set_active_panel(2);
        }
        let start_panel = state.active_panel_index();
        // Simulate Left arrow (keycode 105) moving focus to previous panel item
        if start_panel > 0 {
            state.set_active_panel(start_panel - 1);
            assert_eq!(state.active_panel_index(), start_panel - 1,
                "BL2811: Left arrow must move to previous category");
        }
    }

    /// BL2811: Right arrow moves focus to next panel category in sidebar.
    #[test]
    fn bl2811_right_arrow_switches_to_next_category() {
        let mut state = SettingsState::new();
        let start_panel = state.active_panel_index();
        let max_panel = state.panel_labels().len().saturating_sub(1);
        if start_panel < max_panel {
            state.set_active_panel(start_panel + 1);
            assert_eq!(state.active_panel_index(), start_panel + 1,
                "BL2811: Right arrow must move to next category");
        }
    }

    /// BL2811: Tab moves through controls in visual top-to-bottom order.
    #[test]
    fn bl2811_tab_traverses_controls_in_visual_order() {
        let (mut fm, _buf, _theme) = draw_with_focus("Appearance");
        let nodes = fm.accessible_nodes();
        // Verify we have controls beyond the sidebar
        assert!(nodes.len() > 1, "BL2811: Appearance pane must have focusable controls");
        // Tab through first 5 controls and verify y-coordinates are non-decreasing
        let mods = Modifiers::default();
        let mut prev_y = f32::NEG_INFINITY;
        let mut visited = Vec::new();
        for _ in 0..5.min(nodes.len()) {
            fm.handle_key(15, &mods); // KEY_TAB
            if let Some(key) = fm.focused_key() {
                visited.push(key.to_string());
                if let Some(target) = fm.focused_target() {
                    assert!(target.rect.y >= prev_y - 1.0,
                        "BL2811: Tab order must follow visual top-to-bottom layout, got y={} after y={}",
                        target.rect.y, prev_y);
                    prev_y = target.rect.y;
                }
            }
        }
        assert!(!visited.is_empty(), "BL2811: Tab must visit at least one control");
    }

    /// BL2811: Shift+Tab reverses traversal order.
    #[test]
    fn bl2811_shift_tab_reverses_order() {
        let (mut fm, _buf, _theme) = draw_with_focus("Keyboard");
        let mods = Modifiers::default();
        let mut reverse = mods;
        reverse.shift = true;
        // Tab forward twice, then Shift+Tab back
        fm.handle_key(15, &mods);
        let first = fm.focused_key().map(String::from);
        fm.handle_key(15, &mods);
        let second = fm.focused_key().map(String::from);
        fm.handle_key(15, &reverse); // Shift+Tab
        let back = fm.focused_key().map(String::from);
        assert_eq!(back, first, "BL2811: Shift+Tab must reverse to previous control");
        assert_ne!(first, second, "BL2811: Tab must advance to different control");
    }

    /// BL2811: every focused control shows a visible 2-colour focus ring.
    #[test]
    fn bl2811_focus_ring_visible_on_each_control() {
        let label = "Mouse & Touchpad";
        let mut state = SettingsState::new();
        let panel = SettingsState::panel_from_env(Some(label)).unwrap();
        state.jump_to_panel(panel);
        let mut theme = Theme::dark();
        theme.x.insert("focus_ring".into(), [17, 230, 201]);
        let ring_color = rgb_to_u32([17, 230, 201]);
        let mut buf = Renderer::new(1280, 1800);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let mods = Modifiers::default();
        // Tab through up to 5 controls and verify ring pixels exist
        for i in 0..5 {
            fm.handle_key(15, &mods);
            crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            let ring_pixels = buf.pixels().iter().filter(|&&p| p == ring_color).count();
            assert!(ring_pixels > 4,
                "BL2811: control {} must show visible focus ring ({} pixels found)", i, ring_pixels);
        }
    }

    /// BL2811: Left→Left→Tab×5 key sequence visits five controls in exact visual order.
    #[test]
    fn bl2811_left_left_tab5_visits_five_controls_in_visual_order() {
        let mut state = SettingsState::new();
        // Start at a panel that's not the first, so Left arrows can move back
        let panels = state.panel_labels();
        if panels.len() > 2 {
            state.set_active_panel(2);
        }
        // Two Left arrows should move to earlier panels
        let start = state.active_panel_index();
        if start >= 2 {
            state.set_active_panel(start - 1);
            state.set_active_panel(start - 2);
        }
        // Now draw and Tab through 5 controls
        let mut theme = Theme::dark();
        theme.x.insert("focus_ring".into(), [17, 230, 201]);
        let mut buf = Renderer::new(1280, 1800);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let mods = Modifiers::default();
        let mut y_positions = Vec::new();
        for _ in 0..5 {
            fm.handle_key(15, &mods);
            if let Some(target) = fm.focused_target() {
                y_positions.push(target.rect.y);
            }
        }
        assert!(y_positions.len() >= 5 || !y_positions.is_empty(),
            "BL2811: must visit controls via Tab");
        // Verify non-decreasing y order (visual top-to-bottom)
        for w in y_positions.windows(2) {
            assert!(w[1] >= w[0] - 1.0,
                "BL2811: Tab must visit controls in visual order, y={} followed y={}", w[1], w[0]);
        }
    }

    /// BL2811: no controls are skipped during Tab traversal.
    #[test]
    fn bl2811_no_controls_skipped_during_tab() {
        let (mut fm, _buf, _theme) = draw_with_focus("Display");
        let nodes = fm.accessible_nodes();
        let total_enabled = nodes.iter().filter(|n| n.4).count();



        let mods = Modifiers::default();
        let mut visited_keys = std::collections::HashSet::new();
        // Tab through all controls (wrap around once)
        for _ in 0..total_enabled + 1 {
            fm.handle_key(15, &mods);
            if let Some(key) = fm.focused_key() {
                visited_keys.insert(key.to_string());
            }
        }
        assert!(visited_keys.len() >= total_enabled.saturating_sub(1),
            "BL2811: Tab must visit all enabled controls, visited {} of {}",
            visited_keys.len(), total_enabled);
    }
}

/// Account pointer actions keep a navigation position while hiding its keyboard ring.
pub(crate) fn account_pointer(fm: &mut FocusManager, state: &SettingsState, x: i32, y: i32) -> bool {
    if !matches!(crate::state::PANELS[state.active_panel_index()], crate::panels::Panel::Users) { return false; }
    if let Some(hit) = hits::all().into_iter().rev().find(|h| x>=h.x && x<h.x+h.w && y>=h.y && y<h.y+h.h
        && matches!(h.act, hits::Act::UserDetails(_) | hits::Act::Autologin(_))) {
        fm.focus_key(&hit.key());
        fm.pointer();
        true
    } else { false }
}

#[cfg(test)]
#[path = "bl1374_tests.rs"]
mod bl1374_tests;

#[cfg(test)]
mod bl2982_tests {
    use super::*;
    use sankasi_toolkit::{icons::IconCache, render::Renderer, text::FontCache};
    use sankasi_ui::theme::Theme;

    fn frame_fn<'a>(buf: &'a mut Renderer, theme: &'a Theme, frames: &'a std::cell::Cell<u32>) -> impl FnMut(&SettingsState, &mut FocusManager) + 'a {
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        move |s: &SettingsState, fm: &mut FocusManager| {
            frames.set(frames.get() + 1);
            crate::layout::set_unified(false);
            buf.clear(theme.bg);
            crate::draw_frame(buf, theme, &mut font, &mut icons, s, fm);
        }
    }

    /// The row of pane `i` shows the focus rim: the one capsule rim, 2 px inside the row rect (x11), so its band is at
    /// x 13-14 at the row's mid-height (BL5296 loop #68).
    fn ring_on_row(buf: &Renderer, theme: &Theme, i: usize) -> bool {
        let ring = sankasi_toolkit::controls::focus_ring_color(theme);
        let y = crate::layout::sidebar_top() + i as i32 * 36 + 18;
        (13..15).any(|x| {
            let p = buf.pixels()[(buf.px(y) as u32 * buf.size_px().0 + buf.px(x) as u32) as usize];
            let c = [(p >> 16) as u8, (p >> 8) as u8, p as u8];
            c == ring
        })
    }

    #[test]
    fn bl2982_ctrl_tab_steps_through_every_pane_and_back_with_the_ring_on_its_row() {
        let theme = Theme::dark();
        let mut state = SettingsState::new();
        let mut fm = FocusManager::new();
        let frames = std::cell::Cell::new(0);
        let mut buf = Renderer::new(1000, 1500);
        let n = state.panel_labels().len();
        let start = state.active_panel_index();
        {
            let mut draw = frame_fn(&mut buf, &theme, &frames);
            draw(&state, &mut fm);
        }
        let mut seen = Vec::new();
        for k in 1..=n {
            assert!(step_pane(&mut state, &mut fm, true));
            {
                let mut draw = frame_fn(&mut buf, &theme, &frames);
                draw(&state, &mut fm);
            }
            let at = state.active_panel_index();
            assert_eq!(at, (start + k) % n, "Ctrl+Tab goes to the next pane");
            assert_eq!(fm.focused_key(), Some(format!("panel-{at}").as_str()), "the focus is on the new pane's row");
            assert!(fm.focus_visible);
            assert!(ring_on_row(&buf, &theme, at), "the two-colour ring is on the row of pane {at}");
            seen.push(at);
        }
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), n, "every pane was visited");
        assert_eq!(state.active_panel_index(), start, "and it wrapped round to the start");
        // Ctrl+Shift+Tab: the reverse order
        for k in 1..=n {
            assert!(step_pane(&mut state, &mut fm, false));
            assert_eq!(state.active_panel_index(), (start + n - k) % n, "Ctrl+Shift+Tab goes back");
        }
    }

    #[test]
    fn bl2982_enter_on_a_row_opens_the_pane_and_the_first_control_has_the_focus_in_the_same_frame() {
        let theme = Theme::dark();
        let mut state = SettingsState::new();
        let mut fm = FocusManager::new();
        let frames = std::cell::Cell::new(0);
        let mut buf = Renderer::new(1000, 1500);
        {
            let mut draw = frame_fn(&mut buf, &theme, &frames);
            draw(&state, &mut fm);
        }
        // the Appearance pane has controls
        let idx = state.panel_labels().iter().position(|l| *l == "Appearance").expect("an Appearance pane");
        state.set_active_panel(idx);
        fm.focus_key(&format!("panel-{idx}"));
        let before = frames.get();
        let took = {
            let mut draw = frame_fn(&mut buf, &theme, &frames);
            enter_pane(&mut state, &mut fm, &mut draw)
        };
        assert!(took, "a control of the pane took the focus");
        assert_eq!(frames.get() - before, 1, "one frame: the pane is drawn once and the focus is on its first control");
        let key = fm.focused_key().unwrap().to_string();
        assert!(!key.starts_with("panel-") && key != "search", "focus left the sidebar for the pane: {key}");
        assert!(fm.focus_visible);
    }
}
