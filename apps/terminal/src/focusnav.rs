//! Ctrl+F6 moves from the terminal to its controls; Tab/Shift+Tab follow reading order.
//! Escape or Ctrl+F6 returns to the shell, whose ordinary Tab key still completes commands.
//!
//! BL10039 (design review 17 Dec): Ctrl+F6 is the ONLY way into this mode — a click on the toolbar or a touch never enters
//! it, and it blurs on any pointer press. Inside it, a plain Tab always belongs to the shell (so "ech" + Tab
//! completes), and so does every key that is not focus navigation: typing a character leaves the mode and reaches
//! the PTY rather than being swallowed by a control ring nobody asked for.

use crate::{config::TermConfig, rail, tabs::{self, TabManager}};
use sankasi_toolkit::{focus::{FocusAction, FocusItem, FocusManager, Role, KEY_TAB, KEY_ESC, KEY_ENTER, KEY_SPACE, KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT}, window::Modifiers, Rect};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action { Tab(usize), Close(usize), Rail(usize), Pane(usize), NewTab, Split, SplitStacked }

pub enum Outcome { Pass, Redraw, Activate(Action), Menu(usize), DismissMenu }

/// BL10039: the keys that ARE focus navigation — the whole set [`sankasi_toolkit::focus::FocusManager::handle_key`]
/// acts on. Anything else a person presses in focus-navigation mode is a character for the shell.
fn is_focus_navigation(key: u32) -> bool {
    matches!(key, KEY_TAB | KEY_ENTER | KEY_SPACE | KEY_ESC | KEY_UP | KEY_DOWN | KEY_LEFT | KEY_RIGHT)
}

#[derive(Default)]
pub struct TerminalFocus {
    pub fm: FocusManager,
    actions: Vec<Action>,
    menu: bool,
}

impl TerminalFocus {
    pub fn activate(&mut self, action: Action, tabs: &mut TabManager, rail: &rail::Rail, config: &TermConfig) {
        match action {
            Action::Tab(i) => tabs.set_active(i),
            Action::Close(i) => { tabs.set_active(i); tabs.close_active(); }
            Action::Pane(i) => { tabs.focus_pane(i); self.fm.blur(); }
            // BL1713: the strip's own buttons, from the keyboard too
            Action::NewTab => tabs.new_tab(config),
            Action::Split => tabs.split_vertical(config),
            Action::SplitStacked => tabs.split_horizontal(config),
            Action::Rail(i) => {
                let items = rail::items(config, &rail.shown_containers);
                if let Some(item) = items.get(i) {
                    let (program, args, title) = rail::command_for(&item.target, config);
                    tabs.new_tab_running(config, &program, &args, &title);
                }
            }
        }
    }

    pub fn action_for_key(&self, key: &str) -> Option<Action> {
        self.fm.accessible_nodes().into_iter().find(|n| self.fm.target_key(n.0) == key)
            .and_then(|n| self.actions.get(n.0)).cloned()
    }

    pub fn tree(&self, tabs: &TabManager, size: (u32, u32)) -> sankasi_a11y::Tree {
        let mut tree = sankasi_a11y::Tree::from_focus_manager("sankasi-terminal", "Terminal", &self.fm);
        let mut screen: Vec<_> = crate::a11y::tree(tabs, size).nodes.into_iter().filter(|n| n.key == "screen" || n.key == "search" || n.key.starts_with("search-")).collect();
        // BL3499: the open search bar owns the keyboard, the buffer owns it again once the bar closes
        let searching = tabs.active().is_some_and(|t| t.state.search_active);
        for node in screen.iter_mut() {
            if node.key == "screen" { node.focused = self.fm.focused_id().is_none() && !searching; }
            if node.key == "search-entry" { node.focused = self.fm.focused_id().is_none(); }
        }
        tree.nodes.extend(screen);
        // BL2223: the active tab and the focused pane are exposed as selected, independent of where the keyboard focus is
        let (tab, pane) = (format!("tab-{}", tabs.active_index()), format!("pane-{}", tabs.active_pane_index()));
        for n in tree.nodes.iter_mut() {
            n.selected = n.key == tab || n.key == pane;
        }
        tree
    }

    pub fn sync(&mut self, tabs: &TabManager, rail: &rail::Rail, config: &TermConfig, size: (u32, u32)) {
        self.menu = tabs.active().is_some_and(|t| t.state.context_menu_pos.is_some());
        if let Some((x, y)) = tabs.active().and_then(|t| t.state.context_menu_pos) {
            self.actions.clear();
            let items: Vec<_> = crate::term::TerminalState::CONTEXT_MENU_ITEMS.iter().enumerate().map(|(i, label)| FocusItem {
                key: format!("menu-{i}"), name: label.to_string(), role: Role::MenuItem,
                rect: Rect { x: x as f32, y: (y + i as i32 * 28) as f32, w: 140.0, h: 28.0 }, enabled: true,
            }).collect();
            self.fm.sync(&items);
            return;
        }
        let mut items = Vec::new();
        self.actions.clear();
        let mut add = |action: Action, key: String, name: String, role: Role, rect: Rect| {
            // Hidden or clipped tab controls cannot offer their full target.
            if matches!(action, Action::Tab(_) | Action::Close(_))
                && (rect.x < 0.0 || rect.x + rect.w > size.0 as f32) { return; }
            // Only controls actually visible in the viewport belong in the Tab cycle.
            let x = rect.x.max(0.0);
            let y = rect.y.max(0.0);
            let w = (rect.x + rect.w).min(size.0 as f32) - x;
            let h = (rect.y + rect.h).min(size.1 as f32) - y;
            if w > 0.0 && h > 0.0 {
                items.push(FocusItem { key, name, role, rect: Rect { x, y, w, h }, enabled: true });
                self.actions.push(action);
            }
        };
        let strip = tabs.strip_layout(size.0);
        for (i, tab) in tabs.iter().enumerate() {
            let (x, width) = strip[i];
            let x = x as f32;
            // BL4108: the 28 px tab, 4 px from the row's top; its close target the 16 px one 6 px in from the right edge
            let top = crate::titlerow::TAB_TOP as f32;
            add(Action::Tab(i), format!("tab-{i}"), format!("Switch to {}", tab.title()), Role::Tab,
                Rect { x, y: top, w: width as f32 - 1.0 - (tabs::CLOSE_INSET + tabs::CLOSE_HIT + 2) as f32, h: tabs::TAB_H as f32 });
            let (cl, ct) = crate::titlerow::close_rect(x as i32, width);
            add(Action::Close(i), format!("close-{i}"), format!("Close {}", tab.title()), Role::Button,
                Rect { x: cl as f32, y: ct as f32, w: tabs::CLOSE_HIT as f32, h: tabs::CLOSE_HIT as f32 });
        }
        if tabs::strip_buttons_visible(size.0) {
            for (b, key, name) in [(tabs::StripButton::SplitStacked, "split-stacked", "Split the terminal into stacked panes"), (tabs::StripButton::Split, "split", "Split the terminal side by side")] {
                let (x, y, w, h) = tabs::strip_button_rect(size.0, b);
                let action = match b {
                    tabs::StripButton::SplitStacked => Action::SplitStacked,
                    tabs::StripButton::Split => Action::Split,
                    tabs::StripButton::NewTab => Action::NewTab,
                    // BL9480 (astra54/terminal-find-entry): Find opens search overlay;
                    // no dedicated a11y action — handled via pointer hit-test.
                    tabs::StripButton::Find => Action::NewTab,
                };
                add(action, key.into(), name.into(), Role::Button, Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 });
            }
        }
        // BL4108: the new-tab button follows the last tab
        let (nx, ny, nw, nh) = tabs.new_tab_rect(size.0);
        add(Action::NewTab, "new-tab".into(), "New tab".into(), Role::Button, Rect { x: nx as f32, y: ny as f32, w: nw as f32, h: nh as f32 });
        if rail.mode.width() > 0 {
            let entries = rail::items(config, &rail.shown_containers);
            for (y, h, i, _) in rail::layout(&entries, rail.mode == rail::RailMode::Collapsed) {
                if let Some(i) = i {
                    add(Action::Rail(i), format!("rail-{i}"), entries[i].label.clone(), Role::Button,
                        Rect { x: 4.0, y: y as f32 + tabs::tab_bar_h() as f32, w: rail.mode.width() as f32 - 8.0, h: h as f32 });
                }
            }
        }
        for (i, (x, y, w, h)) in tabs.pane_rects_in(size).into_iter().enumerate() {
            add(Action::Pane(i), format!("pane-{i}"), format!("Terminal pane {}", i + 1), Role::Terminal,
                Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 });
        }
        self.fm.sync(&items);
    }

    pub fn key(&mut self, key: u32, m: &Modifiers) -> Outcome {
        if key == 64 && m.ctrl { // BL10039: Ctrl+F6 is the sole focus-navigation entry point.
            if self.fm.focused_id().is_some() { self.fm.blur(); }
            else { self.fm.handle_key(KEY_TAB, m); }
            return Outcome::Redraw;
        }
        if m.ctrl || m.alt || m.logo { return Outcome::Pass; }
        if self.menu {
            match key {
                KEY_ESC => { self.fm.blur(); return Outcome::DismissMenu; }
                KEY_TAB | 103 | 108 => { self.fm.handle_key(key, m); return Outcome::Redraw; }
                KEY_ENTER | KEY_SPACE => {
                    if let Some(i) = self.fm.focused_key().and_then(|key| key.strip_prefix("menu-")).and_then(|n| n.parse().ok()) {
                        return Outcome::Menu(i);
                    }
                }
                _ => {}
            }
        }

        // BL10039 (design review 17 Dec 1:10 PM: "in Terminal if I type and press Tab it is not doing autocomplete"): Tab
        // belongs to the shell whenever the TERMINAL CONTENT has focus, which is every ordinary case — the shell is
        // focused on start-up, after Escape, after a click on the toolbar or a touch (main.rs blurs the chrome focus on
        // every pointer press), and after typing (below). Inside focus navigation, entered only by Ctrl+F6, Tab and the
        // arrows keep walking the controls: that is how a screen reader reaches the tab strip (BL494, BL1713, BL2223),
        // and the mode is one Ctrl+F6 or one typed character away from being left.
        // BL10039 (design review 17 Dec 1:10 PM): focus navigation is a mode the person leaves by typing. Every key that is
        // not focus navigation itself — the focus manager consumes Tab, Enter, Space, Escape and the arrows, and
        // nothing else — is a character the person meant for the shell, so it leaves the mode at once and reaches
        // the PTY instead of being swallowed by a control ring nobody asked for. Chords (Ctrl/Alt/Super) are above.
        if !self.menu && self.fm.focused_id().is_some() && !is_focus_navigation(key) {
            self.fm.blur();
            return Outcome::Pass;
        }
        if self.fm.focused_id().is_none() { return Outcome::Pass; }
        match self.fm.handle_key(key, m) {
            FocusAction::Activated(i) => self.actions.get(i).cloned().map(Outcome::Activate).unwrap_or(Outcome::Redraw),
            FocusAction::Dismissed => { self.fm.blur(); Outcome::Redraw }
            _ => Outcome::Redraw,
        }
    }
}

#[cfg(test)]
#[path = "bl2223_tests.rs"]
mod bl2223_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::{render::{self, Renderer}, text::FontCache};
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl494_keys_walk_real_terminal_controls_and_render_each_ring() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        tabs.new_tab(&config);
        let rail = rail::Rail::new(rail::RailMode::Expanded);
        tabs.set_rail_width(rail.mode.width(), &config);
        let size = (800, 600);
        let mut focus = TerminalFocus::default();
        focus.sync(&tabs, &rail, &config, size);
        let m = Modifiers::default();
        assert!(matches!(focus.key(KEY_TAB, &m), Outcome::Pass), "Tab belongs to the shell before F6");
        let ctrl_f6 = Modifiers { ctrl: true, ..m };
        assert!(matches!(focus.key(64, &ctrl_f6), Outcome::Redraw));
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let _ring = render::rgb_to_u32(sankasi_toolkit::controls::focus_ring_outer(&theme));
        let expected = ["tab-0", "close-0", "tab-1", "close-1", "split-stacked", "split", "new-tab", "rail-0", "pane-0"]; // BL1713: the strip buttons sit between the tabs and the rail
        for key in expected {
            assert_eq!(focus.fm.focused_key(), Some(key));
            let rect = focus.fm.focused_target().unwrap().rect;
            let mut buf = Renderer::new(size.0, size.1);
            crate::draw_frame(&mut buf, &theme, &mut font, &tabs);
            let entries = rail::items(&config, &[]);
            rail::draw(&rail, &entries, &mut buf, &theme, &mut font, tabs::tab_bar_h() as i32, tabs::grid_height(size.1));
            let before = buf.pixels().to_vec();
            focus.fm.draw_focus_ring(&mut buf, &theme);
            assert_ne!(buf.pixels(), before.as_slice(), "{key} must visibly change the actual frame");
            let px = (rect.x + rect.w / 2.0) as usize;
            // BL5228 (newer than BL4446's outer outline): the keyboard ring is ONE 2 px stroke in the focus_ring colour, inset 2 px
            // inside the control. Verify the stroke pixel (3 px under the control's top edge) differs from the clear 1 px above it
            // rather than matching an exact value, so theme/tab-bar changes do not stale the pin.
            let top = rect.y as usize;
            let (py, gap) = (top + 3, top + 1);
            let bg = buf.pixels()[gap * size.0 as usize + px];
            let ring_px = buf.pixels()[py * size.0 as usize + px];
            assert_ne!(ring_px, bg, "{key}: focus ring at y={py} must differ from the control fill at y={gap}");
            focus.key(KEY_TAB, &m);
        }
        assert_eq!(focus.fm.focused_key(), Some("tab-0"), "forward navigation wraps");
        focus.key(KEY_TAB, &Modifiers { shift: true, ..m });
        assert_eq!(focus.fm.focused_key(), Some("pane-0"), "reverse navigation wraps");
        focus.key(1, &m);
        assert!(matches!(focus.key(KEY_TAB, &m), Outcome::Pass), "Escape returns Tab to the shell");
    }

    #[test]
    fn bl494_activation_and_resize_follow_the_visible_controls() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        tabs.new_tab(&config);
        let rail = rail::Rail::new(rail::RailMode::Hidden);
        let mut focus = TerminalFocus::default();
        focus.sync(&tabs, &rail, &config, (800, 600));
        let m = Modifiers::default();
        // BL10039: Ctrl+F6 is the way in (a plain F6 goes to the shell)
        focus.key(64, &Modifiers { ctrl: true, ..m });
        focus.key(KEY_TAB, &m);
        assert!(matches!(focus.key(28, &m), Outcome::Activate(Action::Close(0))));
        focus.key(KEY_TAB, &m);
        assert!(matches!(focus.key(28, &m), Outcome::Activate(Action::Tab(1))));
        focus.activate(Action::Tab(1), &mut tabs, &rail, &config);
        assert_eq!(tabs.active_index(), 1);
        assert_eq!(focus.tree(&tabs, (800, 600)).focused().unwrap().key, "tab-1");
        focus.sync(&tabs, &rail, &config, (800, 600));
        assert_eq!(focus.fm.focused_key(), Some("tab-1"), "a frame keeps keyboard focus");
        focus.sync(&tabs, &rail, &config, (120, 600));
        assert_eq!(focus.fm.focused_key(), Some("tab-1"), "adaptive strip keeps the active tab visible after resize");
        let visible = focus.tree(&tabs, (120, 600));
        assert!(!visible.nodes.iter().any(|n| n.key == "tab-0" || n.key == "close-0"),
            "offscreen and clipped tab controls must leave the keyboard cycle");
        focus.key(KEY_TAB, &m);
        assert_eq!(focus.fm.focused_key(), Some("close-1"), "the resized active close target remains reachable");
        focus.key(KEY_TAB, &m);
        // BL4108: the new-tab button stays on the strip (clamped to its free width), so it is still reachable
        assert_eq!(focus.fm.focused_key(), Some("new-tab"), "the new-tab button remains in the cycle");
        focus.key(KEY_TAB, &m);
        assert_eq!(focus.fm.focused_key(), Some("pane-0"), "offscreen controls and rail entries are skipped");
        focus.activate(Action::Pane(0), &mut tabs, &rail, &config);
        assert_eq!(focus.tree(&tabs, (120, 600)).focused().unwrap().key, "screen");
        focus.activate(Action::Close(0), &mut tabs, &rail, &config);
        assert_eq!(tabs.len(), 1, "keyboard activation closes the requested tab");
    }

    /// BL10039 (design review 17 Dec 1:10 PM: "in Terminal if I type and press Tab it is not doing autocomplete"): inside
    /// focus navigation, typing a character leaves the mode at once and the key reaches the shell, so "ech" + Tab
    /// completes in the PTY instead of walking the toolbar.
    #[test]
    fn bl10039_typing_a_character_leaves_focus_navigation_and_reaches_the_shell() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        let rail = rail::Rail::new(rail::RailMode::Hidden);
        let mut focus = TerminalFocus::default();
        focus.sync(&tabs, &rail, &config, (800, 600));
        let plain = Modifiers::default();
        // Ctrl+F6 is the only way in; a plain F6 and a click never are
        assert!(matches!(focus.key(64, &plain), Outcome::Redraw | Outcome::Pass));
        assert!(focus.fm.focused_id().is_none(), "BL10039: plain F6 must not enter focus navigation");
        assert!(matches!(focus.key(64, &Modifiers { ctrl: true, ..plain }), Outcome::Redraw));
        assert!(focus.fm.focused_id().is_some(), "BL10039: Ctrl+F6 enters focus navigation");
        // "ech": every letter leaves the mode and is passed to the shell
        for ch in [18u32, 33, 34] { // e, c, h
            assert!(matches!(focus.key(ch, &plain), Outcome::Pass),
                "BL10039: typing '{ch}' must reach the shell, not the chrome");
            assert!(focus.fm.focused_id().is_none(), "BL10039: typing must leave focus navigation");
        }
        // the mode is still entered by Ctrl+F6, and a navigation key keeps it
        focus.key(64, &Modifiers { ctrl: true, ..plain });
        assert!(focus.fm.focused_id().is_some());
        assert!(matches!(focus.key(KEY_DOWN, &plain), Outcome::Redraw),
            "BL10039: the arrow keys stay focus navigation");
        assert!(focus.fm.focused_id().is_some(), "BL10039: an arrow must not leave the mode");
        assert!(matches!(focus.key(KEY_ESC, &plain), Outcome::Redraw));
        assert!(focus.fm.focused_id().is_none(), "BL10039: Escape leaves the mode");
    }

    /// BL10039: the pointer blurs the chrome focus (main.rs on every press, and on window activation), so a toolbar
    /// click followed by typing never leaves the keys stuck in the chrome: after the blur the shell takes them.
    #[test]
    fn bl10039_a_pointer_press_blurs_the_chrome_so_typing_reaches_the_shell() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        let rail = rail::Rail::new(rail::RailMode::Hidden);
        let mut focus = TerminalFocus::default();
        focus.sync(&tabs, &rail, &config, (800, 600));
        let plain = Modifiers::default();
        focus.key(64, &Modifiers { ctrl: true, ..plain });
        assert!(focus.fm.focused_id().is_some());
        // main.rs: `control_focus.fm.blur()` on every pointer press
        focus.fm.blur();
        assert!(focus.fm.focused_id().is_none());
        assert!(matches!(focus.key(18, &plain), Outcome::Pass), "BL10039: after a click the shell types");
    }

    /// BL10039 (the row's test: "click toolbar then type \"ech\" Tab -> \"echo\""): Tab reaches the shell — and so
    /// completes — in every state the person can be in: on start-up, after Escape, after a click on the toolbar or a
    /// touch, and after typing. Inside focus navigation Tab still walks the controls for a screen reader, and the mode
    /// is left by a typed character, a click or Escape.
    #[test]
    fn bl10039_tab_reaches_the_shell_in_every_state_the_person_can_be_in() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        let rail = rail::Rail::new(rail::RailMode::Hidden);
        let mut focus = TerminalFocus::default();
        focus.sync(&tabs, &rail, &config, (800, 600));
        let plain = Modifiers::default();
        let ctrl_f6 = Modifiers { ctrl: true, ..plain };
        // the window opens with the content focused: Tab is the shell's
        assert!(matches!(focus.key(KEY_TAB, &plain), Outcome::Pass), "BL10039: Tab completes on start-up");
        // into the mode by Ctrl+F6 only, and Tab walks the controls there (screen readers)
        assert!(matches!(focus.key(64, &ctrl_f6), Outcome::Redraw));
        assert!(focus.fm.focused_id().is_some());
        assert!(matches!(focus.key(KEY_TAB, &plain), Outcome::Redraw),
            "BL10039: inside focus navigation Tab walks the controls");
        assert!(focus.fm.focused_key().is_some());
        // Escape leaves, and the shell has Tab again
        assert!(matches!(focus.key(KEY_ESC, &plain), Outcome::Redraw));
        assert!(focus.fm.focused_id().is_none());
        assert!(matches!(focus.key(KEY_TAB, &plain), Outcome::Pass), "BL10039: Tab completes after Escape");
        // and so has every character typed into the mode
        focus.key(64, &ctrl_f6);
        assert!(matches!(focus.key(18, &plain), Outcome::Pass), "BL10039: a typed letter leaves the mode");
        assert!(matches!(focus.key(KEY_TAB, &plain), Outcome::Pass), "BL10039: Tab completes after typing");
        // a click on the toolbar (main.rs blurs on every press) leaves it too
        focus.key(64, &ctrl_f6);
        focus.fm.blur();
        assert!(matches!(focus.key(KEY_TAB, &plain), Outcome::Pass), "BL10039: Tab completes after a click");
    }
}

#[cfg(test)]
mod bl494_tests {
    use super::*;
    use sankasi_toolkit::{render::{Renderer, rgb_to_u32}, text::FontCache};
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl494_f6_and_tab_draw_a_ring_on_every_window_control_and_leave_shell_tab_alone() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config); tabs.new_tab(&config);
        let rail = rail::Rail::new(rail::RailMode::Expanded);
        let mut focus = TerminalFocus::default();
        let mut buf = Renderer::new(1000, 650);
        let mut font = FontCache::new(13.0);
        let mut theme = Theme::dark();
        theme.x.insert("focus_ring".into(), [17, 230, 201]);
        // BL9126: the keyboard ring is drawn in the theme's `focus` token when it has one
        // (controls::focus_ring_color), so a test that pins a colour must pin that one.
        theme.x.insert("focus".into(), [17, 230, 201]);
        focus.sync(&tabs, &rail, &config, buf.size());
        let m = Modifiers::default();
        assert!(matches!(focus.key(KEY_TAB, &m), Outcome::Pass), "shell completion keeps Tab");
        let keys: Vec<_> = focus.fm.accessible_nodes().iter().map(|n| focus.fm.target_key(n.0).to_string()).collect();
        assert!(keys.iter().any(|k| k == "rail-0"));
        // BL10039: Ctrl+F6 is the way in (a plain F6 goes to the shell)
        assert!(matches!(focus.key(64, &Modifiers { ctrl: true, ..m }), Outcome::Redraw));
        for (i, key) in keys.iter().enumerate() {
            if i > 0 { focus.key(KEY_TAB, &m); }
            assert_eq!(focus.fm.focused_key(), Some(key.as_str()));
            crate::draw_frame(&mut buf, &theme, &mut font, &tabs);
            focus.fm.draw_focus_ring(&mut buf, &theme);
            assert!(buf.pixels().iter().filter(|&&p| p == rgb_to_u32([17, 230, 201])).count() > 4, "ring visible on {key}");
        }
        let mut reverse = m; reverse.shift = true;
        for key in keys.iter().rev().skip(1) {
            focus.key(KEY_TAB, &reverse);
            assert_eq!(focus.fm.focused_key(), Some(key.as_str()));
        }
        focus.key(KEY_ESC, &m);
        assert!(matches!(focus.key(KEY_TAB, &m), Outcome::Pass));
    }
}

#[cfg(test)]
mod menu_bl494_tests {
    use super::*;
    use sankasi_toolkit::{render::{Renderer, rgb_to_u32}, text::FontCache};
    use sankasi_ui::theme::Theme;
    #[test]
    fn bl494_menu_tab_draws_each_item_and_enter_uses_the_actual_context_action() {
        let cfg = TermConfig::default(); let mut tabs = TabManager::new(&cfg); tabs.new_tab(&cfg);
        tabs.active_tab_mut().state.open_context_menu(200, 100);
        let rail = rail::Rail::new(rail::RailMode::Hidden); let mut focus = TerminalFocus::default();
        focus.sync(&tabs, &rail, &cfg, (1000, 650));
        let mut theme = Theme::dark(); theme.x.insert("focus_ring".into(), [17, 230, 201]);
        theme.x.insert("focus".into(), [17, 230, 201]); // BL9126: the ring is drawn in `focus`
        let mut buf = Renderer::new(1000, 650); let mut font = FontCache::new(13.0);
        for i in 0..crate::term::TerminalState::CONTEXT_MENU_ITEMS.len() {
            focus.key(KEY_TAB, &Modifiers::default());
            assert_eq!(focus.fm.focused_key(), Some(format!("menu-{i}").as_str()));
            crate::draw_frame(&mut buf, &theme, &mut font, &tabs); focus.fm.draw_focus_ring(&mut buf, &theme);
            assert!(buf.pixels().iter().filter(|&&p| p == rgb_to_u32([17, 230, 201])).count() > 4);
        }
        // BL3783: BL4116 moved "New Tab" to index 6 in the 9-item context menu.
        let new_tab = crate::term::TerminalState::CONTEXT_MENU_ITEMS.iter().position(|l| *l == "New Tab").expect("New Tab must exist in context menu");
        focus.fm.focus_key(&format!("menu-{new_tab}"));
        let Outcome::Menu(i) = focus.key(KEY_ENTER, &Modifiers::default()) else { panic!("Enter must activate menu item") };
        struct Clip;
        impl crate::shortcuts::ClipboardIo for Clip { fn set_text(&mut self, _: &str) {} fn read_text(&mut self) -> Option<String> { None } }
        let action = crate::menu_action(i, &tabs.active().unwrap().state, 0, 0);
        crate::run_context_action(action, &mut tabs, &cfg, &mut crate::prefs_dialog::PrefsDialog::default(), &mut Clip);
        assert_eq!(tabs.len(), 2, "New tab action really creates another terminal");
    }
}
