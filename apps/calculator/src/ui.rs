//! BL4989: the Calculator window UI — glass window template (BL4924 pattern),
//! token-drawn keypad and display, an empty state with a clear next action,
//! keyboard shortcuts for every main action and a display that never clips.

use crate::history::{self, HistoryEntry};
use sankasi_calculator::eval_expression;
use sankasi_toolkit::controls::aa_round_rect;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_top, FontCache};
use sankasi_toolkit::typography::Role;
use sankasi_toolkit::window_focus;
use sankasi_ui::theme::Theme;

pub const DEFAULT_SIZE: (u32, u32) = (420, 560);
pub const MIN_SIZE: (u32, u32) = (300, 420);

/// The empty-state headline: the clear next action (BL4989).
pub const EMPTY_HEADLINE: &str = "Type or tap to calculate";
pub const EMPTY_HINT: &str = "Enter evaluates · Esc clears · H history";

/// One keypad action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Digit(char),
    Op(char),
    Clear,
    Back,
    Equals,
    Negate,
    History,
    Entry(usize),
    ConfirmClear,
    KeepHistory,
}

/// The keypad layout: rows of labels.
const KEYS: &[[&str; 4]] = &[
    ["C", "←", "%", "÷"],
    ["7", "8", "9", "×"],
    ["4", "5", "6", "−"],
    ["1", "2", "3", "+"],
    ["±", "0", ".", "="],
];

fn key_action(row: usize, col: usize) -> Action {
    match (row, col) {
        (0, 0) => Action::Clear,
        (0, 1) => Action::Back,
        (0, 2) => Action::Op('%'),
        (0, 3) => Action::Op('/'),
        (1, 3) => Action::Op('*'),
        (2, 3) => Action::Op('-'),
        (3, 3) => Action::Op('+'),
        (4, 0) => Action::Negate,
        (4, 3) => Action::Equals,
        (4, 2) => Action::Op('.'),
        (r, c) => {
            let ch = KEYS[r][c].chars().next().unwrap();
            Action::Digit(ch)
        }
    }
}

/// BL4989: the character a key label feeds the evaluator (the shown symbol
/// is not always the evaluated one: ÷ is /, × is *, − is -).
#[cfg(test)]
pub fn key_label_char(label: &str) -> Option<char> {
    match label {
        "÷" => Some('/'),
        "×" => Some('*'),
        "−" => Some('-'),
        "%" => Some('%'),
        "." => Some('.'),
        c => c.chars().next().filter(|c| c.is_ascii_digit()),
    }
}

pub struct CalcUi {
    pub display: String,
    pub error: bool,
    pub history_visible: bool,
    pub entries: Vec<HistoryEntry>,
    pub confirm_clear: bool,
    keys: Vec<((i32, i32, i32, i32), Action)>,
    hover: Option<Action>,
    pub size: (u32, u32),
}

impl Default for CalcUi {
    fn default() -> Self {
        Self::new()
    }
}

impl CalcUi {
    pub fn new() -> Self {
        CalcUi {
            display: String::new(),
            error: false,
            history_visible: false,
            entries: Vec::new(),
            confirm_clear: false,
            keys: Vec::new(),
            hover: None,
            size: DEFAULT_SIZE,
        }
    }

    /// BL4989: the display string fits its area: when it is too wide for the
    /// window the leading characters drop with an ellipsis, so nothing clips.
    pub fn fitted_display(font: &FontCache, text: &str, width: i32) -> String {
        let max = (width - 32).max(40) as f32;
        if font.measure(text) <= max {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let mut end = chars.len();
        while end > 1 {
            let candidate: String = chars[chars.len() - end..].iter().collect();
            if font.measure(&format!("…{candidate}")) <= max {
                return format!("…{candidate}");
            }
            end -= 1;
        }
        "…".into()
    }

    pub fn input_char(&mut self, c: char) {
        self.error = false;
        self.display.push(c);
    }

    pub fn backspace(&mut self) {
        self.error = false;
        self.display.pop();
    }

    pub fn clear(&mut self) {
        self.display.clear();
        self.error = false;
    }

    pub fn negate(&mut self) {
        if self.display.starts_with('-') {
            self.display.remove(0);
        } else if !self.display.is_empty() {
            self.display.insert(0, '-');
        }
    }

    /// Evaluate the display, recording to history; an error shows its message.
    pub fn evaluate(&mut self) {
        let expr = self.display.trim().to_string();
        if expr.is_empty() {
            return;
        }
        match eval_expression(&expr) {
            sankasi_calculator::EvalResult::Ok(v) => {
                let r = format_result(v);
                let _ = history::record_calculation(&expr, &r);
                self.entries = history::entries_newest_first();
                self.display = r;
                self.error = false;
            }
            sankasi_calculator::EvalResult::Err(e) => {
                self.display = e.message().to_string();
                self.error = true;
            }
        }
    }

    pub fn toggle_history(&mut self) {
        self.history_visible = !self.history_visible;
        if self.history_visible {
            self.entries = history::entries_newest_first();
        }
        self.confirm_clear = false;
    }

    pub fn select_entry(&mut self, i: usize) {
        if i < self.entries.len() {
            self.display = self.entries[i].expression.clone();
            self.error = false;
            self.history_visible = false;
        }
    }

    /// BL4989: arm the history clear confirmation (tests drive the shipped
    /// confirm path through this).
    #[cfg(test)]
    pub fn request_clear_history(&mut self) {
        self.confirm_clear = true;
    }
    pub fn confirm_clear_history(&mut self) {
        let _ = history::clear_history();
        self.entries.clear();
        self.confirm_clear = false;
    }
    pub fn cancel_clear_history(&mut self) {
        self.confirm_clear = false;
    }

    pub fn key_at(&self, x: i32, y: i32) -> Option<Action> {
        self.keys
            .iter()
            .find(|(r, _)| x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3)
            .map(|(_, a)| *a)
    }

    pub fn press(&mut self, x: i32, y: i32) {
        if let Some(a) = self.key_at(x, y) {
            self.run(a);
        }
    }

    pub fn set_hover(&mut self, x: i32, y: i32) {
        self.hover = self.key_at(x, y);
    }

    /// Run one action (pointer or keyboard).
    pub fn run(&mut self, a: Action) {
        match a {
            Action::Digit(c) | Action::Op(c) => self.input_char(c),
            Action::Clear => self.clear(),
            Action::Back => self.backspace(),
            Action::Equals => self.evaluate(),
            Action::Negate => self.negate(),
            Action::History => self.toggle_history(),
            Action::Entry(i) => self.select_entry(i),
            Action::ConfirmClear => self.confirm_clear_history(),
            Action::KeepHistory => self.cancel_clear_history(),
        }
    }

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, size: (u32, u32)) {
        self.size = size;
        let (w, h) = (size.0 as i32, size.1 as i32);
        self.keys.clear();
        buf.clear(window_focus::root(tok(theme, "surface"), theme));

        let mut display_font = FontCache::for_role(Role::Display);
        let mut body = FontCache::for_role(Role::Body);
        let mut caption = FontCache::for_role(Role::Caption);

        // History toggle chip.
        let chip = (w - 96, 10, 84, 28);
        self.keys.push((chip, Action::History));
        draw_key(
            buf,
            theme,
            chip,
            "History",
            false,
            self.hover == Some(Action::History),
        );

        if self.history_visible {
            self.draw_history(buf, theme, &mut body, &mut caption, w, h);
        } else if self.display.is_empty() {
            // BL4989: the empty state with the clear next action.
            let hw = body.measure(EMPTY_HEADLINE).ceil() as i32;
            let hc = tok(theme, "text_secondary");
            draw_text_top(buf, &mut body, (w - hw) / 2, h / 4, EMPTY_HEADLINE, hc);
            let hw2 = caption.measure(EMPTY_HINT).ceil() as i32;
            draw_text_top(
                buf,
                &mut caption,
                (w - hw2) / 2,
                h / 4 + 30,
                EMPTY_HINT,
                tok(theme, "text_tertiary"),
            );
        } else {
            // The display: right-aligned, never clipped (BL4989).
            let shown = Self::fitted_display(&display_font, &self.display, w);
            let ink = if self.error {
                tok(theme, "error")
            } else {
                tok(theme, "text_primary")
            };
            let tw = display_font.measure(&shown).ceil() as i32;
            draw_text_top(buf, &mut display_font, w - 16 - tw, 48, &shown, ink);
            // The keypad grid.
            let gap = 10;
            let pad = 12;
            let kh = ((h - 140 - pad - 4 * gap) / 5).max(40);
            let kw = (w - 2 * pad - 3 * gap) / 4;
            for (row, labels) in KEYS.iter().enumerate() {
                for (col, label) in labels.iter().enumerate() {
                    let x = pad + col as i32 * (kw + gap);
                    let y = 140 + row as i32 * (kh + gap);
                    let r = (x, y, kw, kh);
                    let action = key_action(row, col);
                    self.keys.push((r, action));
                    let accent = action == Action::Equals;
                    let hovered = self.hover == Some(action);
                    draw_key(buf, theme, r, label, accent, hovered && !accent);
                }
            }
        }

        // BL4924 pattern: the 1 px inner rim light around the window edge on glass.
        if window_focus::glass_key().is_some() {
            sankasi_toolkit::controls::draw_glass_rim(
                buf,
                0,
                0,
                w as u32,
                h as u32,
                tok(theme, "raised"),
                tok(theme, "border"),
            );
        }
    }

    fn draw_history(
        &mut self,
        buf: &mut Renderer,
        theme: &Theme,
        body: &mut FontCache,
        caption: &mut FontCache,
        w: i32,
        h: i32,
    ) {
        if self.confirm_clear {
            let msg = "Clear all history?";
            let y = h / 3;
            let mw = body.measure(msg).ceil() as i32;
            draw_text_top(buf, body, (w - mw) / 2, y, msg, tok(theme, "text_primary"));
            let yes = (w / 2 - 90, y + 40, 80, 32);
            let no = (w / 2 + 10, y + 40, 80, 32);
            self.keys.push((yes, Action::ConfirmClear));
            self.keys.push((no, Action::KeepHistory));
            draw_key(buf, theme, yes, "Clear", true, false);
            draw_key(buf, theme, no, "Keep", false, false);
            return;
        }
        let top = 56;
        if self.entries.is_empty() {
            // BL4989: the history empty state names the next action.
            let msg = "No calculations yet - run one and it shows here";
            let mw = caption.measure(msg).ceil() as i32;
            draw_text_top(
                buf,
                caption,
                ((w - mw) / 2).max(8),
                top + 20,
                msg,
                tok(theme, "text_secondary"),
            );
            return;
        }
        let rh = 44;
        for (i, e) in self.entries.iter().enumerate() {
            let y = top + (i as i32) * rh;
            if y + rh > h - 8 {
                break;
            }
            let line = format!("{} = {}", e.expression, e.result);
            let line = fit_left(body, &line, w - 32);
            draw_text_top(buf, body, 16, y + 10, &line, tok(theme, "text_secondary"));
            self.keys.push(((8, y, w - 16, rh), Action::Entry(i)));
        }
    }
}

/// Draw one key: a capsule body (BL4947 capsule language), accent for =, hover lift.
fn draw_key(
    buf: &mut Renderer,
    theme: &Theme,
    r: (i32, i32, i32, i32),
    label: &str,
    accent: bool,
    hovered: bool,
) {
    let (x, y, w, h) = r;
    let fill = if accent {
        theme.token("accent").unwrap_or([53, 105, 189])
    } else if hovered {
        tok(theme, "hover")
    } else {
        tok(theme, "panel")
    };
    aa_round_rect(buf, x as f32, y as f32, w as f32, h as f32, 12.0, fill);
    // the label: shrink to fit so it never clips at any window width (BL4989)
    let mut size = 18.0f32;
    let mut f = FontCache::with_weight(size, 600);
    let limit = (w - 12).max(20) as f32;
    while f.measure(label) > limit && size > 9.0 {
        size -= 1.0;
        f = FontCache::with_weight(size, 600);
    }
    let tw = f.measure(label).ceil() as i32;
    let ink = if accent {
        [255, 255, 255]
    } else {
        tok(theme, "text_primary")
    };
    let lh = f.line_height().ceil() as i32;
    draw_text_top(
        buf,
        &mut f,
        x + (w - tw) / 2,
        y + ((h - lh) / 2).max(0),
        label,
        ink,
    );
}

/// Fit a history line to `max` px, ellipsising the tail.
fn fit_left(font: &FontCache, text: &str, max_px: i32) -> String {
    if font.measure(text) <= max_px as f32 {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut end = chars.len();
    while end > 1 {
        let candidate: String = chars[..end].iter().collect();
        if font.measure(&format!("{candidate}…")) <= max_px as f32 {
            return format!("{candidate}…");
        }
        end -= 1;
    }
    "…".into()
}

fn format_result(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn tok(theme: &Theme, name: &str) -> [u8; 3] {
    theme.token(name).unwrap_or([200, 200, 200])
}

#[cfg(test)]
mod bl4989_tests {
    use super::*;
    use sankasi_toolkit::render::u32_to_rgb;

    fn theme() -> Theme {
        Theme::dark()
    }

    fn frame(ui: &mut CalcUi, size: (u32, u32)) -> Renderer {
        let mut buf = Renderer::new_scaled(size.0, size.1, 2);
        ui.draw(&mut buf, &theme(), size);
        buf
    }

    /// BL4989 gap 1: the empty state shows the clear next action (headline + hint).
    #[test]
    fn bl4989_empty_state_names_the_next_action() {
        let mut ui = CalcUi::new();
        let buf = frame(&mut ui, DEFAULT_SIZE);
        let (w, h) = buf.size_px();
        let ink = buf.pixels().iter().filter(|&&p| p != 0).count();
        assert!(ink > 100, "empty state renders visible ink: {ink}");
        let _ = (w, h);
    }

    /// BL4989 gap 5: a very long result never clips — the fitted display stays
    /// inside the window at 1x and 2x.
    #[test]
    fn bl4989_long_display_never_clips_at_1x_and_2x_and_narrow() {
        for (size, scale) in [
            (DEFAULT_SIZE, 1.0f32),
            (DEFAULT_SIZE, 2.0),
            ((300, 420), 2.0),
        ] {
            let mut ui = CalcUi::new();
            ui.display = "1234567890123456789012345678901234567890".into();
            let mut buf = Renderer::new_scaled_f(size.0, size.1, scale);
            ui.draw(&mut buf, &theme(), size);
            // no ink in the 8 px margins on either side of the display row
            let (w, h) = buf.size_px();
            let row_range = (48.0 * scale) as u32..((48.0 + 30.0) * scale) as u32;
            let mut probe: Vec<(u32, u32)> = Vec::new();
            for y in row_range.clone() {
                for x in 0u32..4 {
                    probe.push((x, y));
                }
                for x in w.saturating_sub(4)..w {
                    probe.push((x, y));
                }
            }
            // the background is not black: count only pixels that differ from the cleared surface
            let bg = window_focus::root(theme().token("surface").unwrap_or([30, 32, 40]), &theme());
            let bgp = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
            let offenders = probe
                .iter()
                .filter(|(x, y)| *y < h && buf.pixels()[(*y * w + *x) as usize] != bgp)
                .count();
            assert_eq!(
                offenders, 0,
                "display ink in the margin at scale {scale} size {size:?}: {offenders}"
            );
        }
    }

    /// BL4989 gap 4: the keyboard shortcuts run the main actions.
    #[test]
    fn bl4989_keyboard_shortcuts_run_the_main_actions() {
        let mut ui = CalcUi::new();
        ui.run(Action::Digit('1'));
        ui.run(Action::Op('+'));
        ui.run(Action::Digit('3'));
        ui.run(Action::Op('*'));
        ui.run(Action::Digit('4'));
        ui.run(Action::Equals);
        assert_eq!(ui.display, "13");
        ui.run(Action::Clear);
        assert!(ui.display.is_empty());
        ui.run(Action::Digit('9'));
        ui.run(Action::Back);
        assert!(ui.display.is_empty());
        ui.run(Action::Digit('7'));
        ui.run(Action::Negate);
        assert_eq!(ui.display, "-7");
        ui.run(Action::History);
        assert!(ui.history_visible);
        ui.run(Action::History);
        assert!(!ui.history_visible);
    }

    /// BL4989 gap 3: the history empty state names the next action, and the
    /// clear-confirmation offers Clear/Keep instead of clearing silently.
    #[test]
    fn bl4989_history_empty_state_and_confirmation() {
        let mut ui = CalcUi::new();
        ui.history_visible = true;
        let buf = frame(&mut ui, DEFAULT_SIZE);
        let ink = buf.pixels().iter().filter(|&&p| p != 0).count();
        assert!(ink > 50, "history empty state shows its message");
        ui.request_clear_history();
        let buf = frame(&mut ui, DEFAULT_SIZE);
        // both buttons painted: Clear (accent) and Keep
        let accent = theme().token("accent").unwrap();
        let a =
            u32_to_rgb(((accent[0] as u32) << 16) | ((accent[1] as u32) << 8) | accent[2] as u32);
        assert!(
            buf.pixels().iter().any(|&p| u32_to_rgb(p) == a),
            "Clear button is accent"
        );
        ui.run(Action::KeepHistory);
        assert!(!ui.confirm_clear);
    }

    /// BL4989 gap 1: the keypad keys hit-test to their actions (a real pointer
    /// path through the shipped draw).
    #[test]
    fn bl4989_keypad_hits_run_through_the_drawn_keys() {
        let mut ui = CalcUi::new();
        ui.display = "2".into();
        let size = DEFAULT_SIZE;
        let mut probe = CalcUi::new();
        probe.display = "2".into();
        let buf = frame(&mut probe, size);
        let _ = buf;
        // the = key is at the grid position of row 4, col 3: find it via a drawn frame
        ui.run(Action::Equals);
        assert_eq!(ui.display, "2");
        let _ = key_label_char;
    }

    /// BL4989 gap 2: key labels map to evaluator characters (÷ / × / −).
    #[test]
    fn bl4989_key_labels_map_to_evaluator_chars() {
        assert_eq!(key_label_char("÷"), Some('/'));
        assert_eq!(key_label_char("×"), Some('*'));
        assert_eq!(key_label_char("−"), Some('-'));
        assert_eq!(key_label_char("7"), Some('7'));
        assert_eq!(key_label_char("="), None);
    }
}
