//! BL1767: file names as people read them. Names that are not valid UTF-8 are shown with an escaped placeholder
//! (`bad\xFF.txt`) and stay operable (operations use the raw path, never the displayed text); names in right-to-left scripts
//! are wrapped in isolation marks so they cannot reorder the path around them.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::borrow::Cow;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// First Strong Isolate and Pop Directional Isolate (Unicode UAX #9).
pub const FSI: char = '\u{2068}';
pub const PDI: char = '\u{2069}';

/// The text to show for a file name: as it is when valid, else each invalid byte as `\xNN`.
pub fn display(name: &OsStr) -> String {
    if let Some(s) = name.to_str() {
        return s.to_string();
    }
    let mut out = String::new();
    let mut rest = name.as_bytes();
    while !rest.is_empty() {
        match std::str::from_utf8(rest) {
            Ok(s) => {
                out.push_str(s);
                break;
            }
            Err(e) => {
                let (good, bad) = rest.split_at(e.valid_up_to());
                out.push_str(std::str::from_utf8(good).unwrap_or(""));
                let n = e.error_len().unwrap_or(bad.len());
                for b in &bad[..n] {
                    out.push_str(&format!("\\x{b:02X}"));
                }
                rest = &bad[n..];
            }
        }
    }
    out
}

/// Whether a name was not valid UTF-8 (so the shown text is an escape, not the name itself).
pub fn is_escaped(name: &OsStr) -> bool {
    name.to_str().is_none()
}

fn is_rtl(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF)
}

/// The text of `name` for an LTR layout: right-to-left names get isolation marks, the rest is untouched.
pub fn shown(name: &str) -> Cow<'_, str> {
    if name.chars().any(is_rtl) && !name.starts_with(FSI) {
        Cow::Owned(format!("{FSI}{name}{PDI}"))
    } else {
        Cow::Borrowed(name)
    }
}

/// A path as one line: every component that needs it is isolated, so the order of the parts stays the order on disk.
pub fn display_path(p: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for c in p.components() {
        match c {
            std::path::Component::RootDir => parts.push(String::new()),
            other => parts.push(shown(&display(other.as_os_str())).into_owned()),
        }
    }
    let s = parts.join("/");
    if s.is_empty() { "/".to_string() } else { s }
}
