//! Text queries of the AT-SPI `Text` interface over a plain string, in character (not byte) offsets: the characters, words and
//! lines around an offset, as Orca asks for them (`GetTextAtOffset`, `GetStringAtOffset`, `GetText`).

/// `AtspiTextBoundaryType`.
pub mod boundary {
    pub const CHAR: u32 = 0;
    pub const WORD_START: u32 = 1;
    pub const WORD_END: u32 = 2;
    pub const SENTENCE_START: u32 = 3;
    pub const SENTENCE_END: u32 = 4;
    pub const LINE_START: u32 = 5;
    pub const LINE_END: u32 = 6;
}

/// `AtspiTextGranularity`.
pub mod granularity {
    pub const CHAR: u32 = 0;
    pub const WORD: u32 = 1;
    pub const SENTENCE: u32 = 2;
    pub const LINE: u32 = 3;
    pub const PARAGRAPH: u32 = 4;
}

fn chars(t: &str) -> Vec<char> {
    t.chars().collect()
}

fn slice(c: &[char], a: usize, b: usize) -> String {
    c[a.min(c.len())..b.min(c.len())].iter().collect()
}

/// Number of characters.
pub fn count(t: &str) -> usize {
    t.chars().count()
}

/// `GetText(start, end)`: end -1 (or past the end) means the end.
pub fn get_text(t: &str, start: i32, end: i32) -> String {
    let c = chars(t);
    let s = start.max(0) as usize;
    let e = if end < 0 { c.len() } else { (end as usize).min(c.len()) };
    if s >= e {
        return String::new();
    }
    slice(&c, s, e)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The line containing `off`: (start, end) where end is the offset after the newline (or the end of the text); an offset at the
/// very end of text that ends in a newline is on the empty last line.
fn line_bounds(c: &[char], off: usize) -> (usize, usize) {
    let off = off.min(c.len());
    let start = c[..off].iter().rposition(|&x| x == '\n').map(|i| i + 1).unwrap_or(0);
    let end = c[off..].iter().position(|&x| x == '\n').map(|i| off + i + 1).unwrap_or(c.len());
    (start, end)
}

/// The word around `off`: (start of the word, start of the next word, end of the word without trailing blanks).
fn word_bounds(c: &[char], off: usize) -> (usize, usize, usize) {
    let off = off.min(c.len());
    let mut s = off;
    // on a blank, the word is the one before it (AT-SPI: the text at the blank belongs to the previous word's trailing space)
    while s > 0 && !is_word(c[s - 1]) && !(s < c.len() && is_word(c[s])) && c[s - 1] != '\n' {
        s -= 1;
    }
    while s > 0 && is_word(c[s - 1]) {
        s -= 1;
    }
    let mut e = s;
    while e < c.len() && is_word(c[e]) {
        e += 1;
    }
    let word_end = e;
    while e < c.len() && !is_word(c[e]) && c[e] != '\n' {
        e += 1;
    }
    (s, e, word_end)
}

/// `GetTextAtOffset(offset, boundary)`: (text, start, end).
pub fn text_at_offset(t: &str, off: i32, b: u32) -> (String, i32, i32) {
    let c = chars(t);
    if off < 0 || off as usize > c.len() {
        return (String::new(), 0, 0);
    }
    let off = off as usize;
    let (s, e) = match b {
        boundary::CHAR => (off, (off + 1).min(c.len())),
        boundary::WORD_START | boundary::WORD_END | boundary::SENTENCE_START | boundary::SENTENCE_END => {
            let (s, next, wend) = word_bounds(&c, off);
            if b == boundary::WORD_END { (s, wend) } else { (s, next) }
        }
        _ => {
            let (s, e) = line_bounds(&c, off);
            if b == boundary::LINE_END { (s, e.saturating_sub((c.get(e.wrapping_sub(1)) == Some(&'\n')) as usize)) } else { (s, e) }
        }
    };
    (slice(&c, s, e), s as i32, e as i32)
}

/// `GetTextBeforeOffset(offset, boundary)`: the unit before the one at `offset`.
pub fn text_before_offset(t: &str, off: i32, b: u32) -> (String, i32, i32) {
    let (_, s, _) = text_at_offset(t, off, b);
    if s <= 0 {
        return (String::new(), 0, 0);
    }
    text_at_offset(t, s - 1, b)
}

/// `GetTextAfterOffset(offset, boundary)`: the unit after the one at `offset`.
pub fn text_after_offset(t: &str, off: i32, b: u32) -> (String, i32, i32) {
    let (_, _, e) = text_at_offset(t, off, b);
    if e as usize >= count(t) {
        return (String::new(), count(t) as i32, count(t) as i32);
    }
    text_at_offset(t, e, b)
}

/// `GetStringAtOffset(offset, granularity)`: like `text_at_offset`, but a word is the word alone (no trailing blanks) and a
/// line has no newline.
pub fn string_at_offset(t: &str, off: i32, g: u32) -> (String, i32, i32) {
    let c = chars(t);
    if off < 0 || off as usize > c.len() {
        return (String::new(), 0, 0);
    }
    let o = off as usize;
    let (s, e) = match g {
        granularity::CHAR => (o, (o + 1).min(c.len())),
        granularity::WORD => {
            let (s, _, wend) = word_bounds(&c, o);
            (s, wend)
        }
        _ => {
            let (s, e) = line_bounds(&c, o);
            (s, e - (c.get(e.wrapping_sub(1)) == Some(&'\n') && e > s) as usize)
        }
    };
    (slice(&c, s, e), s as i32, e as i32)
}

/// The common prefix and suffix of two texts, in characters: what changed is `old[p..old.len()-q]` -> `new[p..new.len()-q]`.
pub fn changed_span(old: &str, new: &str) -> (usize, usize) {
    let (a, b) = (chars(old), chars(new));
    let p = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let max_q = a.len().min(b.len()) - p;
    let q = a.iter().rev().zip(b.iter().rev()).take(max_q).take_while(|(x, y)| x == y).count();
    (p, q)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "hello big world\nsecond line\n\nlast";

    #[test]
    fn characters_and_ranges_count_unicode_not_bytes() {
        assert_eq!(count("héllo\n日本"), 8);
        assert_eq!(get_text("héllo日本", 1, 4), "éll");
        assert_eq!(get_text(T, 6, 9), "big");
        assert_eq!(get_text(T, 6, -1), &T[6..]);
        assert_eq!(get_text(T, 5, 5), "");
        assert_eq!(get_text(T, 30, 99), "ast");
        assert_eq!(get_text(T, -3, 3), "hel");
    }

    #[test]
    fn lines_are_found_from_any_offset() {
        assert_eq!(text_at_offset(T, 3, boundary::LINE_START), ("hello big world\n".into(), 0, 16));
        assert_eq!(text_at_offset(T, 20, boundary::LINE_START).0, "second line\n");
        assert_eq!(text_at_offset(T, 28, boundary::LINE_START), ("\n".into(), 28, 29), "an empty line is its newline");
        assert_eq!(text_at_offset(T, 31, boundary::LINE_START).0, "last");
        assert_eq!(string_at_offset(T, 3, granularity::LINE), ("hello big world".into(), 0, 15));
        assert_eq!(string_at_offset(T, 28, granularity::LINE), (String::new(), 28, 28));
        assert_eq!(text_at_offset(T, 99, boundary::LINE_START), (String::new(), 0, 0));
    }

    #[test]
    fn lines_before_and_after() {
        assert_eq!(text_before_offset(T, 20, boundary::LINE_START).0, "hello big world\n");
        assert_eq!(text_before_offset(T, 3, boundary::LINE_START), (String::new(), 0, 0));
        assert_eq!(text_after_offset(T, 3, boundary::LINE_START).0, "second line\n");
        assert_eq!(text_after_offset(T, 31, boundary::LINE_START).0, "", "nothing after the last line");
    }

    #[test]
    fn words_with_and_without_their_trailing_blanks() {
        assert_eq!(text_at_offset(T, 7, boundary::WORD_START), ("big ".into(), 6, 10));
        assert_eq!(text_at_offset(T, 7, boundary::WORD_END), ("big".into(), 6, 9));
        assert_eq!(string_at_offset(T, 1, granularity::WORD), ("hello".into(), 0, 5));
        assert_eq!(string_at_offset(T, 12, granularity::WORD).0, "world");
        assert_eq!(text_at_offset("a_b c", 0, boundary::WORD_START).0, "a_b ", "underscore is part of a word");
    }

    #[test]
    fn single_characters() {
        assert_eq!(text_at_offset("日本", 1, boundary::CHAR), ("本".into(), 1, 2));
        assert_eq!(string_at_offset("abc", 3, granularity::CHAR), (String::new(), 3, 3), "past the last character");
    }

    #[test]
    fn the_changed_span_is_what_between_the_common_ends() {
        assert_eq!(changed_span("abc", "abc"), (3, 0));
        assert_eq!(changed_span("hello world", "hello brave world"), (6, 5));
        assert_eq!(changed_span("ab", "abXY"), (2, 0));
        assert_eq!(changed_span("", "x"), (0, 0));
        let (p, q) = changed_span("line1\nline2\n", "line1\nline2\nline3\n");
        assert_eq!((p, q), (12, 0));
    }
}
