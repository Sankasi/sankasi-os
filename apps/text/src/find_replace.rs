//! BL2663: Find/Replace bar for the text editor.
//!
//! Pure state machine: no rendering, no window dependency. The bar is toggled by Ctrl+F,
//! tracks a search query (literal or regex), maintains live match indices, and supports
//! Replace (current match) and Replace All. The regex toggle persists per session.
//!
//! Design decisions from the coordinator assignment:
//! - Bar height: 36 px logical
//! - Input field width: 280 px logical
//! - Match highlight: accent token at 30% alpha
//! - Match count label: "n of m" in text_secondary 13 px
//! - Bar background: material.chrome glass (blur 14, tint α 0.72 dark / 0.78 light)

// BL4845: this module is not yet wired into the shipped binary; keep it warning-clean without dead-code noise (its tests still run).
#![cfg_attr(not(test), allow(dead_code))]
use regex::Regex;
use std::time::Instant;

/// BL3061: duration of the replace-row expand/collapse animation (look-and-feel.md §9 `fast` token).
pub const REPLACE_ANIM_MS: u64 = 140;

/// BL3061/BL4171: collapsed bar height in logical pixels (adjusted for 28 px nav buttons).
pub const BAR_H_COLLAPSED: i32 = 44;
/// BL3061/BL4171: expanded bar height (collapsed + replace row) in logical pixels.
pub const BAR_H_EXPANDED: i32 = 76;
/// BL3061: inset from the top/left/right edges of the editor area.
pub const BAR_INSET: i32 = 8;
/// BL3061: search/replace field corner radius (`md` = 10 px per design/tokens.json).
pub const FIELD_RADIUS: u32 = 10;
/// BL3061/BL4171: prev/next button size in logical pixels (≥28 px per design audit).
pub const NAV_BTN_SIZE: i32 = 28;

/// The persistent find/replace state, owned by `App`.
pub struct FindState {
    /// Whether the find bar is visible.
    pub open: bool,
    /// BL3061: whether the replace row is shown (toggled by Ctrl+H or the replace toggle button).
    pub show_replace: bool,
    /// BL3061: when the replace row started expanding or collapsing (for the 140 ms animation).
    pub replace_anim_start: Option<Instant>,
    /// The current search query text.
    pub query: String,
    /// The replacement text.
    pub replace_text: String,
    /// Whether regex mode is enabled (persists per session).
    pub regex: bool,
    /// Which input field has focus: true = find, false = replace.
    pub focus_find: bool,
    /// Cached compiled regex (rebuilt when query or regex flag changes).
    compiled: Option<Regex>,
    /// The last query+regex combination that was compiled.
    compiled_key: String,
}

impl FindState {
    pub fn new() -> Self {
        FindState {
            open: false,
            show_replace: false,
            replace_anim_start: None,
            query: String::new(),
            replace_text: String::new(),
            regex: false,
            focus_find: true,
            compiled: None,
            compiled_key: String::new(),
        }
    }

    /// BL3061: toggle the replace row on/off and start the 140 ms expand/collapse animation.
    pub fn toggle_replace(&mut self) {
        self.show_replace = !self.show_replace;
        self.replace_anim_start = Some(Instant::now());
    }

    /// BL3061: the current bar height in logical pixels, accounting for the in-flight
    /// expand/collapse animation (linear interpolation over REPLACE_ANIM_MS).
    pub fn bar_height(&self, now: Instant) -> i32 {
        let target = if self.show_replace { BAR_H_EXPANDED } else { BAR_H_COLLAPSED };
        match self.replace_anim_start {
            Some(start) => {
                let elapsed = now.saturating_duration_since(start).as_millis() as u64;
                if elapsed >= REPLACE_ANIM_MS {
                    target
                } else {
                    let from = if self.show_replace { BAR_H_COLLAPSED } else { BAR_H_EXPANDED };
                    let t = elapsed as f64 / REPLACE_ANIM_MS as f64;
                    (from as f64 + (target - from) as f64 * t).round() as i32
                }
            }
            None => target,
        }
    }

    /// BL3061: true while the replace-row animation is still in progress.
    pub fn animating(&self, now: Instant) -> bool {
        self.replace_anim_start
            .map(|s| now.saturating_duration_since(s).as_millis() < REPLACE_ANIM_MS as u128)
            .unwrap_or(false)
    }

    /// Toggle the find bar open/closed. When opening, pre-populate with the current selection if any.
    pub fn toggle(&mut self, selection_text: Option<&str>) {
        self.open = !self.open;
        if self.open {
            if let Some(sel) = selection_text {
                if !sel.is_empty() && !sel.contains('\n') {
                    self.query = sel.to_string();
                    self.invalidate_cache();
                }
            }
            self.focus_find = true;
        }
    }

    /// Type a character into the focused field.
    pub fn type_char(&mut self, ch: char) {
        if self.focus_find {
            self.query.push(ch);
        } else {
            self.replace_text.push(ch);
        }
        self.invalidate_cache();
    }

    /// Append a string to the focused field (for paste).
    pub fn insert_str(&mut self, s: &str) {
        if self.focus_find {
            self.query.push_str(s);
        } else {
            self.replace_text.push_str(s);
        }
        self.invalidate_cache();
    }

    /// Backspace on the focused field.
    pub fn backspace(&mut self) {
        if self.focus_find {
            self.query.pop();
        } else {
            self.replace_text.pop();
        }
        self.invalidate_cache();
    }

    /// Tab moves focus between find and replace fields.
    pub fn tab(&mut self) {
        self.focus_find = !self.focus_find;
    }

    /// Toggle regex mode (persists per session).
    pub fn toggle_regex(&mut self) {
        self.regex = !self.regex;
        self.invalidate_cache();
    }

    /// Compute all match ranges in `content`. Returns `Vec<(start, end)>` byte offsets.
    pub fn matches(&mut self, content: &str) -> Vec<(usize, usize)> {
        if self.query.is_empty() {
            return Vec::new();
        }
        self.ensure_compiled();
        match &self.compiled {
            Some(re) => re.find_iter(content).map(|m| (m.start(), m.end())).collect(),
            None => Vec::new(), // invalid regex → no matches
        }
    }

    /// The index (0-based) of the match containing or after `caret`, and total count.
    /// Returns `(current_index, total)` where current_index is 0-based.
    pub fn current_match_index(&mut self, content: &str, caret: usize) -> (usize, usize) {
        let ms = self.matches(content);
        if ms.is_empty() {
            return (0, 0);
        }
        // Find the first match at or after the caret; wrap around if none.
        let idx = ms.iter().position(|&(s, _)| s >= caret).unwrap_or(0);
        (idx, ms.len())
    }

    /// Replace the match at the current caret position (or the first match if none selected).
    /// Returns true if a replacement was made.
    pub fn replace_current(&mut self, content: &mut String, caret: usize) -> Option<usize> {
        if self.query.is_empty() {
            return None;
        }
        self.ensure_compiled();
        let re = self.compiled.as_ref()?;
        // Find the match at or after caret
        let m = re.find_at(content, caret).or_else(|| re.find(content))?;
        let start = m.start();
        let end = m.end();
        let replacement = if self.regex {
            // For regex replace, use the replacement string as-is (no capture group expansion
            // in this simple implementation; full $1 support would need Captures::expand).
            self.replace_text.clone()
        } else {
            self.replace_text.clone()
        };
        let new_len = replacement.len();
        content.replace_range(start..end, &replacement);
        Some(start + new_len)
    }

    /// Replace all matches in the document. Returns the number of replacements made.
    pub fn replace_all(&mut self, content: &mut String) -> usize {
        if self.query.is_empty() {
            return 0;
        }
        self.ensure_compiled();
        let Some(re) = self.compiled.as_ref() else { return 0 };
        let replacement = self.replace_text.clone();
        let mut count = 0;
        // Replace from end to start to preserve earlier offsets.
        let matches: Vec<_> = re.find_iter(content).map(|m| (m.start(), m.end())).collect();
        for (start, end) in matches.into_iter().rev() {
            content.replace_range(start..end, &replacement);
            count += 1;
        }
        count
    }

    /// Move to the next match (wrapping). Returns the byte offset of the match start.
    pub fn next_match(&mut self, content: &str, caret: usize) -> Option<usize> {
        let ms = self.matches(content);
        if ms.is_empty() {
            return None;
        }
        // First match strictly after caret, or wrap to first.
        ms.iter()
            .find(|&&(s, _)| s > caret)
            .or(Some(&ms[0]))
            .map(|&(s, _)| s)
    }

    /// Move to the previous match (wrapping). Returns the byte offset of the match start.
    pub fn prev_match(&mut self, content: &str, caret: usize) -> Option<usize> {
        let ms = self.matches(content);
        if ms.is_empty() {
            return None;
        }
        // Last match strictly before caret, or wrap to last.
        ms.iter()
            .rev()
            .find(|&&(s, _)| s < caret)
            .or_else(|| ms.last())
            .map(|&(s, _)| s)
    }

    fn invalidate_cache(&mut self) {
        self.compiled_key.clear();
    }

    fn ensure_compiled(&mut self) {
        let key = format!("{}:{}", self.regex, self.query);
        if self.compiled_key == key {
            return;
        }
        self.compiled_key = key;
        if self.query.is_empty() {
            self.compiled = None;
            return;
        }
        let pattern = if self.regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        self.compiled = Regex::new(&pattern).ok();
    }
}

/// Format the match count label as "n of m" (1-indexed).
pub fn match_count_label(current: usize, total: usize) -> String {
    if total == 0 {
        "0 of 0".to_string()
    } else {
        format!("{} of {}", current + 1, total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2663_literal_find_counts_matches_live() {
        let mut fs = FindState::new();
        fs.query = "foo".into();
        let content = "foo bar foo baz foo";
        let ms = fs.matches(content);
        assert_eq!(ms.len(), 3, "BL2663: literal 'foo' must find 3 matches");
        assert_eq!(ms[0], (0, 3));
        assert_eq!(ms[1], (8, 11));
        assert_eq!(ms[2], (16, 19));
    }

    #[test]
    fn bl2663_regex_find_updates_live_on_query_change() {
        let mut fs = FindState::new();
        fs.regex = true;
        fs.query = "foo.*?bar".into();
        let content = "fooXXbar baz fooYYbar";
        let ms = fs.matches(content);
        assert_eq!(ms.len(), 2, "BL2663: regex 'foo.*?bar' must find 2 matches");
        // Change query → matches update immediately
        fs.query = "baz".into();
        let ms2 = fs.matches(content);
        assert_eq!(ms2.len(), 1, "BL2663: match count must update live on query change");
    }

    #[test]
    fn bl2663_replace_all_changes_every_match() {
        let mut fs = FindState::new();
        fs.query = "foo".into();
        fs.replace_text = "qux".into();
        let mut content = "foo bar foo baz foo".to_string();
        let count = fs.replace_all(&mut content);
        assert_eq!(count, 3, "BL2663: Replace All must report 3 replacements");
        assert_eq!(content, "qux bar qux baz qux", "BL2663: Replace All must change every match");
    }

    #[test]
    fn bl2663_replace_all_with_regex() {
        let mut fs = FindState::new();
        fs.regex = true;
        fs.query = "foo.*?bar".into();
        fs.replace_text = "REPLACED".into();
        let mut content = "fooXXbar baz fooYYbar end".to_string();
        let count = fs.replace_all(&mut content);
        assert_eq!(count, 2, "BL2663: regex Replace All must report 2 replacements");
        assert_eq!(content, "REPLACED baz REPLACED end");
    }

    #[test]
    fn bl2663_replace_current_only_replaces_one() {
        let mut fs = FindState::new();
        fs.query = "foo".into();
        fs.replace_text = "X".into();
        let mut content = "foo foo foo".to_string();
        let next_caret = fs.replace_current(&mut content, 0);
        assert!(next_caret.is_some());
        assert_eq!(content, "X foo foo", "BL2663: Replace must change only the current match");
    }

    #[test]
    fn bl2663_match_count_label_format() {
        assert_eq!(match_count_label(0, 5), "1 of 5");
        assert_eq!(match_count_label(2, 5), "3 of 5");
        assert_eq!(match_count_label(0, 0), "0 of 0");
    }

    #[test]
    fn bl2663_invalid_regex_produces_no_matches() {
        let mut fs = FindState::new();
        fs.regex = true;
        fs.query = "[invalid".into();
        let ms = fs.matches("test [invalid data");
        assert_eq!(ms.len(), 0, "BL2663: invalid regex must produce zero matches, not panic");
    }

    #[test]
    fn bl2663_regex_toggle_persists() {
        let mut fs = FindState::new();
        assert!(!fs.regex);
        fs.toggle_regex();
        assert!(fs.regex, "BL2663: regex toggle must persist");
        fs.toggle_regex();
        assert!(!fs.regex);
    }

    #[test]
    fn bl2663_next_and_prev_wrap() {
        let mut fs = FindState::new();
        fs.query = "a".into();
        let content = "a b a c a";
        // Next from caret 0 → second 'a' at 4
        assert_eq!(fs.next_match(content, 0), Some(4));
        // Next from caret 8 → wraps to first 'a' at 0
        assert_eq!(fs.next_match(content, 8), Some(0));
        // Prev from caret 0 → wraps to last 'a' at 8
        assert_eq!(fs.prev_match(content, 0), Some(8));
    }

    #[test]
    fn bl2663_empty_query_no_matches() {
        let mut fs = FindState::new();
        fs.query = String::new();
        assert_eq!(fs.matches("anything").len(), 0);
        assert_eq!(fs.current_match_index("anything", 0), (0, 0));
    }

    #[test]
    fn bl2663_type_char_and_backspace() {
        let mut fs = FindState::new();
        fs.type_char('f');
        fs.type_char('o');
        fs.type_char('o');
        assert_eq!(fs.query, "foo");
        fs.backspace();
        assert_eq!(fs.query, "fo");
    }

    #[test]
    fn bl2663_tab_switches_focus() {
        let mut fs = FindState::new();
        assert!(fs.focus_find);
        fs.tab();
        assert!(!fs.focus_find);
        fs.type_char('x');
        assert_eq!(fs.replace_text, "x");
        assert_eq!(fs.query, "");
    }

    // ── BL3061: find/replace bar layout, animation, and hit targets ────────────────

    #[test]
    fn bl3061_bar_height_collapsed_when_replace_hidden() {
        let fs = FindState::new();
        let now = Instant::now();
        assert_eq!(fs.bar_height(now), BAR_H_COLLAPSED, "collapsed bar must be 44 px");
    }

    #[test]
    fn bl3061_bar_height_expanded_after_animation_completes() {
        let mut fs = FindState::new();
        fs.toggle_replace();
        // Simulate time past the animation duration.
        let after = fs.replace_anim_start.unwrap() + std::time::Duration::from_millis(REPLACE_ANIM_MS + 1);
        assert_eq!(fs.bar_height(after), BAR_H_EXPANDED, "expanded bar must be 76 px after 140 ms");
        assert!(!fs.animating(after), "animation must be finished");
    }

    #[test]
    fn bl3061_bar_height_interpolates_during_animation() {
        let mut fs = FindState::new();
        fs.toggle_replace();
        let mid = fs.replace_anim_start.unwrap() + std::time::Duration::from_millis(REPLACE_ANIM_MS / 2);
        let h = fs.bar_height(mid);
        assert!(
            h > BAR_H_COLLAPSED && h < BAR_H_EXPANDED,
            "BL3061: at midpoint the bar height {} must be between {} and {}",
            h, BAR_H_COLLAPSED, BAR_H_EXPANDED
        );
        assert!(fs.animating(mid), "animation must still be in progress at midpoint");
    }

    #[test]
    fn bl3061_toggle_replace_flips_show_replace_and_starts_animation() {
        let mut fs = FindState::new();
        assert!(!fs.show_replace);
        fs.toggle_replace();
        assert!(fs.show_replace, "toggle must set show_replace=true");
        assert!(fs.replace_anim_start.is_some(), "toggle must start the animation");
        fs.toggle_replace();
        assert!(!fs.show_replace, "second toggle must collapse");
        assert!(fs.replace_anim_start.is_some(), "collapse also starts the animation");
    }

    #[test]
    fn bl3061_prev_next_buttons_are_at_least_24_px_square() {
        // The spec says prev/next buttons are 24 px square; verify the constant.
        assert!(
            NAV_BTN_SIZE >= 24,
            "BL3061: nav button size must be ≥ 24 px for hit-target compliance (got {})",
            NAV_BTN_SIZE
        );
    }

    #[test]
    fn bl3061_field_radius_matches_md_token() {
        // design/tokens.json radius.md = 10.
        assert_eq!(FIELD_RADIUS, 10, "BL3061: search field radius must be md (10 px)");
    }

    #[test]
    fn bl3061_match_count_updates_live_on_query_change() {
        let mut fs = FindState::new();
        fs.query = "foo".into();
        let content = "foo bar foo baz";
        let (_, total) = fs.current_match_index(content, 0);
        assert_eq!(total, 2, "initial query finds 2 matches");
        fs.query = "bar".into();
        fs.invalidate_cache();
        let (_, total2) = fs.current_match_index(content, 0);
        assert_eq!(total2, 1, "match count must update live when query changes");
    }
}