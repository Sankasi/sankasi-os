//! Terminal emulation beyond the basics, as methods of `TerminalState` (a child module of `term`, so it reaches its private parts):
//! Clear Scrollback and Reset (BL2204), program titles from OSC 0 and OSC 2 (BL2205), the alternate screen, application keys, mouse and
//! focus reporting (BL2206), cursor shape requests (BL2212), OSC 52 clipboard writes (BL2213) and the scroll preferences (BL2210).

use super::*;
use crate::config::CursorStyle;

/// BL2205: the longest title kept, in characters.
pub const TITLE_MAX: usize = 256;

/// BL2205: a title from the program, made safe to show: control characters removed, at most [`TITLE_MAX`] characters.
pub fn sanitize_title(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control()).take(TITLE_MAX).collect::<String>().trim().to_string()
}

/// BL2206: the screen that is not showing while the alternate screen is.
pub struct AltScreen {
    grid: Vec<Vec<Cell>>,
    cursor: (usize, usize),
}

/// BL2213: what a program may do to the clipboard with OSC 52.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Osc52Policy {
    Deny,
    Allow,
    /// Ask once per tab; the answer holds for the rest of the tab's life.
    #[default]
    Ask,
}

impl Osc52Policy {
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "deny" | "off" | "never" => Self::Deny,
            "allow" | "on" | "always" => Self::Allow,
            _ => Self::Ask,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Deny => "deny",
            Self::Allow => "allow",
            Self::Ask => "ask",
        }
    }
}

/// BL2213: the largest clipboard write accepted, decoded, in bytes.
pub const OSC52_MAX: usize = 100_000;

/// vte 0.13's OSC buffer (MAX_OSC_RAW): longer strings arrive cut off.
const PARSER_OSC_LIMIT: usize = 1024;

#[derive(Default)]
pub struct Osc52 {
    pub policy: Osc52Policy,
    /// The tab's answer to the question (None: not asked yet).
    pub decision: Option<bool>,
    /// A write waiting for the answer.
    pub pending: Option<String>,
    /// How many times the question was put (once per tab).
    pub prompts: u32,
    /// Reads and oversized writes refused since the tab began (for the log and the tests).
    pub refused: u32,
}

/// BL2206: one mouse event as the program wants to hear of it.
#[derive(Clone, Copy, Debug)]
pub struct MouseEvent {
    /// 0 left, 1 middle, 2 right, 64 wheel up, 65 wheel down
    pub button: u8,
    pub pressed: bool,
    /// the pointer moved (a drag with a button held, or plain motion)
    pub motion: bool,
    pub col: usize,
    pub row: usize,
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a') as u32 + 26),
            b'0'..=b'9' => Some((c - b'0') as u32 + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        acc = (acc << 6) | val(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

impl TerminalState {
    // ---- BL2204: Clear Scrollback and Reset -----------------------------------------------------------------------------------------

    /// Ctrl+Shift+K: the history is emptied, the screen is kept.
    pub fn clear_scrollback(&mut self) {
        self.scrollback = Scrollback::new(self.max_scrollback);
        self.scroll_offset = 0;
        self.scroll_held = false;
        self.search_match_index = None;
        self.search_total_matches = 0;
        if self.search_active {
            self.refresh_search_query();
        }
    }

    /// RIS (`ESC c`) and the Reset command: the screen, history, attributes, modes, cursor shape and titles go back to the defaults. The
    /// profile (cursor style and blink, scroll options, the OSC 52 policy) is kept: it is not the program's to change.
    pub fn full_reset(&mut self) {
        if let Some(alt) = self.alt.take() {
            self.grid = alt.grid;
        }
        for row in self.grid.iter_mut() {
            row.fill(Cell::default());
        }
        self.cursor = (0, 0);
        self.saved_cursor = None;
        self.current_fg = None;
        self.current_bg = None;
        self.current_bold = false;
        self.current_hyperlink_url = None;
        self.bracketed_paste_mode = false;
        self.app_cursor_keys = false;
        self.app_keypad = false;
        self.mouse_mode = 0;
        self.mouse_sgr = false;
        self.focus_reporting = false;
        self.cursor_style = self.profile_cursor_style;
        self.cursor_blink_request = None;
        self.program_title = None;
        self.pending_window_title = None;
        self.osc52.pending = None;
        self.bell_flash = 0.0;
        self.bell_pending = false;
        self.clear_scrollback();
    }

    // ---- BL2205: titles ------------------------------------------------------------------------------------------------------------

    /// OSC 0 and OSC 2: the program's title (empty clears it).
    pub fn set_program_title(&mut self, raw: &str) {
        let t = sanitize_title(raw);
        if t.is_empty() {
            self.program_title = None;
        } else {
            self.program_title = Some(t.clone());
            self.pending_window_title = Some(t);
        }
    }

    // ---- BL2206: alternate screen, application keys, mouse and focus -----------------------------------------------------------------

    pub fn on_alt_screen(&self) -> bool {
        self.alt.is_some()
    }

    /// DECSC: remember the cursor.
    pub fn save_cursor(&mut self) {
        self.saved_cursor = Some(self.cursor);
    }

    /// DECRC: go back to the remembered cursor.
    pub fn restore_cursor(&mut self) {
        if let Some((r, c)) = self.saved_cursor {
            self.cursor = (r.min(self.rows.saturating_sub(1)), c.min(self.cols.saturating_sub(1)));
        }
    }

    /// Modes 47, 1047 and 1049: the alternate screen, which has no history of its own and leaves the main screen's untouched. 1049 also
    /// saves the cursor on the way in and restores it on the way out.
    pub fn set_alt_screen(&mut self, on: bool, save_cursor: bool) {
        if on == self.alt.is_some() {
            return;
        }
        if on {
            if save_cursor {
                self.save_cursor();
            }
            let blank = vec![vec![Cell::default(); self.cols]; self.rows];
            let main = std::mem::replace(&mut self.grid, blank);
            self.alt = Some(AltScreen { grid: main, cursor: self.cursor });
            self.cursor = (0, 0);
            self.scroll_offset = 0;
        } else if let Some(main) = self.alt.take() {
            self.grid = main.grid;
            self.cursor = main.cursor;
            if save_cursor {
                self.restore_cursor();
            }
        }
    }

    /// The bytes an arrow key (`A` up, `B` down, `C` right, `D` left) sends: `ESC O x` in application cursor mode, `ESC [ x` otherwise.
    pub fn arrow_bytes(&self, dir: char) -> Vec<u8> {
        let mut v = vec![0x1b, if self.app_cursor_keys { b'O' } else { b'[' }];
        v.push(dir as u8);
        v
    }

    /// The report of a mouse event for the program, None when no mouse mode is on, when Shift is held (it forces the terminal's own
    /// selection), or when the mode does not report this kind of event. SGR (1006) or the old X10 byte encoding.
    pub fn mouse_report(&self, e: MouseEvent) -> Option<Vec<u8>> {
        if self.mouse_mode == 0 || e.shift {
            return None;
        }
        let wheel = e.button >= 64;
        if e.motion {
            let drag = e.pressed;
            if !(self.mouse_mode == 1003 || (self.mouse_mode == 1002 && drag)) {
                return None;
            }
        }
        let mut cb = if wheel { e.button } else if !e.pressed && !self.mouse_sgr { 3 } else { e.button };
        if e.motion {
            cb += 32;
        }
        if e.alt {
            cb += 8;
        }
        if e.ctrl {
            cb += 16;
        }
        let (x, y) = (e.col + 1, e.row + 1);
        if self.mouse_sgr {
            // motion is reported with M whatever the button, a release with m
            let end = if e.pressed || wheel || e.motion { 'M' } else { 'm' };
            Some(format!("\x1b[<{cb};{x};{y}{end}").into_bytes())
        } else {
            if x > 223 || y > 223 {
                return None;
            }
            Some(vec![0x1b, b'[', b'M', 32 + cb, 32 + x as u8, 32 + y as u8])
        }
    }

    /// Focus reporting (1004): what the program hears when the window gains or loses focus.
    pub fn focus_report(&self, focused: bool) -> Option<Vec<u8>> {
        self.focus_reporting.then(|| if focused { b"\x1b[I".to_vec() } else { b"\x1b[O".to_vec() })
    }

    /// DECSET and DECRST: the private modes. Returns whether any was one this terminal knows.
    pub(super) fn private_mode(&mut self, mode: u16, on: bool) -> bool {
        match mode {
            1 => self.app_cursor_keys = on,
            47 | 1047 => self.set_alt_screen(on, false),
            1049 => self.set_alt_screen(on, true),
            66 => self.app_keypad = on,
            1000 | 1002 | 1003 => self.mouse_mode = if on { mode } else if self.mouse_mode == mode { 0 } else { self.mouse_mode },
            1006 => self.mouse_sgr = on,
            1004 => self.focus_reporting = on,
            2004 => self.bracketed_paste_mode = on,
            // BL2753: DEC private mode 9 triggers a bell (same effect as BEL \x07).
            9 if on => {
                self.bell_flash = 1.0;
                self.bell_pending = true;
                self.last_bell_time = Some(std::time::Instant::now());
            }
            _ => return false,
        }
        true
    }

    // ---- BL2212: cursor shape ------------------------------------------------------------------------------------------------------

    /// DECSCUSR (`CSI Ps SP q`): 0 or 1 a blinking block (0: the profile's own), 2 a steady block, 3 and 4 an underline, 5 and 6 a bar,
    /// odd values blink and even ones are steady.
    pub(super) fn set_cursor_request(&mut self, ps: u16) {
        let (style, blink) = match ps {
            0 => {
                self.cursor_style = self.profile_cursor_style;
                self.cursor_blink_request = None;
                return;
            }
            1 => (CursorStyle::Block, true),
            2 => (CursorStyle::Block, false),
            3 => (CursorStyle::Underline, true),
            4 => (CursorStyle::Underline, false),
            5 => (CursorStyle::Bar, true),
            6 => (CursorStyle::Bar, false),
            _ => return,
        };
        self.cursor_style = style;
        self.cursor_blink_request = Some(blink);
    }

    /// Whether the cursor blinks: the profile's setting for the default style; a program's request only when the profile allows blinking.
    pub fn effective_cursor_blink(&self) -> bool {
        self.profile_cursor_blink && self.cursor_blink_request.unwrap_or(true)
    }

    /// The profile's cursor style and blink, applied (a reset or a preferences change).
    pub fn set_profile_cursor(&mut self, style: CursorStyle, blink: bool) {
        self.profile_cursor_style = style;
        self.profile_cursor_blink = blink;
        if self.cursor_blink_request.is_none() {
            self.cursor_style = style;
        }
    }

    // ---- BL2213: OSC 52 -------------------------------------------------------------------------------------------------------------

    /// `OSC 52 ; <selection> ; <base64 data>`: a write sets the clipboard, subject to the policy; a read (`?`) is always refused; a payload
    /// over [`OSC52_MAX`] bytes is dropped.
    pub(super) fn osc52(&mut self, selection: &[u8], data: &[u8]) {
        let _ = selection;
        let data = String::from_utf8_lossy(data);
        if data.trim() == "?" {
            self.osc52.refused += 1;
            return;
        }
        // the VT parser keeps at most 1024 bytes of an OSC string and cuts the rest off silently: a payload that reached that
        // length was truncated, so it is dropped rather than set as a partial clipboard (and anything past the limit is too large)
        if data.len() >= PARSER_OSC_LIMIT - 24 || data.len() > OSC52_MAX / 3 * 4 + 8 {
            self.osc52.refused += 1;
            return;
        }
        let Some(bytes) = b64_decode(&data) else { return };
        if bytes.len() > OSC52_MAX {
            self.osc52.refused += 1;
            return;
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        match (self.osc52.policy, self.osc52.decision) {
            (Osc52Policy::Deny, _) | (_, Some(false)) => {}
            (Osc52Policy::Allow, _) | (_, Some(true)) => self.apply_clipboard_write(text),
            (Osc52Policy::Ask, None) => {
                if self.osc52.pending.is_none() {
                    self.osc52.prompts += 1;
                }
                self.osc52.pending = Some(text);
            }
        }
    }

    fn apply_clipboard_write(&mut self, text: String) {
        self.clipboard = text.clone();
        self.clipboard_out = Some(text);
    }

    /// Whether the tab is asking whether programs may set the clipboard.
    pub fn osc52_prompting(&self) -> bool {
        self.osc52.pending.is_some() && self.osc52.decision.is_none()
    }

    /// The answer to the question: kept for the rest of the tab; a waiting write is applied (Yes) or dropped (No).
    pub fn answer_osc52(&mut self, allow: bool) {
        self.osc52.decision = Some(allow);
        if let Some(text) = self.osc52.pending.take() {
            if allow {
                self.apply_clipboard_write(text);
            }
        }
    }

    // ---- BL2210: scroll preferences --------------------------------------------------------------------------------------------------

    /// Scroll the view by `delta` lines (positive: towards the older lines).
    pub fn scroll_lines(&mut self, delta: isize) {
        let max = self.scrollback.len() as isize;
        self.scroll_offset = (self.scroll_offset as isize + delta).clamp(0, max) as usize;
        if self.scroll_offset == 0 {
            self.scroll_held = false;
        }
    }

    /// BL10067: the anchor a batch of output must keep. `(history length before the batch, hold it)`.
    ///
    /// The view is held when it is above the bottom and the profile does not ask to follow output. The
    /// shipped PTY path (`Tab::poll_output`, `SplitPane::poll_output`) drives the VT parser directly
    /// rather than through [`TerminalState::feed_bytes`], so it has to take this anchor itself — before
    /// BL10067 it did not, which is why BL2210's indicator never once appeared in a real Terminal: the
    /// arriving output simply drifted the view down through the history and `scroll_held` was never set.
    pub fn output_anchor(&self) -> (usize, bool) {
        (self.scrollback.len(), self.scroll_offset > 0 && !self.scroll_on_output)
    }

    /// BL10067: the batch has been applied. While the view is held the offset grows with the history, so
    /// the same lines stay at the top of the view; a profile that asks to follow output goes back to the
    /// live screen. `anchor` is what [`TerminalState::output_anchor`] returned before the batch.
    pub fn apply_output_anchor(&mut self, anchor: (usize, bool)) {
        let (before, held) = anchor;
        if held {
            let grown = self.scrollback.len().saturating_sub(before);
            self.scroll_offset = (self.scroll_offset + grown).min(self.scrollback.len());
            self.scroll_held = true;
        } else if self.scroll_offset > 0 {
            self.scroll_offset = 0;
            self.scroll_held = false;
        }
    }

    /// A key was typed: the view goes back to the live screen when the profile says so.
    pub fn on_keystroke(&mut self) {
        if self.scroll_on_keystroke {
            self.scroll_offset = 0;
            self.scroll_held = false;
        }
    }

    /// BL10067: whether the "New output ↓" button shows. The row asks for the explicit route back to
    /// live output whenever the view is above the bottom, not only while output had arrived and been
    /// held back (BL2210): reading older lines is enough. BL2210's own cases still hold — a held view
    /// shows the button, and the live view (offset 0) shows nothing — so this is a widening, not a
    /// change of meaning for anything BL2210 pinned.
    pub fn jump_to_bottom_visible(&self) -> bool {
        self.scroll_offset > 0
    }

    /// Back to the live screen (the indicator, End).
    pub fn jump_to_bottom(&mut self) {
        self.scroll_offset = 0;
        self.scroll_held = false;
    }

    /// BL2320: scroll the viewport so that the previous prompt mark is at the
    /// top of the visible area. Returns true when the offset changed.
    pub fn scroll_to_previous_prompt(&mut self) -> bool {
        let viewport_top = self.scrollback.len().saturating_sub(self.scroll_offset);
        // Find the last prompt mark strictly above the current viewport top.
        let target = self.prompt_marks.iter().rev()
            .find(|&&m| m < viewport_top)
            .copied();
        if let Some(abs) = target {
            let new_offset = self.scrollback.len().saturating_sub(abs);
            if new_offset != self.scroll_offset {
                self.scroll_offset = new_offset;
                self.scroll_held = true;
                return true;
            }
        }
        false
    }

    /// BL2320: scroll the viewport so that the next prompt mark is at the top
    /// of the visible area. Returns true when the offset changed.
    pub fn scroll_to_next_prompt(&mut self) -> bool {
        let viewport_top = self.scrollback.len().saturating_sub(self.scroll_offset);
        // BL10040: the first prompt mark below the viewport top (the one at the top is where the view already is; ">=" never
        // moved after a jump back), and past the last one the live screen, as Cmd+Down on a Mac
        let target = self.prompt_marks.iter()
            .find(|&&m| m > viewport_top)
            .copied()
            .or((self.scroll_offset > 0).then_some(self.scrollback.len()));
        if let Some(abs) = target {
            let new_offset = self.scrollback.len().saturating_sub(abs);
            if new_offset != self.scroll_offset {
                self.scroll_offset = new_offset;
                if new_offset == 0 {
                    self.scroll_held = false;
                }
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term() -> TerminalState {
        TerminalState::new(40, 10, 5000)
    }

    #[test]
    fn bl2204_clear_scrollback_empties_history_and_keeps_the_screen_and_reset_restores_the_defaults() {
        let mut t = term();
        for i in 0..2000 {
            t.feed_line(&format!("line {i}"));
        }
        assert!(t.scrollback_len() > 1900, "history: {}", t.scrollback_len());
        let screen: Vec<String> = t.grid.iter().map(|r| r.iter().map(Cell::text).collect()).collect();
        t.clear_scrollback();
        assert_eq!(t.scrollback_len(), 0, "no history lines");
        let after: Vec<String> = t.grid.iter().map(|r| r.iter().map(Cell::text).collect()).collect();
        assert_eq!(screen, after, "the visible screen is kept");
        // odd modes and attributes, then Reset
        t.feed_bytes(b"\x1b[1;31m\x1b[?2004h\x1b[?1h\x1b[?1000h\x1b[?1006h\x1b[?1004h\x1b[4 q\x1b]2;a title\x07\x1b[?1049h");
        t.feed_bytes(b"alt text");
        t.feed_bytes(b"\x1bc");
        assert!(!t.bracketed_paste_mode && !t.app_cursor_keys && !t.on_alt_screen());
        assert_eq!((t.mouse_mode, t.mouse_sgr, t.focus_reporting), (0, false, false));
        assert_eq!((t.current_fg, t.current_bg, t.current_bold), (None, None, false));
        assert_eq!(t.cursor_style, t.profile_cursor_style);
        assert!(t.program_title.is_none());
        assert_eq!(t.cursor, (0, 0));
        assert!(t.grid.iter().all(|r| r.iter().all(|c| c.ch == ' ')), "the screen is blank");
        assert_eq!(t.scrollback_len(), 0);
    }

    #[test]
    fn bl2205_osc_0_and_2_set_a_clean_bounded_title() {
        let mut t = term();
        t.feed_bytes(b"\x1b]0;first\x07");
        assert_eq!(t.program_title.as_deref(), Some("first"));
        t.feed_bytes(b"\x1b]2;second\x1b\\");
        assert_eq!(t.program_title.as_deref(), Some("second"));
        t.set_program_title("ev\u{1}il\u{7f} ti\u{85}tle\u{1b}");
        assert_eq!(t.program_title.as_deref(), Some("evil title"), "control characters are removed");
        t.feed_bytes("\x1b]2;a\u{85}b\x07".as_bytes());
        assert_eq!(t.program_title.as_deref(), Some("ab"), "also from the sequence");
        let long = format!("\x1b]0;{}\x07", "x".repeat(1000));
        t.feed_bytes(long.as_bytes());
        assert_eq!(t.program_title.as_ref().unwrap().chars().count(), TITLE_MAX, "bounded");
        t.feed_bytes(b"\x1b]2;\x07");
        assert!(t.program_title.is_none(), "an empty title clears it");
        t.feed_bytes(b"\x1b]0;again\x07\x1bc");
        assert!(t.program_title.is_none(), "reset restores the default");
    }

    #[test]
    fn bl2206_the_alternate_screen_keeps_both_screens_and_the_scrollback() {
        let mut t = term();
        for i in 0..30 {
            t.feed_line(&format!("main {i}"));
        }
        let history = t.scrollback_len();
        t.feed_bytes(b"\x1b[3;5Hmark");
        let cursor_before = t.cursor;
        t.feed_bytes(b"\x1b[?1049h");
        assert!(t.on_alt_screen());
        assert!(t.grid.iter().all(|r| r.iter().all(|c| c.ch == ' ')), "the alternate screen starts blank");
        for i in 0..40 {
            t.feed_line(&format!("alt {i}"));
        }
        assert_eq!(t.scrollback_len(), history, "the alternate screen adds nothing to the scrollback");
        t.feed_bytes(b"\x1b[?1049l");
        assert!(!t.on_alt_screen());
        assert_eq!(t.cursor, cursor_before, "1049 restores the cursor");
        let text: String = t.grid.iter().map(|r| r.iter().map(Cell::text).collect::<String>()).collect::<Vec<_>>().join("\n");
        assert!(text.contains("main 29") && !text.contains("alt "), "the main screen is back as it was");
        assert_eq!(t.scrollback_len(), history);
        // 47 and 1047 switch the screen too, without the cursor
        t.feed_bytes(b"\x1b[?47h");
        assert!(t.on_alt_screen());
        t.feed_bytes(b"\x1b[?47l");
        assert!(!t.on_alt_screen());
    }

    fn click(col: usize, row: usize, pressed: bool) -> MouseEvent {
        MouseEvent { button: 0, pressed, motion: false, col, row, shift: false, alt: false, ctrl: false }
    }

    #[test]
    fn bl2206_mouse_clicks_are_reported_exactly_and_shift_forces_local_selection() {
        let mut t = term();
        assert!(t.mouse_report(click(3, 4, true)).is_none(), "no mouse mode: nothing is reported");
        t.feed_bytes(b"\x1b[?1000h\x1b[?1006h");
        assert_eq!(t.mouse_report(click(3, 4, true)).unwrap(), b"\x1b[<0;4;5M");
        assert_eq!(t.mouse_report(click(3, 4, false)).unwrap(), b"\x1b[<0;4;5m");
        let mut right = click(0, 0, true);
        right.button = 2;
        assert_eq!(t.mouse_report(right).unwrap(), b"\x1b[<2;1;1M");
        let mut wheel = click(9, 9, true);
        wheel.button = 64;
        assert_eq!(t.mouse_report(wheel).unwrap(), b"\x1b[<64;10;10M");
        let mut shifted = click(3, 4, true);
        shifted.shift = true;
        assert!(t.mouse_report(shifted).is_none(), "Shift: the terminal selects locally");
        // drag motion only in 1002 and 1003; plain motion only in 1003
        let mut drag = click(5, 5, true);
        drag.motion = true;
        assert!(t.mouse_report(drag).is_none(), "1000 does not report motion");
        t.feed_bytes(b"\x1b[?1002h");
        assert_eq!(t.mouse_report(drag).unwrap(), b"\x1b[<32;6;6M");
        let mut hover = click(5, 5, false);
        hover.motion = true;
        hover.button = 3; // no button held
        assert!(t.mouse_report(hover).is_none());
        t.feed_bytes(b"\x1b[?1003h");
        assert_eq!(t.mouse_report(hover).unwrap(), b"\x1b[<35;6;6M");
        // the old encoding without 1006
        t.feed_bytes(b"\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000h");
        assert_eq!(t.mouse_report(click(0, 0, true)).unwrap(), vec![0x1b, b'[', b'M', 32, 33, 33]);
        t.feed_bytes(b"\x1b[?1000l");
        assert!(t.mouse_report(click(0, 0, true)).is_none());
    }

    #[test]
    fn bl2206_focus_and_application_keys() {
        let mut t = term();
        assert!(t.focus_report(true).is_none());
        t.feed_bytes(b"\x1b[?1004h");
        assert_eq!(t.focus_report(true).unwrap(), b"\x1b[I");
        assert_eq!(t.focus_report(false).unwrap(), b"\x1b[O");
        assert_eq!(t.arrow_bytes('A'), b"\x1b[A");
        t.feed_bytes(b"\x1b[?1h\x1b[?66h");
        assert_eq!(t.arrow_bytes('A'), b"\x1bOA");
        assert!(t.app_keypad);
        t.feed_bytes(b"\x1b[?1l\x1b[?66l");
        assert_eq!((t.app_cursor_keys, t.app_keypad), (false, false));
    }

    #[test]
    fn bl2212_decscusr_sets_the_cursor_shape_and_blink_and_the_profile_limits_blinking() {
        let mut t = term();
        t.set_profile_cursor(CursorStyle::Bar, true);
        assert_eq!(t.cursor_style, CursorStyle::Bar);
        for (seq, style, blink) in [
            ("\x1b[1 q", CursorStyle::Block, true),
            ("\x1b[2 q", CursorStyle::Block, false),
            ("\x1b[3 q", CursorStyle::Underline, true),
            ("\x1b[4 q", CursorStyle::Underline, false),
            ("\x1b[5 q", CursorStyle::Bar, true),
            ("\x1b[6 q", CursorStyle::Bar, false),
        ] {
            t.feed_bytes(seq.as_bytes());
            assert_eq!((t.cursor_style, t.effective_cursor_blink()), (style, blink), "{seq:?}");
        }
        t.feed_bytes(b"\x1b[2 q\x1bc");
        assert_eq!(t.cursor_style, CursorStyle::Bar, "reset restores the profile style");
        assert!(t.effective_cursor_blink(), "and its blink");
        t.feed_bytes(b"\x1b[3 q\x1b[0 q");
        assert_eq!(t.cursor_style, CursorStyle::Bar, "0 is the profile's own");
        // a profile that forbids blinking wins over a request to blink
        t.set_profile_cursor(CursorStyle::Block, false);
        t.feed_bytes(b"\x1b[5 q");
        assert_eq!((t.cursor_style, t.effective_cursor_blink()), (CursorStyle::Bar, false));
        assert!(!{ t.feed_bytes(b"\x1bc"); t.effective_cursor_blink() }, "the default style also follows the profile's blink off");
    }

    fn osc52(data: &str) -> Vec<u8> {
        format!("\x1b]52;c;{data}\x07").into_bytes()
    }

    #[test]
    fn bl2213_osc_52_writes_follow_the_permission_reads_are_refused_and_big_payloads_dropped() {
        // "hello" in base64
        let hello = "aGVsbG8=";
        let mut t = term();
        t.osc52.policy = Osc52Policy::Deny;
        t.feed_bytes(&osc52(hello));
        assert_eq!(t.clipboard, "", "denied: the clipboard is untouched");
        t.osc52.policy = Osc52Policy::Allow;
        t.feed_bytes(&osc52(hello));
        assert_eq!(t.clipboard, "hello", "allowed");
        assert_eq!(t.clipboard_out.take().as_deref(), Some("hello"), "and handed to the system clipboard");
        // ask: the first write raises the prompt once; the answer holds for the tab
        let mut t = term();
        t.osc52.policy = Osc52Policy::Ask;
        t.feed_bytes(&osc52(hello));
        assert!(t.osc52_prompting() && t.osc52.prompts == 1);
        assert_eq!(t.clipboard, "", "nothing is set before the answer");
        t.feed_bytes(&osc52("d29ybGQ="));
        assert_eq!(t.osc52.prompts, 1, "the prompt appears once");
        t.answer_osc52(true);
        assert_eq!(t.clipboard, "world", "the newest waiting write is applied");
        t.feed_bytes(&osc52(hello));
        assert_eq!((t.clipboard.as_str(), t.osc52.prompts), ("hello", 1), "no second prompt");
        // ask, answered no: later writes are dropped without asking
        let mut t = term();
        t.feed_bytes(&osc52(hello));
        t.answer_osc52(false);
        t.feed_bytes(&osc52(hello));
        assert_eq!((t.clipboard.as_str(), t.osc52.prompts), ("", 1));
        // a read is refused whatever the policy
        let mut t = term();
        t.osc52.policy = Osc52Policy::Allow;
        t.clipboard = "secret".into();
        t.feed_bytes(&osc52("?"));
        assert_eq!(t.osc52.refused, 1);
        // oversized: dropped
        let big = "QUJD".repeat(OSC52_MAX / 3 + 10);
        t.clipboard.clear();
        t.feed_bytes(&osc52(&big));
        assert_eq!((t.clipboard.as_str(), t.osc52.refused), ("", 2), "an oversized payload is dropped");
    }

    #[test]
    fn bl2210_held_output_keeps_the_view_and_a_keystroke_returns_to_the_bottom() {
        let mut t = term();
        for i in 0..100 {
            t.feed_line(&format!("line {i}"));
        }
        t.scroll_page_up();
        let at = t.scroll_offset;
        assert!(at > 0);
        // scroll on output on (the default): the view jumps to the live screen
        t.feed_bytes(b"new output\r\n");
        assert_eq!(t.scroll_offset, 0);
        // off: the view stays on the same lines, and the indicator shows
        t.scroll_on_output = false;
        t.scroll_page_up();
        let before = t.scroll_offset;
        let first_visible = t.scrollback.get(t.scrollback_len() - before).map(|l| l.text());
        t.feed_bytes(b"more output\r\nand more\r\n");
        assert!(t.scroll_offset >= before, "the offset follows the history so the same lines stay in view: {} vs {before}", t.scroll_offset);
        let still = t.scrollback.get(t.scrollback_len() - t.scroll_offset).map(|l| l.text());
        assert_eq!(first_visible, still, "the same line is at the top of the view");
        assert!(t.jump_to_bottom_visible());
        // a keystroke returns to the bottom when scroll on keystroke is on
        t.scroll_on_keystroke = false;
        t.on_keystroke();
        assert!(t.scroll_offset > 0, "keystroke off: the view stays");
        t.scroll_on_keystroke = true;
        t.on_keystroke();
        assert_eq!(t.scroll_offset, 0);
        assert!(!t.jump_to_bottom_visible());
    }
}
