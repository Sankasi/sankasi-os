//! A dropdown with a popover list (look-and-feel section 2: popovers; 2.3: menu rows): the trigger shows the value, the list opens 4 px below
//! it (above when there is no room), rows are 32 px with 12 px left padding, arrow keys move the highlight, typing selects by prefix,
//! Enter picks, Escape closes without a change.

use crate::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

pub const ROW_H: i32 = 32;
pub const GAP: i32 = 4;
pub const PAD: i32 = 4;
pub const GUTTER: i32 = 8;
pub const MAX_ROWS: usize = 8;
/// Typing within this many ms of the last letter adds to the prefix; later it starts a new one.
pub const TYPE_RESET_MS: u64 = 800;
/// Popover open: 140 ms, translateY -4 to 0.
pub const OPEN_MS: u64 = 140;

/// Linux evdev key codes the windows deliver.
pub mod keys {
    pub const ESC: u32 = 1;
    pub const ENTER: u32 = 28;
    pub const KP_ENTER: u32 = 96;
    pub const SPACE: u32 = 57;
    pub const HOME: u32 = 102;
    pub const UP: u32 = 103;
    pub const END: u32 = 107;
    pub const DOWN: u32 = 108;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// nothing for the dropdown (the key or click was not its)
    Ignored,
    /// handled; redraw
    Handled,
    /// an option was chosen (the list closed)
    Chosen(usize),
    /// closed without a choice
    Closed,
}

#[derive(Clone, Debug)]
pub struct Dropdown {
    pub options: Vec<String>,
    pub selected: usize,
    pub open: bool,
    /// the row the keyboard or pointer is on
    pub highlight: usize,
    first_visible: usize,
    typed: String,
    typed_at: u64,
    opened_at: u64,
    /// where the list's rows were drawn last: (rect, option index)
    pub rows: Vec<(Rect, usize)>,
    pub popup: Rect,
}

impl Dropdown {
    pub fn new(options: &[&str], selected: usize) -> Dropdown {
        Dropdown { options: options.iter().map(|s| s.to_string()).collect(), selected, open: false, highlight: selected, first_visible: 0, typed: String::new(), typed_at: 0, opened_at: 0, rows: Vec::new(), popup: (0, 0, 0, 0) }
    }

    pub fn from_strings(options: Vec<String>, selected: usize) -> Dropdown {
        Dropdown { options, selected, open: false, highlight: selected, first_visible: 0, typed: String::new(), typed_at: 0, opened_at: 0, rows: Vec::new(), popup: (0, 0, 0, 0) }
    }

    pub fn value(&self) -> &str {
        self.options.get(self.selected).map(String::as_str).unwrap_or("")
    }

    pub fn open_at(&mut self, now_ms: u64) {
        self.open = true;
        self.highlight = self.selected.min(self.options.len().saturating_sub(1));
        self.opened_at = now_ms;
        self.typed.clear();
        self.scroll_to_highlight();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.rows.clear();
    }

    fn visible_rows(&self) -> usize {
        self.options.len().min(MAX_ROWS)
    }

    fn scroll_to_highlight(&mut self) {
        let v = self.visible_rows();
        if self.highlight < self.first_visible {
            self.first_visible = self.highlight;
        } else if self.highlight >= self.first_visible + v {
            self.first_visible = self.highlight + 1 - v;
        }
    }

    fn move_to(&mut self, i: usize) -> Outcome {
        self.highlight = i.min(self.options.len().saturating_sub(1));
        self.scroll_to_highlight();
        Outcome::Handled
    }

    fn choose(&mut self, i: usize) -> Outcome {
        self.selected = i;
        self.close();
        Outcome::Chosen(i)
    }

    /// A key (evdev code) while the list is open. Closed, Enter, Space, Up and Down open it (when `focused`).
    pub fn key(&mut self, code: u32, now_ms: u64) -> Outcome {
        if self.options.is_empty() {
            return Outcome::Ignored;
        }
        if !self.open {
            return match code {
                keys::ENTER | keys::KP_ENTER | keys::SPACE | keys::DOWN | keys::UP => {
                    self.open_at(now_ms);
                    Outcome::Handled
                }
                _ => Outcome::Ignored,
            };
        }
        match code {
            keys::ESC => {
                self.close();
                Outcome::Closed
            }
            keys::DOWN => self.move_to((self.highlight + 1).min(self.options.len() - 1)),
            keys::UP => self.move_to(self.highlight.saturating_sub(1)),
            keys::HOME => self.move_to(0),
            keys::END => self.move_to(self.options.len() - 1),
            keys::ENTER | keys::KP_ENTER => self.choose(self.highlight),
            _ => Outcome::Handled,
        }
    }

    /// Typed text: the first option starting with what was typed (a repeated letter steps through the options with that letter).
    pub fn type_text(&mut self, text: &str, now_ms: u64) -> Outcome {
        if !self.open || self.options.is_empty() {
            return Outcome::Ignored;
        }
        if now_ms.saturating_sub(self.typed_at) > TYPE_RESET_MS {
            self.typed.clear();
        }
        self.typed_at = now_ms;
        self.typed.push_str(&text.to_lowercase());
        let n = self.options.len();
        let same_letter = self.typed.chars().count() > 1 && self.typed.chars().all(|c| Some(c) == self.typed.chars().next());
        let (prefix, start) = if same_letter {
            (self.typed.chars().next().unwrap().to_string(), self.highlight + 1)
        } else {
            (self.typed.clone(), 0)
        };
        for k in 0..n {
            let i = (start + k) % n;
            if self.options[i].to_lowercase().starts_with(&prefix) {
                return self.move_to(i);
            }
        }
        Outcome::Handled
    }

    /// A click or hover at (x, y) while the list is open.
    pub fn click(&mut self, x: i32, y: i32) -> Outcome {
        if !self.open {
            return Outcome::Ignored;
        }
        if let Some((_, i)) = self.rows.iter().find(|(r, _)| inside(*r, x, y)).copied() {
            return self.choose(i);
        }
        // outside the list: it closes, and the click is not passed on
        self.close();
        Outcome::Closed
    }

    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        if let Some((_, i)) = self.rows.iter().find(|(r, _)| inside(*r, x, y)).copied() {
            if self.highlight != i {
                self.highlight = i;
                return true;
            }
        }
        false
    }

    /// The scroll wheel over the list.
    pub fn scroll(&mut self, dy: f64) -> bool {
        let v = self.visible_rows();
        let max = self.options.len().saturating_sub(v);
        let n = if dy > 0.0 { (self.first_visible + 1).min(max) } else { self.first_visible.saturating_sub(1) };
        let changed = n != self.first_visible;
        self.first_visible = n;
        changed
    }

    /// Where the list goes for a trigger and the window: (x, y, w, h), 4 px below, above when it does not fit, clamped to 8 px gutters.
    pub fn popup_rect(&self, trigger: Rect, bounds: (i32, i32)) -> Rect {
        let w = trigger.2.max(160);
        let h = self.visible_rows() as i32 * ROW_H + 2 * PAD;
        let x = trigger.0.min(bounds.0 - GUTTER - w).max(GUTTER);
        let below = trigger.1 + trigger.3 + GAP;
        let y = if below + h + GUTTER <= bounds.1 { below } else { (trigger.1 - GAP - h).max(GUTTER) };
        (x, y, w, h)
    }

    /// The trigger: the value and a chevron, an accent border while open.
    pub fn draw_trigger(&self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: Rect) {
        dropdown(buf, theme, fonts, r, self.value());
        if self.open {
            stroke(buf, r, 10.0, tok(theme, "accent"), mix(tok(theme, "surface"), tok(theme, "popover"), 0.0));
            dropdown_inner(buf, theme, fonts, r, self.value());
        }
    }

    /// The popover list over the page. Call last. `now_ms` drives the 140 ms rise (none when `reduce_motion`).
    pub fn draw_popup(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, trigger: Rect, bounds: (i32, i32), now_ms: u64, reduce_motion: bool) {
        self.rows.clear();
        if !self.open {
            return;
        }
        let mut r = self.popup_rect(trigger, bounds);
        let t = if reduce_motion { 1.0 } else { (now_ms.saturating_sub(self.opened_at) as f32 / OPEN_MS as f32).clamp(0.0, 1.0) };
        r.1 += (-4.0 * (1.0 - t)).round() as i32;
        self.popup = r;
        // e2: a soft contact shadow under the popover
        rrect_a(buf, (r.0 - 1, r.1 + 2, r.2 + 2, r.3 + 2), 11.0, [0, 0, 0], 0.30);
        stroke(buf, r, 10.0, mix(tok(theme, "surface"), tok(theme, "text_primary"), 0.14), tok(theme, "popover"));
        let v = self.visible_rows();
        for k in 0..v {
            let i = self.first_visible + k;
            let Some(label) = self.options.get(i) else { break };
            let row = (r.0 + PAD, r.1 + PAD + k as i32 * ROW_H, r.2 - 2 * PAD, ROW_H);
            // rows beside the curved corner cap their radius at outer minus inset
            let rad = 6.0;
            if i == self.selected {
                rrect(buf, row, rad, tok(theme, "selected"));
            }
            if i == self.highlight {
                rrect_a(buf, row, rad, tok(theme, "hover"), if i == self.selected { 0.5 } else { 1.0 });
            }
            if i == self.selected {
                fill(buf, (row.0 + 2, row.1 + 8, 3, row.3 - 16), tok(theme, "accent"));
            }
            let shown = fit(&fonts.body, label, row.2 - 24);
            text_row(buf, &mut fonts.body, row.0 + 12, row.1, row.3, &shown, tok(theme, "text_primary"));
            self.rows.push((row, i));
        }
        if self.options.len() > v {
            // a thin scroll thumb on the right edge
            let total = self.options.len() as f32;
            let th = ((v as f32 / total) * (r.3 - 2 * PAD) as f32).max(12.0) as i32;
            let ty = r.1 + PAD + ((self.first_visible as f32 / total) * (r.3 - 2 * PAD) as f32) as i32;
            rrect(buf, (r.0 + r.2 - 5, ty, 3, th), 1.5, mix(tok(theme, "popover"), tok(theme, "text_muted"), 0.6));
        }
    }
}

/// The trigger's inside (label and chevron) without its stroke, for redrawing over an accent border.
fn dropdown_inner(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: Rect, value: &str) {
    rrect(buf, (r.0 + 1, r.1 + 1, r.2 - 2, r.3 - 2), 9.0, tok(theme, "surface"));
    text_row(buf, &mut fonts.body, r.0 + 12, r.1, r.3, value, tok(theme, "text_primary"));
    let (cx, cy) = (r.0 + r.2 - 18, r.1 + r.3 / 2);
    let c = tok(theme, "text_secondary");
    for i in 0..4 {
        fill(buf, (cx - 4 + i, cy + 2 - i, 1, 2), c);
        fill(buf, (cx + 4 - i, cy + 2 - i, 1, 2), c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dd() -> Dropdown {
        Dropdown::new(&["None", "Daily", "Weekly", "Monthly", "Yearly"], 0)
    }

    #[test]
    fn rows_are_32_px_the_list_is_4_px_below_the_trigger_and_clamped() {
        let d = dd();
        let r = d.popup_rect((100, 100, 200, 36), (800, 600));
        assert_eq!(r, (100, 140, 200, 5 * 32 + 8), "4 px below the trigger");
        // not enough room below: above it
        let r = d.popup_rect((100, 500, 200, 36), (800, 600));
        assert_eq!(r.1 + r.3 + 4, 500, "above, 4 px clear of the trigger");
        // clamped to the right edge with an 8 px gutter; a narrow trigger gets at least 160 px
        let r = d.popup_rect((750, 100, 100, 36), (800, 600));
        assert_eq!((r.0 + r.2, r.2), (792, 160));
        // at most 8 rows show
        let big = Dropdown::from_strings((0..20).map(|i| i.to_string()).collect(), 0);
        assert_eq!(big.popup_rect((0, 0, 200, 36), (800, 900)).3, 8 * 32 + 8);
    }

    #[test]
    fn arrow_keys_move_enter_picks_escape_closes_without_a_change() {
        let mut d = dd();
        assert_eq!(d.key(keys::DOWN, 0), Outcome::Handled, "Down opens it");
        assert!(d.open);
        assert_eq!(d.key(keys::DOWN, 0), Outcome::Handled);
        assert_eq!(d.key(keys::DOWN, 0), Outcome::Handled);
        assert_eq!(d.highlight, 2);
        assert_eq!(d.key(keys::UP, 0), Outcome::Handled);
        assert_eq!(d.highlight, 1);
        assert_eq!(d.key(keys::END, 0), Outcome::Handled);
        assert_eq!(d.highlight, 4);
        assert_eq!(d.key(keys::DOWN, 0), Outcome::Handled);
        assert_eq!(d.highlight, 4, "stops at the end");
        assert_eq!(d.key(keys::HOME, 0), Outcome::Handled);
        assert_eq!(d.highlight, 0);
        d.key(keys::DOWN, 0);
        assert_eq!(d.key(keys::ESC, 0), Outcome::Closed);
        assert_eq!(d.selected, 0, "Escape changes nothing");
        d.open_at(0);
        d.key(keys::DOWN, 0);
        d.key(keys::DOWN, 0);
        assert_eq!(d.key(keys::ENTER, 0), Outcome::Chosen(2));
        assert_eq!((d.selected, d.value(), d.open), (2, "Weekly", false));
        // reopened on the current value
        d.open_at(0);
        assert_eq!(d.highlight, 2);
    }

    #[test]
    fn typing_selects_by_prefix_and_a_repeated_letter_steps() {
        let mut d = Dropdown::new(&["Mon", "Monthly", "Morning", "Tue"], 0);
        d.open_at(0);
        assert_eq!(d.type_text("t", 10), Outcome::Handled);
        assert_eq!(d.highlight, 3);
        // within 800 ms the letters add up: "mo" then "mon" then "mont"
        d.type_text("m", 2_000);
        assert_eq!(d.highlight, 0);
        d.type_text("o", 2_100);
        d.type_text("n", 2_200);
        d.type_text("t", 2_300);
        assert_eq!(d.highlight, 1, "Monthly");
        // after a pause it starts over
        d.type_text("m", 4_000);
        d.type_text("m", 4_100);
        assert_eq!(d.highlight, 1, "mm steps through the m options");
        // no match leaves the highlight
        d.type_text("z", 9_000);
        assert_eq!(d.highlight, 1);
        let mut closed = dd();
        assert_eq!(closed.type_text("d", 0), Outcome::Ignored, "closed: not its");
    }

    #[test]
    fn a_click_on_a_row_chooses_and_a_click_outside_closes() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 600);
        let mut fonts = Fonts::new();
        let mut d = dd();
        d.open_at(0);
        d.draw_popup(&mut buf, &theme, &mut fonts, (100, 100, 200, 36), (800, 600), 1000, false);
        assert_eq!(d.rows.len(), 5);
        let (r0, _) = d.rows[0];
        let (r1, _) = d.rows[1];
        assert_eq!((r0.3, r1.1 - r0.1), (32, 32), "32 px rows");
        assert_eq!(r0.0 - d.popup.0, 4, "4 px inside the popover");
        assert!(d.hover(r1.0 + 5, r1.1 + 5));
        assert_eq!(d.highlight, 1);
        assert_eq!(d.click(r1.0 + 5, r1.1 + 5), Outcome::Chosen(1));
        assert!(!d.open);
        d.open_at(0);
        d.draw_popup(&mut buf, &theme, &mut fonts, (100, 100, 200, 36), (800, 600), 1000, false);
        assert_eq!(d.click(5, 5), Outcome::Closed);
        assert_eq!(d.selected, 1);
    }

    #[test]
    fn the_selected_row_has_the_selected_fill_and_an_accent_marker() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 600);
        let mut d = dd();
        d.selected = 2;
        d.open_at(0);
        d.draw_popup(&mut buf, &theme, &mut Fonts::new(), (100, 100, 200, 36), (800, 600), 1000, true);
        let (row, _) = d.rows[2];
        assert_eq!(pixel(&buf, row.0 + 3, row.1 + 16), tok(&theme, "accent"), "the marker");
        assert_ne!(pixel(&buf, row.0 + 60, row.1 + 2), tok(&theme, "popover"), "selected fill under the highlight");
        let (other, _) = d.rows[4];
        assert_eq!(pixel(&buf, other.0 + 150, other.1 + 16), tok(&theme, "popover"), "other rows are the popover");
        // the rise: at the start of the 140 ms the list is 4 px higher
        let mut e = dd();
        e.open_at(1000);
        e.draw_popup(&mut buf, &theme, &mut Fonts::new(), (100, 100, 200, 36), (800, 600), 1000, false);
        let early = e.popup.1;
        e.draw_popup(&mut buf, &theme, &mut Fonts::new(), (100, 100, 200, 36), (800, 600), 1200, false);
        assert_eq!(early + 4, e.popup.1);
    }

    #[test]
    fn long_lists_scroll_and_keep_the_highlight_visible() {
        let mut d = Dropdown::from_strings((0..20).map(|i| format!("Zone {i}")).collect(), 0);
        d.open_at(0);
        for _ in 0..10 {
            d.key(keys::DOWN, 0);
        }
        assert!(d.highlight >= d.first_visible && d.highlight < d.first_visible + 8);
        assert_eq!(d.first_visible, 3);
        assert!(d.scroll(1.0));
        assert!(d.scroll(-1.0));
    }
}
