//! TM4/TM5: the command palette (Ctrl+Shift+P): every terminal action in one fuzzy-searchable list.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// One palette entry: a stable id (what the debug log and tests name), the label shown, and its shortcut text.
pub struct Entry {
    pub id: &'static str,
    pub label: &'static str,
    pub shortcut: &'static str,
}

pub const ENTRIES: &[Entry] = &[
    Entry { id: "new_tab", label: "New tab", shortcut: "Ctrl+Shift+T" },
    Entry { id: "close_tab", label: "Close tab", shortcut: "Ctrl+Shift+W" },
    // BL10040: macOS Terminal's Cmd+N, Cmd+D and Cmd+Up/Down, on Ctrl+Shift as every app action here (plain Ctrl is the shell's)
    Entry { id: "new_window", label: "New window", shortcut: "Ctrl+Shift+N" },
    Entry { id: "split_pane", label: "Split pane", shortcut: "Ctrl+Shift+D" },
    Entry { id: "prev_prompt", label: "Jump to previous prompt", shortcut: "Ctrl+Shift+Up" },
    Entry { id: "next_prompt", label: "Jump to next prompt", shortcut: "Ctrl+Shift+Down" },
    // BL4119: Windows-style tab cycling (Ctrl+Tab / Ctrl+Shift+Tab) per design spec.⁬
    Entry { id: "next_tab", label: "Next tab", shortcut: "Ctrl+Tab" },
    Entry { id: "prev_tab", label: "Previous tab", shortcut: "Ctrl+Shift+Tab" },
    Entry { id: "split_horizontal", label: "Split pane horizontally", shortcut: "Ctrl+Shift+O" },
    Entry { id: "split_vertical", label: "Split pane vertically", shortcut: "Ctrl+Shift+E" },
    Entry { id: "next_pane", label: "Focus next pane", shortcut: "Alt+Right" },
    Entry { id: "prev_pane", label: "Focus previous pane", shortcut: "Alt+Left" },
    Entry { id: "grow_pane", label: "Grow pane", shortcut: "Ctrl+Shift+Right" },
    Entry { id: "shrink_pane", label: "Shrink pane", shortcut: "Ctrl+Shift+Left" },
    Entry { id: "close_pane", label: "Close pane", shortcut: "Ctrl+Shift+B" },
    Entry { id: "find", label: "Find in scrollback", shortcut: "Ctrl+Shift+F" },
    // BL4960: the shell commands this tab has run (shell integration), searchable.
    Entry { id: "command_history", label: "Command history", shortcut: "Ctrl+Shift+H" },
    Entry { id: "copy", label: "Copy", shortcut: "Ctrl+Shift+C" },
    Entry { id: "paste", label: "Paste", shortcut: "Ctrl+Shift+V" },
    Entry { id: "select_all", label: "Select all", shortcut: "Ctrl+Shift+A" },
    Entry { id: "zoom_in", label: "Increase font size", shortcut: "Ctrl+Shift+=" },
    Entry { id: "zoom_out", label: "Decrease font size", shortcut: "Ctrl+Shift+-" },
    Entry { id: "zoom_reset", label: "Reset font size", shortcut: "Ctrl+Shift+0" },
    Entry { id: "scroll_page_up", label: "Scroll up one page", shortcut: "Shift+PgUp" },
    Entry { id: "scroll_page_down", label: "Scroll down one page", shortcut: "Shift+PgDn" },
    // BL2204/BL2207/BL2208: clearing, resetting, reopening and restarting
    Entry { id: "clear_scrollback", label: "Clear scrollback", shortcut: "Ctrl+Shift+K" },
    Entry { id: "reset_terminal", label: "Reset terminal", shortcut: "" },
    Entry { id: "reopen_tab", label: "Reopen closed tab", shortcut: "Ctrl+Shift+Z" },
    Entry { id: "rename_tab", label: "Rename tab", shortcut: "" },
    Entry { id: "restart_shell", label: "Restart shell", shortcut: "" },
    Entry { id: "secure_keyboard_entry", label: "Secure Keyboard Entry", shortcut: "" },
    Entry { id: "save_layout", label: "Save layout", shortcut: "" },
    Entry { id: "restore_layout", label: "Restore saved layout", shortcut: "" },
    Entry { id: "toggle_rail", label: "Toggle session rail", shortcut: "Ctrl+Shift+R" },
    // BL3409: Ctrl+, opens Preferences in every app that has them
    Entry { id: "preferences", label: "Preferences", shortcut: "Ctrl+," },
    // BL1170: dynamic profile switcher — "switch_profile" opens a sub-list of
    // saved profiles from ProfileStore; the run_action handler expands it at
    // query time so the palette always reflects the current set of profiles.
    Entry { id: "switch_profile", label: "Switch Profile…", shortcut: "" },
    Entry { id: "command_palette", label: "Command palette", shortcut: "Ctrl+Shift+P" },
];

/// Fuzzy match: the query's letters must appear in order in `text` (case-insensitive). Higher is better:
/// consecutive letters and matches at word starts score more. None when it does not match.
pub fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    let q: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).flat_map(|c| c.to_lowercase()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = text.chars().flat_map(|c| c.to_lowercase()).collect();
    let mut score = 0;
    let mut qi = 0;
    let mut prev_match: Option<usize> = None;
    for (ti, &c) in t.iter().enumerate() {
        if qi < q.len() && c == q[qi] {
            score += 1;
            if prev_match == Some(ti.wrapping_sub(1)) {
                score += 3;
            }
            if ti == 0 || t[ti - 1] == ' ' {
                score += 2;
            }
            prev_match = Some(ti);
            qi += 1;
        }
    }
    (qi == q.len()).then_some(score - (t.len() as i32) / 8)
}

#[derive(Default)]
pub struct Palette {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    pub results_focused: bool,
}

/// What a key did in the palette.
#[derive(Debug, PartialEq, Eq)]
pub enum PaletteKey {
    Nothing,
    Changed,
    Run(&'static str),
    Closed,
}

impl Palette {
    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.results_focused = false;
        crate::debug::log("palette open");
    }

    /// Entries matching the query, best first (all entries, in list order, for an empty query).
    pub fn filtered(&self) -> Vec<&'static Entry> {
        let mut v: Vec<(i32, usize, &'static Entry)> = ENTRIES
            .iter()
            .enumerate()
            .filter_map(|(i, e)| fuzzy_score(&self.query, e.label).map(|s| (s, i, e)))
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        v.into_iter().map(|(_, _, e)| e).collect()
    }

    /// A key press while the palette is open (evdev keycode).
    pub fn key(&mut self, keycode: u32) -> PaletteKey { self.key_shift(keycode, false) }

    pub fn key_shift(&mut self, keycode: u32, shift: bool) -> PaletteKey {
        if keycode == 15 {
            let n = self.filtered().len();
            let from = if self.results_focused { self.selected + 1 } else { 0 };
            let next = (from as i32 + if shift { -1 } else { 1 }).rem_euclid((n + 1) as i32) as usize;
            self.results_focused = next > 0;
            if next > 0 { self.selected = next - 1; }
            return PaletteKey::Changed;
        }
        if matches!(keycode, 103 | 108) { self.results_focused = true; }
        else if keycode != 28 { self.results_focused = false; }
        match keycode {
            1 => {
                self.open = false;
                crate::debug::log("palette closed");
                PaletteKey::Closed
            }
            28 => {
                let list = self.filtered();
                match list.get(self.selected) {
                    Some(e) => {
                        self.open = false;
                        crate::debug::log(format!("palette run {}", e.id));
                        PaletteKey::Run(e.id)
                    }
                    None => PaletteKey::Nothing,
                }
            }
            103 => {
                self.selected = self.selected.saturating_sub(1);
                PaletteKey::Changed
            }
            108 => {
                let n = self.filtered().len();
                if self.selected + 1 < n {
                    self.selected += 1;
                }
                PaletteKey::Changed
            }
            14 => {
                self.query.pop();
                self.selected = 0;
                PaletteKey::Changed
            }
            k => match crate::keycode_to_search_char(k) {
                Some(c) => {
                    self.query.push(c);
                    self.selected = 0;
                    crate::debug::log(format!("palette matches={}", self.filtered().len()));
                    PaletteKey::Changed
                }
                None => PaletteKey::Nothing,
            },
        }
    }
}

const ROW_H: u32 = 30;
const MAX_ROWS: usize = 9;
const INPUT_H: u32 = 44;

/// Draw the palette centred near the top of the window: a `panel` card with a `border` hairline, an input row and
/// up to nine result rows with the selected one in the `selected` colour and its shortcut on the right.
pub fn draw(p: &Palette, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, km: &crate::keymap::Keymap) {
    if !p.open {
        return;
    }
    let (w, _h) = buf.size();
    let list = p.filtered();
    let rows = list.len().min(MAX_ROWS).max(1) as u32;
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
    let q = if p.query.is_empty() { "Type a command".to_string() } else { format!("{}_", p.query) };
    let qc = if p.query.is_empty() { theme.mut_ } else { theme.fg };
    sankasi_toolkit::text::draw_text_baseline(buf, font, px + 16, b, &q, qc);
    if !p.results_focused {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, (px + 6) as f32, (py + 5) as f32, (pw - 12) as f32, (INPUT_H - 10) as f32, r as f32, theme);
    }
    buf.fill_rect(px + 8, py + INPUT_H as i32, pw - 16, 1, sankasi_toolkit::anim::mix(panel, border, 0.5));
    if list.is_empty() {
        let y = py + INPUT_H as i32 + 6;
        let b = sankasi_toolkit::text::baseline_for_row(font, y, ROW_H);
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + 16, b, "No matching command", theme.mut_);
        return;
    }
    // keep the selected row in view when the list is longer than the window of rows
    let first = p.selected.saturating_sub(MAX_ROWS - 1);
    for (i, e) in list.iter().enumerate().skip(first).take(MAX_ROWS) {
        let y = py + INPUT_H as i32 + 6 + ((i - first) as u32 * ROW_H) as i32;
        if i == p.selected {
            buf.fill_rounded_rect(px + 6, y, pw - 12, ROW_H - 2, sankasi_toolkit::anim::RADIUS_SM, sel);
            if p.results_focused {
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, (px + 6) as f32, y as f32,
                (pw - 12) as f32, (ROW_H - 2) as f32, sankasi_toolkit::focus::FOCUS_RING_RADIUS, theme);
            }
        }
        let b = sankasi_toolkit::text::baseline_for_row(font, y, ROW_H - 2);
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + 18, b, e.label, theme.fg);
        // the combo in force (a remap in terminal-keys.json shows here), not the default
        if let Some(c) = km.combo_for(e.id) {
            let text = c.to_text();
            let sw = font.measure(&text) as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, font, px + pw as i32 - sw - 16, b, &text, theme.mut_);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_str(p: &mut Palette, s: &str) {
        for c in s.chars() {
            let k = match c {
                ' ' => 57,
                'a' => 30, 'b' => 48, 'c' => 46, 'd' => 32, 'e' => 18, 'f' => 33, 'i' => 23, 'l' => 38,
                'n' => 49, 'z' => 44, 'p' => 25, 'r' => 19, 's' => 31, 't' => 20, 'w' => 17, 'o' => 24, 'u' => 22,
                _ => panic!("no key for {c}"),
            };
            p.key(k);
        }
    }

    #[test]
    fn fuzzy_needs_letters_in_order() {
        assert!(fuzzy_score("nt", "New tab").is_some());
        assert!(fuzzy_score("tn", "New tab").is_none());
        assert!(fuzzy_score("", "anything").is_some());
        assert!(fuzzy_score("NEW", "new tab").is_some());
    }

    #[test]
    fn fuzzy_prefers_consecutive_and_word_start() {
        let a = fuzzy_score("split", "Split pane horizontally").unwrap();
        let b = fuzzy_score("split", "Scroll up one page, then paste it").unwrap_or(-99);
        assert!(a > b);
    }

    #[test]
    fn typing_filters_and_enter_runs_the_best_match() {
        let mut p = Palette::default();
        p.open();
        assert_eq!(p.filtered().len(), ENTRIES.len());
        type_str(&mut p, "find");
        assert_eq!(p.filtered()[0].id, "find");
        assert_eq!(p.key(28), PaletteKey::Run("find"));
        assert!(!p.open);
    }

    #[test]
    fn split_matches_exactly_the_split_commands() {
        let mut p = Palette::default();
        p.open();
        type_str(&mut p, "split");
        let ids: Vec<&str> = p.filtered().iter().map(|e| e.id).collect();
        assert_eq!(ids, ["split_pane", "split_horizontal", "split_vertical"], "BL10040: Split pane is Cmd+D's");
    }

    #[test]
    fn down_selects_the_next_entry_and_up_stops_at_the_first() {
        let mut p = Palette::default();
        p.open();
        p.key(108);
        assert_eq!(p.selected, 1);
        let second = p.filtered()[1].id;
        assert_eq!(p.key(28), PaletteKey::Run(second));
        p.open();
        p.key(103);
        assert_eq!(p.selected, 0);
    }

    #[test]
    fn escape_closes_and_backspace_widens() {
        let mut p = Palette::default();
        p.open();
        type_str(&mut p, "pr");
        let narrow = p.filtered().len();
        p.key(14);
        assert!(p.filtered().len() > narrow);
        assert_eq!(p.key(1), PaletteKey::Closed);
        assert!(!p.open);
    }

    #[test]
    fn no_match_runs_nothing() {
        let mut p = Palette::default();
        p.open();
        type_str(&mut p, "zzz");
        assert!(p.filtered().is_empty());
        assert_eq!(p.key(28), PaletteKey::Nothing);
        assert!(p.open);
    }

    #[test]
    fn every_entry_id_is_unique() {
        let mut ids: Vec<&str> = ENTRIES.iter().map(|e| e.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), ENTRIES.len());
    }

    #[test]
    fn draws_a_card_with_the_selected_row_in_the_selected_token() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 600);
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        let mut p = Palette::default();
        draw(&p, &mut buf, &theme, &mut font, &crate::keymap::Keymap::defaults());
        assert!(buf.pixels().iter().all(|&px| px == bg), "closed palette draws nothing");
        p.open();
        draw(&p, &mut buf, &theme, &mut font, &crate::keymap::Keymap::defaults());
        let sel = sankasi_toolkit::render::rgb_to_u32(theme.token("selected").unwrap_or(theme.panel));
        let y = (crate::tabs::grid_top() + 16 + INPUT_H + 6 + 4) as usize;
        assert_eq!(buf.pixels()[y * 900 + 450], sel, "first row is highlighted");
        assert_ne!(buf.pixels()[y * 900 + 20], sel, "outside the card is untouched");
    }
}

#[cfg(test)]
mod bl494_tests {
    use super::*;
    #[test]
    fn bl494_tab_walks_palette_input_and_results_and_reverse_tab_returns_to_input() {
        let mut p = Palette::default(); p.open();
        let mut theme = Theme::dark(); theme.x.insert("focus_ring".into(), [17, 230, 201]);
        theme.x.insert("focus".into(), [17, 230, 201]); // BL9126: the ring is drawn in `focus`
        let mut buf = Renderer::new(1000, 900); let mut font = FontCache::new(13.0);
        let km = crate::keymap::Keymap::defaults();
        for i in 0..p.filtered().len() {
            p.key_shift(15, false); assert!(p.results_focused); assert_eq!(p.selected, i);
            draw(&p, &mut buf, &theme, &mut font, &km);
            assert!(buf.pixels().iter().filter(|&&px| px == sankasi_toolkit::render::rgb_to_u32([17, 230, 201])).count() > 4);
        }
        p.key_shift(15, false); assert!(!p.results_focused);
        p.key_shift(15, true); assert!(p.results_focused); assert_eq!(p.selected, p.filtered().len() - 1);
    }
}
