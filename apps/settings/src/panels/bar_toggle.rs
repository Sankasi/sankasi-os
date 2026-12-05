//! BL2469: Settings > Display > "Show top bar" for the selected monitor (docs/design/display-bar-toggle.md). Under the Night Light
//! block, only with several monitors (a lone monitor has no row: hiding its bar would leave no way to the shell), a 56 px row like
//! its neighbours with the top bar glyph, the label, the helper text and a 40 x 22 switch; the whole row is one target. Switching
//! the last visible bar off is refused: the switch goes toward off for 80 ms and springs back, and a 2 s note says why.

use super::*;
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// The row's height (the Variable refresh rate row's, the same label and helper lines).
pub const ROW_H: i32 = 56;
/// How long the switch shows the refused change before it springs back, and how long the note stays.
const NUDGE: Duration = Duration::from_millis(80);
const NOTE: Duration = Duration::from_secs(2);

pub const LABEL: &str = "Show top bar";
pub const HELPER: &str = "Hide to give apps more vertical space on this display.";

thread_local! {
    /// The monitor whose last bar was refused, and when.
    static REFUSED: RefCell<Option<(String, Instant)>> = const { RefCell::new(None) };
}

/// Remember that switching the bar off on `name` was refused (the note and the switch's nudge follow).
pub(crate) fn refuse(name: &str) {
    REFUSED.with(|r| *r.borrow_mut() = Some((name.to_string(), Instant::now())));
}

/// Test: forget a refusal.
#[cfg(test)]
pub(crate) fn reset() {
    REFUSED.with(|r| *r.borrow_mut() = None);
}

/// Whether the note for `name` is up at `now`, and whether the switch is still in its 80 ms nudge toward off.
fn state_of(name: &str, now: Instant) -> (bool, bool) {
    REFUSED.with(|r| match r.borrow().as_ref() {
        Some((n, at)) if n == name => (now.duration_since(*at) < NOTE, now.duration_since(*at) < NUDGE),
        _ => (false, false),
    })
}

/// The top bar glyph: a horizontal line with three dots beneath, 18 x 18 in a 28 x 28 target.
fn glyph(buf: &mut Renderer, x: i32, y: i32, ink: [u8; 3]) {
    buf.fill_rect(x, y + 2, 18, 2, ink);
    for i in 0..3 {
        buf.fill_circle(x + 3 + i * 6, y + 11, 1, ink);
    }
}

/// Draw the row at `(x, cy)` across `card_w` for monitor `name`; returns the y below it (and its note, while it is up).
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, cy: i32, card_w: u32, name: &str) -> i32 {
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let shown = crate::desktop_config::output_bar_setting(name);
    let (note, nudge) = state_of(name, Instant::now());
    draw_card(buf, theme, x, cy, card_w, ROW_H as u32);
    // the glyph in its 28 x 28 target, at rest in the secondary ink and in the primary one when the row is the focus
    let hover = hits::interaction(x, cy, card_w, ROW_H as u32).hovered;
    glyph(buf, x + 12 + 5, cy + (ROW_H - 18) / 2, if hover { theme.fg } else { muted });
    let tx = x + 12 + 28 + 6;
    draw_text(buf, font, tx, cy + 10, LABEL, theme.fg);
    draw_text(buf, font, tx, cy + 30, HELPER, muted);
    let (vx, vy) = toggle_slot(x, card_w, cy, ROW_H as u32);
    // a refused switch-off shows off for 80 ms (nothing with reduced motion), then springs back to on
    draw_toggle(buf, vx, vy, shown && !(nudge && !theme.reduce_motion), theme);
    hits::add(x, cy, card_w, ROW_H as u32, Act::BarOutput(name.to_string()));
    let mut end = cy + ROW_H;
    if note {
        draw_text(buf, font, tx, end + 4, crate::desktop_config::BAR_LAST_MESSAGE, muted);
        end += 24;
    }
    end
}
