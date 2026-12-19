//! BL9940 (design review 15 Dec: "how do you pin apps in the top bar? I don't see any way to add or remove"): the menu of an app icon in the
//! bar, as the macOS Dock's: the app's windows, New Window (Open when it is not running), Show All Windows, Options with Keep in Bar,
//! Open at Login and Show in Files, and Quit (Force Quit with Alt held). A right click opens it, and a 500 ms touch (the compositor sends that as a right click, BL9270), on an icon in the bar
//! or on a row of the "+N" list. It replaces BL9829's list of windows, whose rows are its first part.

use crate::sni::{MenuEntry, MenuKind, MenuRow};
use crate::state::{State, WindowInfo};
use sankasi_app_discovery::autostart;

/// More windows than this are not listed one by one (the menu would run off the screen); Show All Windows still brings up every one.
pub const MAX_WINDOWS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Window(u64),
    /// Start the app: Open when it is not running, New Window when it is.
    Launch,
    ShowAll,
    /// Keep in Bar, switched on or off.
    Keep(bool),
    /// Open at Login, switched on or off.
    Login(bool),
    /// Show the app's desktop entry in Files.
    Reveal,
    Quit,
    /// With Alt held: the app's processes are ended at once.
    ForceQuit,
}

/// The app's desktop entry, read when its menu opens.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub exec: String,
    pub file: Option<std::path::PathBuf>,
    /// It starts with the session.
    pub login: bool,
}

/// What the menu says about the app.
pub struct App<'a> {
    pub windows: Vec<&'a WindowInfo>,
    pub kept: bool,
    /// It has a desktop entry, so it can be started and kept.
    pub installed: bool,
    /// BL10043: it is running with no window — a tray/background app whose last window was closed (Slack, Discord,
    /// Teams). Its menu is Open / Options / Quit instead of the window list.
    pub background: bool,
    /// It starts with the session; its entry can be shown in Files.
    pub login: bool,
    pub has_file: bool,
    /// Alt is held: Quit is Force Quit.
    pub alt: bool,
}

/// The rows in order; a row without an action is a separator or the Options label.
pub fn rows(app: &App) -> Vec<(MenuRow, Option<Action>)> {
    let row = |label: &str, kind: MenuKind, checked: bool, depth: usize, header: bool| MenuRow {
        depth,
        entry: MenuEntry { id: 0, label: label.into(), enabled: true, kind, checked, icon_name: String::new(), shortcut: String::new(), submenu: false, children: vec![] },
        header,
    };
    let plain = |label: &str, a: Action| (row(label, MenuKind::Normal, false, 0, false), Some(a));
    let separator = || (row("", MenuKind::Separator, false, 0, false), None);
    let running = !app.windows.is_empty();
    let mut v = Vec::new();
    for w in app.windows.iter().take(MAX_WINDOWS) {
        let title = if w.title.is_empty() { "Window" } else { &w.title };
        let label = if w.minimized { format!("{title} \u{2014} Minimized") } else { title.to_string() };
        v.push((row(&label, MenuKind::Check, w.active && !w.minimized, 0, false), Some(Action::Window(w.id))));
    }
    if running {
        v.push(separator());
    }
    if app.installed {
        v.push(plain(if running { "New Window" } else { "Open" }, Action::Launch));
    }
    if running {
        v.push(plain("Show All Windows", Action::ShowAll));
    }
    if app.installed || app.kept {
        if !v.is_empty() {
            v.push(separator());
        }
        v.push((row("Options", MenuKind::Normal, false, 0, true), None));
        // a running app's icon stays until it quits, so it is a switch; without it, removing takes the icon away
        v.push(if running || !app.kept {
            (row("Keep in Bar", MenuKind::Check, app.kept, 1, false), Some(Action::Keep(!app.kept)))
        } else {
            (row("Remove from Bar", MenuKind::Normal, false, 1, false), Some(Action::Keep(false)))
        });
        if app.installed {
            v.push((row("Open at Login", MenuKind::Check, app.login, 1, false), Some(Action::Login(!app.login))));
        }
        if app.has_file {
            v.push((row("Show in Files", MenuKind::Normal, false, 1, false), Some(Action::Reveal)));
        }
    }
    // BL10043: a background app (running, no window) keeps Quit too: its windows are gone, so the process itself
    // is what Quit ends.
    if running || app.background {
        v.push(separator());
        v.push(if app.alt { plain("Force Quit", Action::ForceQuit) } else { plain("Quit", Action::Quit) });
    }
    v
}

/// The pins after Keep in Bar is switched for `app_id`: added at the end, or every spelling of it removed.
pub fn keep(pins: &[String], app_id: &str, on: bool) -> Vec<String> {
    let mut v: Vec<String> = pins.iter().filter(|p| on || !crate::bar::same_app(p, app_id)).cloned().collect();
    if on && !v.iter().any(|p| crate::bar::same_app(p, app_id)) {
        v.push(app_id.to_string());
    }
    v
}

/// `s` as one word of a shell command.
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

impl State {
    pub fn dock_menu_rows(&self) -> Vec<(MenuRow, Option<Action>)> {
        let Some(app_id) = self.app_window_menu.as_deref() else { return vec![] };
        rows(&App {
            windows: self.windows.iter().filter(|w| crate::bar::same_app(&w.app_id, app_id)).collect(),
            kept: self.is_pinned(app_id),
            // BL10043: a background app (running, no window) is still installed, so its menu keeps Open / Keep in Bar / Open at Login
            installed: self.app_window_menu_entry.is_some() || self.is_installed_app(app_id),
            background: self.is_background_app(app_id),
            login: self.app_window_menu_entry.as_ref().is_some_and(|e| e.login),
            has_file: self.app_window_menu_entry.as_ref().is_some_and(|e| e.file.is_some()),
            alt: self.alt_down,
        })
    }

    /// Open the menu of the icon `app_id`, under it (under the "+N" item when it is one of the hidden ones); a second right click
    /// on the same icon closes it.
    pub fn open_dock_menu(&mut self, app_id: &str) {
        use crate::bar::Element;
        if self.popup_kind() == Some(crate::popup::PopupKind::AppWindows) && self.app_window_menu.as_deref() != Some(app_id) {
            self.destroy_popup();
        }
        self.app_window_menu = Some(app_id.to_string());
        self.app_window_menu_entry = self.launcher_apps().iter().find(|a| crate::bar::same_app(&a.app_id, app_id)).map(|a| Entry {
            id: a.app_id.clone(),
            name: a.name.clone(),
            exec: a.exec.clone(),
            file: sankasi_app_discovery::desktop_file(&a.app_id),
            login: autostart::app_starts_in(&autostart::user_dir(), &autostart::system_dirs(), &a.app_id),
        });
        let at = |want: &dyn Fn(&Element) -> bool| self.layout.elements.iter().find(|(e, ..)| want(e)).map(|(_, x, ..)| *x as u32);
        let anchor = at(&|e| matches!(e, Element::AppIcon { app_id: a, .. } if crate::bar::same_app(a, app_id)))
            .or_else(|| at(&|e| matches!(e, Element::AppOverflow { .. })))
            .unwrap_or(0);
        self.toggle_popup(crate::popup::PopupKind::AppWindows, anchor);
        self.popup_selected = -1; // no row is chosen until the pointer or a key is on one
    }

    /// The selectable row under popup-local `y`.
    pub fn dock_menu_row_at(&self, y: f32) -> Option<usize> {
        let rows: Vec<MenuRow> = self.dock_menu_rows().into_iter().map(|r| r.0).collect();
        let i = crate::sni::menu_layout(&rows).rows.iter().position(|(top, h)| y >= *top && y < top + h)?;
        rows[i].selectable().then(|| rows[..i].iter().filter(|r| r.selectable()).count())
    }

    /// Carry out the `n`th selectable row and close the menu.
    pub fn dock_menu_choose(&mut self, n: usize) {
        let Some(action) = self.dock_menu_rows().into_iter().filter_map(|r| r.1).nth(n) else { return };
        let Some(app_id) = self.app_window_menu.clone() else { return };
        crate::debug::log(format!("dock menu: {action:?} for {app_id}"));
        self.close_popup();
        let mine = |w: &&WindowInfo| crate::bar::same_app(&w.app_id, &app_id);
        match action {
            Action::Window(id) => self.bring_up(&[id]),
            Action::ShowAll => {
                let ids: Vec<u64> = self.windows.iter().filter(mine).map(|w| w.id).collect();
                self.bring_up(&ids);
            }
            Action::Launch => self.launch_icon_app(&app_id),
            Action::Keep(on) => {
                let pins: Vec<String> = self.pinned_apps.iter().map(|p| p.id.clone()).collect();
                self.save_pins(&keep(&pins, &app_id, on));
            }
            Action::Login(on) => {
                let Some(e) = &self.app_window_menu_entry else { return };
                if let Err(err) = autostart::set_app_in(&autostart::user_dir(), &autostart::system_dirs(), &e.id, &e.name, &e.exec, on) {
                    log::warn!("BL9940: Open at Login for {}: {err}", e.id);
                }
            }
            Action::Reveal => {
                let Some(file) = self.app_window_menu_entry.as_ref().and_then(|e| e.file.clone()) else { return };
                if let Err(err) = self.activation.spawn_shell(&format!("sankasi-files {}", quote(&file.to_string_lossy()))) {
                    log::warn!("BL9940: Show in Files: {err}");
                }
            }
            // the bar does not know a window's process: the compositor does (launch_socket.rs `force-quit`);
            // a background app has no window, so its tray item's process is signalled instead (BL10043)
            Action::ForceQuit => {
                let windowed = self.windows.iter().any(|w| crate::bar::same_app(&w.app_id, &app_id));
                if windowed {
                    let ids: std::collections::BTreeSet<&str> = self.windows.iter().filter(mine).map(|w| w.app_id.as_str()).collect();
                    ids.iter().for_each(|id| self.send_launch_cmd(&format!("force-quit {id}\n")));
                } else {
                    self.quit_background_app(&app_id, true);
                }
            }
            // each window is asked to close, so an app with unsaved work can still ask; a background app
            // (no windows) is quit through its process (BL10043)
            Action::Quit => {
                if !self.quit_background_app(&app_id, false) {
                    self.windows.iter().filter(mine).filter_map(|w| w.handle.as_ref()).for_each(|h| h.close());
                }
            }
        }
    }

    /// Restore the windows that are minimised and focus the last one.
    fn bring_up(&self, ids: &[u64]) {
        let handles: Vec<_> = self.windows.iter().filter(|w| ids.contains(&w.id)).filter_map(|w| w.handle.as_ref().map(|h| (h, w.minimized))).collect();
        for (h, minimized) in &handles {
            if *minimized {
                h.unset_minimized();
            }
        }
        if let (Some((h, _)), Some(seat)) = (handles.last(), self.seat.as_ref()) {
            h.activate(seat);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(id: u64, title: &str, active: bool, minimized: bool) -> WindowInfo {
        WindowInfo { id, app_id: "files".into(), title: title.into(), active, minimized, icon: String::new(), handle: None, output_count: 0, output_ids: vec![], demands_attention: false }
    }
    fn text(app: &App) -> Vec<String> {
        rows(app).iter().map(|(r, a)| match r.entry.kind {
            MenuKind::Separator => "-".to_string(),
            _ => format!("{}{}{}", if r.entry.checked { "* " } else { "" }, r.entry.label, if a.is_none() { ":" } else { "" }),
        }).collect()
    }

    #[test]
    fn bl9940_a_running_app_lists_its_windows_and_can_be_kept_or_quit() {
        let w = [win(1, "Home", true, false), win(2, "", false, false), win(3, "Music", false, true)];
        let app = App { windows: w.iter().collect(), kept: true, installed: true, login: false, has_file: true, alt: false, background: false };
        assert_eq!(text(&app), ["* Home", "Window", "Music \u{2014} Minimized", "-", "New Window", "Show All Windows", "-", "Options:", "* Keep in Bar", "Open at Login", "Show in Files", "-", "Quit"]);
        let actions: Vec<Action> = rows(&app).into_iter().filter_map(|r| r.1).collect();
        assert_eq!(actions, [Action::Window(1), Action::Window(2), Action::Window(3), Action::Launch, Action::ShowAll, Action::Keep(false), Action::Login(true), Action::Reveal, Action::Quit]);
        // what is drawn as choosable is what has an action: the click and the keyboard count the same rows
        assert!(rows(&app).iter().all(|(r, a)| r.selectable() == a.is_some()));
        let alt = App { alt: true, login: true, windows: app.windows.clone(), ..app };
        assert_eq!(text(&alt)[text(&alt).len() - 4..], ["* Open at Login", "Show in Files", "-", "Force Quit"]);
        assert!(rows(&alt).iter().any(|r| r.1 == Some(Action::Login(false))) && rows(&alt).last().unwrap().1 == Some(Action::ForceQuit));
        let app = App { kept: false, ..app };
        assert!(text(&app).contains(&"Keep in Bar".to_string()) && rows(&app).iter().any(|r| r.1 == Some(Action::Keep(true))));
    }

    #[test]
    fn bl9940_an_app_that_is_not_running_opens_or_is_removed() {
        assert_eq!(text(&App { windows: vec![], kept: true, installed: true, login: false, has_file: true, alt: false, background: false }), ["Open", "-", "Options:", "Remove from Bar", "Open at Login", "Show in Files"]);
        assert_eq!(text(&App { windows: vec![], kept: true, installed: false, login: false, has_file: false, alt: false, background: false }), ["Options:", "Remove from Bar"], "an uninstalled app's icon can still be removed");
        let w = [win(1, "Tool", false, false)];
        assert_eq!(text(&App { windows: w.iter().collect(), kept: false, installed: false, login: false, has_file: false, alt: false, background: false }), ["Tool", "-", "Show All Windows", "-", "Quit"], "nothing to start, nothing to keep");
    }

    /// BL10043: a running app with no window (Slack after its last window closed) keeps Open, Options and Quit.
    #[test]
    fn bl10043_a_background_app_offers_open_options_and_quit() {
        let bg = |kept: bool, installed: bool, alt: bool| App {
            windows: Vec::<&WindowInfo>::new(), kept, installed, login: false, has_file: false, alt, background: true,
        };
        assert_eq!(text(&bg(false, true, false)), ["Open", "-", "Options:", "Keep in Bar", "Open at Login", "-", "Quit"]);
        let actions: Vec<Action> = rows(&bg(false, true, false)).into_iter().filter_map(|r| r.1).collect();
        assert_eq!(actions, [Action::Launch, Action::Keep(true), Action::Login(true), Action::Quit]);
        assert!(rows(&bg(false, true, false)).iter().all(|(r, a)| r.selectable() == a.is_some()));
        // pinned as well: the pin can be removed (the background icon stays while the app runs); Alt held: Force Quit
        assert!(text(&bg(true, true, false)).contains(&"Remove from Bar".to_string()));
        assert_eq!(text(&bg(false, true, true)).last().unwrap(), &"Force Quit");
        // an uninstalled background app (its tray item only) can still be quit
        assert_eq!(text(&bg(false, false, false)), ["-", "Quit"]);
    }

    #[test]
    fn bl9940_many_windows_still_fit_the_screen() {
        let w: Vec<WindowInfo> = (1..40).map(|i| win(i, "W", false, false)).collect();
        let r: Vec<MenuRow> = rows(&App { windows: w.iter().collect(), kept: true, installed: true, login: false, has_file: true, alt: false, background: false }).into_iter().map(|r| r.0).collect();
        assert!(crate::sni::menu_layout(&r).height < 720.0 - 40.0);
    }

    #[test]
    fn bl9940_keeping_adds_at_the_end_once_and_removing_takes_every_spelling() {
        let pins: Vec<String> = ["files", "org.sankasi.terminal"].map(String::from).to_vec();
        assert_eq!(keep(&pins, "store", true), ["files", "org.sankasi.terminal", "store"]);
        assert_eq!(keep(&pins, "sankasi-terminal", true), pins);
        assert_eq!(keep(&pins, "sankasi-terminal", false), ["files"]);
    }

    #[test]
    fn bl9940_a_path_is_one_word_for_the_shell() {
        let p = "/a b/it's $(x).desktop";
        let out = std::process::Command::new("sh").args(["-c", &format!("printf %s {}", quote(p))]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), p);
    }
}
