//! BL1753: a Settings value text ("55%") that changes cross-fades from the old value with a slight vertical shift, through the
//! one helper in `sankasi_motion::micro` the top bar uses too. The text sits on the card, so a fade is a mix of the text
//! colour towards the card colour.

use sankasi_motion::micro::AnimatedText;
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::Instant,
};

thread_local! {
    /// BL2083: values the person is dragging right now: their next draw shows the new text at once (no cross-fade).
    static DIRECT: RefCell<std::collections::HashSet<&'static str>> = RefCell::new(std::collections::HashSet::new());
    static TEXTS: RefCell<HashMap<&'static str, AnimatedText>> = RefCell::new(HashMap::new());
    static BASE: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn ms(now: Instant) -> f64 {
    let base = BASE.with(|b| match b.get() {
        Some(t) => t,
        None => {
            b.set(Some(now));
            now
        }
    });
    now.saturating_duration_since(base).as_secs_f64() * 1000.0
}

/// BL2083: the value `key` is being changed by direct input (a pointer on its slider): show its next text without easing. The
/// cross-fade stays for changes that come from somewhere else (a volume key, another app).
pub(crate) fn direct(key: &'static str) {
    DIRECT.with(|d| d.borrow_mut().insert(key));
}

/// Draw `text` right-aligned at `right`, `key` naming the value (one animated text per key).
pub(crate) fn draw_right(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, right: i32, y: i32, key: &'static str, text: &str, fg: [u8; 3], now: Instant) {
    let t = ms(now);
    let (frame, old) = TEXTS.with(|texts| {
        let mut texts = texts.borrow_mut();
        if DIRECT.with(|d| d.borrow_mut().remove(key)) {
            texts.remove(key);
        }
        let a = texts.entry(key).or_default();
        a.set(text, t);
        let (f, old) = a.frame(t, theme.reduce_motion);
        (f, old.to_string())
    });
    let card = sankasi_toolkit::controls::raised(theme);
    let mut put = |s: &str, alpha: f64, dy: f64| {
        if s.is_empty() || alpha <= 0.0 {
            return;
        }
        let w = font.measure(s).ceil() as i32;
        let colour = sankasi_toolkit::anim::mix(card, fg, alpha as f32);
        super::draw_text(buf, font, right - w, y + dy.round() as i32, s, colour);
    };
    if frame.done {
        put(text, 1.0, 0.0);
    } else {
        put(&old, frame.old_alpha, frame.old_dy);
        put(text, frame.new_alpha, frame.new_dy);
    }
}

/// A value text is still fading at `now` (redraw each frame while true).
pub(crate) fn animating(now: Instant, reduce_motion: bool) -> bool {
    let t = ms(now);
    TEXTS.with(|texts| texts.borrow().values().any(|a| a.animating(t, reduce_motion)))
}

#[cfg(test)]
pub(crate) fn reset() {
    TEXTS.with(|t| t.borrow_mut().clear());
    DIRECT.with(|d| d.borrow_mut().clear());
    BASE.with(|b| b.set(None));
}
