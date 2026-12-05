//! The Sankasi XCursor theme (`cursors/` inside the Sankasi and Sankasi-Dark icon themes): a parser for the Xcursor format
//! and a scale-aware lookup. The dark pointer with a white outline is for the light appearance (`Sankasi`), the white pointer
//! for the dark one (`Sankasi-Dark`). Nominal sizes are 24, 32 and 48 (Settings: Normal, Large, Extra large) plus 64 and 96, so
//! a 2x output asks for `size * scale` and gets a sharp image.

use std::path::{Path, PathBuf};

/// One frame of a cursor.
#[derive(Clone, Debug)]
pub struct CursorImage {
    pub nominal: u32,
    pub width: u32,
    pub height: u32,
    pub xhot: u32,
    pub yhot: u32,
    /// Frame delay in milliseconds (0 for a still cursor).
    pub delay_ms: u32,
    /// BGRA, premultiplied alpha (the Xcursor ARGB32 little-endian layout).
    pub argb: Vec<u8>,
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Parse an Xcursor file. None when it is malformed.
pub fn parse_xcursor(b: &[u8]) -> Option<Vec<CursorImage>> {
    if b.get(0..4)? != b"Xcur" {
        return None;
    }
    let header = u32_at(b, 4)? as usize;
    let n = u32_at(b, 12)? as usize;
    let mut out = Vec::new();
    for i in 0..n {
        let e = header + 12 * i;
        if u32_at(b, e)? != 0xFFFD_0002 {
            continue; // comment chunks are skipped
        }
        let nominal = u32_at(b, e + 4)?;
        let p = u32_at(b, e + 8)? as usize;
        let (w, h) = (u32_at(b, p + 16)?, u32_at(b, p + 20)?);
        if w == 0 || h == 0 || w > 2048 || h > 2048 {
            return None;
        }
        let len = (w * h * 4) as usize;
        out.push(CursorImage {
            nominal,
            width: w,
            height: h,
            xhot: u32_at(b, p + 24)?,
            yhot: u32_at(b, p + 28)?,
            delay_ms: u32_at(b, p + 32)?,
            argb: b.get(p + 36..p + 36 + len)?.to_vec(),
        });
    }
    (!out.is_empty()).then_some(out)
}

/// The frames of the nominal size closest to `want` (ties go to the larger), in file order.
pub fn best_size(images: &[CursorImage], want: u32) -> Vec<&CursorImage> {
    let Some(best) = images.iter().map(|i| i.nominal).min_by_key(|&n| (n.abs_diff(want), std::cmp::Reverse(n))) else {
        return Vec::new();
    };
    images.iter().filter(|i| i.nominal == best).collect()
}

/// Cursor theme roots (same places as the icon theme).
fn roots(dark: bool) -> Vec<PathBuf> {
    let name = if dark { "Sankasi-Dark" } else { "Sankasi" };
    let mut v = Vec::new();
    if let Some(d) = std::env::var_os("SANKASI_ICON_THEME_DIR") {
        let d = PathBuf::from(d);
        v.push(if dark { d.with_file_name("Sankasi-Dark") } else { d });
    }
    if let Some(h) = std::env::var_os("XDG_DATA_HOME") {
        v.push(PathBuf::from(h).join("icons").join(name));
    }
    v.push(PathBuf::from("/usr/local/share/icons").join(name));
    v.push(PathBuf::from("/usr/share/icons").join(name));
    #[cfg(debug_assertions)]
    v.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../design/icon-theme").join(name));
    v
}

/// Load the cursor `name` (a CSS/XCursor name: `left_ptr`, `text`, `pointer`, `ew-resize`, ...) for a pointer of `size` logical
/// pixels on an output of `scale`: the frames of the nominal size nearest `size * scale`. None when the theme lacks the name.
pub fn load(name: &str, size: u32, scale: u32, dark: bool) -> Option<Vec<CursorImage>> {
    load_from(&roots(dark), name, size, scale)
}

/// [`load`] for a fractional output scale (1.25, 1.5): the frames of the nominal size nearest `size * scale`. The theme has 30, 40 and 60
/// for 1.25x of the three pointer sizes, so a 1.25x display gets a pointer drawn for it, not a scaled one.
pub fn load_f(name: &str, size: u32, scale: f32, dark: bool) -> Option<Vec<CursorImage>> {
    load_from_f(&roots(dark), name, size, scale)
}

pub fn load_from_f(roots: &[PathBuf], name: &str, size: u32, scale: f32) -> Option<Vec<CursorImage>> {
    let want = (size.max(1) as f32 * scale.max(1.0)).round() as u32;
    load_from(roots, name, want, 1)
}

/// As [`load`] from explicit theme roots, first hit wins.
pub fn load_from(roots: &[PathBuf], name: &str, size: u32, scale: u32) -> Option<Vec<CursorImage>> {
    if name.is_empty() || name.contains('/') || name.contains("..") {
        return None;
    }
    for r in roots {
        if let Ok(bytes) = std::fs::read(r.join("cursors").join(name)) {
            if let Some(all) = parse_xcursor(&bytes) {
                return Some(best_size(&all, size.max(1) * scale.max(1)).into_iter().cloned().collect());
            }
        }
    }
    None
}

/// Directory of a theme's cursors (tests).
pub fn cursor_dir(theme_root: &Path) -> PathBuf {
    theme_root.join("cursors")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(dark: bool) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../design/icon-theme").join(if dark { "Sankasi-Dark" } else { "Sankasi" })
    }

    const NAMES: &[&str] = &[
        "left_ptr", "text", "pointer", "grab", "grabbing", "crosshair", "ew-resize", "ns-resize", "nwse-resize", "nesw-resize", "move",
        "not-allowed", "zoom-in", "zoom-out", "wait", "progress", "help", "copy",
        // legacy X names and CSS names apps ask for
        "default", "arrow", "hand2", "xterm", "watch", "fleur", "col-resize", "row-resize", "sb_h_double_arrow", "top_left_corner",
        "left_ptr_watch", "question_arrow", "closedhand", "openhand", "all-scroll", "dnd-copy", "X_cursor",
    ];

    #[test]
    fn every_cursor_name_resolves_in_both_themes_at_each_pointer_size() {
        for dark in [false, true] {
            for name in NAMES {
                for size in [24u32, 30, 32, 40, 48, 60, 64, 96] {
                    let f = load_from(&[root(dark)], name, size, 1).unwrap_or_else(|| panic!("{name} missing (dark={dark})"));
                    assert!(!f.is_empty());
                    assert!(f.iter().all(|i| i.nominal == size && i.width == size && i.height == size), "{name}@{size}: {:?}", f[0].nominal);
                }
            }
        }
    }

    #[test]
    fn scale_picks_the_larger_nominal_size_for_a_sharp_pointer() {
        let f = load_from(&[root(false)], "left_ptr", 24, 2).unwrap();
        assert_eq!(f[0].nominal, 48);
        let f = load_from(&[root(false)], "left_ptr", 32, 2).unwrap();
        assert_eq!(f[0].nominal, 64);
        let f = load_from(&[root(false)], "left_ptr", 48, 2).unwrap();
        assert_eq!(f[0].nominal, 96);
        // an odd request gets the nearest (ties up): 44 is between 40 and 48; 40 itself has its own drawing since 1.25x
        assert_eq!(load_from(&[root(false)], "left_ptr", 44, 1).unwrap()[0].nominal, 48);
        assert_eq!(load_from(&[root(false)], "left_ptr", 40, 1).unwrap()[0].nominal, 40);
    }

    /// Pointer, text, resize and busy cursors at 1x, 1.25x and 2x: every pointer size (Normal 24, Large 32, Extra large 48) at every
    /// scale has a nominal size drawn for exactly that pixel size, never a scaled neighbour.
    #[test]
    fn every_pointer_size_has_its_own_drawing_at_1x_1_25x_and_2x() {
        for (size, scale, want) in [
            (24u32, 1.0f32, 24u32), (32, 1.0, 32), (48, 1.0, 48),
            (24, 1.25, 30), (32, 1.25, 40), (48, 1.25, 60),
            (24, 2.0, 48), (32, 2.0, 64), (48, 2.0, 96),
        ] {
            for name in ["left_ptr", "text", "pointer", "ew-resize", "ns-resize", "nwse-resize", "nesw-resize", "wait", "progress"] {
                for dark in [false, true] {
                    let f = load_from_f(&[root(dark)], name, size, scale).unwrap_or_else(|| panic!("{name} {size}@{scale}"));
                    assert_eq!(f[0].nominal, want, "{name} {size}@{scale}x");
                }
            }
        }
        // in between (1.5x of Normal = 36) the nearer drawing is used, ties to the larger
        assert_eq!(load_from_f(&[root(false)], "left_ptr", 24, 1.5).unwrap()[0].nominal, 40);
    }

    /// The tip of the arrow is on a whole pixel at every size (a tip between pixels is a blurry tip at 1.25x): there is ink at the hot
    /// spot and none well up and to the left of it.
    #[test]
    fn the_arrow_tip_sits_on_its_hot_spot_pixel_at_every_size() {
        for size in [24u32, 30, 32, 40, 48, 60, 64, 96] {
            let i = &load_from(&[root(false)], "left_ptr", size, 1).unwrap()[0];
            let a = |x: i32, y: i32| -> u8 {
                if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 {
                    0
                } else {
                    i.argb[((y as u32 * size + x as u32) * 4 + 3) as usize]
                }
            };
            let (hx, hy) = (i.xhot as i32, i.yhot as i32);
            let near: u32 = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))).map(|(dx, dy)| a(hx + dx, hy + dy) as u32).sum();
            assert!(near > 300, "{size}px: nothing at the hot spot ({hx},{hy})");
            assert!(a(hx - 3, hy - 3) < 40, "{size}px: ink far up-left of the tip");
        }
    }

    #[test]
    fn hotspots_lie_inside_the_image_and_scale_with_it() {
        for name in ["left_ptr", "text", "pointer", "ew-resize", "crosshair", "zoom-in", "help"] {
            let small = &load_from(&[root(false)], name, 24, 1).unwrap()[0];
            let big = &load_from(&[root(false)], name, 48, 1).unwrap()[0];
            assert!(small.xhot < small.width && small.yhot < small.height, "{name}");
            assert!((big.xhot as i32 - 2 * small.xhot as i32).abs() <= 1 && (big.yhot as i32 - 2 * small.yhot as i32).abs() <= 1, "{name}: hot spot does not scale");
        }
        let a = &load_from(&[root(false)], "left_ptr", 48, 1).unwrap()[0];
        assert!(a.xhot <= 12 && a.yhot <= 12, "the arrow's hot spot is its tip (top left): {},{}", a.xhot, a.yhot);
    }

    fn alpha_count(i: &CursorImage) -> usize {
        i.argb.chunks_exact(4).filter(|p| p[3] > 128).count()
    }

    #[test]
    fn cursors_are_drawn_not_blank_and_the_two_themes_have_opposite_bodies() {
        for name in NAMES.iter().take(18) {
            for dark in [false, true] {
                for size in [24u32, 48, 96] {
                    let i = &load_from(&[root(dark)], name, size, 1).unwrap()[0];
                    let n = alpha_count(i);
                    assert!(n > (size * size) as usize / 14, "{name} dark={dark} {size}px has only {n} solid pixels");
                    assert!(n < (size * size) as usize * 7 / 10, "{name} dark={dark} {size}px is a blob ({n})");
                }
            }
        }
        // the body of the arrow: dark for the light appearance, light for the dark appearance
        let mid = |dark: bool| {
            let i = &load_from(&[root(dark)], "left_ptr", 96, 1).unwrap()[0];
            let (x, y) = (i.width as usize * 21 / 96, i.height as usize * 36 / 96);
            let o = (y * i.width as usize + x) * 4;
            (i.argb[o] as u32 + i.argb[o + 1] as u32 + i.argb[o + 2] as u32) / 3
        };
        assert!(mid(false) < 90 && mid(true) > 170, "light-appearance body {} / dark-appearance body {}", mid(false), mid(true));
    }

    #[test]
    fn busy_cursors_are_animated_and_the_rest_are_still() {
        let wait = load_from(&[root(false)], "wait", 32, 1).unwrap();
        assert_eq!(wait.len(), 12);
        assert!(wait.iter().all(|f| f.delay_ms == 80));
        assert!(wait[0].argb != wait[3].argb, "frames differ");
        assert_eq!(load_from(&[root(false)], "progress", 32, 1).unwrap().len(), 12);
        let still = load_from(&[root(false)], "left_ptr", 32, 1).unwrap();
        assert_eq!(still.len(), 1);
        assert_eq!(still[0].delay_ms, 0);
    }

    #[test]
    fn malformed_files_and_bad_names_are_refused() {
        assert!(parse_xcursor(b"nope").is_none());
        assert!(parse_xcursor(b"Xcur\x10\0\0\0\0\0\x01\0\x01\0\0\0").is_none());
        assert!(load_from(&[root(false)], "../index.theme", 24, 1).is_none());
        assert!(load_from(&[root(false)], "no-such-cursor", 24, 1).is_none());
    }

    #[test]
    fn the_cursor_theme_directory_is_part_of_both_icon_themes() {
        for dark in [false, true] {
            assert!(cursor_dir(&root(dark)).is_dir());
        }
    }
}
