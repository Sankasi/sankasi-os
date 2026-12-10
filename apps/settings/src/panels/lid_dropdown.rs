//! BL3027: lid close action dropdown (Suspend/Hibernate/Shutdown/Do Nothing) for Settings > Power.
//! The trigger opens a popover list using sankasi-appui's Dropdown (fast token 140 ms per look-and-feel §9);
//! a choice writes to logind.conf HandleLidSwitch via polkit-authenticated helper and updates desktop.json.
//! One list is open at a time; it is drawn last, over the pane.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_appui::dropdown::Outcome;
use sankasi_appui::{ActiveDropdown, Fonts};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;

/// Which lid action row is being edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LidTarget {
    Battery,
    Ac,
}

struct Open {
    target: LidTarget,
    active: ActiveDropdown,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) };
    static START: std::time::Instant = std::time::Instant::now();
}

fn now_ms() -> u64 {
    START.with(|s| s.elapsed().as_millis() as u64)
}

pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

pub fn close() {
    OPEN.with(|o| *o.borrow_mut() = None);
}

/// The four lid actions exposed by the dropdown (BL3027).
pub const LID_OPTIONS: [&str; 4] = ["suspend", "hibernate", "poweroff", "ignore"];

/// Human-readable label for a lid action word.
pub fn lid_option_label(word: &str) -> &'static str {
    match word {
        "hibernate" => "Hibernate",
        "poweroff" => "Shut down",
        "ignore" => "Do nothing",
        _ => "Suspend",
    }
}

/// Index of `word` in LID_OPTIONS, defaulting to 0 (suspend).
fn option_index(word: &str) -> usize {
    LID_OPTIONS.iter().position(|w| *w == word).unwrap_or(0)
}

/// Open the lid action dropdown anchored on `trigger` (x, y, w, h).
pub fn open(target: LidTarget, trigger: (i32, i32, i32, i32)) {
    let cfg = crate::desktop_config::load();
    let current = match target {
        LidTarget::Battery => &cfg.lid_close_action,
        LidTarget::Ac => &cfg.lid_close_action_ac,
    };
    let sel = option_index(current);
    let options: Vec<String> = LID_OPTIONS.iter().map(|w| lid_option_label(w).to_string()).collect();
    let active = ActiveDropdown::open("lid-action", options, sel, trigger, now_ms());
    OPEN.with(|o| *o.borrow_mut() = Some(Open { target, active }));
}

/// Apply the chosen lid action: write logind drop-in via polkit helper and persist to desktop.json.
fn apply(target: LidTarget, choice: usize) {
    let word = LID_OPTIONS.get(choice).copied().unwrap_or("suspend");
    let mut cfg = crate::desktop_config::load();
    match target {
        LidTarget::Battery => cfg.lid_close_action = word.to_string(),
        LidTarget::Ac => cfg.lid_close_action_ac = word.to_string(),
    }
    if let Err(e) = crate::power::apply_idle_lid_policy(cfg.suspend_timeout_secs, &cfg.lid_close_action, &cfg.lid_close_action_ac) {
        eprintln!("sankasi-settings: lid action: {e}");
    }
}

/// A click while the list is open: a row chooses, anything else closes it.
pub fn click(x: i32, y: i32) -> bool {
    let chosen = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let open = o.as_mut()?;
        let out = open.active.dd.click(x, y);
        let r = match out {
            Outcome::Chosen(i) => Some((open.target, i)),
            _ => None,
        };
        *o = None;
        Some(r)
    });
    match chosen {
        Some(Some((target, i))) => {
            apply(target, i);
            true
        }
        Some(None) => true,
        None => false,
    }
}

pub fn key(code: u32) -> bool {
    let (out, target) = match OPEN.with(|o| o.borrow_mut().as_mut().map(|op| (op.active.dd.key(code, now_ms()), op.target))) {
        Some(v) => v,
        None => return false,
    };
    match out {
        Outcome::Chosen(i) => {
            close();
            apply(target, i);
            true
        }
        Outcome::Closed => {
            close();
            true
        }
        Outcome::Handled => true,
        Outcome::Ignored => false,
    }
}

pub fn text(s: &str) -> bool {
    OPEN.with(|o| o.borrow_mut().as_mut().map(|op| op.active.dd.type_text(s, now_ms()) != Outcome::Ignored).unwrap_or(false))
}

pub fn hover(x: i32, y: i32) -> bool {
    OPEN.with(|o| o.borrow_mut().as_mut().map(|op| op.active.dd.hover(x, y)).unwrap_or(false))
}

pub fn scroll(dy: f64) -> bool {
    OPEN.with(|o| o.borrow_mut().as_mut().map(|op| op.active.dd.scroll(dy)).unwrap_or(false))
}

/// The open list's popup rectangle and row rects (for tests).
pub fn geometry() -> Option<((i32, i32, i32, i32), Vec<(i32, i32, i32, i32)>)> {
    OPEN.with(|o| o.borrow().as_ref().map(|op| (op.active.dd.popup, op.active.dd.rows.iter().map(|(r, _)| *r).collect())))
}

/// Draw the open list over the frame (call last).
pub fn draw(buf: &mut Renderer, theme: &Theme) {
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let Some(op) = o.as_mut() else { return };
        FONTS.with(|f| {
            let mut f = f.borrow_mut();
            let fonts = f.get_or_insert_with(Fonts::new);
            let (w, h) = buf.size();
            let reduce = crate::desktop_config::load().reduce_motion;
            op.active.dd.draw_popup(buf, theme, fonts, op.active.trigger, (w as i32, h as i32), now_ms(), reduce);
        });
    });
}

#[cfg(test)]
mod bl3027_tests {
    use super::*;

    #[test]
    fn bl3027_lid_options_has_four_entries() {
        assert_eq!(LID_OPTIONS.len(), 4, "BL3027: dropdown must offer exactly 4 lid actions");
    }

    #[test]
    fn bl3027_lid_options_includes_hibernate() {
        assert!(LID_OPTIONS.contains(&"hibernate"), "BL3027: Hibernate must be an option");
    }

    #[test]
    fn bl3027_lid_options_includes_suspend() {
        assert!(LID_OPTIONS.contains(&"suspend"), "BL3027: Suspend must be an option");
    }

    #[test]
    fn bl3027_lid_options_includes_poweroff() {
        assert!(LID_OPTIONS.contains(&"poweroff"), "BL3027: Shutdown must be an option");
    }

    #[test]
    fn bl3027_lid_options_includes_ignore() {
        assert!(LID_OPTIONS.contains(&"ignore"), "BL3027: Do Nothing must be an option");
    }

    #[test]
    fn bl3027_option_labels_are_human_readable() {
        assert_eq!(lid_option_label("suspend"), "Suspend");
        assert_eq!(lid_option_label("hibernate"), "Hibernate");
        assert_eq!(lid_option_label("poweroff"), "Shut down");
        assert_eq!(lid_option_label("ignore"), "Do nothing");
    }

    #[test]
    fn bl3027_option_index_defaults_to_suspend() {
        assert_eq!(option_index("unknown"), 0, "BL3027: unknown word must default to suspend index");
    }

    #[test]
    fn bl3027_option_index_maps_correctly() {
        assert_eq!(option_index("suspend"), 0);
        assert_eq!(option_index("hibernate"), 1);
        assert_eq!(option_index("poweroff"), 2);
        assert_eq!(option_index("ignore"), 3);
    }

    #[test]
    fn bl3027_dropdown_open_ms_is_fast_token() {
        // The Dropdown widget uses OPEN_MS = 140 which matches look-and-feel §9 fast token.
        assert_eq!(sankasi_appui::dropdown::OPEN_MS, 140, "BL3027: dropdown animation must use fast token (140 ms)");
    }

    #[test]
    fn bl3027_initially_not_open() {
        close();
        assert!(!is_open(), "BL3027: dropdown must start closed");
    }

    #[test]
    fn bl3027_geometry_none_when_closed() {
        close();
        assert!(geometry().is_none(), "BL3027: no geometry when closed");
    }
}