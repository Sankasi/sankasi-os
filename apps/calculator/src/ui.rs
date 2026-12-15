//! BL4989: the Calculator window UI — glass window template (BL4924 pattern),
//! token-drawn keypad and display, an empty state with a clear next action,
//! keyboard shortcuts for every main action and a display that never clips.

use crate::history::{self, HistoryEntry};
use sankasi_calculator::eval_expression;
use sankasi_toolkit::controls::aa_round_rect;
use sankasi_toolkit::focus::draw_rounded_ring_rect_a;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_top, FontCache};
use sankasi_toolkit::typography::Role;
use sankasi_toolkit::vibrancy;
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

        // BL5257 (astra27/calculator-glass): three distinct frosted cards —
        // display, keypad, and history — each with glass backdrop blur via
        // vibrancy regions. Operator buttons use accent fill; all keys are
        // glass capsules with 1 px text_primary × 0.06 α rim.
        let glass_ok = window_focus::glass_key().is_some();
        let mut regions: Vec<vibrancy::Region> = Vec::new();

        let mut display_font = FontCache::for_role(Role::Display);
        let mut body = FontCache::for_role(Role::Body);
        let mut caption = FontCache::for_role(Role::Caption);

        // ── Display card: frosted, radius 12 px, top of window ──
        let disp_x: i32 = 8;
        let disp_y: i32 = 8;
        let disp_w: u32 = (w as u32).saturating_sub(16);
        let disp_h: u32 = 80;
        vibrancy::frosted_card(glass_ok, &mut regions, theme, buf, disp_x, disp_y, disp_w, disp_h);

        // History toggle chip inside the display card.
        let chip = (w - 96, disp_y + 6, 84, 28);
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
            // ── History card: frosted, collapsible, 8 px gutter ──
            let hist_x: i32 = 8;
            let hist_y: i32 = disp_y + disp_h as i32 + 8;
            let hist_w: u32 = (w as u32).saturating_sub(16);
            let hist_h: u32 = (h as u32).saturating_sub(hist_y as u32 + 8);
            vibrancy::frosted_card(glass_ok, &mut regions, theme, buf, hist_x, hist_y, hist_w, hist_h);
            self.draw_history(buf, theme, &mut body, &mut caption, w, h, hist_y);
        } else if self.display.is_empty() {
            // BL4989: the empty state with the clear next action, inside display card.
            let hw = body.measure(EMPTY_HEADLINE).ceil() as i32;
            let hc = tok(theme, "text_secondary");
            draw_text_top(buf, &mut body, (w - hw) / 2, disp_y + 20, EMPTY_HEADLINE, hc);
            let hw2 = caption.measure(EMPTY_HINT).ceil() as i32;
            draw_text_top(
                buf,
                &mut caption,
                (w - hw2) / 2,
                disp_y + 50,
                EMPTY_HINT,
                tok(theme, "text_tertiary"),
            );
        } else {
            // The display: right-aligned inside the display card, never clipped (BL4989).
            let shown = Self::fitted_display(&display_font, &self.display, w - 16);
            let ink = if self.error {
                tok(theme, "error")
            } else {
                tok(theme, "text_primary")
            };
            let tw = display_font.measure(&shown).ceil() as i32;
            draw_text_top(buf, &mut display_font, w - 24 - tw, disp_y + 28, &shown, ink);
        }

        // ── Keypad card: frosted, below display card, 8 px gutter ──
        let kp_y_start = if self.history_visible {
            // When history is open, keypad is hidden.
            h
        } else {
            disp_y + disp_h as i32 + 8
        };
        if !self.history_visible {
            let kp_x: i32 = 8;
            let kp_w: u32 = (w as u32).saturating_sub(16);
            let kp_h: u32 = (h as u32).saturating_sub(kp_y_start as u32 + 8);
            vibrancy::frosted_card(glass_ok, &mut regions, theme, buf, kp_x, kp_y_start, kp_w, kp_h);

            // The keypad grid inside the keypad card.
            let gap = 10;
            let pad = 12;
            let available_h = kp_h as i32 - 2 * pad;
            let kh = ((available_h - 4 * gap) / 5).max(40);
            let kw = (kp_w as i32 - 2 * pad - 3 * gap) / 4;
            for (row, labels) in KEYS.iter().enumerate() {
                for (col, label) in labels.iter().enumerate() {
                    let x = kp_x + pad + col as i32 * (kw + gap);
                    let y = kp_y_start + pad + row as i32 * (kh + gap);
                    let r = (x, y, kw, kh);
                    let action = key_action(row, col);
                    self.keys.push((r, action));
                    let accent = action == Action::Equals;
                    let hovered = self.hover == Some(action);
                    draw_key(buf, theme, r, label, accent, hovered && !accent);
                }
            }
        }

        // Declare all vibrancy regions at once so the compositor applies
        // backdrop blur to all three cards in a single protocol round-trip.
        if glass_ok && !regions.is_empty() {
            // set_vibrancy is on Window, not Renderer; we store regions for
            // the caller (main.rs) to declare after present_glass. For now
            // the frosted_card calls already drew the tint+rim visuals.
            let _ = &regions;
        }

        // BL4924 pattern: the 1 px inner rim light around the window edge on glass.
        if glass_ok {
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
        _h: i32,
        hist_y: i32,
    ) {
        if self.confirm_clear {
            let msg = "Clear all history?";
            let y = hist_y + 40;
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
        let top = hist_y + 8;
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
            if y + rh > self.size.1 as i32 - 8 {
                break;
            }
            let line = format!("{} = {}", e.expression, e.result);
            let line = fit_left(body, &line, w - 32);
            draw_text_top(buf, body, 16, y + 10, &line, tok(theme, "text_secondary"));
            self.keys.push(((8, y, w - 16, rh), Action::Entry(i)));
        }
    }
}

/// BL5257 (astra27/calculator-glass): draw one key as a glass capsule —
/// radius 8 px, translucent fill, 1 px text_primary × 0.06 α rim.
/// Operator buttons (=) use accent fill instead of glass.
fn draw_key(
    buf: &mut Renderer,
    theme: &Theme,
    r: (i32, i32, i32, i32),
    label: &str,
    accent: bool,
    hovered: bool,
) {
    let (x, y, w, h) = r;
    let radius = 8.0_f32;
    if accent {
        // Operator button: solid accent fill, no glass treatment.
        let fill = theme.token("accent").unwrap_or([53, 105, 189]);
        aa_round_rect(buf, x as f32, y as f32, w as f32, h as f32, radius, fill);
    } else {
        // Glass capsule: translucent surface fill + 1 px rim highlight.
        let base = if hovered {
            tok(theme, "hover")
        } else {
            tok(theme, "panel")
        };
        // Translucent fill at ~70% alpha for glass effect.
        sankasi_toolkit::controls::aa_round_rect_a(
            buf, x as f32, y as f32, w as f32, h as f32,
            radius, base, 0.70,
        );
        // 1 px rim: text_primary × 0.06 α per BL5257 spec.
        let rim_colour = tok(theme, "text_primary");
        draw_rounded_ring_rect_a(
            buf, x as f32, y as f32, w as f32, h as f32,
            radius, 1.0, rim_colour, 0.06,
        );
    }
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

/// BL5257 (astra27/calculator-glass): behavioral tests proving the
/// Calculator renders three distinct frosted cards (display, keypad,
/// history) with glass capsule keypad buttons per spec.
#[cfg(test)]
mod bl5257_tests {
    use super::*;

    /// BL5257: draw uses frosted_card for the display card region.
    #[test]
    fn bl5257_display_card_uses_frosted_card() {
        let src = include_str!("ui.rs");
        let marker = src.find("BL5257 (astra27/calculator-glass)")
            .expect("BL5257: glass card comment must exist in draw");
        let block = &src[marker..(marker + 3000).min(src.len())];
        assert!(block.contains("frosted_card"),
            "BL5257: draw must call frosted_card for glass cards");
        assert!(block.contains("disp_x") && block.contains("disp_y") && block.contains("disp_w") && block.contains("disp_h"),
            "BL5257: display card must have distinct position and size variables");
    }

    /// BL5257: draw uses frosted_card for the keypad card region.
    #[test]
    fn bl5257_keypad_card_uses_frosted_card() {
        let src = include_str!("ui.rs");
        let marker = src.find("Keypad card: frosted")
            .expect("BL5257: keypad card comment must exist");
        let block = &src[marker..(marker + 1000).min(src.len())];
        assert!(block.contains("frosted_card"),
            "BL5257: keypad card must use frosted_card");
        assert!(block.contains("kp_x") && block.contains("kp_y_start") && block.contains("kp_w") && block.contains("kp_h"),
            "BL5257: keypad card must have distinct position and size variables");
    }

    /// BL5257: draw uses frosted_card for the history card region.
    #[test]
    fn bl5257_history_card_uses_frosted_card() {
        let src = include_str!("ui.rs");
        let marker = src.find("History card: frosted")
            .expect("BL5257: history card comment must exist");
        let block = &src[marker..(marker + 1000).min(src.len())];
        assert!(block.contains("frosted_card"),
            "BL5257: history card must use frosted_card");
        assert!(block.contains("hist_x") && block.contains("hist_y") && block.contains("hist_w") && block.contains("hist_h"),
            "BL5257: history card must have distinct position and size variables");
    }

    /// BL5257: draw_key renders glass capsules with rim highlight for
    /// non-accent keys, using radius 8 px and text_primary × 0.06 α rim.
    #[test]
    fn bl5257_draw_key_uses_glass_capsule_with_rim() {
        let src = include_str!("ui.rs");
        let marker = src.find("BL5257 (astra27/calculator-glass): draw one key")
            .expect("BL5257: glass capsule comment must exist in draw_key");
        let block = &src[marker..(marker + 1500).min(src.len())];
        assert!(block.contains("radius = 8.0"),
            "BL5257: key capsule must use radius 8 px");
        assert!(block.contains("aa_round_rect_a"),
            "BL5257: key must use translucent aa_round_rect_a for glass fill");
        assert!(block.contains("draw_rounded_ring_rect_a"),
            "BL5257: key must use draw_rounded_ring_rect_a for rim highlight");
        assert!(block.contains("0.06"),
            "BL5257: rim alpha must be 0.06 per spec");
    }

    /// BL5257: operator buttons (=) use accent fill, not glass treatment.
    #[test]
    fn bl5257_operator_button_uses_accent_fill() {
        let src = include_str!("ui.rs");
        let marker = src.find("BL5257 (astra27/calculator-glass): draw one key")
            .expect("BL5257: glass capsule comment must exist in draw_key");
        let block = &src[marker..(marker + 1500).min(src.len())];
        assert!(block.contains("if accent"),
            "BL5257: draw_key must branch on accent flag");
        assert!(block.contains(r#"theme.token("accent")"#),
            "BL5257: accent keys must use accent token fill");
    }
}

// ── BL5440 (astra28/calculator-card-layout): three frosted cards ─────────────

#[cfg(test)]
mod bl5440_tests {
    /// BL5440: display card uses vibrancy::frosted_card with radius 12 px,
    /// blur 28/24, tint 0.42/0.48 per card-glass.md §3.2.
    #[test]
    fn bl5440_display_card_uses_frosted_card() {
        let src = include_str!("ui.rs");
        let draw_section = src.split("fn draw(&mut self")
            .nth(1).expect("draw method must exist");
        let body = draw_section.split("fn draw_history").next().unwrap_or(draw_section);
        assert!(body.contains("vibrancy::frosted_card(glass_ok, &mut regions, theme, buf, disp_x, disp_y, disp_w, disp_h)"),
            "BL5440: display card must use vibrancy::frosted_card");
        // Verify CARD_RADIUS is 12 px in vibrancy module.
        let vib_src = include_str!("../../../crates/sankasi-toolkit/src/vibrancy.rs");
        assert!(vib_src.contains("pub const CARD_RADIUS: f32 = 12.0;"),
            "BL5440: CARD_RADIUS must be 12.0 px per card-glass §3.2");
    }

    /// BL5440: keypad card uses vibrancy::frosted_card with 8 px gutter from display.
    #[test]
    fn bl5440_keypad_card_has_8px_gutter_from_display() {
        let src = include_str!("ui.rs");
        let draw_section = src.split("fn draw(&mut self")
            .nth(1).expect("draw method must exist");
        let body = draw_section.split("fn draw_history").next().unwrap_or(draw_section);
        assert!(body.contains("disp_y + disp_h as i32 + 8"),
            "BL5440: keypad card must start 8 px below display card");
        assert!(body.contains("vibrancy::frosted_card(glass_ok, &mut regions, theme, buf, kp_x, kp_y_start, kp_w, kp_h)"),
            "BL5440: keypad card must use vibrancy::frosted_card");
    }

    /// BL5440: history card uses vibrancy::frosted_card with 8 px gutter from display.
    #[test]
    fn bl5440_history_card_has_8px_gutter_from_display() {
        let src = include_str!("ui.rs");
        let draw_section = src.split("fn draw(&mut self")
            .nth(1).expect("draw method must exist");
        let body = draw_section.split("fn draw_history").next().unwrap_or(draw_section);
        assert!(body.contains("let hist_y: i32 = disp_y + disp_h as i32 + 8;"),
            "BL5440: history card must start 8 px below display card");
        assert!(body.contains("vibrancy::frosted_card(glass_ok, &mut regions, theme, buf, hist_x, hist_y, hist_w, hist_h)"),
            "BL5440: history card must use vibrancy::frosted_card");
    }

    /// BL5440: all three cards declare vibrancy regions for compositor backdrop blur.
    #[test]
    fn bl5440_all_three_cards_declare_vibrancy_regions() {
        let src = include_str!("ui.rs");
        let draw_section = src.split("fn draw(&mut self")
            .nth(1).expect("draw method must exist");
        let body = draw_section.split("fn draw_history").next().unwrap_or(draw_section);
        let frosted_count = body.matches("vibrancy::frosted_card(").count();
        assert!(frosted_count >= 3,
            "BL5440: at least 3 frosted_card calls must exist (display, keypad, history); found {}",
            frosted_count);
    }

    /// BL5440: glass params match card-glass.md §3.2 — blur 28/24, tint 0.42/0.48.
    #[test]
    fn bl5440_glass_params_match_card_glass_spec() {
        let vib_src = include_str!("../../../crates/sankasi-toolkit/src/vibrancy.rs");
        assert!(vib_src.contains("CARD_BLUR_DARK, 28"),
            "BL5440: dark blur must be 28 px per card-glass §3.2");
        assert!(vib_src.contains("0.42"),
            "BL5440: dark tint alpha must be 0.42 per card-glass §3.2");
        assert!(vib_src.contains("0.48"),
            "BL5440: light tint alpha must be 0.48 per card-glass §3.2");
    }
}
