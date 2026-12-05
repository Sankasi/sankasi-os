//! CG6 step 3: the text the compositor draws. Its one font is Inter, compiled into the binary
//! (the static Regular, Medium and SemiBold faces in crates/sankasi-toolkit/fonts, `include_bytes!` in shell/mod.rs): no font file is read at runtime, so no font
//! data from outside ever reaches a font parser, and none has to move to the helper. What does come from outside is
//! the text itself: a client names its window (xdg_toplevel.set_title, X11 WM_NAME) and itself (set_app_id). That is
//! cleaned here, where it enters, before it is drawn in a title bar or the switcher, logged, or used to find an app:
//!
//! - a title keeps at most [`MAX_TITLE`] characters, without control characters and without the bidirectional
//!   overrides and isolates that could make one title read as another; its first line break stays, as the title bar's
//!   subtitle comes after it (shell::title_lines), every other one is a space;
//! - an app id is accepted only as a plain id (letters, digits, `.`, `_`, `-`, at most [`MAX_APP_ID`] bytes, no `..`),
//!   anything else is no app id: an id is joined to package folders, so it must never be a path.

/// Longer than any title a title bar can show; the cost of laying it out stays bounded.
pub const MAX_TITLE: usize = 256;
/// As the desktop entry and D-Bus name limits.
pub const MAX_APP_ID: usize = 255;

fn bidi_control(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{061C}')
}

/// A client's window title, safe to draw and log.
pub fn title(raw: &str) -> String {
    let mut broke = false;
    let t: String = raw
        .chars()
        .map(|c| {
            if c == '\n' && !broke {
                broke = true;
                c
            } else if c == '\t' || c == '\n' || c == '\r' {
                ' '
            } else {
                c
            }
        })
        .filter(|c| *c == '\n' || !c.is_control())
        .filter(|c| !bidi_control(*c))
        .take(MAX_TITLE)
        .collect();
    t.trim().to_string()
}

/// Whether `s` is a plain app id (never a path).
pub fn is_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_APP_ID
        && !s.starts_with('.')
        && !s.contains("..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// A client's app id, or empty when it is not a plain id.
pub fn app_id(raw: &str) -> String {
    if is_id(raw) {
        raw.to_string()
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_bounded_and_cannot_hide_or_reorder_what_it_says() {
        assert_eq!(title("  Files — Documents  "), "Files — Documents");
        assert_eq!(title("a\u{0}b\u{7}c\u{1b}[31md"), "abc[31md");
        assert_eq!(
            title("line\none\ttab"),
            "line\none tab",
            "the first break: the subtitle"
        );
        assert_eq!(title("a\nb\r\nc"), "a\nb  c", "one break only");
        // "invoice\u{202E}fdp.exe" would read as "invoiceexe.pdf"
        assert_eq!(title("invoice\u{202E}fdp.exe"), "invoicefdp.exe");
        assert_eq!(title("x\u{2067}y\u{2069}"), "xy");
        assert_eq!(title(&"界".repeat(10_000)).chars().count(), MAX_TITLE);
        assert_eq!(title("प्रणाम"), "प्रणाम", "combining marks stay");
    }

    #[test]
    fn an_app_id_is_a_plain_id_never_a_path() {
        for ok in [
            "org.sankasi.help",
            "org.gnome.Nautilus",
            "firefox",
            "my_app-2",
        ] {
            assert_eq!(app_id(ok), ok);
        }
        for bad in [
            "../../etc",
            "org.sankasi/../../x",
            "/abs",
            ".hidden",
            "a..b",
            "",
            "has space",
            "naïve",
            "a\0b",
        ] {
            assert_eq!(app_id(bad), "", "{bad:?}");
        }
        assert_eq!(app_id(&"a".repeat(MAX_APP_ID)).len(), MAX_APP_ID);
        assert_eq!(app_id(&"a".repeat(MAX_APP_ID + 1)), "");
    }
}
