//! BL3493: soft wrap. The editor draws a long line as several rows, breaking after a space where it can and in the word where it must; the
//! rows are worked out from the width (the editor's width less the gutter) only for the lines on screen, so turning it on is one frame
//! for a file of a few hundred KB.

// BL4845: this module is not yet wired into the shipped binary; keep it warning-clean without dead-code noise (its tests still run).
#![cfg_attr(not(test), allow(dead_code))]
/// One row of the screen: the byte range of the text in it and the 0-based logical line it belongs to; `first` is its line's first row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub first: bool,
}

/// The byte ranges (relative to `line`) a logical line breaks into at `width` px, given a text measurer.
pub fn break_line(line: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> Vec<(usize, usize)> {
    break_line_upto(line, width, measure, usize::MAX)
}

/// As [`break_line`], but it stops after `limit` rows: a single line of megabytes is worked out only as far as the screen shows.
pub fn break_line_upto(line: &str, width: f32, measure: &dyn Fn(&str) -> f32, limit: usize) -> Vec<(usize, usize)> {
    if line.is_empty() || width <= 0.0 {
        return vec![(0, line.len())];
    }
    let mut rows = Vec::new();
    let mut row_start = 0usize;
    let mut row_w = 0f32;
    let mut i = 0usize;
    // the words, each with the spaces after it, so a break falls after a space
    while i < line.len() {
        if rows.len() >= limit {
            return rows;
        }
        let rest = &line[i..];
        let word_len = {
            let non_space = rest.find(' ').unwrap_or(rest.len());
            let spaces = rest[non_space..].len() - rest[non_space..].trim_start_matches(' ').len();
            non_space + spaces
        };
        let word = &line[i..i + word_len];
        let ww = measure(word);
        if row_w + ww <= width || (row_w == 0.0 && ww <= width) {
            row_w += ww;
            i += word_len;
            continue;
        }
        if row_w > 0.0 {
            // the word does not fit after what the row has: break before it
            rows.push((row_start, i));
            row_start = i;
            row_w = 0.0;
            continue;
        }
        // a word wider than the row: break inside it, a character at a time
        let mut used = 0f32;
        let mut j = i;
        for (k, ch) in word.char_indices() {
            let cw = measure(&word[k..k + ch.len_utf8()]);
            if used + cw > width && j > row_start {
                break;
            }
            used += cw;
            j = i + k + ch.len_utf8();
        }
        rows.push((row_start, j));
        row_start = j;
        row_w = 0.0;
        i = j;
    }
    if row_start < line.len() || rows.is_empty() {
        rows.push((row_start, line.len()));
    }
    rows
}

/// Rows from logical line `first_line` on, at most `max_rows` of them. Without wrap each line is one row.
pub fn rows_from(content: &str, first_line: usize, max_rows: usize, wrap_width: Option<f32>, measure: &dyn Fn(&str) -> f32) -> Vec<Row> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    for (n, line) in content.split('\n').enumerate() {
        let line_start = offset;
        offset += line.len() + 1;
        if n < first_line {
            continue;
        }
        if out.len() >= max_rows {
            break;
        }
        match wrap_width {
            None => out.push(Row { start: line_start, end: line_start + line.len(), line: n, first: true }),
            Some(w) => {
                for (k, (a, b)) in break_line_upto(line, w, measure, max_rows - out.len()).into_iter().enumerate() {
                    out.push(Row { start: line_start + a, end: line_start + b, line: n, first: k == 0 });
                    if out.len() >= max_rows {
                        break;
                    }
                }
            }
        }
    }
    out
}

/// The row of `rows` the byte offset `off` is on: the last row that starts at or before it (a caret at a break is at the start of the next).
pub fn row_of(rows: &[Row], off: usize) -> Option<usize> {
    rows.iter().rposition(|r| r.start <= off && (off <= r.end))
        .map(|i| {
            // at the end of a row that wraps (not the end of its line), the caret belongs to the next row
            if i + 1 < rows.len() && rows[i].line == rows[i + 1].line && off == rows[i].end { i + 1 } else { i }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    // a fixed-width font: 10 px a character
    fn m(s: &str) -> f32 {
        s.chars().count() as f32 * 10.0
    }

    #[test]
    fn a_line_that_fits_is_one_row_and_an_empty_one_too() {
        assert_eq!(break_line("hello world", 200.0, &m), vec![(0, 11)]);
        assert_eq!(break_line("", 200.0, &m), vec![(0, 0)]);
    }

    #[test]
    fn a_long_line_breaks_after_a_space() {
        // 8 characters a row
        let rows = break_line("aaa bbb ccc ddd", 80.0, &m);
        let text: Vec<&str> = rows.iter().map(|(a, b)| &"aaa bbb ccc ddd"[*a..*b]).collect();
        assert_eq!(text, vec!["aaa bbb ", "ccc ddd"]);
        // nothing is lost and the rows run on from each other
        assert_eq!(rows.first().unwrap().0, 0);
        assert_eq!(rows.last().unwrap().1, 15);
        assert!(rows.windows(2).all(|w| w[0].1 == w[1].0));
    }

    #[test]
    fn a_word_wider_than_the_row_breaks_inside_it() {
        let s = "abcdefghijklmnopqrstuvwxyz";
        let rows = break_line(s, 100.0, &m);
        assert_eq!(rows, vec![(0, 10), (10, 20), (20, 26)]);
    }

    #[test]
    fn wide_characters_are_not_cut_in_half() {
        let s = "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}";
        for (a, b) in break_line(s, 30.0, &m) {
            assert!(s.is_char_boundary(a) && s.is_char_boundary(b));
        }
    }

    #[test]
    fn rows_run_from_the_first_line_shown_and_stop_at_the_limit() {
        let content = "aaa bbb ccc ddd\nshort\nx";
        let rows = rows_from(content, 0, 100, Some(80.0), &m);
        assert_eq!(rows.iter().map(|r| (r.line, r.first)).collect::<Vec<_>>(), vec![(0, true), (0, false), (1, true), (2, true)]);
        let from1 = rows_from(content, 1, 100, Some(80.0), &m);
        assert_eq!(from1.len(), 2);
        assert_eq!(rows_from(content, 0, 2, Some(80.0), &m).len(), 2);
        // without wrap: a row a line
        assert_eq!(rows_from(content, 0, 100, None, &m).len(), 3);
    }

    #[test]
    fn the_caret_at_a_break_is_on_the_next_row_and_at_a_line_end_on_its_own() {
        let content = "aaa bbb ccc ddd\nx";
        let rows = rows_from(content, 0, 100, Some(80.0), &m);
        assert_eq!(row_of(&rows, 0), Some(0));
        assert_eq!(row_of(&rows, 8), Some(1), "the break: the start of the second row");
        assert_eq!(row_of(&rows, 15), Some(1), "the end of the line stays on its last row");
        assert_eq!(row_of(&rows, 16), Some(2));
    }
}
