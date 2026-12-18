//! BL9805 (design review 14 Dec 3:01 PM, PC5: "where is the menu bar?"; 5:08 PM: "it should be under a menu icon"; 5:37 PM: right
//! after the Sankasi logo): the focused app's menus behind ONE compact menu button, the slot right after the logo (before
//! the app icons), one bar button wide whatever the app. A click opens the glass app menu (BL2965), whose rows are the
//! app's menus as submenus (File >, Edit >, View >, Window >, Help >) above its New Window / About / Quit block.
//!
//! The menus come from the app's own model (`sankasi-appmenu`, published by the Sankasi apps) or its real export over
//! `com.canonical.dbusmenu` (BL9871) with Edit, Window and Help added when it has none of its own. BL9871 item 5 (owner
//! 15 Dec: "what is the use of your own menus?"): an app that exports nothing shows ONLY its app-name menu — About, Hide,
//! Quit — never fake File/Edit items that do nothing. The items the bar adds act through the bar itself:
//! `sankasi:` commands (close, minimise, zoom, full screen, the app's windows, Help), and Edit's chords typed into the app
//! by the compositor (`edit-key`, only right after the person's click). An app's own items go to the app as before.
use sankasi_appmenu::{Group, Item, Model};

/// The prefix of the commands the bar carries out itself (an app's own commands never start with it).
pub const SYS: &str = "sankasi:";

fn item(label: &str, command: &str, shortcut: Option<&str>, enabled: bool) -> Item {
    Item { label: label.into(), command: command.into(), shortcut: shortcut.map(String::from), separator: false, enabled }
}

fn sep() -> Item {
    Item { label: String::new(), command: String::new(), shortcut: None, separator: true, enabled: false }
}

/// What the composed menu bar needs to know about the focused app.
pub struct App<'a> {
    pub name: &'a str,
    /// its .desktop file declares a command (New Window can start it)
    pub can_launch: bool,
    /// its windows: (toplevel id, title)
    pub windows: &'a [(u64, String)],
}

fn edit_group() -> Group {
    Group {
        title: "Edit".into(),
        items: vec![
            item("Undo", "sankasi:edit:undo", Some("Ctrl+Z"), true),
            item("Redo", "sankasi:edit:redo", Some("Ctrl+Shift+Z"), true),
            sep(),
            item("Cut", "sankasi:edit:cut", Some("Ctrl+X"), true),
            item("Copy", "sankasi:edit:copy", Some("Ctrl+C"), true),
            item("Paste", "sankasi:edit:paste", Some("Ctrl+V"), true),
            item("Select All", "sankasi:edit:select-all", Some("Ctrl+A"), true),
        ],
    }
}

/// Window: Minimize, Zoom, Merge All Windows (BL9957: the app's windows in one frame of tabs, two or more of them),
/// then the app's windows (choosing one brings it forward).
fn window_group(app: &App) -> Group {
    let any = !app.windows.is_empty();
    let mut items = vec![
        item("Minimize", "sankasi:minimize", None, any),
        item("Zoom", "sankasi:zoom", None, any),
        item("Merge All Windows", "sankasi:merge-all-windows", None, app.windows.len() >= 2),
    ];
    if any {
        items.push(sep());
        for (id, title) in app.windows {
            let label = if title.trim().is_empty() { app.name.to_string() } else { title.clone() };
            items.push(item(&label, &format!("sankasi:window:{id}"), None, true));
        }
    }
    Group { title: "Window".into(), items }
}

fn help_group() -> Group {
    Group { title: "Help".into(), items: vec![item("Sankasi Help", "sankasi:help", None, true)] }
}

/// The app's windows as the Window menu of an app that exports its own menus (BL9871): before its Help, or at the end. Nothing else is
/// added to them.
pub fn with_windows(app: &App, mut own: Model) -> Model {
    if !own.groups.is_empty() && !own.groups.iter().any(|g| g.title.eq_ignore_ascii_case("Window")) {
        let at = own.groups.iter().position(|g| g.title.eq_ignore_ascii_case("Help")).unwrap_or(own.groups.len());
        own.groups.insert(at, window_group(app));
    }
    own
}

/// The menus of an app that publishes a model: its own groups (Edit added after File, Window before Help, Help at the end, when it
/// has none of its own). Empty with no app, and (BL9871 item 5) for an app that publishes nothing: its menu is then the app's name with
/// About, Hide and Quit, never File or Edit items that do nothing.
pub fn compose(app: &App, published: Option<&Model>) -> Model {
    if app.name.trim().is_empty() {
        return Model::default();
    }
    let mut groups = Vec::new();
    match published.filter(|m| !m.groups.is_empty()) {
        None => {}
        Some(m) => {
            let has = |t: &str| m.groups.iter().any(|g| g.title.eq_ignore_ascii_case(t));
            let mut own = m.groups.clone();
            if !has("Edit") {
                let at = own.iter().position(|g| g.title.eq_ignore_ascii_case("File")).map_or(0, |i| i + 1);
                own.insert(at, edit_group());
            }
            // Window goes before the app's Help, or at the end
            if !has("Window") {
                let at = own.iter().position(|g| g.title.eq_ignore_ascii_case("Help")).unwrap_or(own.len());
                own.insert(at, window_group(app));
            }
            if !has("Help") {
                own.push(help_group());
            }
            groups.extend(own);
        }
    }
    Model { groups }
}

/// What a `sankasi:` command asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sys {
    NewWindow,
    About,
    Hide,
    Quit,
    CloseWindow,
    Fullscreen,
    Minimize,
    Zoom,
    Window(u64),
    /// BL9957: Window > Merge All Windows
    MergeAllWindows,
    Help,
    /// an edit chord (the compositor's `edit-key` word)
    Edit(String),
}

pub fn sys(command: &str) -> Option<Sys> {
    let c = command.strip_prefix(SYS)?;
    Some(match c {
        "new-window" => Sys::NewWindow,
        "about" => Sys::About,
        "hide" => Sys::Hide,
        "quit" => Sys::Quit,
        "close-window" => Sys::CloseWindow,
        "fullscreen" => Sys::Fullscreen,
        "minimize" => Sys::Minimize,
        "zoom" => Sys::Zoom,
        "help" => Sys::Help,
        "merge-all-windows" => Sys::MergeAllWindows,
        _ => {
            if let Some(id) = c.strip_prefix("window:") {
                Sys::Window(id.parse().ok()?)
            } else if let Some(w) = c.strip_prefix("edit:") {
                if !matches!(w, "undo" | "redo" | "cut" | "copy" | "paste" | "select-all") {
                    return None;
                }
                Sys::Edit(w.into())
            } else {
                return None;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(m: &Model) -> Vec<&str> {
        m.groups.iter().map(|g| g.title.as_str()).collect()
    }

    #[test]
    fn bl9805_c_an_app_without_a_model_gets_only_its_app_name_menu() {
        // BL9871 item 5 (design review 15 Dec): "what is the use of your own menus?": no File or Edit; the popup is the app's name, About, Hide, Quit
        let w = vec![(7u64, "Inbox".to_string())];
        assert_eq!(compose(&App { name: "Slack", can_launch: true, windows: &w }, None), Model::default());
        assert_eq!(crate::popover_data::app_menu_items(false), ["About", "Hide", "Quit"]);
    }

    /// BL9871: an app's exported menus stay as they are; the bar adds its windows before Help.
    #[test]
    fn bl9871_an_exported_menu_gains_only_the_window_list() {
        let w = vec![(7u64, "Inbox".to_string())];
        let app = App { name: "Claude", can_launch: true, windows: &w };
        let g = |t: &str| Group { title: t.into(), items: vec![item("x", "dbusmenu:1", None, true)] };
        let m = with_windows(&app, Model { groups: vec![g("File"), g("Go"), g("Help")] });
        assert_eq!(titles(&m), ["File", "Go", "Window", "Help"]);
        assert!(m.groups[2].items.iter().any(|i| i.label == "Inbox" && sys(&i.command) == Some(Sys::Window(7))));
        assert_eq!(titles(&with_windows(&app, Model { groups: vec![g("Window")] })), ["Window"], "its own Window menu is not doubled");
        assert_eq!(with_windows(&app, Model::default()), Model::default());
    }

    /// BL9957: the Window menu's Merge All Windows, and only when the app has two or more windows.
    #[test]
    fn bl9957_window_menu_has_merge_all_windows() {
        // an app that publishes menus (an app that publishes nothing has no menus at all, BL9871)
        let published = Model { groups: vec![Group { title: "File".into(), items: vec![item("Open", "files:open", None, true)] }] };
        let merge = |ws: &[(u64, &str)]| {
            let owned: Vec<(u64, String)> = ws.iter().map(|(i, t)| (*i, (*t).to_string())).collect();
            let app = App { name: "Files", can_launch: true, windows: &owned };
            let m = compose(&app, Some(&published));
            m.groups.iter().find(|g| g.title == "Window").and_then(|g| g.items.iter().find(|i| i.label == "Merge All Windows")).map(|i| i.enabled)
        };
        let w = vec![(7u64, "Inbox"), (8, "Downloads")];
        assert_eq!(merge(&w), Some(true), "two windows can be merged");
        assert_eq!(merge(&[(7, "Inbox")]), Some(false), "one window has nothing to merge");
        assert_eq!(merge(&[]), Some(false));
        assert_eq!(sys("sankasi:merge-all-windows"), Some(Sys::MergeAllWindows));
        let owned: Vec<(u64, String)> = w.iter().map(|(i, t)| (*i, (*t).to_string())).collect();
        let app = App { name: "Files", can_launch: true, windows: &owned };
        let m = with_windows(&app, Model { groups: vec![Group { title: "File".into(), items: vec![] }] });
        assert!(m.groups[1].items.iter().any(|i| i.label == "Merge All Windows"), "an exported menu's added Window menu has it too");
    }

    #[test]
    fn bl9805_e_one_compact_menu_button_right_after_the_logo() {
        use crate::bar::{BarLayout, Element, BAR_BTN_W};
        let mut l = BarLayout::default();
        l.compute(1280.0, 36.0, &[], "Files", &|s: &str| s.len() as f32 * 7.0, 0, "us", &["us".to_string()], crate::bar::ClockFormat::TwentyFour);
        let kinds: Vec<&str> = l.elements.iter().map(|(e, ..)| BarLayout::kind_name(e)).collect();
        assert_eq!(&kinds[..2], [BarLayout::kind_name(&Element::AppGrid), BarLayout::kind_name(&Element::MenuBarTitles { titles: vec![] })], "{kinds:?}");
        let (_, gx, _, gw) = &l.elements[0];
        let (_, mx, _, mw) = &l.elements[1];
        assert_eq!(*mw, BAR_BTN_W, "one bar button wide, whatever menus the app has");
        assert!(mx > &(gx + gw) && *mx - (gx + gw) <= 8.5, "right after the logo");
        assert!(l.elements.iter().filter(|(e, ..)| matches!(e, Element::AppIcon { .. })).all(|(_, x, ..)| *x >= mx + mw), "before the app icons");
        assert!(!BarLayout::is_interactive(&Element::CentreTitle { app_name: "Files".into(), window_title: String::new() }), "the title stays text");
    }

    #[test]
    fn bl9861_the_menu_button_is_about_78_percent_of_a_tray_glyph_centred_and_as_bold() {
        use crate::glyphs::{draw_bar_glyph_h, BAR_ICON_PX, MENU_BTN_INK_PX};
        for scale in [1.0_f32, 2.0] {
            let ink = |h: f32| {
                let side = (28.0 * scale) as u32;
                let mut pm = tiny_skia::Pixmap::new(side, side).unwrap();
                assert!(draw_bar_glyph_h(&mut pm, "app-menu", 14.0, 14.0, [255, 255, 255], 1.0, scale, h));
                let (mut top, mut bot, mut first_run) = (u32::MAX, 0, 0);
                for y in 0..side {
                    let row = (0..side).any(|x| pm.pixel(x, y).unwrap().alpha() >= 128);
                    if row { top = top.min(y); bot = y; }
                }
                // the first line's thickness, at the middle column
                for y in top..=bot { if pm.pixel(side / 2, y).unwrap().alpha() >= 128 { first_run += 1 } else { break } }
                (top as f32 / scale, (bot + 1) as f32 / scale, first_run)
            };
            let (t0, b0, s0) = ink(BAR_ICON_PX);
            let (t1, b1, s1) = ink(MENU_BTN_INK_PX);
            let r = (b1 - t1) / (b0 - t0);
            assert!((0.72..=0.82).contains(&r), "menu button ink {r:.2} of the tray glyphs' at {scale}x");
            assert!(((t1 + b1) / 2.0 - 14.0).abs() <= 1.0, "vertically centred at {scale}x: {t1}..{b1}");
            assert!(s1 + 1 >= s0, "the stroke stays bold at {scale}x: {s1} vs {s0} px");
        }
    }

    #[test]
    fn bl9805_d_an_apps_own_menus_keep_their_order_and_gain_edit_window_help_only_when_missing() {
        let g = |t: &str| Group { title: t.into(), items: vec![item("X", "x", None, true)] };
        let files = Model { groups: vec![g("File"), g("Edit"), g("View"), g("Tools")] };
        let m = compose(&App { name: "Files", can_launch: true, windows: &[] }, Some(&files));
        assert_eq!(titles(&m), ["File", "Edit", "View", "Tools", "Window", "Help"]);
        let terminal = Model { groups: vec![g("File"), g("Edit"), g("View"), g("Help")] };
        let m = compose(&App { name: "Terminal", can_launch: true, windows: &[] }, Some(&terminal));
        assert_eq!(titles(&m), ["File", "Edit", "View", "Window", "Help"]);
        assert_eq!(m.groups[4].items[0].command, "x", "the app's own Help stays its own");
        let calendar = Model { groups: vec![g("File"), g("View")] };
        let m = compose(&App { name: "Calendar", can_launch: true, windows: &[] }, Some(&calendar));
        assert_eq!(titles(&m), ["File", "Edit", "View", "Window", "Help"]);
    }

}

impl crate::state::State {
    /// The focused app's windows, for the Window menu.
    fn menu_bar_windows(&self) -> Vec<(u64, String)> {
        self.windows
            .iter()
            .filter(|w| w.handle.is_some() && crate::bar::same_app(&w.app_id, &self.focused_app_id))
            .map(|w| (w.id, w.title.clone()))
            .collect()
    }

    /// BL9871: the focused app's real menu, when it exports one, on the page the open menu is on.
    fn dbus_menu(&self) -> Option<Model> {
        let (_, entries) = self.dbus_menu_entry()?;
        let at = self.app_menu_at.as_ref().map(|(id, steps)| (*id, steps.as_slice()));
        Some(crate::appmenu_registrar::dbus_to_model(&entries, at)).filter(|m| !m.groups.is_empty())
    }

    /// BL9871: the exported menu of the focused app, and the window its rows click back to. None for an app with no window (a menu
    /// outlives its window for a moment).
    pub fn dbus_menu_entry(&self) -> Option<(u64, Vec<crate::sni::MenuEntry>)> {
        let shown = self.windows.iter().any(|w| w.handle.is_some() && crate::bar::same_app(&w.app_id, &self.focused_app_id));
        self.app_menu_reg.of_app(&self.focused_app_id).filter(|_| shown)
    }

    /// The focused app's menus (`compose`): what the app menu shows as its submenus.
    pub fn menu_bar_model(&self) -> Model {
        if self.focused_app_id.trim().is_empty() && self.focused_app_name.trim().is_empty() {
            return Model::default();
        }
        let name = self.app_display_names.get(&self.focused_app_id).cloned().unwrap_or_else(|| self.focused_app_name.clone());
        let windows = self.menu_bar_windows();
        let app = App { name: &name, can_launch: !self.focused_app_exec.is_empty(), windows: &windows };
        // BL9871: the app's own exported menu wins over the published model; with neither the menu is the app's name alone
        match self.dbus_menu() {
            Some(m) => with_windows(&app, m),
            None => compose(&app, self.app_menu_published().as_ref()),
        }
    }

    /// The window of the focused app a window command acts on: its active one, else its first.
    fn menu_bar_target(&self) -> Option<&crate::state::WindowInfo> {
        let mine = |w: &&crate::state::WindowInfo| w.handle.is_some() && crate::bar::same_app(&w.app_id, &self.focused_app_id);
        self.windows.iter().filter(mine).find(|w| w.active).or_else(|| self.windows.iter().find(mine))
    }

    /// Carry out a chosen submenu item: the bar's own (`sankasi:`) here, an app's own through its command pipe. Closes
    /// the menu.
    pub fn menu_bar_run(&mut self, command: &str) {
        let Some(s) = sys(command) else {
            // the app's own command, to the app
            self.app_menu_dispatch(command);
            return;
        };
        self.close_popup();
        log::info!("BL9805: menu bar {:?} for {}", s, self.focused_app_id);
        match s {
            Sys::NewWindow => self.activate_app_menu_action("new-window"),
            Sys::About => self.activate_app_menu_action("about"),
            Sys::Quit => self.activate_app_menu_action("quit"),
            Sys::Hide => {
                for w in self.windows.iter().filter(|w| crate::bar::same_app(&w.app_id, &self.focused_app_id)) {
                    if let Some(h) = &w.handle {
                        h.set_minimized();
                    }
                }
            }
            Sys::CloseWindow => {
                if let Some(h) = self.menu_bar_target().and_then(|w| w.handle.clone()) {
                    h.close();
                }
            }
            Sys::Minimize => {
                if let Some(h) = self.menu_bar_target().and_then(|w| w.handle.clone()) {
                    h.set_minimized();
                }
            }
            Sys::Zoom => {
                if let Some(w) = self.menu_bar_target() {
                    if let Some(h) = &w.handle {
                        if crate::toplevel::is_maximized(w.id) { h.unset_maximized() } else { h.set_maximized() }
                    }
                }
            }
            Sys::Fullscreen => {
                if let Some(h) = self.menu_bar_target().and_then(|w| w.handle.clone()) {
                    h.set_fullscreen(None);
                }
            }
            Sys::Window(id) => {
                if let (Some(w), Some(seat)) = (self.windows.iter().find(|w| w.id == id), self.seat.as_ref()) {
                    if let Some(h) = &w.handle {
                        if w.minimized {
                            h.unset_minimized();
                        }
                        h.activate(seat);
                    }
                }
            }
            Sys::MergeAllWindows => {
                if !self.focused_app_id.is_empty() {
                    self.send_launch_cmd(&format!("merge-windows {}\n", self.focused_app_id));
                }
            }
            Sys::Help => {
                if let Err(e) = std::process::Command::new("sankasi-help").spawn() {
                    log::warn!("BL9805: Help could not start sankasi-help: {e}");
                }
            }
            Sys::Edit(word) => self.send_launch_cmd(&format!("edit-key {word}\n")),
        }
    }
}

#[cfg(test)]
mod bl9815_tests {
    /// BL9855 (design review 14 Dec 10:01 PM, over BL9815): the Sankasi logo opens the APP LAUNCHER again; the session actions are the
    /// power row at the bottom of the launcher (and the Control Centre's account row), each asking first.
    #[test]
    fn bl9855_the_logo_opens_the_launcher_with_a_power_row() {
        let src = include_str!("state.rs");
        assert!(!src.contains("BL9815 (design review 14 Dec 6:46 PM"), "the logo no longer opens the system menu");
        let click = src.find("control appgrid").expect("the logo click handler");
        assert!(src[click..click + 1200].contains("self.toggle_popup(PopupKind::Launcher, anchor_x)"), "a logo click opens the launcher");
        use crate::launcher_grid as lg;
        let labels: Vec<&str> = lg::POWER_BUTTONS.iter().map(|b| b.1).collect();
        assert_eq!(labels, ["Lock", "Sleep", "Power"]);
        let (pw, body_h) = (584.0, 400.0);
        let (rx, ry, rw, rh) = lg::power_row_rect(pw, body_h);
        assert!(ry >= body_h && ry + rh <= body_h + lg::POWER_ROW_H, "under the grid, inside the row");
        let b = lg::power_buttons(pw, body_h);
        assert!((b[2].0 + b[2].2 - (rx + rw)).abs() < 0.5, "the buttons end at the right edge");
        assert!(b[0].0 > rx + 150.0, "the account has the left side");
        for (i, &(x, y, w, h)) in b.iter().enumerate() {
            assert_eq!(lg::power_button_at(pw, body_h, x + w / 2.0, y + h / 2.0), Some(i));
            assert!(crate::popover_data::needs_confirm(lg::POWER_BUTTONS[i].2), "{} asks first", lg::POWER_BUTTONS[i].1);
        }
        assert_eq!(lg::power_button_at(pw, body_h, rx + 10.0, ry + rh / 2.0), None, "the account is not a button");
        // every ending action still asks first
        for a in crate::popover_data::USER_ACTIONS.iter() {
            assert!(crate::popover_data::needs_confirm(a.action), "{} asks first", a.label);
        }
    }
}

#[cfg(test)]
mod bl9861_tray_tests {
    /// BL9861 (owner: all tray icons bold): an app's thin template art (Claude, Slack) is thickened at its final size to the
    /// system glyphs' weight; solid art is left alone.
    #[test]
    fn bl9861_thin_tray_art_is_thickened_to_the_bar_weight_and_solid_art_is_not() {
        use crate::glyphs::{bar_stroke_px, mean_stroke_px, thicken_to_bar_weight};
        let scale = 2.0;
        let mut thin = tiny_skia::Pixmap::new(48, 48).unwrap();
        for i in 8..40 {
            for (x, y) in [(i, 23), (i, 24), (23, i), (24, i)] {
                thin.pixels_mut()[y * 48 + x] = tiny_skia::PremultipliedColorU8::from_rgba(255, 255, 255, 255).unwrap();
            }
        }
        let before = mean_stroke_px(&thin).unwrap();
        assert!(thicken_to_bar_weight(&mut thin, [255, 255, 255], scale) >= 1, "a 2 px cross is thickened");
        let after = mean_stroke_px(&thin).unwrap();
        let want = bar_stroke_px(scale) * scale;
        assert!(after > before && (after - want).abs() <= 1.5, "{before:.1} -> {after:.1} device px, the bar weight is {want:.1}");
        let mut solid = tiny_skia::Pixmap::new(48, 48).unwrap();
        solid.fill(tiny_skia::Color::WHITE);
        assert_eq!(thicken_to_bar_weight(&mut solid, [255, 255, 255], scale), 0, "solid art is left alone");
        // the app-art rule (median run): thin rays meeting at a solid hub are thickened, the hub does not stop it
        let mut star = tiny_skia::Pixmap::new(48, 48).unwrap();
        let px = tiny_skia::PremultipliedColorU8::from_rgba(255, 255, 255, 255).unwrap();
        for i in 6..42 { for d in 0..2 { star.pixels_mut()[(23 + d) * 48 + i] = px; star.pixels_mut()[i * 48 + 23 + d] = px; } }
        for y in 18..30 { for x in 18..30 { star.pixels_mut()[y * 48 + x] = px; } }
        assert!(crate::glyphs::thicken_thin_art(&mut star, [255, 255, 255], scale) >= 1, "rays at a hub are thickened");
    }
}

#[cfg(test)]
mod bl9856_tests {
    /// BL9856 (design review 14 Dec 10:01 PM: "why app menu starts with 2 columns and weird bg"): the app menu's surface keeps room
    /// for a submenu; nothing may be painted there until one opens (a full-surface shadow was frosted into a dark second
    /// column on PC5). Only the shown panels carry the shadow.
    #[test]
    fn bl9856_the_app_menu_paints_nothing_where_no_submenu_is_open() {
        let src = include_str!("draw.rs");
        let f = &src[src.find("pub fn draw_popup(").unwrap()..];
        let f = &f[..f.find("\n}\n").unwrap()];
        let full = f.find("popover_body_shadow(&mut pixmap, (pw, ph)").expect("the popover shadow");
        assert!(f[..full].contains("!app_menu_panels"), "no full-surface shadow behind the app menu's panels");
        let per_panel = f.find("fill_rounded_rect(&mut pixmap, px + sox, py + soy, pwid, phei").expect("a shadow per shown panel");
        assert!(f[..per_panel].contains("crate::app_menu::panels(l, state.app_menu_sub)"), "only the panels that are shown");
        // with no submenu open there is one panel: the menu column
        let m = sankasi_appmenu::Model { groups: vec![sankasi_appmenu::Group { title: "File".into(), items: vec![] }] };
        let l = crate::app_menu::layout(Some(&m), true);
        assert_eq!(crate::app_menu::panels(&l, None).len(), 1);
        assert!(l.width > crate::app_menu::panels(&l, None)[0].2, "the surface is wider than the column (room for a submenu)");
    }
}

#[cfg(test)]
mod bl9815_cc_tests {
    use crate::control_center as cc;

    /// BL9815: the Control Centre ends with the account and power row: three round buttons inside it (Lock, Log Out,
    /// Shut Down), each asking first, and the panel is tall enough for it.
    #[test]
    fn bl9815_control_centre_has_an_account_and_power_row() {
        for media in [false, true] {
            let l = cc::layout(media);
            assert!(l.session.y + l.session.h <= l.height, "the row is inside the panel");
            assert!(l.media.map_or(true, |m| m.y + m.h <= l.session.y), "it comes after Now Playing");
            let b = cc::session_buttons(&l.session);
            for r in &b {
                assert!(r.x >= l.session.x && r.x + r.w <= l.session.x + l.session.w && r.y >= l.session.y && r.y + r.h <= l.session.y + l.session.h);
            }
            assert!(b[0].x + b[0].w < b[1].x && b[1].x + b[1].w < b[2].x, "three separate buttons");
        }
        let labels: Vec<&str> = cc::SESSION_BUTTONS.iter().map(|b| b.1).collect();
        assert_eq!(labels, ["Lock", "Log Out", "Shut Down"]);
        for (_, _, a) in cc::SESSION_BUTTONS {
            assert!(crate::popover_data::needs_confirm(a), "{a:?} asks first");
        }
        let src = include_str!("state.rs");
        assert!(src.contains("self.ask_confirm(cc::SESSION_BUTTONS[b].2)"), "a click asks for the confirm");
    }
}

#[cfg(test)]
mod bl9817_tests {
    /// BL9817: a closing popup gives the keyboard up when its fade starts and takes no keys during the fade.
    #[test]
    fn bl9817_a_closing_popup_releases_the_keyboard_at_once() {
        let popup = include_str!("popup.rs");
        let fade = popup.find("popup.closing_since = Some(std::time::Instant::now());").expect("the fade start");
        assert!(popup[fade..fade + 600].contains("KeyboardInteractivity::None"), "the fade gives the keyboard up");
        let state = include_str!("state.rs");
        let guard = state.find("BL9817 (keyboard-focus-routing)").expect("the key guard");
        let first_popup_use = state.find("TB10: Super+B (keycode 48 + Mod4)").unwrap();
        assert!(guard < first_popup_use && state[guard..guard + 400].contains("closing_since.is_some()"), "keys are dropped before any popup sees them");
    }
}
