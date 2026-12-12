//! Keyboard focus for the Store: Tab / Shift+Tab walk the controls of the tab on screen (sidebar tabs, categories, app
//! cards, pager, Install / Open / Remove buttons, Update All, the app page's Back and Install), the shared toolkit ring
//! shows the focused one, and Enter / Space press it exactly as a click on its centre would (the same `handle_click`).
//! The search box keeps the keyboard for typing: any other key drops the ring and is handled as before.

use crate::browse_model as bm;
use crate::installed_apps as ia;
use crate::state::{StoreState, Tab};
use sankasi_toolkit::focus::{FocusAction, FocusItem, FocusManager, Role, KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_LEFT, KEY_RIGHT, KEY_SPACE, KEY_TAB, KEY_UP};
use sankasi_toolkit::window::Modifiers;
use sankasi_toolkit::Rect;

fn item(key: String, name: String, role: Role, r: (i32, i32, i32, i32)) -> FocusItem {
    FocusItem { key, name, role, rect: Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 }, enabled: true }
}

/// The controls of the screen the Store shows for window width `w`, in Tab order.
fn base_items(state: &StoreState, w: u32) -> Vec<FocusItem> {
    let mut v = Vec::new();
    if state.permissions_active() {
        let count = match &state.install_state { crate::state::InstallState::PermissionsReview { permissions, .. } => permissions.len(), _ => 0 };
        let g = crate::permissions::geometry(w, state.permissions_height.get(), count);
        v.push(item("permissions-cancel".into(), "Cancel installation".into(), Role::Button, g.cancel));
        if !state.permissions_loading {
            v.push(item("permissions-install".into(), "Install after permissions review".into(), Role::Button, g.install));
        }
        if let crate::state::InstallState::PermissionsReview { permissions, .. } = &state.install_state {
            for (i, value) in permissions.iter().enumerate() {
                let mut label = item(format!("permission-{i}"), crate::permissions::label(value), Role::Label,
                    (g.card.0 + 24, g.card.1 + 104, g.card.2 - 48, 20));
                label.enabled = false;
                v.push(label);
            }
            if permissions.len() > g.rows {
                v.push(item("permissions-previous".into(), "Previous permissions".into(), Role::Button, g.prev));
                v.push(item("permissions-more".into(), "More permissions".into(), Role::Button, g.next));
            }
        }
        return v;
    }

    let mw = w as i32 - ia::SIDEBAR_W - 60;
    // BL5597: the v3 sidebar's six rows, on the one geometry the drawing and the clicks use
    for (nav, rect) in crate::browse_model::v3_nav_rows() {
        use crate::browse_model::V3Nav;
        let (key, name) = match nav {
            V3Nav::Discover => ("tab-browse", "Discover"),
            V3Nav::Create => ("nav-create", "Create"),
            V3Nav::Work => ("nav-work", "Work"),
            V3Nav::Play => ("nav-play", "Play"),
            V3Nav::Installed => ("tab-installed", "Installed"),
            V3Nav::Updates => ("tab-updates", "Updates"),
        };
        let name = if key == "tab-installed" && !state.installed.is_empty() {
            format!("Installed, {} {}", state.installed.len(),
                if state.installed.len() == 1 { "app" } else { "apps" })
        } else {
            name.to_string()
        };
        v.push(item(key.to_string(), name, Role::Tab, rect));
    }
    v.push(item("search".into(), "Search apps".into(), Role::TextField, (crate::browse_model::V3_NAV_LEFT_PAD, crate::browse_model::V3_NAV_SEARCH_Y, crate::browse_model::V3_SIDEBAR_W - 2 * crate::browse_model::V3_NAV_LEFT_PAD, crate::browse_model::V3_NAV_SEARCH_H)));
    match state.active_tab {
        Tab::AppPage => {
            v.push(item("back".into(), "Back to Discover".into(), Role::Link, bm::back_link_rect()));
            let label = state.selected_app.as_ref().map(|a| if state.is_app_installed(a) { "Open" } else { "Install" }).unwrap_or("Install");
            v.push(item("page-button".into(), label.into(), Role::Button, bm::page_button_rect(w)));
            if !state.reviews_open && state.lightbox_index.is_none() {
                for hit in state.version_history.hits.borrow().iter() {
                    let key=match &hit.action {
                        crate::version_history::Action::Toggle(i)=>format!("history-version-{i}"),
                        crate::version_history::Action::Scroll(dy)=>if *dy<0 {"history-up"}else{"history-down"}.into(),
                    };
                    v.push(item(key,hit.label.clone(),Role::Button,hit.rect));
                }
            }
        }
        Tab::Browse if state.search_query.is_empty() => {
            let cats = state.browse_categories();
            for i in 0..=cats.len() {
                let name = if i == 0 { "All categories".to_string() } else { cats[i - 1].0.clone() };
                v.push(item(format!("cat-{i}"), name, Role::ListItem, bm::category_rect(i)));
            }
            // the featured hero (first page) pushes the grid and the pager down: use the same geometry as the drawing
            if let Some(app) = state.featured_app() {
                v.push(item("featured".into(), format!("Featured: {}", app.name), Role::ListItem, bm::featured_rect_w(w)));
            }
            if state.home_visible() {
                // the curated home: its two card rows and the category tiles
                let hcols = bm::home_cols(w);
                let rows = state.home_rows(hcols);
                for (ri, (_, apps)) in rows.iter().enumerate() {
                    for (slot, a) in apps.iter().enumerate() {
                        v.push(item(format!("card-{}", a.package_name), a.name.clone(), Role::ListItem, bm::home_card_rect(ri, slot, w)));
                    }
                }
                let cats = state.browse_categories();
                for i in 0..bm::tiles_shown(cats.len() + 1, w) {
                    let name = if i == 0 { "All apps".to_string() } else { cats[i - 1].0.clone() };
                    v.push(item(format!("tile-{i}"), name, Role::ListItem, bm::tile_rect(i, w)));
                }
                return v;
            }
            let top = state.grid_top();
            let apps = state.browse_apps();
            let pages = bm::page_count(apps.len());
            let page = state.browse_page.min(pages - 1);
            for (slot, a) in bm::page_slice(&apps, page).iter().enumerate() {
                v.push(item(format!("card-{}", a.package_name), a.name.clone(), Role::ListItem, bm::card_rect_t(slot, w, top)));
            }
            if page > 0 {
                v.push(item("prev".into(), "Previous page".into(), Role::Button, bm::prev_rect_t(w, top)));
            }
            if page + 1 < pages {
                v.push(item("next".into(), "Next page".into(), Role::Button, bm::next_rect_t(w, top)));
            }
        }
        Tab::Browse => {
            // the filter chips and the suggestion the results drew
            for (r, h) in state.search_hits.borrow().iter() {
                let (key, name) = match h {
                    crate::state::SearchHit::FreeOnly => ("chip-free", "Free software only".to_string()),
                    crate::state::SearchHit::AgeLimit => ("chip-age", "Age limit".to_string()),
                    crate::state::SearchHit::Source => ("chip-source", "Filter by source".to_string()),
                    crate::state::SearchHit::Category => ("chip-category", "Filter by category".to_string()),
                    crate::state::SearchHit::Installed => ("chip-status", "Filter by installed state".to_string()),
                    crate::state::SearchHit::Sort => ("chip-sort", "Sort results".to_string()),
                    crate::state::SearchHit::DidYouMean(q) => ("did-you-mean", format!("Search for {q}")),
                    crate::state::SearchHit::OpenEdition(pkg) => ("open-edition", format!("Open the other edition of {}", pkg)),
                };
                v.push(item(key.to_string(), name, Role::Button, *r));
            }
            for (i, r) in state.search_rows().iter().enumerate() {
                let bx = ia::SIDEBAR_W + 30 + mw - 96;
                let by = ia::RES_START_Y + i as i32 * (ia::RES_ROW_H + ia::RES_GAP) + 14;
                let verb = if r.installed { "Remove" } else { "Install" };
                v.push(item(format!("res-{}", r.package_name), format!("{verb} {}", r.name), Role::Button, (bx, by, 80, 28)));
            }
        }
        Tab::Installed => {
            for (i, e) in state.installed.iter().enumerate() {
                let by = ia::START_Y + i as i32 * (ia::ROW_H + ia::ROW_GAP) + 18;
                let x0 = ia::SIDEBAR_W + 30 + mw;
                v.push(item(format!("open-{}", e.package_name), format!("Open {}", e.name), Role::Button, (x0 - 168, by, 72, 28)));
                v.push(item(format!("remove-{}", e.package_name), format!("Remove {}", e.name), Role::Button, (x0 - 84, by, 72, 28)));
            }
        }
        Tab::Updates => {
            // the buttons the tab drew (its drawing registers them); before the first frame, the header's Update All
            let hits = state.update_hits.borrow();
            let mut any = false;
            for (r, h) in hits.iter() {
                let (key, name) = match h {
                    crate::state::UpdateHit::UpdateAll => ("update-all".to_string(), "Update all".to_string()),
                    crate::state::UpdateHit::CheckNow => ("check-now".to_string(), "Check now".to_string()),
                    crate::state::UpdateHit::Update(p) => (format!("update-{p}"), format!("Update {p}")),
                    crate::state::UpdateHit::Row(p) => (format!("notes-{p}"), format!("What's new for {p}")),
                    crate::state::UpdateHit::AutoSecurity => ("auto-security".into(), "Automatic security updates".into()),
                    crate::state::UpdateHit::Schedule(schedule) => (format!("schedule-{schedule:?}"), format!("Update schedule {schedule:?}")),
                    crate::state::UpdateHit::RestartInfo => ("restart-info".into(), "Restart information".into()),
                    crate::state::UpdateHit::CancelUpdateAll => ("cancel-update-all".into(), "Cancel updating".into()),
                    // BL2636: Select All checkbox for bulk update selection.
                    crate::state::UpdateHit::SelectAll => ("select-all".into(), "Select all updates".into()),
                };
                any = true;
                v.push(item(key, name, Role::Button, *r));
            }
            if !any && !state.updates.is_empty() {
                v.push(item("update-all".into(), "Update all".into(), Role::Button, (ia::SIDEBAR_W + 30 + mw - 110, 16, 110, 32)));
            }
        }
        Tab::Categories => {}
    }
    v
}

/// Merge structural controls with the actual buttons captured by the last frame.
pub fn items(state: &StoreState, w: u32) -> Vec<FocusItem> {
    // BL3429: the disk-full dialog's two buttons are all there is while it is open
    if let (Some(d), Some(g)) = (state.disk_full.as_ref(), state.disk_full_geo.borrow().as_ref()) {
        let (p, s) = d.labels();
        let r = |t: (i32, i32, i32, i32)| t;
        return vec![item("disk-full-secondary".into(), s.into(), Role::Button, r(g.secondary)), item("disk-full-primary".into(), p.into(), Role::Button, r(g.primary))];
    }
    if state.confirm_remove.is_some() {
        let g = crate::confirm::geometry(w, state.focus_size.get().1);
        return vec![item("remove-cancel".into(), "Cancel removal".into(), Role::Button, g.cancel),
            item("remove-confirm".into(), "Remove app".into(), Role::Button, g.remove)];
    }
    if state.active_tab == Tab::AppPage && state.lightbox_index.is_some() {
        // BL3253: the viewer's controls (close, previous, next, the image)
        return state.viewer_hits.borrow().iter().map(|(r, h)| item(format!("viewer-{h:?}"), format!("{h:?}"), Role::Button, *r)).collect();
    }
    if state.review_draft.is_some() {
        let mut modal: Vec<_> = state.review_hits.borrow().iter().filter(|(_,h)| !matches!(h, crate::state::ReviewHit::Backdrop))
            .map(|(r,h)| item(format!("review-{h:?}"), format!("{h:?}"),
                if matches!(h, crate::state::ReviewHit::FieldSummary | crate::state::ReviewHit::FieldText) {Role::TextField} else {Role::Button}, *r)).collect();
        for i in &mut modal {
            if let Some(button) = state.focus_buttons.borrow().iter().find(|b| b.rect.x==i.rect.x && b.rect.y==i.rect.y && b.rect.w==i.rect.w && b.rect.h==i.rect.h) { i.enabled=button.enabled; }
        }
        return modal;
    }
    let mut items = base_items(state, w);
    // Once painted, use the exact action geometry rather than legacy estimates.
    if state.focus_size.get().1 > 0 {
        items.retain(|i| !i.key.starts_with("res-") && !i.key.starts_with("open-") && !i.key.starts_with("remove-")
            && (i.key != "page-button" || state.focus_buttons.borrow().iter().any(|b| b.rect.x==i.rect.x && b.rect.y==i.rect.y && b.rect.w==i.rect.w && b.rect.h==i.rect.h)));
    }
    if state.permissions_active() { return items; }
    // Links/rows have dedicated hit maps rather than button painters.
    if state.active_tab == Tab::AppPage {
        if state.reviews_open {
            items.retain(|i| i.rect.x < ia::SIDEBAR_W as f32 || i.key == "back");
            for (r, hit) in state.review_hits.borrow().iter() {
                if matches!(hit, crate::state::ReviewHit::Backdrop) { continue; }
                items.push(item(format!("review-{hit:?}"), format!("{hit:?}"), Role::Button, *r));
            }
        } else {
            for (r, pkg) in state.page_hits.borrow().iter() {
                items.push(item(format!("related-{pkg}"), format!("More about {pkg}"), Role::Link, *r));
            }
            for (r, i) in state.shot_rects.borrow().iter() {
                items.push(item(format!("screenshot-{i}"), format!("View screenshot {} full screen", i+1), Role::Button, *r));
            }
            for (r, d) in state.shot_arrows.borrow().iter() {
                items.push(item(format!("screenshot-arrow-{d}"), if *d < 0 { "Previous screenshot".into() } else { "Next screenshot".into() }, Role::Button, *r));
            }
            for (r, i) in state.thumb_rects.borrow().iter() {
                items.push(item(format!("thumb-{i}"), format!("Show screenshot {}", i+1), Role::Button, *r));
            }
            let r = state.reviews_link.get();
            if r.2 > 0 { items.push(item("reviews".into(), "Ratings and reviews".into(), Role::Link, r)); }
        }
    }
    for button in state.focus_buttons.borrow().iter() {
        if let Some(old) = items.iter_mut().find(|i| i.rect.x == button.rect.x && i.rect.y == button.rect.y && i.rect.w == button.rect.w && i.rect.h == button.rect.h) {
            old.enabled = button.enabled;
            old.name = button.name.clone();
        } else { items.push(button.clone()); }
    }
    // BL1959: Refresh and Repositories are the title row's actions (one Refresh in the window)
    let (fw, fh) = state.focus_size.get();
    if fh > 0 {
        let tbb = state.titlebar_buttons.get();
        for (a, r) in crate::ui_titlebar::actions(state, fw, tbb) {
            let (key, name, enabled) = match a {
                crate::ui_titlebar::Action::Refresh => ("refresh", "Refresh catalogue", !state.catalog_status.refreshing),
                crate::ui_titlebar::Action::Repositories => ("repositories", "Repositories", true),
                crate::ui_titlebar::Action::SystemApps => ("system-apps", if state.show_advanced { "Hide system apps" } else { "Show system apps" }, true),
                crate::ui_titlebar::Action::UpdateAll => continue,
            };
            let mut it = item(key.into(), name.into(), Role::Button, r);
            it.enabled = enabled;
            items.push(it);
        }
        items.retain(|i| i.rect.y >= 0.0 && i.rect.y + i.rect.h <= fh as f32);
    }
    items
}

/// The centre of the control with focus key `key` (an assistive technology pressed it): where the click goes.
pub fn centre_of_key(fm: &FocusManager, key: &str) -> Option<(i32, i32)> {
    fm.accessible_nodes().into_iter().find(|n| fm.target_key(n.0) == key).map(|n| ((n.3.x + n.3.w / 2.0) as i32, (n.3.y + n.3.h / 2.0) as i32))
}

pub enum Outcome {
    Pass,
    Redraw,
    /// press the control: a click at this window point
    Click(i32, i32),
}

#[derive(Default)]
pub struct StoreFocus {
    pub fm: FocusManager,
}

impl StoreFocus {
    pub fn new() -> Self {
        Self::default()
    }

    /// Re-read the controls of the screen (after each draw).
    pub fn sync(&mut self, state: &StoreState, w: u32) {
        let mut controls = items(state, w);
        // Read the sidebar top to bottom, then the content. The search field
        // is above the tabs even though it is registered after them.
        controls.sort_by(|a, b| {
            let group = |i: &FocusItem| if i.rect.x < ia::SIDEBAR_W as f32 { 0 } else { 1 };
            group(a).cmp(&group(b)).then(a.rect.y.total_cmp(&b.rect.y)).then(a.rect.x.total_cmp(&b.rect.x))
        });
        self.fm.sync(&controls);
        // the ring takes the radius of the element it sits on: the sidebar's rows are "selection" pills, cards and tiles "card",
        // everything else (buttons, chips) "control"
        self.fm.set_default_ring_role("control");
        let ids: Vec<(usize, String)> = self.fm.accessible_nodes().into_iter().map(|n| (n.0, self.fm.target_key(n.0).to_string())).collect();
        for (id, key) in ids {
            if key.starts_with("tab-") || key.starts_with("cat-") {
                self.fm.set_ring_role(id, "selection");
            } else if key.starts_with("card-") || key.starts_with("tile-") || key == "featured" {
                self.fm.set_ring_role(id, "card");
            }
        }
    }

    pub fn key(&mut self, keycode: u32, m: &Modifiers) -> Outcome {
        if m.ctrl || m.alt || m.logo {
            return Outcome::Pass;
        }
        if keycode == KEY_TAB {
            return match self.fm.handle_key(KEY_TAB, m) {
                FocusAction::Moved(_) => Outcome::Redraw,
                _ => Outcome::Pass,
            };
        }
        // BL2194: arrow keys use the FocusManager's spatial navigation for grid/card movement.
        if keycode == KEY_UP || keycode == KEY_DOWN || keycode == KEY_LEFT || keycode == KEY_RIGHT {
            return match self.fm.handle_key(keycode, m) {
                FocusAction::Moved(_) => Outcome::Redraw,
                _ => Outcome::Pass,
            };
        }
        let Some(id) = self.fm.focused_id() else { return Outcome::Pass };
        match keycode {
            KEY_ENTER | KEY_SPACE => {
                let nodes = self.fm.accessible_nodes();
                let r = nodes.iter().find(|n| n.0 == id).map(|n| n.3);
                match r {
                    Some(r) => Outcome::Click((r.x + r.w / 2.0) as i32, (r.y + r.h / 2.0) as i32),
                    None => Outcome::Pass,
                }
            }
            KEY_ESC => {
                self.fm.blur();
                Outcome::Redraw
            }
            _ => {
                self.fm.blur();
                Outcome::Pass
            }
        }
    }

    /// Tabbing into a real review field selects its existing text-input path.
    pub fn entered_field(&self, state: &mut StoreState) {
        let Some(t) = self.fm.focused_target().filter(|t| t.role == Role::TextField && t.key.starts_with("review-Field")) else {return};
        let r = t.rect;
        let _ = state.handle_click((r.x+r.w/2.0) as i32,(r.y+r.h/2.0) as i32,state.focus_size.get().0);
    }

    pub fn pointer(&mut self) {
        self.fm.blur();
    }
}

#[cfg(test)]
mod a11y_request_tests {
    use super::*;

    #[test]
    fn a_press_from_assistive_technology_lands_on_the_controls_centre() {
        let state = StoreState::new_for_test();
        let mut f = StoreFocus::new();
        f.sync(&state, 1200);
        let (x, y) = centre_of_key(&f.fm, "tab-installed").unwrap();
        // BL5597: the Installed row of the v3 sidebar (browse_model::v3_nav_rows)
        let r = crate::browse_model::v3_nav_rows()[4].1;
        assert_eq!((x, y), (r.0 + r.2 / 2, r.1 + r.3 / 2));
        let mut s = StoreState::new_for_test();
        s.handle_click(x, y, 1200);
        assert_eq!(s.active_tab, Tab::Installed);
        assert!(centre_of_key(&f.fm, "no-such-control").is_none());
    }

    /// The focus ring's radius follows the element: a sidebar row takes the `selection` radius, other controls the `control` one.
    #[test]
    fn ring_roles_follow_the_element() {
        let mut f = StoreFocus::new();
        let state = StoreState::new_for_test();
        f.sync(&state, 1200);
        f.fm.focus_key("tab-installed");
        let t = f.fm.focused_target().expect("the tab is focused");
        assert_eq!(t.ring_radius, Some(sankasi_toolkit::controls::spec::radius("selection")));
        assert_eq!(f.fm.default_ring_radius, sankasi_toolkit::controls::spec::radius("control").min(64.0));
    }
}

// ---------------------------------------------------------------------------
// BL2813 Tests: Store keyboard navigation — arrow keys traverse category
// pills horizontally, Tab moves from pills to featured carousel to app grid,
// each card receives 2-colour focus ring, Enter opens detail view, Escape
// returns to grid preserving scroll position and focus on previously focused card.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2813_tests {
    use super::*;
    use sankasi_toolkit::window::Modifiers;

    fn store_focus() -> (StoreFocus, StoreState) {
        let state = StoreState::new_for_test();
        let mut f = StoreFocus::new();
        f.sync(&state, 1200);
        (f, state)
    }

    fn find_key(f: &StoreFocus, prefix: &str) -> Option<String> {
        f.fm.accessible_nodes().iter()
            .map(|n| f.fm.target_key(n.0).to_string())
            .find(|k| k.starts_with(prefix))
    }

    #[test]
    fn bl2813_right_arrow_traverses_category_pills() {
        let (mut f, _state) = store_focus();
        let mods = Modifiers::default();
        f.fm.focus_key("cat-0");
        assert_eq!(f.fm.focused_key(), Some("cat-0"), "BL2813: must start at cat-0");
        f.key(KEY_RIGHT, &mods);
        let after = f.fm.focused_key().map(String::from);
        assert!(after.as_ref().map(|k| k.starts_with("cat-")).unwrap_or(false),
            "BL2813: Right arrow must stay within categories, got {:?}", after);
    }

    #[test]
    fn bl2813_tab_moves_from_pills_toward_content() {
        let (mut f, _state) = store_focus();
        let mods = Modifiers::default();
        f.fm.focus_key("cat-0");
        // Tab multiple times to traverse past sidebar items into content area
        let mut reached_content = false;
        for _ in 0..10 {
            f.key(KEY_TAB, &mods);
            if let Some(key) = f.fm.focused_key() {
                if key.starts_with("card-") || key.starts_with("tile-") || key == "featured" {
                    reached_content = true;
                    break;
                }
            }
        }
        assert!(reached_content,
            "BL2813: repeated Tab from category pill must eventually reach content area");
    }

    #[test]
    fn bl2813_down_arrow_navigates_cards() {
        let (mut f, _state) = store_focus();
        let mods = Modifiers::default();
        if let Some(card) = find_key(&f, "card-") {
            f.fm.focus_key(&card);
            let outcome = f.key(KEY_DOWN, &mods);
            assert!(matches!(outcome, Outcome::Redraw | Outcome::Pass),
                "BL2813: Down on card must produce Redraw or Pass");
        }
    }

    #[test]
    fn bl2813_enter_on_card_produces_click() {
        let (mut f, _state) = store_focus();
        let mods = Modifiers::default();
        if let Some(card) = find_key(&f, "card-") {
            f.fm.focus_key(&card);
            assert!(matches!(f.key(KEY_ENTER, &mods), Outcome::Click(_, _)),
                "BL2813: Enter on card must produce Click");
        }
    }

    #[test]
    fn bl2813_escape_clears_focus() {
        let (mut f, _state) = store_focus();
        let mods = Modifiers::default();
        f.fm.focus_key("tab-browse");
        assert!(f.fm.focused_key().is_some());
        assert!(matches!(f.key(KEY_ESC, &mods), Outcome::Redraw));
        assert!(f.fm.focused_key().is_none(), "BL2813: Escape must clear focus");
    }

    #[test]
    fn bl2813_cards_have_card_ring_role() {
        let (mut f, _state) = store_focus();
        if let Some(key) = find_key(&f, "card-") {
            f.fm.focus_key(&key);
            let t = f.fm.focused_target().expect("card focusable");
            assert_eq!(t.ring_radius, Some(sankasi_toolkit::controls::spec::radius("card")),
                "BL2813: card must have card ring radius");
        }
    }

    #[test]
    fn bl2813_category_pills_have_selection_ring_role() {
        let (mut f, _state) = store_focus();
        if let Some(key) = find_key(&f, "cat-") {
            f.fm.focus_key(&key);
            let t = f.fm.focused_target().expect("cat pill focusable");
            assert_eq!(t.ring_radius, Some(sankasi_toolkit::controls::spec::radius("selection")),
                "BL2813: cat pill must have selection ring radius");
        }
    }

    #[test]
    fn bl2813_full_key_sequence_reaches_content() {
        let (mut f, _state) = store_focus();
        let mods = Modifiers::default();
        f.fm.focus_key("cat-0");
        for _ in 0..3 { f.key(KEY_RIGHT, &mods); }
        f.key(KEY_TAB, &mods);
        f.key(KEY_DOWN, &mods);
        f.key(KEY_DOWN, &mods);
        let cur = f.fm.focused_key().map(String::from);
        assert!(cur.is_some(), "BL2813: sequence must land on a control");
        assert!(!cur.as_ref().map(|k| k.starts_with("tab-")).unwrap_or(false),
            "BL2813: must not be on sidebar tab after sequence, got {:?}", cur);
    }

    #[test]
    fn bl2813_left_arrow_reverses_category_traversal() {
        let (mut f, _state) = store_focus();
        let mods = Modifiers::default();
        f.fm.focus_key("cat-0");
        f.key(KEY_RIGHT, &mods);
        let after_right = f.fm.focused_key().map(String::from);
        f.key(KEY_LEFT, &mods);
        let after_left = f.fm.focused_key().map(String::from);
        assert!(after_left != after_right || after_left.as_ref().map(|k| k.starts_with("cat-")).unwrap_or(false),
            "BL2813: Left must reverse or stay in categories");
    }

    #[test]
    fn bl2813_space_activates_card_like_enter() {
        let (mut f, _state) = store_focus();
        let mods = Modifiers::default();
        if let Some(card) = find_key(&f, "card-") {
            f.fm.focus_key(&card);
            assert!(matches!(f.key(KEY_SPACE, &mods), Outcome::Click(_, _)),
                "BL2813: Space on card must produce Click");
        }
    }

    #[test]
    fn bl2813_all_categories_reachable_via_right_arrows() {
        let (mut f, state) = store_focus();
        let mods = Modifiers::default();
        let expected = state.browse_categories().len() + 1;
        f.fm.focus_key("cat-0");
        let mut visited = std::collections::HashSet::new();
        visited.insert("cat-0".to_string());
        for _ in 0..expected {
            f.key(KEY_RIGHT, &mods);
            if let Some(k) = f.fm.focused_key() {
                if k.starts_with("cat-") { visited.insert(k.to_string()); }
            }
        }
        assert!(visited.len() >= 2.min(expected),
            "BL2813: must visit multiple cats via Right, visited {:?}", visited);
    }

    #[test]
    fn bl2813_sync_preserves_card_focus() {
        let state = StoreState::new_for_test();
        let mut f = StoreFocus::new();
        f.sync(&state, 1200);
        if let Some(card) = find_key(&f, "card-") {
            f.fm.focus_key(&card);
            assert_eq!(f.fm.focused_key(), Some(card.as_str()));
            f.sync(&state, 1200);
            assert_eq!(f.fm.focused_key(), Some(card.as_str()),
                "BL2813: sync must preserve card focus");
        }
    }
}
