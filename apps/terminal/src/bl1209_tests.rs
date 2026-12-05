/// BL1209: mouse selection — double-click selects word, triple-click selects
/// line. Headless tests construct a TerminalState with known content and
/// assert select_word_at and select_line_at return the correct substrings,
/// and that note_click tracks multi-click counts within the 400 ms window.
use crate::term::TerminalState;

fn term_with_text(text: &str) -> TerminalState {
    let mut t = TerminalState::new(80, 24, 100);
    t.feed_bytes(text.as_bytes());
    t
}

#[test]
fn bl1209_double_click_selects_word_at_cursor() {
    let mut t = term_with_text("hello world foo_bar baz");
    t.copy_on_select = true; // BL3497: the clipboard is filled only with the option on
    // "hello" occupies cols 0-4 on row 0.
    let word = t.select_word_at(0, 2);
    assert_eq!(word, "hello",
        "BL1209: double-click at col 2 of 'hello' must select 'hello', got '{word}'");
    assert_eq!(t.clipboard, "hello",
        "BL1209: clipboard must contain selected word");
}

#[test]
fn bl1209_double_click_selects_underscore_word() {
    let mut t = term_with_text("foo_bar baz");
    // "foo_bar" is one word (underscore is a word char).
    let word = t.select_word_at(0, 3);
    assert_eq!(word, "foo_bar",
        "BL1209: double-click inside 'foo_bar' must select full underscore-word, got '{word}'");
}

#[test]
fn bl1209_double_click_on_whitespace_selects_single_char() {
    let mut t = term_with_text("hello world");
    // Col 5 is the space between "hello" and "world".
    let ch = t.select_word_at(0, 5);
    assert_eq!(ch, " ",
        "BL1209: double-click on whitespace must select single space, got '{ch}'");
}

#[test]
fn bl1209_triple_click_selects_entire_line_trimmed() {
    let mut t = term_with_text("hello world   ");
    t.copy_on_select = true; // BL3497
    let line = t.select_line_at(0);
    assert_eq!(line, "hello world",
        "BL1209: triple-click must select entire line trimmed, got '{line}'");
    assert_eq!(t.clipboard, "hello world",
        "BL1209: clipboard must contain selected line");
}

#[test]
fn bl1209_triple_click_on_empty_row_returns_empty() {
    let mut t = term_with_text("hello");
    // Row 1 is empty (only row 0 has content).
    let line = t.select_line_at(1);
    assert_eq!(line, "",
        "BL1209: triple-click on empty row must return empty string, got '{line}'");
}

#[test]
fn bl1209_note_click_counts_double_and_triple_within_window() {
    let mut t = term_with_text("hello world");
    // First click at (0, 2): count = 1.
    let c1 = t.note_click(0, 2);
    assert_eq!(c1, 1, "BL1209: first click must return count 1");
    // Second click at same cell within 400 ms: count = 2 (double-click).
    let c2 = t.note_click(0, 2);
    assert_eq!(c2, 2, "BL1209: second click at same cell must return count 2");
    // Third click at same cell: count = 3 (triple-click).
    let c3 = t.note_click(0, 2);
    assert_eq!(c3, 3, "BL1209: third click at same cell must return count 3");
}

#[test]
fn bl1209_note_click_resets_on_different_cell() {
    let mut t = term_with_text("hello world");
    let _ = t.note_click(0, 2);
    let _ = t.note_click(0, 2);
    // Click at a different cell resets the counter.
    let c = t.note_click(0, 6);
    assert_eq!(c, 1,
        "BL1209: click at different cell must reset count to 1, got {c}");
}

#[test]
fn bl1209_select_word_out_of_bounds_returns_empty() {
    let mut t = term_with_text("hello");
    let word = t.select_word_at(99, 0);
    assert_eq!(word, "",
        "BL1209: select_word_at out-of-bounds row must return empty, got '{word}'");
    let word2 = t.select_word_at(0, 99);
    assert_eq!(word2, "",
        "BL1209: select_word_at out-of-bounds col must return empty, got '{word2}'");
}