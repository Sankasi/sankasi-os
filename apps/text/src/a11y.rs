//! BL2174: the text editor's accessibility state — AT-SPI Text interface data,
//! caret events, selection ranges, described values for line/column, and live
//! announcements for find bar results. Pure Rust so every behaviour is tested
//! headlessly without D-Bus.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// BL4845: this module is not yet wired into the shipped binary; keep it warning-clean without dead-code noise (its tests still run).
#![cfg_attr(not(test), allow(dead_code))]
/// An event emitted when the accessible state changes. Screen readers consume
/// these to announce caret movement, selection changes, and live regions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum A11yEvent {
    /// The caret moved to a new character offset.
    CaretMoved { offset: usize },
    /// The selection changed (start, end in character offsets; None = cleared).
    SelectionChanged { start: usize, end: usize },
    /// The selection was cleared.
    SelectionCleared,
    /// A live region announcement (e.g. find results count).
    LiveAnnouncement(String),
    /// The described value changed (line and column for the status line).
    DescribedValueChanged { line: usize, col: usize },
}

/// The AT-SPI Text interface state of the text area. Tracks content, caret
/// offset, selection range, and emits events on state changes.
pub struct TextAccessible {
    /// The full document content as seen by the accessibility layer.
    content: String,
    /// Current caret position in character offsets (not bytes).
    caret_offset: usize,
    /// Active selection range in character offsets, if any.
    selection: Option<(usize, usize)>,
    /// Events emitted since last drain.
    events: Vec<A11yEvent>,
    /// Last announced find results count (to avoid duplicate announcements).
    last_find_count: Option<usize>,
    /// Current line and column (1-based) for the described value.
    line: usize,
    col: usize,
}

impl TextAccessible {
    pub fn new() -> Self {
        TextAccessible {
            content: String::new(),
            caret_offset: 0,
            selection: None,
            events: Vec::new(),
            last_find_count: None,
            line: 1,
            col: 1,
        }
    }

    /// Update the full document content. Called after every edit.
    pub fn set_content(&mut self, content: &str) {
        self.content = content.to_string();
        // Clamp caret to new content length.
        let max = self.content.chars().count();
        if self.caret_offset > max {
            self.set_caret(max);
        }
        // Clamp selection.
        if let Some((s, e)) = self.selection {
            let s = s.min(max);
            let e = e.min(max);
            if s == e {
                self.selection = None;
                self.events.push(A11yEvent::SelectionCleared);
            } else {
                self.selection = Some((s, e));
            }
        }
    }

    /// Get the full text content (AT-SPI `GetText(0, -1)`).
    pub fn get_text(&self) -> &str {
        &self.content
    }

    /// Get a substring by character offsets (AT-SPI `GetText(start, end)`).
    /// `end < 0` or past the end means the end of text.
    pub fn get_text_range(&self, start: i32, end: i32) -> String {
        let chars: Vec<char> = self.content.chars().collect();
        let s = (start.max(0) as usize).min(chars.len());
        let e = if end < 0 {
            chars.len()
        } else {
            (end as usize).min(chars.len())
        };
        if s >= e {
            return String::new();
        }
        chars[s..e].iter().collect()
    }

    /// Character count of the content.
    pub fn char_count(&self) -> usize {
        self.content.chars().count()
    }

    /// Set the caret offset (in characters). Emits `CaretMoved` if changed.
    pub fn set_caret(&mut self, offset: usize) {
        let max = self.content.chars().count();
        let offset = offset.min(max);
        if offset != self.caret_offset {
            self.caret_offset = offset;
            self.events.push(A11yEvent::CaretMoved { offset });
        }
    }

    /// Current caret offset in characters.
    pub fn caret_offset(&self) -> usize {
        self.caret_offset
    }

    /// Set the selection range (in character offsets). Emits `SelectionChanged`
    /// or `SelectionCleared`. `start == end` clears the selection.
    pub fn set_selection(&mut self, start: usize, end: usize) {
        let max = self.content.chars().count();
        let s = start.min(max);
        let e = end.min(max);
        if s == e {
            if self.selection.is_some() {
                self.selection = None;
                self.events.push(A11yEvent::SelectionCleared);
            }
        } else {
            let ordered = (s.min(e), s.max(e));
            if self.selection != Some(ordered) {
                self.selection = Some(ordered);
                self.events.push(A11yEvent::SelectionChanged {
                    start: ordered.0,
                    end: ordered.1,
                });
            }
        }
    }

    /// Clear the selection. Emits `SelectionCleared` if there was one.
    pub fn clear_selection(&mut self) {
        if self.selection.is_some() {
            self.selection = None;
            self.events.push(A11yEvent::SelectionCleared);
        }
    }

    /// Current selection range in character offsets, if any.
    pub fn selection(&self) -> Option<(usize, usize)> {
        self.selection
    }

    /// Get the selected text, if any.
    pub fn selected_text(&self) -> Option<String> {
        let (s, e) = self.selection?;
        Some(self.get_text_range(s as i32, e as i32))
    }

    /// Update the described value (line and column from the status line).
    /// Emits `DescribedValueChanged` if either changed.
    pub fn set_line_col(&mut self, line: usize, col: usize) {
        if line != self.line || col != self.col {
            self.line = line;
            self.col = col;
            self.events.push(A11yEvent::DescribedValueChanged { line, col });
        }
    }

    /// Current line and column (1-based).
    pub fn line_col(&self) -> (usize, usize) {
        (self.line, self.col)
    }

    /// Announce find bar results as a live region. Only announces when the
    /// count changes to avoid redundant speech.
    pub fn announce_find_results(&mut self, count: usize) {
        if self.last_find_count != Some(count) {
            self.last_find_count = Some(count);
            let msg = if count == 0 {
                "No matches found".to_string()
            } else if count == 1 {
                "1 match found".to_string()
            } else {
                format!("{} matches found", count)
            };
            self.events.push(A11yEvent::LiveAnnouncement(msg));
        }
    }

    /// Drain all pending events (consumed by the screen reader or test).
    pub fn drain_events(&mut self) -> Vec<A11yEvent> {
        std::mem::take(&mut self.events)
    }

    /// Peek at pending events without consuming them.
    pub fn peek_events(&self) -> &[A11yEvent] {
        &self.events
    }

    /// Convert a byte offset to a character offset for this content.
    pub fn byte_to_char_offset(&self, byte_offset: usize) -> usize {
        let clamped = byte_offset.min(self.content.len());
        self.content[..clamped].chars().count()
    }

    /// Convert a character offset to a byte offset for this content.
    pub fn char_to_byte_offset(&self, char_offset: usize) -> usize {
        self.content
            .char_indices()
            .nth(char_offset)
            .map(|(i, _)| i)
            .unwrap_or(self.content.len())
    }
}

impl Default for TextAccessible {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod bl2174_tests {
    use super::*;
    use crate::editor::Editor;
    use crate::Document;

    /// Helper: create an editor with given content and sync a11y state.
    fn editor_with_a11y(text: &str) -> (Editor, TextAccessible) {
        let mut doc = Document::new();
        doc.set_content(text);
        let editor = Editor::new(doc);
        let mut a11y = TextAccessible::new();
        a11y.set_content(text);
        (editor, a11y)
    }

    /// Sync editor state into the a11y layer (simulating what the UI loop does).
    fn sync(editor: &Editor, a11y: &mut TextAccessible) {
        a11y.set_content(&editor.doc.content);
        let char_off = a11y.byte_to_char_offset(editor.caret());
        a11y.set_caret(char_off);
        if let Some((a, b)) = editor.selection() {
            let ca = a11y.byte_to_char_offset(a);
            let cb = a11y.byte_to_char_offset(b);
            a11y.set_selection(ca, cb);
        } else {
            a11y.clear_selection();
        }
        let (line, col) = editor.line_col();
        a11y.set_line_col(line, col);
    }

    /// BL2174: opening a three-line file exposes the full content through
    /// the Text interface.
    #[test]
    fn bl2174_text_interface_exposes_content() {
        let content = "alpha\nbeta\ngamma";
        let (_, a11y) = editor_with_a11y(content);

        assert_eq!(a11y.get_text(), content);
        assert_eq!(a11y.char_count(), content.chars().count());
        // GetText(0, -1) returns everything.
        assert_eq!(a11y.get_text_range(0, -1), content);
        // GetText(0, 5) returns first 5 characters.
        assert_eq!(a11y.get_text_range(0, 5), "alpha");
        // GetText(6, 10) returns "beta".
        assert_eq!(a11y.get_text_range(6, 10), "beta");
    }

    /// BL2174: moving the caret updates the offset and emits a caret event.
    #[test]
    fn bl2174_caret_movement_emits_event() {
        let (mut editor, mut a11y) = editor_with_a11y("alpha\nbeta\ngamma");

        // Initial state: caret at 0.
        assert_eq!(a11y.caret_offset(), 0);

        // Move right (character by character).
        editor.right(false);
        sync(&editor, &mut a11y);

        let events = a11y.drain_events();
        assert!(
            events.iter().any(|e| matches!(e, A11yEvent::CaretMoved { offset: 1 })),
            "BL2174: moving right must emit CaretMoved(1), got {:?}",
            events
        );
        assert_eq!(a11y.caret_offset(), 1);

        // Move to end of line.
        editor.end(false);
        sync(&editor, &mut a11y);

        let events = a11y.drain_events();
        assert!(
            events.iter().any(|e| matches!(e, A11yEvent::CaretMoved { offset: 5 })),
            "BL2174: end-of-line must emit CaretMoved(5), got {:?}",
            events
        );
    }

    /// BL2174: Shift+Right creates a selection range visible through the
    /// Text interface.
    #[test]
    fn bl2174_shift_right_creates_selection() {
        let (mut editor, mut a11y) = editor_with_a11y("hello world");

        // Start at beginning, select 5 characters with Shift+Right.
        for _ in 0..5 {
            editor.right(true);
        }
        sync(&editor, &mut a11y);

        let sel = a11y.selection();
        assert!(sel.is_some(), "BL2174: Shift+Right must create a selection");
        let (s, e) = sel.unwrap();
        assert_eq!(s, 0, "BL2174: selection start must be 0");
        assert_eq!(e, 5, "BL2174: selection end must be 5");
        assert_eq!(
            a11y.selected_text().as_deref(),
            Some("hello"),
            "BL2174: selected text must be 'hello'"
        );

        let events = a11y.drain_events();
        assert!(
            events.iter().any(|e| matches!(e, A11yEvent::SelectionChanged { .. })),
            "BL2174: selection must emit SelectionChanged, got {:?}",
            events
        );
    }

    /// BL2174: the described value tracks line and column from the status line.
    #[test]
    fn bl2174_described_value_tracks_line_col() {
        let (mut editor, mut a11y) = editor_with_a11y("alpha\nbeta\ngamma");

        // Initial: line 1, col 1.
        assert_eq!(a11y.line_col(), (1, 1));

        // Move down to line 2.
        editor.down(false);
        sync(&editor, &mut a11y);

        assert_eq!(a11y.line_col(), (2, 1));
        let events = a11y.drain_events();
        assert!(
            events.iter().any(|e| matches!(e, A11yEvent::DescribedValueChanged { line: 2, col: 1 })),
            "BL2174: moving to line 2 must emit DescribedValueChanged, got {:?}",
            events
        );

        // Move right on line 2.
        editor.right(false);
        editor.right(false);
        sync(&editor, &mut a11y);

        assert_eq!(a11y.line_col(), (2, 3));
    }

    /// BL2174: find bar results are announced as live region events.
    #[test]
    fn bl2174_find_results_live_announcement() {
        let (_, mut a11y) = editor_with_a11y("foo bar foo baz foo");

        // Simulate find results.
        a11y.announce_find_results(3);
        let events = a11y.drain_events();
        assert!(
            events.iter().any(|e| matches!(e, A11yEvent::LiveAnnouncement(msg) if msg.contains("3 matches"))),
            "BL2174: 3 matches must announce '3 matches found', got {:?}",
            events
        );

        // Same count again: no duplicate announcement.
        a11y.announce_find_results(3);
        assert!(
            a11y.drain_events().is_empty(),
            "BL2174: same count must not re-announce"
        );

        // Different count: new announcement.
        a11y.announce_find_results(1);
        let events = a11y.drain_events();
        assert!(
            events.iter().any(|e| matches!(e, A11yEvent::LiveAnnouncement(msg) if msg.contains("1 match"))),
            "BL2174: 1 match must announce '1 match found', got {:?}",
            events
        );

        // Zero matches.
        a11y.announce_find_results(0);
        let events = a11y.drain_events();
        assert!(
            events.iter().any(|e| matches!(e, A11yEvent::LiveAnnouncement(msg) if msg.contains("No matches"))),
            "BL2174: 0 matches must announce 'No matches found', got {:?}",
            events
        );
    }

    /// BL2174: typing text updates content and caret, emitting both events.
    #[test]
    fn bl2174_typing_updates_content_and_caret() {
        let (mut editor, mut a11y) = editor_with_a11y("");

        editor.insert("hi");
        sync(&editor, &mut a11y);

        assert_eq!(a11y.get_text(), "hi");
        assert_eq!(a11y.caret_offset(), 2);
        let events = a11y.drain_events();
        assert!(
            events.iter().any(|e| matches!(e, A11yEvent::CaretMoved { offset: 2 })),
            "BL2174: typing must emit CaretMoved, got {:?}",
            events
        );
    }

    /// BL2174: clearing selection emits SelectionCleared.
    #[test]
    fn bl2174_clearing_selection_emits_event() {
        let (mut editor, mut a11y) = editor_with_a11y("hello world");

        // Create selection.
        editor.right(true);
        editor.right(true);
        sync(&editor, &mut a11y);
        assert!(a11y.selection().is_some());
        a11y.drain_events(); // consume selection event

        // Press left without shift to collapse.
        editor.left(false);
        sync(&editor, &mut a11y);

        assert!(a11y.selection().is_none(), "BL2174: plain arrow must clear selection");
        let events = a11y.drain_events();
        assert!(
            events.iter().any(|e| matches!(e, A11yEvent::SelectionCleared)),
            "BL2174: clearing selection must emit SelectionCleared, got {:?}",
            events
        );
    }

    /// BL2174: byte-to-char and char-to-byte conversions handle multibyte.
    #[test]
    fn bl2174_unicode_offset_conversion() {
        let (_, a11y) = editor_with_a11y("héllo");
        // 'é' is 2 bytes in UTF-8, so "héllo" is 6 bytes but 5 chars.
        assert_eq!(a11y.char_count(), 5);
        assert_eq!(a11y.byte_to_char_offset(0), 0); // 'h'
        assert_eq!(a11y.byte_to_char_offset(1), 1); // start of 'é'
        assert_eq!(a11y.byte_to_char_offset(3), 2); // 'l' after 'é'
        assert_eq!(a11y.char_to_byte_offset(0), 0);
        assert_eq!(a11y.char_to_byte_offset(1), 1);
        assert_eq!(a11y.char_to_byte_offset(2), 3);
    }
}