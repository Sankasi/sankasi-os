//! BL4960: searchable command history (Ctrl+Shift+H). The commands the shell
//! integration reported (OSC 133, blocks::CommandLog) in one overlay list; a
//! query filters it, arrows move, Enter sends the selected command to the
//! shell (without running it: the text lands on the prompt for editing).

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const ROW_H: u32 = 28;
const MAX_ROWS: usize = 10;
const INPUT_H: u32 = 40;

#[derive(Default)]
pub struct HistorySearch {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    /// The matches at the last keystroke (query applied), newest first.
    results: Vec<String>,
}

/// What a key did in the history overlay.
#[derive(Debug, PartialEq, Eq)]
pub enum HistKey {
    Nothing,
    Changed,
    /// Enter with a command under the selection: the text to send to the shell.
    Pick(String),
    Closed,
}

impl HistorySearch {
    pub fn open(&mut self, history: &crate::blocks::CommandLog) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.results = history.history_matches(&self.query);
        crate::debug::log(format!("hist open, {} entries", self.results.len()));
    }

    /// The currently selected command (Enter's payload without closing).
    pub fn picked(&self) -> Option<&str> {
        self.results.get(self.selected).map(String::as_str)
    }

    pub fn refresh(&mut self, history: &crate::blocks::CommandLog) {
        self.results = history.history_matches(&self.query);
        if self.selected >= self.results.len() {
            self.selected = self.results.len().saturating_sub(1);
        }
    }

    /// A key press while the overlay is open (evdev keycode).
    pub fn key(&mut self, keycode: u32, history: &crate::blocks::CommandLog) -> HistKey {
        match keycode {
            1 => {
                self.open = false;
                crate::debug::log("hist closed");
                HistKey::Closed
            }
            103 => {
                self.selected = self.selected.saturating_sub(1);
                HistKey::Changed
            }
            108 => {
                if self.selected + 1 < self.results.len() {
                    self.selected += 1;
                }
                HistKey::Changed
            }
            28 => {
                let picked = self.picked().map(str::to_owned);
                self.open = false;
                match picked {
                    Some(cmd) => {
                        crate::debug::log(format!("hist pick {cmd:?}"));
                        HistKey::Pick(cmd)
                    }
                    None => HistKey::Closed,
                }
            }
            14 => {
                self.query.pop();
                self.selected = 0;
                self.refresh(history);
                HistKey::Changed
            }
            k => match crate::keycode_to_search_char(k) {
                Some(c) => {
                    self.query.push(c);
                    self.selected = 0;
                    self.refresh(history);
                    crate::debug::log(format!("hist query {:?} matches={}", self.query, self.results.len()));
                    HistKey::Changed
                }
                None => HistKey::Nothing,
            },
        }
    }
}

/// Draw the overlay near the top of the window, like the command palette.
pub fn draw(h: &HistorySearch, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
    if !h.open {
        return;
    }
    let (w, _h) = buf.size();
    let rows = h.results.len().min(MAX_ROWS).max(1) as u32;
    let pw = 520u32.min(w.saturating_sub(40));
    let ph = INPUT_H + rows * ROW_H + 12;
    let px = ((w - pw) / 2) as i32;
    let py = crate::tabs::grid_top() as i32 + 16;
    let panel = theme.token("panel").unwrap_or(theme.bg);
    let border = theme.token("border").unwrap_or(theme.mut_);
    let sel = theme.token("selected").unwrap_or(panel);
    let r = sankasi_toolkit::anim::RADIUS_MD;
    buf.fill_rounded_rect(px - 1, py - 1, pw + 2, ph + 2, r + 1, sankasi_toolkit::anim::mix(panel, border, 0.8));
    buf.fill_rounded_rect(px, py, pw, ph, r, panel);
    let b = sankasi_toolkit::text::baseline_for_row(font, py, INPUT_H);
    let q = if h.query.is_empty() { "Search command history".to_string() } else { format!("{}_", h.query) };
    let qc = if h.query.is_empty() { theme.mut_ } else { theme.fg };
    sankasi_toolkit::text::draw_text_baseline(buf, font, px + 16, b, &q, qc);
    buf.fill_rect(px + 8, py + INPUT_H as i32, pw - 16, 1, sankasi_toolkit::anim::mix(panel, border, 0.5));
    if h.results.is_empty() {
        let y = py + INPUT_H as i32 + 6;
        let b = sankasi_toolkit::text::baseline_for_row(font, y, ROW_H);
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + 16, b, "No matching command", theme.mut_);
        return;
    }
    let first = h.selected.saturating_sub(MAX_ROWS - 1);
    for (i, cmd) in h.results.iter().enumerate().skip(first).take(MAX_ROWS) {
        let y = py + INPUT_H as i32 + 6 + ((i - first) as u32 * ROW_H) as i32;
        if i == h.selected {
            buf.fill_rounded_rect(px + 6, y, pw - 12, ROW_H - 2, sankasi_toolkit::anim::RADIUS_SM, sel);
        }
        let b = sankasi_toolkit::text::baseline_for_row(font, y, ROW_H - 2);
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + 18, b, cmd, theme.fg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn hist() -> crate::blocks::CommandLog {
        let mut log = crate::blocks::CommandLog::default();
        let t = Instant::now();
        fn p<'a>(parts: &'a [&'a str]) -> Vec<&'a [u8]> { parts.iter().map(|s| s.as_bytes()).collect() }
        for (cmd, _code) in [("cargo build", 0), ("cargo test", 1), ("cargo test", 1), ("ls -la", 0)] {
            log.note_command(cmd);
            log.on_osc133(&p(&["133", "C"]), t);
            log.on_osc133(&p(&["133", "D", "0"]), t + Duration::from_millis(10));
        }
        log
    }

    fn type_str(h: &mut HistorySearch, log: &crate::blocks::CommandLog, s: &str) {
        for c in s.chars() {
            let k = match c {
                'a' => 30, 'b' => 48, 'c' => 46, 'd' => 32, 'e' => 18, 'g' => 34, 'i' => 23, 'l' => 38,
                'o' => 24, 'r' => 19, 's' => 31, 't' => 20, 'u' => 22, ' ' => 57, '-' => 12, 'z' => 44,
                _ => panic!("no key for {c}"),
            };
            h.key(k, log);
        }
    }

    #[test]
    fn bl4960_open_lists_history_newest_first_and_enter_picks() {
        let log = hist();
        let mut h = HistorySearch::default();
        h.open(&log);
        assert_eq!(h.picked(), Some("ls -la"));
        // one Down: to "cargo test" (duplicate collapsed)
        assert_eq!(h.key(108, &log), HistKey::Changed);
        assert_eq!(h.picked(), Some("cargo test"));
        match h.key(28, &log) {
            HistKey::Pick(cmd) => assert_eq!(cmd, "cargo test"),
            other => panic!("expected Pick, got {other:?}"),
        }
        assert!(!h.open);
    }

    #[test]
    fn bl4960_query_filters_and_escape_closes() {
        let log = hist();
        let mut h = HistorySearch::default();
        h.open(&log);
        type_str(&mut h, &log, "test");
        assert_eq!(h.results, ["cargo test"]);
        assert_eq!(h.picked(), Some("cargo test"));
        assert_eq!(h.key(1, &log), HistKey::Closed);
        assert!(!h.open);
    }

    #[test]
    fn bl4960_empty_history_and_no_match_are_safe() {
        let empty = crate::blocks::CommandLog::default();
        let mut h = HistorySearch::default();
        h.open(&empty);
        assert!(h.picked().is_none());
        assert_eq!(h.key(28, &empty), HistKey::Closed);
        let log = hist();
        h.open(&log);
        type_str(&mut h, &log, "zzz");
        assert!(h.results.is_empty());
        assert!(h.picked().is_none());
    }
}
