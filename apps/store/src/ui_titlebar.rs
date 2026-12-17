//! The unified title row (BL929): the first 28 px of the Store's surface. The compositor draws only its three round buttons over the
//! corner `Buttons` names; everything else in the row is the Store's: the sidebar's glass carried up behind the app name, the window's
//! surface behind the current view's name. There is no separate header row below it.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::titlebar::{self, Buttons, Side};
use sankasi_toolkit::titlebar_toolbar::{self as tb, Kind, Spec};
use sankasi_ui::theme::Theme;

use crate::state::{StoreState, Tab};

/// Height of the row in logical px.
pub const TITLE_H: i32 = 28;

/// The view's name in the row.
pub fn view_name(tab: Tab) -> &'static str {
    match tab {
        Tab::Browse | Tab::Categories => "Discover",
        Tab::AppPage => "App",
        Tab::Updates => "Updates",
        Tab::Installed => "Installed",
    }
}

/// BL2018: the app's name in the window chrome: none. The shell supplies the app's identity (look-and-feel no-app-name rule); the window's
/// accessible name stays "App Store" (`crate::WINDOW_TITLE`) and the row names only the section.
pub const CHROME_APP_NAME: &str = "";

/// Where the app name and the view name start (x), clear of the buttons: `(app_x, view_x)`.
pub fn text_origins(b: Buttons) -> (i32, i32) {
    let side = crate::browse_model::SIDEBAR_W;
    let app_x = match b.side {
        Side::Left => b.inset as i32 + 8,
        Side::Right => 16,
    };
    (app_x.min(side - 60), crate::browse_model::content_x())
}

/// A page action on the right of the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Refresh,
    /// BL1959: the repositories window moved here from the footer (Ctrl+R opens it too).
    Repositories,
    /// BL5598: "Show system components" (the Advanced setting) lives in the Store's title row menu, not on the clean Discover home.
    SystemApps,
    UpdateAll,
}

/// The actions the row offers and their rects (x, y, w, h), right-aligned and clear of the buttons: Refresh on every page, Update all on
/// the Updates page while the page offers it.
pub fn actions(state: &StoreState, width: u32, b: Buttons) -> Vec<(Action, (i32, i32, i32, i32))> {
    let (_, right_pad) = sankasi_toolkit::titlebar::content_pads(b, 12);
    let mut x = width as i32 - right_pad as i32;
    let mut out = Vec::new();
    let mut want = vec![(Action::Refresh, 64), (Action::Repositories, 96)];
    // BL5598: the system-apps toggle needs room: below 960 px it would crowd the view name and the last-updated text, so it is offered from there
    if width >= 960 {
        want.push((Action::SystemApps, 128));
    }
    if state.active_tab == Tab::Updates {
        want.push((Action::UpdateAll, 84));
    }
    for (a, w) in want {
        x -= w;
        out.push((a, (x, 3, w, TITLE_H - 6)));
        x -= 6;
    }
    out
}

/// BL1959: the x where the last-updated text ends: just left of the actions' group, which it belongs to.
pub fn last_updated_right(state: &StoreState, width: u32, b: Buttons) -> i32 {
    actions(state, width, b).last().map(|(_, (x, ..))| *x - 10).unwrap_or(width as i32 - 12)
}

/// The action under a point of the row (surface coordinates), if any.
pub fn action_at(state: &StoreState, width: u32, b: Buttons, x: i32, y: i32) -> Option<Action> {
    actions(state, width, b).into_iter().find(|(_, r)| crate::browse_model::in_rect(*r, x, y)).map(|(a, _)| a)
}

thread_local! {
    /// BL9958: the side the compositor's buttons stand on (set from the window's `buttons` event).
    static BUTTONS_SIDE: std::cell::Cell<Side> = const { std::cell::Cell::new(Side::Left) };
    /// BL9958: the row laid out by the last frame (empty before the first one).
    static ROW: std::cell::RefCell<Option<Row>> = const { std::cell::RefCell::new(None) };
}

/// BL9958 (owner/unified-titlebar-toolbar): a row item placed by the toolkit's component: one of the page actions, or the
/// view's name (text: a press on it is not a control).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemId {
    Action(Action),
    ViewName,
}

/// BL9958: a laid-out row: the items in order (id, x, width) and the content rectangle (x, w) clear of the traffic lights.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub items: Vec<(ItemId, i32, u32)>,
    pub content: (i32, u32),
}

/// BL9958: what a press at (x, y) of the row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// On the compositor's round buttons: not the app's.
    Buttons,
    /// On one of the page actions.
    Action(Action),
    /// On the view's name (text): the app moves the window.
    Move,
    /// Outside the row.
    Outside,
}

/// BL9958: the buttons the row is laid out against: the side the compositor said, the room kept clear of the traffic
/// lights, the 28 px row.
fn buttons() -> Buttons {
    Buttons { side: BUTTONS_SIDE.with(|c| c.get()), inset: 72, row_height: TITLE_H as u32 }
}

/// BL9958: the compositor said the round buttons stand at `side`.
pub fn set_buttons_side(side: Side) {
    BUTTONS_SIDE.with(|c| c.set(side));
}

/// BL9958: lay the row out by the component (kept for the presses of this frame) and return it: the view's name, then
/// the page actions, each 8 px apart clear of the traffic lights; an item that does not fit is dropped.
pub fn layout_row(state: &StoreState, width: u32, name_w: u32) -> Row {
    let (b, width) = (buttons(), width);
    let (view_x, _) = text_origins(b);
    let mut specs: Vec<Spec> = Vec::new();
    let mut ids: Vec<ItemId> = Vec::new();
    if name_w > 0 && view_x >= b.inset as i32 {
        specs.push(Spec { id: ids.len() as u32, kind: Kind::Text, width: name_w });
        ids.push(ItemId::ViewName);
    }
    for (a, (_, _, w, _)) in actions(state, width, b).iter() {
        specs.push(Spec { id: ids.len() as u32, kind: Kind::Control, width: (*w).max(0) as u32 });
        ids.push(ItemId::Action(*a));
    }
    let row = tb::layout(b, width, &specs);
    let placed: Vec<(ItemId, i32, u32)> = row
        .items
        .iter()
        .filter_map(|it| ids.get(it.id as usize).map(|id| (*id, it.rect.0, it.rect.2)))
        .collect();
    let out = Row { items: placed, content: (row.content.0, row.content.2) };
    ROW.with(|r| *r.borrow_mut() = Some(out.clone()));
    out
}

/// BL9958: what a press at (x, y) of the row does: the last laid-out row's answer (the component's item under the
/// pointer: an action, or the name or an empty part, which moves the window), the compositor's buttons, or a miss.
pub fn row_press(state: &StoreState, width: u32, x: i32, y: i32) -> Press {
    let b = buttons();
    if y < 0 || y >= b.row_height as i32 {
        return Press::Outside;
    }
    if titlebar::on_buttons(b, width, x, y) {
        return Press::Buttons;
    }
    match ROW.with(|r| r.borrow().clone()) {
        Some(row) => match row.items.iter().find(|(_, ix, iw)| x >= *ix && x < *ix + *iw as i32) {
            Some((ItemId::Action(a), _, _)) => Press::Action(*a),
            _ => Press::Move,
        },
        // No row laid out yet (before the first frame): the painted rects answer the action under the pointer.
        None => match action_at(state, width, b, x, y) {
            Some(a) => Press::Action(a),
            None => Press::Move,
        },
    }
}

/// BL9958: whether the row may take a window move at (x, y): the view's name, an empty part of it, never the traffic
/// lights or a page action.
pub fn draggable(state: &StoreState, width: u32, x: i32, y: i32) -> bool {
    row_press(state, width, x, y) == Press::Move
}

/// BL9958: the row laid out by the last frame (empty before the first one).
pub fn last_row() -> Row {
    ROW.with(|r| r.borrow().clone().unwrap_or_default())
}

/// Draw the row into the top `TITLE_H` px of `full`.
pub fn draw(full: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &StoreState, b: Buttons) {
    let (w, _) = full.size();
    // BL9037 (loop 66: "the dark header breaks the shared glass language"): in the glass frame the row is the root key like the page below it (alpha 0,
    // so the compositor's frost and the wallpaper hue show through it), not an opaque charcoal strip
    let bg = sankasi_toolkit::window_focus::glass_key().unwrap_or_else(|| theme.token("panel").unwrap_or(theme.panel));
    full.fill_rect(0, 0, w, TITLE_H as u32, bg);
    // the sidebar's glass continues up behind the buttons; its hairline ends at the row's bottom edge
    crate::design::glass_sidebar(full, theme, 0, 0, crate::browse_model::SIDEBAR_W as u32, TITLE_H as u32);
    let (app_x, view_x) = text_origins(b);
    // BL2018: no app name here (the shell shows who this is); only the section
    if !CHROME_APP_NAME.is_empty() {
        sankasi_toolkit::text::draw_text_baseline(full, font, app_x, 19, CHROME_APP_NAME, theme.mut_);
    }
    let name = view_name(state.active_tab);
    let name_w = font.measure(name).ceil() as u32;
    // BL9958: the row (the view's name and the page actions) laid out by the toolkit's title bar + toolbar component,
    // clear of the traffic lights and 8 px apart, for this frame's presses (row_press).
    layout_row(state, w, name_w);
    sankasi_toolkit::text::draw_text_baseline(full, font, view_x, 19, name, theme.fg);
    // the last-updated text is part of the Refresh group, on its left
    let updated = state.last_updated_label();
    let uw = font.measure(&updated).ceil() as i32;
    sankasi_toolkit::text::draw_text_baseline(full, font, last_updated_right(state, w, b) - uw, 19, &updated, theme.mut_);
    // page actions on the right: quiet pills with their label centred
    let busy = state.update_all_progress.is_some() || state.updating.is_some();
    for (a, (x, y, aw, ah)) in actions(state, w, b) {
        let (label, on) = match a {
            Action::Refresh => (if state.catalog_status.refreshing { "\u{2026}" } else { "Refresh" }, !state.catalog_status.refreshing),
            Action::Repositories => ("Repositories", true),
            Action::SystemApps => (if state.show_advanced { "Hide system apps" } else { "Show system apps" }, true),
            Action::UpdateAll => ("Update all", !busy && !state.updates.is_empty()),
        };
        crate::design::blend_rounded(full, x, y, aw, ah, 6.0, theme.line, 0.55);
        let tw = font.measure(label) as i32;
        let col = if on { theme.fg } else { theme.mut_ };
        sankasi_toolkit::text::draw_text_baseline(full, font, x + (aw - tw) / 2, 19, label, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL9958 (owner/unified-titlebar-toolbar): the row is the toolkit's title bar + toolbar component's: the view's name
    /// and the page actions are its items, clear of the traffic lights and 8 px apart; a press is one of the page actions,
    /// a window move (the name or an empty part), the compositor's buttons, or a miss.
    #[test]
    fn bl9958_the_row_is_the_toolkit_component_s_items_after_the_traffic_lights() {
        let state = StoreState::new();
        let (w, _) = (1200u32, 800u32);
        let row = layout_row(&state, w, 80);
        let acts = actions(&state, w, Buttons::default());
        let ids: Vec<ItemId> = row.items.iter().map(|(id, ..)| *id).collect();
        assert_eq!(ids.first(), Some(&ItemId::ViewName), "the view's name is the first item");
        for (a, _) in &acts {
            assert!(ids.contains(&ItemId::Action(*a)), "{a:?} is an item of the row: {ids:?}");
        }
        for (id, x, width) in &row.items {
            assert!(*x >= row.content.0, "{id:?} at {x} is under the traffic lights");
            assert!(*x + *width as i32 <= w as i32, "{id:?} is inside the window");
            assert!(*width > 0 || *id == ItemId::ViewName, "{id:?} has a width");
        }
        assert_eq!(row.content.0, 72, "the content starts after the traffic lights");
    }

    #[test]
    fn bl9958_a_press_is_a_page_action_a_window_move_the_compositors_buttons_or_a_miss() {
        let state = StoreState::new();
        let (w, _) = (1200u32, 800u32);
        let row = layout_row(&state, w, 80);
        let refresh = row.items.iter().find(|(id, ..)| *id == ItemId::Action(Action::Refresh)).expect("Refresh is placed");
        let (cx, cw) = row.content;
        assert_eq!(row_press(&state, w, refresh.1 + refresh.2 as i32 / 2, 14), Press::Action(Action::Refresh));
        assert!(!draggable(&state, w, refresh.1 + refresh.2 as i32 / 2, 14), "a page action is not a drag area");
        // the view's name is text: a press on it moves the window
        let name = row.items.iter().find(|(id, ..)| *id == ItemId::ViewName).unwrap();
        assert_eq!(row_press(&state, w, name.1 + 2, 14), Press::Move);
        // an empty part of the row moves the window
        let free = (cx..cx + cw as i32).find(|x| !row.items.iter().any(|(_, ix, iw)| *x >= *ix && *x < *ix + *iw as i32));
        if let Some(x) = free {
            assert_eq!(row_press(&state, w, x, 14), Press::Move);
        }
        assert_eq!(row_press(&state, w, 20, 14), Press::Buttons, "over the traffic lights");
        assert_eq!(row_press(&state, w, 600, TITLE_H as i32), Press::Outside, "below the row");
    }

    #[test]
    fn text_clears_the_buttons_on_either_side() {
        let (a, v) = text_origins(Buttons::default());
        assert!(a >= 72 && v > a);
        let (a, _) = text_origins(Buttons { side: Side::Right, inset: 72, row_height: 28 });
        assert!(a < 72, "buttons on the right leave the left free");
    }

    #[test]
    fn the_row_is_drawn_and_leaves_the_button_corner_clear() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = StoreState::new();
        let mut r = Renderer::new(1200, 828);
        r.clear([1, 2, 3]);
        draw(&mut r, &theme, &mut font, &state, Buttons::default());
        let px = |x: usize, y: usize| r.pixels()[y * 1200 + x] & 0xFFFFFF;
        // below the row nothing was touched
        assert_eq!(px(600, 40), 0x010203);
        // inside the row: the view name is drawn (some pixel differs from the row's plain surface)
        let plain = px(900, 14);
        let drawn = (200..400).any(|x| px(x, 14) != plain || px(x, 19) != plain);
        assert!(drawn, "the view's name is in the row");
        let acts = actions(&state, 1200, Buttons::default());
        assert_eq!(acts.iter().filter(|(a, _)| *a == Action::Refresh).count(), 1, "one Refresh");
        assert_eq!(acts.len(), 3, "Refresh, Repositories and the system-apps toggle off the Updates page");
        let (x, y, w, h) = acts.iter().find(|(a, _)| *a == Action::Refresh).unwrap().1;
        assert!(x + w <= 1200 - 12 && y + h <= TITLE_H);
        assert_eq!(action_at(&state, 1200, Buttons::default(), x + 3, y + 3), Some(Action::Refresh));
        assert_eq!(action_at(&state, 1200, Buttons::default(), 100, 14), None);
        // nothing is drawn in the 72 px the compositor's buttons cover (only the sidebar's flat glass)
        let _first = px(5, 14);
        let first = px(36, 14); // (BL5597: the glass sidebar edge at x 0..2 is not text)
        assert!((2..72).all(|x| px(x, 14) == first), "the button corner holds no text");
    }

    /// BL5598: "Show system components" (Advanced) lives in the title row's actions, not on the home: a pill beside Repositories whose label follows the
    /// setting, whose rect does not overlap the other actions or the last-updated text, at 1280 and 1920.
    #[test]
    fn bl5598_the_system_apps_toggle_is_a_title_row_action() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        for w in [1280u32, 1920] {
            let mut state = StoreState::new();
            let acts = actions(&state, w, Buttons::default());
            let (_, sys) = *acts.iter().find(|(a, _)| *a == Action::SystemApps).expect("the system-apps action is offered");
            assert_eq!(action_at(&state, w, Buttons::default(), sys.0 + 4, sys.1 + 4), Some(Action::SystemApps));
            for (i, (_, a)) in acts.iter().enumerate() {
                assert!(a.0 >= 0 && a.0 + a.2 <= w as i32 && a.1 + a.3 <= TITLE_H, "{w}: action {i} is inside the row");
                for (_, b) in acts.iter().skip(i + 1) {
                    assert!(a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0, "{w}: actions do not overlap");
                }
            }
            assert!(last_updated_right(&state, w, Buttons::default()) <= acts.iter().map(|(_, r)| r.0).min().unwrap() - 10 + 1);
            let mut draw_it = |s: &StoreState| {
                let mut r = Renderer::new(w, 60);
                r.clear([1, 2, 3]);
                draw(&mut r, &theme, &mut font, s, Buttons::default());
                r.pixels().to_vec()
            };
            let off = draw_it(&state);
            state.show_advanced = true;
            let on = draw_it(&state);
            let changed = (0..TITLE_H as usize).flat_map(|y| (sys.0 as usize..(sys.0 + sys.2) as usize).map(move |x| (x, y))).filter(|&(x, y)| off[y * w as usize + x] != on[y * w as usize + x]).count();
            assert!(changed > 20, "{w}: the pill's label follows the setting ({changed} px differ)");
        }
    }
}
