//! BL1798: the editing state of the text window: caret, selection, undo and redo over a [`Document`].
//!
//! Pure and window-free so every behaviour is unit tested. Positions are byte offsets on `char` boundaries of
//! `doc.content`; the window turns them into pixels.

use crate::Document;

/// The most undo steps kept.
const MAX_UNDO: usize = 500;

/// BL2662: Snapshot must be Debug for Editor's Debug derive.
#[derive(Clone, Debug)]
struct Snapshot {
    content: String,
    caret: usize,
    anchor: Option<usize>,
}

/// BL2662: Editor must be Clone+Debug for multi-tab support (each Tab owns an Editor).
#[derive(Clone, Debug)]
pub struct Editor {
    pub doc: Document,
    caret: usize,
    /// The other end of the selection when one is active (the caret is the moving end).
    anchor: Option<usize>,
    /// The column up/down keep while moving through shorter lines.
    goal_col: Option<usize>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// BL3493: soft wrap is on for this buffer.
    pub wrap: bool,
}

/// BL3492: what a pane keeps of its own over the shared text: where its caret is, the other end of its selection and the column up/down keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ViewState {
    pub caret: usize,
    pub anchor: Option<usize>,
    pub goal_col: Option<usize>,
}

impl Editor {
    pub fn new(doc: Document) -> Self {
        Editor { doc, caret: 0, anchor: None, goal_col: None, undo: Vec::new(), redo: Vec::new(), wrap: false }
    }

    pub fn view(&self) -> ViewState {
        ViewState { caret: self.caret, anchor: self.anchor, goal_col: self.goal_col }
    }

    /// Put a pane's view in (the offsets are clamped to the text and to character boundaries: the other pane may have shortened it).
    pub fn set_view(&mut self, v: ViewState) {
        let fit = |o: usize| {
            let mut o = o.min(self.doc.content.len());
            while !self.doc.content.is_char_boundary(o) {
                o -= 1;
            }
            o
        };
        self.caret = fit(v.caret);
        self.anchor = v.anchor.map(fit);
        self.goal_col = v.goal_col;
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    /// The selected byte range, ordered, when there is a selection.
    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        (a != self.caret).then(|| (a.min(self.caret), a.max(self.caret)))
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (a, b) = self.selection()?;
        Some(&self.doc.content[a..b])
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { content: self.doc.content.clone(), caret: self.caret, anchor: self.anchor }
    }

    /// Record the state before a change, and forget what could be redone.
    /// BL2175: made public so app.rs can record undo for Shift+Tab dedent.
    pub fn before_change(&mut self) {
        let s = self.snapshot();
        self.undo.push(s);
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn restore(&mut self, s: Snapshot) {
        self.doc.set_content(&s.content);
        self.caret = s.caret.min(self.doc.content.len());
        self.anchor = s.anchor.filter(|a| *a <= self.doc.content.len());
        self.goal_col = None;
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else { return false };
        let now = self.snapshot();
        self.redo.push(now);
        self.restore(prev);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        let now = self.snapshot();
        self.undo.push(now);
        self.restore(next);
        true
    }

    // ---- text boundaries ------------------------------------------------------------------------------------------------

    fn prev_boundary(&self, i: usize) -> usize {
        self.doc.content[..i].char_indices().next_back().map(|(p, _)| p).unwrap_or(0)
    }

    fn next_boundary(&self, i: usize) -> usize {
        self.doc.content[i..].chars().next().map(|c| i + c.len_utf8()).unwrap_or(i)
    }

    pub fn line_start(&self, i: usize) -> usize {
        self.doc.content[..i].rfind('\n').map(|p| p + 1).unwrap_or(0)
    }

    pub fn line_end(&self, i: usize) -> usize {
        self.doc.content[i..].find('\n').map(|p| i + p).unwrap_or(self.doc.content.len())
    }

    /// The caret's 1-based line and column (columns count characters).
    pub fn line_col(&self) -> (usize, usize) {
        let line = self.doc.content[..self.caret].matches('\n').count() + 1;
        let col = self.doc.content[self.line_start(self.caret)..self.caret].chars().count() + 1;
        (line, col)
    }

    // ---- editing --------------------------------------------------------------------------------------------------------

    fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection() else { return false };
        let mut c = self.doc.content.clone();
        c.replace_range(a..b, "");
        self.doc.set_content(&c);
        self.caret = a;
        self.anchor = None;
        true
    }

    /// Type or paste `text`: replaces the selection.
    pub fn insert(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.before_change();
        self.delete_selection();
        let mut c = self.doc.content.clone();
        c.insert_str(self.caret, text);
        self.doc.set_content(&c);
        self.caret += text.len();
        self.anchor = None;
        self.goal_col = None;
    }

    pub fn backspace(&mut self) {
        if self.selection().is_none() && self.caret == 0 {
            return;
        }
        self.before_change();
        if !self.delete_selection() {
            let from = self.prev_boundary(self.caret);
            let mut c = self.doc.content.clone();
            c.replace_range(from..self.caret, "");
            self.doc.set_content(&c);
            self.caret = from;
        }
        self.goal_col = None;
    }

    pub fn delete_forward(&mut self) {
        if self.selection().is_none() && self.caret >= self.doc.content.len() {
            return;
        }
        self.before_change();
        if !self.delete_selection() {
            let to = self.next_boundary(self.caret);
            let mut c = self.doc.content.clone();
            c.replace_range(self.caret..to, "");
            self.doc.set_content(&c);
        }
        self.goal_col = None;
    }

    /// Cut: the selected text, removed (None without a selection).
    pub fn cut(&mut self) -> Option<String> {
        let text = self.selected_text()?.to_string();
        self.before_change();
        self.delete_selection();
        self.goal_col = None;
        Some(text)
    }

    /// Copy: the selected text.
    pub fn copy(&self) -> Option<String> {
        self.selected_text().map(str::to_string)
    }

    // ---- movement -------------------------------------------------------------------------------------------------------

    fn move_to(&mut self, to: usize, extend: bool, keep_goal: bool) {
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.caret);
            }
        } else {
            self.anchor = None;
        }
        self.caret = to.min(self.doc.content.len());
        if !keep_goal {
            self.goal_col = None;
        }
    }

    pub fn left(&mut self, extend: bool) {
        // with a selection and no shift, the caret goes to the selection's start
        if !extend {
            if let Some((a, _)) = self.selection() {
                return self.move_to(a, false, false);
            }
        }
        let to = self.prev_boundary(self.caret);
        self.move_to(to, extend, false);
    }

    pub fn right(&mut self, extend: bool) {
        if !extend {
            if let Some((_, b)) = self.selection() {
                return self.move_to(b, false, false);
            }
        }
        let to = self.next_boundary(self.caret);
        self.move_to(to, extend, false);
    }

    pub fn home(&mut self, extend: bool) {
        let to = self.line_start(self.caret);
        self.move_to(to, extend, false);
    }

    pub fn end(&mut self, extend: bool) {
        let to = self.line_end(self.caret);
        self.move_to(to, extend, false);
    }

    pub fn doc_start(&mut self, extend: bool) {
        self.move_to(0, extend, false);
    }

    pub fn doc_end(&mut self, extend: bool) {
        let to = self.doc.content.len();
        self.move_to(to, extend, false);
    }

    fn col_in_line(&self, i: usize) -> usize {
        self.doc.content[self.line_start(i)..i].chars().count()
    }

    /// The byte offset of column `col` (in characters) of the line starting at `start`, clamped to the line's end.
    fn offset_of_col(&self, start: usize, col: usize) -> usize {
        let end = self.line_end(start);
        let mut at = start;
        for _ in 0..col {
            if at >= end {
                break;
            }
            at = self.next_boundary(at);
        }
        at.min(end)
    }

    pub fn up(&mut self, extend: bool) {
        let goal = self.goal_col.unwrap_or_else(|| self.col_in_line(self.caret));
        let start = self.line_start(self.caret);
        if start == 0 {
            return self.move_to(0, extend, true);
        }
        let prev_start = self.line_start(start - 1);
        let to = self.offset_of_col(prev_start, goal);
        self.goal_col = Some(goal);
        self.move_to(to, extend, true);
    }

    pub fn down(&mut self, extend: bool) {
        let goal = self.goal_col.unwrap_or_else(|| self.col_in_line(self.caret));
        let end = self.line_end(self.caret);
        if end >= self.doc.content.len() {
            let to = self.doc.content.len();
            return self.move_to(to, extend, true);
        }
        let to = self.offset_of_col(end + 1, goal);
        self.goal_col = Some(goal);
        self.move_to(to, extend, true);
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.caret = self.doc.content.len();
        self.goal_col = None;
    }

    /// Put the caret at byte offset `pos` (a click); `extend` keeps the selection's other end (a drag or shift-click).
    pub fn set_caret(&mut self, pos: usize, extend: bool) {
        let mut p = pos.min(self.doc.content.len());
        while !self.doc.content.is_char_boundary(p) {
            p -= 1;
        }
        self.move_to(p, extend, false);
    }

    /// Replace the whole document (opening a file): no history, caret at the start.
    pub fn load(&mut self, doc: Document) {
        *self = Editor::new(doc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed(text: &str) -> Editor {
        let mut d = Document::new();
        d.set_content(text);
        Editor::new(d)
    }

    #[test]
    fn typing_moves_the_caret_and_marks_the_document_modified() {
        let mut e = ed("");
        assert!(!e.doc.dirty);
        e.insert("hello");
        assert_eq!(e.doc.content, "hello");
        assert_eq!(e.caret(), 5);
        assert!(e.doc.dirty);
        e.insert(" wörld");
        assert_eq!(e.doc.content, "hello wörld");
        assert_eq!(e.line_col(), (1, 12));
    }

    #[test]
    fn backspace_and_delete_remove_whole_characters() {
        let mut e = ed("aé");
        e.doc_end(false);
        e.backspace();
        assert_eq!(e.doc.content, "a");
        e.doc_start(false);
        e.delete_forward();
        assert_eq!(e.doc.content, "");
        let mut empty = ed("");
        empty.backspace(); // at the start of an empty document: nothing happens, and no undo step is made
        assert!(!empty.undo());
    }

    #[test]
    fn selection_by_shift_arrows_replaced_by_typing() {
        let mut e = ed("hello world");
        e.doc_start(false);
        for _ in 0..5 {
            e.right(true);
        }
        assert_eq!(e.selected_text(), Some("hello"));
        e.insert("goodbye");
        assert_eq!(e.doc.content, "goodbye world");
        assert!(e.selection().is_none());
    }

    #[test]
    fn copy_cut_and_paste() {
        let mut e = ed("one two");
        e.select_all();
        assert_eq!(e.copy().as_deref(), Some("one two"));
        assert_eq!(e.cut().as_deref(), Some("one two"));
        assert_eq!(e.doc.content, "");
        e.insert("one two"); // paste
        assert_eq!(e.doc.content, "one two");
        assert_eq!(e.cut(), None, "nothing selected: nothing cut");
    }

    #[test]
    fn undo_and_redo_walk_the_history() {
        let mut e = ed("");
        e.insert("a");
        e.insert("b");
        e.backspace();
        assert_eq!(e.doc.content, "a");
        assert!(e.undo());
        assert_eq!(e.doc.content, "ab");
        assert!(e.undo());
        assert!(e.undo());
        assert_eq!(e.doc.content, "");
        assert!(!e.undo());
        assert!(e.redo());
        assert_eq!(e.doc.content, "a");
        assert!(e.redo());
        assert!(e.redo());
        assert_eq!(e.doc.content, "a");
        assert!(!e.redo());
        e.undo();
        e.insert("z"); // a new edit forgets the redo history
        assert!(!e.redo());
    }

    #[test]
    fn undo_back_to_the_saved_text_clears_the_modified_flag() {
        let mut e = ed("saved");
        e.doc.save().ok(); // no path: stays as is; the saved point is the loaded text
        e.doc_end(false);
        e.insert("!");
        assert!(e.doc.dirty);
        e.undo();
        assert_eq!(e.doc.content, "saved");
    }

    #[test]
    fn up_and_down_keep_their_column_through_short_lines() {
        let mut e = ed("abcdef\nab\nabcdef");
        e.set_caret(5, false); // column 5 of line 1
        e.down(false);
        assert_eq!(e.line_col(), (2, 3), "the short line ends at its end");
        e.down(false);
        assert_eq!(e.line_col(), (3, 6), "the goal column is remembered");
        e.up(false);
        e.up(false);
        assert_eq!(e.line_col(), (1, 6));
    }

    #[test]
    fn home_end_and_line_col() {
        let mut e = ed("ab\ncde");
        e.doc_end(false);
        assert_eq!(e.line_col(), (2, 4));
        e.home(false);
        assert_eq!(e.line_col(), (2, 1));
        e.up(false);
        e.end(false);
        assert_eq!(e.line_col(), (1, 3));
    }

    #[test]
    fn a_plain_arrow_collapses_the_selection_to_its_edge() {
        let mut e = ed("abcdef");
        e.set_caret(1, false);
        e.set_caret(4, true);
        assert_eq!(e.selection(), Some((1, 4)));
        e.left(false);
        assert_eq!((e.caret(), e.selection()), (1, None));
        e.set_caret(1, false);
        e.set_caret(4, true);
        e.right(false);
        assert_eq!((e.caret(), e.selection()), (4, None));
    }
}
