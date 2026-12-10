//! BL3511 (docs/design/installer-language-keyboard-passphrase.md section 2): the keyboard layout preview: a 300 x 100 px diagram of the layout
//! with the physical key that is down highlighted, and the characters a layout makes of the physical keys (so the test field can show
//! what the chosen layout types, whatever layout the live session itself has). A layout without a picture here shows the spec's fallback text.
//!
//! The pictures are tables, not SVG files: the legends of the 45 character keys of each layout in physical (evdev) order, for the layouts the
//! installer carries a picture of; the others fall back to text.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// The highlight snaps over `instant` (look-and-feel section 9: 80 ms), never animated.
pub const INSTANT_MS: u64 = 80;
pub const DIAGRAM_W: i32 = 450;
pub const DIAGRAM_H: i32 = 156;
pub const KEY: i32 = 28;
pub const GAP: i32 = 3;
pub const FALLBACK: &str = "Visual preview not available for this layout.";

/// The evdev codes of the character keys, row by row: digits, top, home, bottom.
pub const ROWS: [&[u32]; 4] = [
    &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
    &[16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27],
    &[30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40],
    &[44, 45, 46, 47, 48, 49, 50, 51, 52, 53],
];
pub const LSHIFT: u32 = 42;
pub const RSHIFT: u32 = 54;
pub const SPACE: u32 = 57;
pub const BACKSPACE: u32 = 14;

/// (normal, shifted) legends in the order of [`ROWS`].
fn tables(layout: &str) -> Option<(&'static str, &'static str)> {
    Some(match layout {
        "us" => ("1234567890-=qwertyuiop[]asdfghjkl;'zxcvbnm,./", "!@#$%^&*()_+QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>?"),
        "gb" => ("1234567890-=qwertyuiop[]asdfghjkl;'zxcvbnm,./", "!\"£$%^&*()_+QWERTYUIOP{}ASDFGHJKL:@ZXCVBNM<>?"),
        "dvorak" => ("1234567890[]',.pyfgcrl/=aoeuidhtns-;qjkxbmwvz", "!@#$%^&*(){}\"<>PYFGCRL?+AOEUIDHTNS_:QJKXBMWVZ"),
        "colemak" => ("1234567890-=qwfpgjluy;[]arstdhneio'zxcvbkm,./", "!@#$%^&*()_+QWFPGJLUY:{}ARSTDHNEIO\"ZXCVBKM<>?"),
        "de" => ("1234567890ß´qwertzuiopü+asdfghjklöäyxcvbnm,.-", "!\"§$%&/()=?`QWERTZUIOPÜ*ASDFGHJKLÖÄYXCVBNM;:_"),
        "fr" => ("&é\"'(-è_çà)=azertyuiop^$qsdfghjklmùwxcvbn,;:!", "1234567890°+AZERTYUIOP¨£QSDFGHJKLM%WXCVBN?./§"),
        _ => return None,
    })
}

/// Whether the installer has a picture of `layout`.
pub fn has_diagram(layout: &str) -> bool {
    tables(layout).is_some()
}

fn index_of(code: u32) -> Option<usize> {
    let mut n = 0;
    for row in ROWS {
        for &c in row {
            if c == code {
                return Some(n);
            }
            n += 1;
        }
    }
    None
}

/// The character `layout` makes of the physical key `code` (shifted or not).
pub fn legend(layout: &str, code: u32, shift: bool) -> Option<char> {
    let (a, b) = tables(layout)?;
    index_of(code).and_then(|i| (if shift { b } else { a }).chars().nth(i))
}

/// Where the keys of the diagram are, in the 300 x 100 box (x, y, w, h relative to it): (evdev code, rect).
pub fn key_rects() -> Vec<(u32, (i32, i32, i32, i32))> {
    let mut v = Vec::new();
    let pitch = KEY + GAP;
    // the four character rows, staggered like a keyboard (scaled for the BL4741 enlarged diagram)
    let starts = [45, 60, 72, 18 + 54 + GAP];
    for (r, row) in ROWS.iter().enumerate() {
        let y = r as i32 * pitch + 1;
        for (i, &code) in row.iter().enumerate() {
            v.push((code, (starts[r] + i as i32 * pitch, y, KEY, KEY)));
        }
    }
    // the bottom row's Shift keys, 54 px wide, and the space bar, 162 px wide (BL4741 scale)
    let y3 = 3 * pitch + 1;
    v.push((LSHIFT, (18, y3, 54, KEY)));
    v.push((RSHIFT, (starts[3] + 10 * pitch, y3, 54, KEY)));
    v.push((SPACE, ((DIAGRAM_W - 162) / 2, 4 * pitch + 1, 162, KEY)));
    v
}
