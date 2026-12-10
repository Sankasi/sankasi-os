//! BL2962: the location precision control of Settings > Privacy (docs/design/permission-prompts.md 7.3) as a real dropdown: the trigger
//! opens a popover list (sankasi-appui's dropdown: Precise, Approximate, Denied; arrow keys, type to select, Enter, Escape); a choice
//! takes effect at once, no confirmation. One list is open at a time; it is drawn last, over the pane.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_appui::dropdown::Outcome;
use sankasi_appui::{ActiveDropdown, Fonts};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;

struct Open {
    device: usize,
    app: usize,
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

/// Open the list of the `app`th app under the `device`th device, anchored on `trigger` (x, y, w, h).
pub fn open(device: usize, app: usize, trigger: (i32, i32, i32, i32)) {
    let r = crate::consent_review::current();
    let sel = r.devices.get(device).and_then(|d| d.apps.get(app)).map(|a| crate::consent_review::location_choice(&a.detail, &a.state)).unwrap_or(0);
    let options = crate::consent_review::LOCATION_CHOICES.iter().map(|s| s.to_string()).collect();
    let active = ActiveDropdown::open("location", options, sel, trigger, now_ms());
    OPEN.with(|o| *o.borrow_mut() = Some(Open { device, app, active }));
}

fn apply(device: usize, app: usize, choice: usize) {
    if let Err(e) = crate::consent_review::location_set(device, app, choice) {
        eprintln!("sankasi-settings: location precision: {e}");
    }
}

/// A click while the list is open: a row chooses, anything else closes it. The click is always the list's.
pub fn click(x: i32, y: i32) -> bool {
    let chosen = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let open = o.as_mut()?;
        let out = open.active.dd.click(x, y);
        let r = match out {
            Outcome::Chosen(i) => Some((open.device, open.app, i)),
            _ => None,
        };
        *o = None;
        Some(r)
    });
    match chosen {
        Some(Some((d, a, i))) => {
            apply(d, a, i);
            true
        }
        Some(None) => true,
        None => false,
    }
}

pub fn key(code: u32) -> bool {
    let (out, d, a) = match OPEN.with(|o| o.borrow_mut().as_mut().map(|op| (op.active.dd.key(code, now_ms()), op.device, op.app))) {
        Some(v) => v,
        None => return false,
    };
    match out {
        Outcome::Chosen(i) => {
            close();
            apply(d, a, i);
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

/// The open list's rows and popover rectangle (tests and focus code).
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
