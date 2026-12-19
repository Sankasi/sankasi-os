//! BL4094 (docs/design/icons/colourful-everywhere.md §4): file-type GLYPH renderer.
//!
//! Maps file extensions to their category hue and glyph name per the spec's §4 table,
//! then draws via [`sankasi_toolkit::icon_tile::icon_glyph`] so colours always come
//! through the theme API (never hard-coded; palette stops may be retuned by BL3767).
//! Unknown extensions fall back to the generic-folder blue hue with a `folder-closed` glyph.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::icon_tile::icon_glyph;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

/// The hue and glyph name for a file type, looked up by extension.
struct FileType {
    hue: &'static str,
    glyph: &'static str,
}

/// §4 extension → (hue, glyph) map. Extensions are stored lowercase without the dot.
// BL3770: glyph names must exist in design/icons.json so icon_glyph can render them.
// The spec §4 names (page-lines, image-mountain, etc.) were not registered; map to
// existing icon theme names that convey the same category.
const FILE_TYPES: &[(&[&str], FileType)] = &[
    // Documents — emerald / file-text
    (&["odt", "docx", "txt", "md"], FileType { hue: "emerald", glyph: "file-text" }),
    // PDFs — emerald / file-pdf
    (&["pdf"], FileType { hue: "emerald", glyph: "file-pdf" }),
    // Pictures — rose / file-image
    (&["png", "jpg", "jpeg", "webp", "svg", "heic"], FileType { hue: "rose", glyph: "file-image" }),
    // Music — tangerine / file-audio
    (&["flac", "mp3", "ogg", "m4a"], FileType { hue: "tangerine", glyph: "file-audio" }),
    // Videos — rose / file-video
    (&["mp4", "mkv", "webm", "mov"], FileType { hue: "rose", glyph: "file-video" }),
    // Archives — blue / file-zip
    (&["zip", "tar", "gz", "7z"], FileType { hue: "blue", glyph: "file-zip" }),
    // Spreadsheets — emerald / file-sheet
    (&["ods", "xlsx", "csv"], FileType { hue: "emerald", glyph: "file-sheet" }),
    // Presentations — violet / file-slides
    (&["odp", "pptx"], FileType { hue: "violet", glyph: "file-slides" }),
    // Code / scripts — cyan / file-code
    (&["rs", "py", "sh", "js", "toml", "json"], FileType { hue: "cyan", glyph: "file-code" }),
    // Executables — slate / file-binary
    (&["elf", "bin", "appimage"], FileType { hue: "slate", glyph: "file-binary" }),
    // Fonts — violet / file (no dedicated font glyph; generic file in violet hue)
    (&["ttf", "otf", "woff"], FileType { hue: "violet", glyph: "file" }),
];

/// Fallback for unknown extensions: generic-folder blue with folder glyph (§4 last row).
const FALLBACK: FileType = FileType { hue: "blue", glyph: "folder" };

/// Look up the hue and glyph for a filename's extension. Returns the fallback for
/// unknown extensions or filenames without an extension.
pub fn file_type_for(filename: &str) -> (&'static str, &'static str) {
    let ext = filename.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if ext.is_empty() || ext == filename.to_ascii_lowercase() {
        return (FALLBACK.hue, FALLBACK.glyph);
    }
    for (exts, ft) in FILE_TYPES {
        if exts.contains(&ext.as_str()) {
            return (ft.hue, ft.glyph);
        }
    }
    (FALLBACK.hue, FALLBACK.glyph)
}

/// Draw a file-type GLYPH icon at (x, y) in `size` logical px.
/// Uses the shared [`icon_glyph`] primitive so colours come through the theme API.
/// Returns true if both the hue and glyph were found and drawn.
pub fn draw_file_icon(
    buf: &mut Renderer,
    theme: &Theme,
    icons: &mut IconCache,
    filename: &str,
    x: i32,
    y: i32,
    size: i32,
    disabled: bool,
) -> bool {
    let (hue, glyph) = file_type_for(filename);
    icon_glyph(buf, theme, icons, hue, glyph, x, y, size, disabled)
}

/// BL4425 (design review 4 Dec 17:39, 10-files-sidebar: "`.out` files still use folder-shaped icons despite their File type"): the icon of a
/// listed entry from what it is, not from its name alone. A folder is the folder; a file is its extension's type, and a file whose extension
/// is unknown (or that has none) is the generic file, never the folder `file_type_for` falls back to for a name alone.
pub fn entry_type_for(name: &str, is_dir: bool) -> (&'static str, &'static str) {
    if is_dir {
        return ("blue", "folder");
    }
    match file_type_for(name) {
        (_, "folder") => ("slate", "file"),
        t => t,
    }
}

/// [`draw_file_icon`] for a listed entry: [`entry_type_for`] its name and whether it is a folder.
#[allow(clippy::too_many_arguments)]
pub fn draw_entry_icon(buf: &mut Renderer, theme: &Theme, icons: &mut IconCache, name: &str, is_dir: bool, x: i32, y: i32, size: i32, disabled: bool) -> bool {
    let (hue, glyph) = entry_type_for(name, is_dir);
    icon_glyph(buf, theme, icons, hue, glyph, x, y, size, disabled)
}

/// BL10064 (astra1217/files-link-disclosure, P1): the arrow badge that tells a symbolic link's icon apart from an
/// ordinary folder's or file's. A 7 px diagonal arrow (↗) at the icon's bottom-right corner, in the accent token
/// (never a hard-coded colour), one logical px stroke.
pub const LINK_BADGE: i32 = 7;

/// Draw the link arrow badge over an icon drawn in the `size` box at (x, y).
pub fn draw_link_badge(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, size: i32) {
    let accent = theme.token("accent").unwrap_or(theme.accent);
    // the badge's 7 px box sits inside the icon's bottom-right corner
    let bx = x + size - LINK_BADGE;
    let by = y + size - LINK_BADGE;
    // the shaft: from the badge's bottom-left to its top-right
    buf.fill_rect(bx + 1, by + LINK_BADGE - 2, (LINK_BADGE - 2) as u32, 1, accent);
    let mut t = 0;
    while t < LINK_BADGE - 2 {
        let d = LINK_BADGE - 3 - t;
        buf.fill_rect(bx + 1 + t, by + LINK_BADGE - 2 - d, 1, 1, accent);
        t += 1;
    }
    // the head: two pixels of the corner
    buf.fill_rect(bx + LINK_BADGE - 2, by + 1, 2, 1, accent);
    buf.fill_rect(bx + LINK_BADGE - 2, by + 1, 1, 2, accent);
    buf.fill_rect(bx + LINK_BADGE - 3, by + 1, 1, 1, accent);
}

/// [`draw_view_icon`] for a listed entry that may be a symbolic link: the icon, plus the link arrow badge when the
/// path is a symbolic link. The badge is what makes a linked folder distinguishable from an ordinary one in the
/// List, Details, Tree, Home and Trash views (BL10064).
#[allow(clippy::too_many_arguments)]
pub fn draw_entry_icon_with_link(buf: &mut Renderer, theme: &Theme, icons: &mut IconCache, entry: &crate::model::Entry,
    x: i32, y: i32, size: i32, fg: [u8; 3]) -> bool {
    let drawn = if entry.is_dir {
        draw_entry_icon(buf, theme, icons, &entry.name, true, x, y, size, false)
    } else {
        draw_view_icon(buf, theme, icons, entry, x, y, size, fg)
    };
    if crate::links::is_symlink(&entry.path) {
        draw_link_badge(buf, theme, x, y, size);
    }
    drawn
}

/// BL10022: the icon of a listed entry wherever a view is not List. A folder is the same blue folder List draws
/// ([`draw_entry_icon`]: one asset family, one hue, at every size); a file keeps its theme icon, tinted `fg` when it is symbolic.
/// Returns false when nothing could be drawn.
#[allow(clippy::too_many_arguments)]
pub fn draw_view_icon(buf: &mut Renderer, theme: &Theme, icons: &mut IconCache, entry: &crate::model::Entry, x: i32, y: i32, size: i32, fg: [u8; 3]) -> bool {
    if entry.is_dir {
        return draw_entry_icon(buf, theme, icons, &entry.name, true, x, y, size, false);
    }
    match icons.get(&crate::view::icon_for_entry(entry), size as u32, fg) {
        Some(bmp) => {
            sankasi_toolkit::icons::blit_icon(buf, &bmp, x, y);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl4425_a_file_of_unknown_type_is_the_generic_file_and_a_folder_is_the_folder() {
        assert_eq!(entry_type_for("a1-sc8.out", false), ("slate", "file"), "a .out file is a file");
        assert_eq!(entry_type_for("LICENSE", false), ("slate", "file"), "a file with no extension is a file");
        assert_eq!(entry_type_for("Documents", true), ("blue", "folder"));
        assert_eq!(entry_type_for("photos.jpg", true), ("blue", "folder"), "a folder named like a file is still a folder");
        assert_eq!(entry_type_for("report.pdf", false), file_type_for("report.pdf"), "a known type keeps its icon");
    }

    /// BL3770 / BL4094: known extensions map to the correct hue and an existing icon theme glyph.
    #[test]
    fn bl4094_known_extensions_map_to_correct_hue() {
        assert_eq!(file_type_for("report.pdf"), ("emerald", "file-pdf"));
        assert_eq!(file_type_for("photo.JPG"), ("rose", "file-image"));
        assert_eq!(file_type_for("song.flac"), ("tangerine", "file-audio"));
        assert_eq!(file_type_for("clip.mp4"), ("rose", "file-video"));
        assert_eq!(file_type_for("backup.tar"), ("blue", "file-zip"));
        assert_eq!(file_type_for("data.csv"), ("emerald", "file-sheet"));
        assert_eq!(file_type_for("slides.odp"), ("violet", "file-slides"));
        assert_eq!(file_type_for("main.rs"), ("cyan", "file-code"));
        assert_eq!(file_type_for("app.AppImage"), ("slate", "file-binary"));
        assert_eq!(file_type_for("font.ttf"), ("violet", "file"));
    }

    /// BL3770 / BL4094: unknown extensions fall back to generic-folder blue.
    #[test]
    fn bl4094_unknown_extension_falls_back_to_blue_folder() {
        assert_eq!(file_type_for("readme.xyz"), ("blue", "folder"));
        assert_eq!(file_type_for("noext"), ("blue", "folder"));
        assert_eq!(file_type_for(""), ("blue", "folder"));
    }

    /// BL3770 / BL4094: extension lookup is case-insensitive.
    #[test]
    fn bl4094_extension_lookup_is_case_insensitive() {
        assert_eq!(file_type_for("PHOTO.PNG"), ("rose", "file-image"));
        assert_eq!(file_type_for("Main.RS"), ("cyan", "file-code"));
        assert_eq!(file_type_for("Doc.PDF"), ("emerald", "file-pdf"));
    }

    /// BL4094: the module uses icon_glyph from the shared BL4084 primitive, not a local implementation.
    #[test]
    fn bl4094_uses_shared_icon_glyph_primitive() {
        let src = include_str!("icon.rs");
        assert!(
            src.contains("use sankasi_toolkit::icon_tile::icon_glyph"),
            "BL4094: must import icon_glyph from the shared BL4084 primitive"
        );
        assert!(
            src.contains("icon_glyph(buf, theme, icons,"),
            "BL4094: draw_file_icon must call the shared icon_glyph primitive"
        );
    }

    /// BL3770 / BL4094: no hard-coded colour literals — all colours come through theme.icon_hue().
    #[test]
    fn bl4094_no_hardcoded_colours() {
        let src = include_str!("icon.rs");
        // BL3770: exclude comment lines AND this test function itself (which contains
        // the literal string "[0x" in its assertion, causing a false positive).
        let mut in_test_fn = false;
        let code_lines: Vec<&str> = src.lines()
            .filter(|l| {
                let trimmed = l.trim_start();
                if trimmed.starts_with("//") || trimmed.starts_with("//!") { return false; }
                if trimmed.starts_with("fn bl4094_no_hardcoded_colours") { in_test_fn = true; }
                if in_test_fn { return false; }
                true
            })
            .collect();
        let code = code_lines.join("\n");
        assert!(
            !code.contains("[0x") && !code.contains("[0X"),
            "BL4094: no hard-coded hex colour arrays in code"
        );
        assert!(
            !code.contains("rgb(") && !code.contains("RGBA("),
            "BL4094: no hard-coded rgb() calls in code"
        );
    }
}