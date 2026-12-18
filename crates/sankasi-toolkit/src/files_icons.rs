//! BL5285 (owner/files-icons-sidebar): shared flat SVG icon theme for Files app.
//!
//! Embeds all icon path data from docs/design/files-icons.md §2.3 (24×24) and
//! §2.4 (64×64). Icons are rendered as flat single-colour glyphs via the
//! existing `icon_glyph` / `IconCache` pipeline — no gradients, no outlines,
//! no inner shadows. Theme-aware colours come from the caller's hue token.
//!
//! This module provides a lookup function that returns SVG markup for any
//! known icon name at the requested size bucket (24 or 64). The `icon_theme`
//! module calls this before searching on-disk theme directories so these
//! built-in icons always resolve.

/// Returns complete SVG markup for the named icon at the given pixel size,
/// or `None` if the name is unknown. The SVG uses `fill="currentColor"` so
/// the rasterizer tints it with the caller's foreground colour.
pub fn builtin_svg(name: &str, px: u32) -> Option<&'static str> {
    // Choose size bucket: ≤32 → 24×24 paths, >32 → 64×64 paths.
    if px <= 32 {
        svg_24(name)
    } else {
        svg_64(name).or_else(|| svg_24(name))
    }
}

/// Whether `name` is a known built-in Files icon.
pub fn has(name: &str) -> bool {
    svg_24(name).is_some()
}

// ---------------------------------------------------------------------------
// 24×24 SVG paths (docs/design/files-icons.md §2.3)
// ---------------------------------------------------------------------------

fn svg_24(name: &str) -> Option<&'static str> {
    let d = match name {
        "folder" | "folder-symbolic" => FOLDER_24,
        "home" | "user-home" | "user-home-symbolic" => HOME_24,
        "desktop" | "user-desktop" | "user-desktop-symbolic" => DESKTOP_24,
        "folder-documents" | "documents" | "folder-documents-symbolic" => DOCUMENTS_24,
        "download" | "downloads" | "folder-download" | "folder-download-symbolic" => DOWNLOADS_24,
        "music" | "folder-music" | "folder-music-symbolic" => MUSIC_24,
        "image" | "pictures" | "folder-pictures" | "folder-pictures-symbolic" => PICTURES_24,
        "video" | "videos" | "folder-videos" | "folder-videos-symbolic" => VIDEOS_24,
        "trash" | "user-trash" | "user-trash-symbolic" => TRASH_24,
        "network" | "network-workgroup" | "network-workgroup-symbolic" => NETWORK_24,
        "drive-harddisk" | "disk" | "drive-harddisk-symbolic" => DISK_24,
        "text-x-generic" | "text" | "text-x-generic-symbolic" => TEXT_24,
        "image-x-generic" | "image-file" | "image-x-generic-symbolic" => IMAGE_FILE_24,
        "audio-x-generic" | "audio-file" | "audio-x-generic-symbolic" => AUDIO_FILE_24,
        "video-x-generic" | "video-file" | "video-x-generic-symbolic" => VIDEO_FILE_24,
        "application-pdf" | "pdf" | "application-pdf-symbolic" => PDF_24,
        "package-x-generic" | "archive" | "package-x-generic-symbolic" => ARCHIVE_24,
        "text-x-script" | "code" | "text-x-script-symbolic" => CODE_24,
        "application-x-executable" | "executable" | "application-x-executable-symbolic" => EXECUTABLE_24,
        "x-office-document" | "generic-file" | "x-office-document-symbolic" => GENERIC_FILE_24,
        "sidebar-left" | "sidebar-left-symbolic" => SIDEBAR_LEFT_24,
        _ => return None,
    };
    Some(d)
}

// BL10019: the sidebar toggle (macOS sidebar.left): a window outline with its left column ruled off, never three bars.
const SIDEBAR_LEFT_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="2.9" y="4.9" width="18.2" height="14.2" rx="3"/><path d="M9.2 4.9V19.1M5.5 8.4H6.6M5.5 11.4H6.6"/></g></svg>"#;

// Folder family — same geometry, differentiated by tint only (§2.3).
const FOLDER_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M3 7C3 5.89543 3.89543 5 5 5H9L11 7H19C20.1046 7 21 7.89543 21 9V19C21 20.1046 20.1046 21 19 21H5C3.89543 21 3 20.1046 3 19V7Z"/></svg>"#;
const HOME_24: &str = FOLDER_24;
const DESKTOP_24: &str = FOLDER_24;
const DOCUMENTS_24: &str = FOLDER_24;
const DOWNLOADS_24: &str = FOLDER_24;
const MUSIC_24: &str = FOLDER_24;
// BL9755: "image" must read as an image (framed picture: sun + mountains), not a folder.
const PICTURES_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M4 4.5h16a1.5 1.5 0 0 1 1.5 1.5v12a1.5 1.5 0 0 1-1.5 1.5H4A1.5 1.5 0 0 1 2.5 18V6A1.5 1.5 0 0 1 4 4.5Zm1.5 2v11h13v-11Z"/><circle cx="9" cy="9" r="1.5" fill="currentColor"/><path fill="currentColor" d="M4.5 17l4.2-4.8a1 1 0 0 1 1.5 0l2.3 2.6 1.5-1.7a1 1 0 0 1 1.5 0l4 4.2v1.2h-15Z"/></svg>"#;
const VIDEOS_24: &str = FOLDER_24;

const TRASH_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" d="M6 7H18L17 20C16.8954 20.5523 16.4103 21 15.8478 21H8.15217C7.58972 21 7.10457 20.5523 7 20L6 7ZM4 7H20M9 7V4C9 3.44772 9.44772 3 10 3H14C14.5523 3 15 3.44772 15 4V7M10 11V17M14 11V17"/></svg>"#;

const NETWORK_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M12 2C6.47715 2 2 6.47715 2 12C2 17.5228 6.47715 22 12 22C17.5228 22 22 17.5228 22 12C22 6.47715 17.5228 2 12 2ZM2 12H22M12 2C14.5013 4.73835 15.9228 8.29203 16 12C15.9228 15.708 14.5013 19.2616 12 22C9.49872 19.2616 8.07725 15.708 8 12C8.07725 8.29203 9.49872 4.73835 12 2Z"/></svg>"#;

const DISK_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M4 6C4 4.89543 4.89543 4 6 4H18C19.1046 4 20 4.89543 20 6V18C20 19.1046 19.1046 20 18 20H6C4.89543 20 4 19.1046 4 18V6ZM8 4V8H16V4M7 14H17"/></svg>"#;

const GENERIC_FILE_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20"/></svg>"#;

const TEXT_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M8 13H16M8 17H13"/></svg>"#;

const IMAGE_FILE_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M8 17L10.5 14L12.5 16L14.5 13.5L17 17H8Z"/></svg>"#;

const AUDIO_FILE_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M10 14C10 14 10 12 12 12C14 12 14 14 14 14V17C14 17 14 19 12 19C10 19 10 17 10 17V14Z"/></svg>"#;

const VIDEO_FILE_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M9 13L16 16.5L9 20V13Z"/></svg>"#;

const PDF_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M8 14H11C12.1046 14 13 14.8954 13 16C13 17.1046 12.1046 18 11 18H8V14Z"/></svg>"#;

const ARCHIVE_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M11 11H13V13H11V11ZM11 14H13V16H11V14ZM11 17H13V19H11V17Z"/></svg>"#;

const CODE_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M9 14L7 16.5L9 19M15 14L17 16.5L15 19M13 13L11 20"/></svg>"#;

const EXECUTABLE_24: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M9 14H15M9 17H15M12 11V20"/></svg>"#;

// ---------------------------------------------------------------------------
// 64×64 SVG paths (docs/design/files-icons.md §2.4)
// ---------------------------------------------------------------------------

fn svg_64(name: &str) -> Option<&'static str> {
    let d = match name {
        "folder" | "folder-symbolic" => FOLDER_64,
        "home" | "user-home" | "user-home-symbolic" => HOME_64,
        "desktop" | "user-desktop" | "user-desktop-symbolic" => DESKTOP_64,
        "folder-documents" | "documents" | "folder-documents-symbolic" => DOCUMENTS_64,
        "download" | "downloads" | "folder-download" | "folder-download-symbolic" => DOWNLOADS_64,
        "music" | "folder-music" | "folder-music-symbolic" => MUSIC_64,
        "image" | "pictures" | "folder-pictures" | "folder-pictures-symbolic" => PICTURES_64,
        "video" | "videos" | "folder-videos" | "folder-videos-symbolic" => VIDEOS_64,
        "trash" | "user-trash" | "user-trash-symbolic" => TRASH_64,
        "network" | "network-workgroup" | "network-workgroup-symbolic" => NETWORK_64,
        "drive-harddisk" | "disk" | "drive-harddisk-symbolic" => DISK_64,
        "text-x-generic" | "text" | "text-x-generic-symbolic" => TEXT_64,
        "image-x-generic" | "image-file" | "image-x-generic-symbolic" => IMAGE_FILE_64,
        "audio-x-generic" | "audio-file" | "audio-x-generic-symbolic" => AUDIO_FILE_64,
        "video-x-generic" | "video-file" | "video-x-generic-symbolic" => VIDEO_FILE_64,
        "application-pdf" | "pdf" | "application-pdf-symbolic" => PDF_64,
        "package-x-generic" | "archive" | "package-x-generic-symbolic" => ARCHIVE_64,
        "text-x-script" | "code" | "text-x-script-symbolic" => CODE_64,
        "application-x-executable" | "executable" | "application-x-executable-symbolic" => EXECUTABLE_64,
        "x-office-document" | "generic-file" | "x-office-document-symbolic" => GENERIC_FILE_64,
        _ => return None,
    };
    Some(d)
}

const FOLDER_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M8 18C8 14.6863 10.6863 12 14 12H24L29 17H50C53.3137 17 56 19.6863 56 23V50C56 53.3137 53.3137 56 50 56H14C10.6863 56 8 53.3137 8 50V18Z"/><line x1="12" y1="34" x2="52" y2="34" stroke="currentColor" stroke-opacity="0.3" stroke-width="1"/></svg>"#;
const HOME_64: &str = FOLDER_64;
const DESKTOP_64: &str = FOLDER_64;
const DOCUMENTS_64: &str = FOLDER_64;
const DOWNLOADS_64: &str = FOLDER_64;
const MUSIC_64: &str = FOLDER_64;
const PICTURES_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M12 10h40a4 4 0 0 1 4 4v36a4 4 0 0 1-4 4H12a4 4 0 0 1-4-4V14a4 4 0 0 1 4-4Zm4 8v28h32V18Z"/><circle cx="25" cy="25" r="4" fill="currentColor"/><path fill="currentColor" d="M12.5 51l11-13a2.5 2.5 0 0 1 3.8 0l6 7 3.8-4.5a2.5 2.5 0 0 1 3.8 0L53 52.8V54H12.5Z"/></svg>"#;
const VIDEOS_64: &str = FOLDER_64;

const TRASH_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" d="M16 18H48L45.5 52C45.2239 54.7614 42.8969 57 40.1217 57H23.8783C21.1031 57 18.7761 54.7614 18.5 52L16 18ZM10 18H54M24 18V10C24 8.89543 24.8954 8 26 8H38C39.1046 8 40 8.89543 40 10V18M26 28V47M38 28V47M32 28V47"/></svg>"#;

const NETWORK_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M32 4C16.536 4 4 16.536 4 32C4 47.464 16.536 60 32 60C47.464 60 60 47.464 60 32C60 16.536 47.464 4 32 4ZM4 32H60M32 4C38.6275 11.3023 42.4612 20.8114 42.6667 32C42.4612 43.1886 38.6275 52.6977 32 60C25.3725 52.6977 21.5388 43.1886 21.3333 32C21.5388 20.8114 25.3725 11.3023 32 4ZM14 14L50 50M50 14L14 50"/></svg>"#;

const DISK_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M10 14C10 10.6863 12.6863 8 16 8H48C51.3137 8 54 10.6863 54 14V50C54 53.3137 51.3137 56 48 56H16C12.6863 56 10 53.3137 10 50V14ZM20 8V18H44V8M18 38H46"/><circle cx="48" cy="48" r="2" fill="currentColor" opacity="0.5"/></svg>"#;

const GENERIC_FILE_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54"/><line x1="18" y1="32" x2="46" y2="32" stroke="currentColor" stroke-opacity="0.2" stroke-width="1"/><line x1="18" y1="40" x2="46" y2="40" stroke="currentColor" stroke-opacity="0.2" stroke-width="1"/><line x1="18" y1="48" x2="38" y2="48" stroke="currentColor" stroke-opacity="0.2" stroke-width="1"/></svg>"#;

const TEXT_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M20 34H44M20 42H38M20 50H32"/></svg>"#;

const IMAGE_FILE_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M20 48L27 38L33 44L39 35L48 48H20Z"/><circle cx="44" cy="28" r="3" fill="currentColor"/></svg>"#;

const AUDIO_FILE_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M26 36C26 36 26 30 32 30C38 30 38 36 38 36V46C38 46 38 52 32 52C26 52 26 46 26 46V36ZM32 26V30"/></svg>"#;

const VIDEO_FILE_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M24 34L42 43L24 52V34Z"/></svg>"#;

const PDF_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M20 36H28C30.2091 36 32 37.7909 32 40C32 42.2091 30.2091 44 28 44H24V48H20V36Z"/></svg>"#;

const ARCHIVE_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M29 26H35V32H29V26ZM29 34H35V40H29V34ZM29 42H35V48H29V42ZM29 50H35V56H29V50Z"/></svg>"#;

const CODE_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M22 36L16 43L22 50M42 36L48 43L42 50M35 32L29 54"/></svg>"#;

const EXECUTABLE_64: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="currentColor" d="M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M22 34H42M22 42H42M22 50H36M32 28V56"/></svg>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl5285_all_folder_icons_share_geometry_at_24() {
        let folders = ["folder", "home", "desktop", "folder-documents",
                       "download", "music", "video"];
        let base = svg_24("folder").unwrap();
        for name in &folders {
            assert_eq!(svg_24(name), Some(base),
                "BL5285: {} must share folder geometry at 24px", name);
        }
        // BL9755: "image" has its own picture glyph (sun + mountains), not folder geometry.
        assert_ne!(svg_24("image"), Some(base),
            "BL9755: image must not render as a folder at 24px");
    }

    #[test]
    fn bl5285_all_folder_icons_share_geometry_at_64() {
        let folders = ["folder", "home", "desktop", "folder-documents",
                       "download", "music", "video"];
        let base = svg_64("folder").unwrap();
        for name in &folders {
            assert_eq!(svg_64(name), Some(base),
                "BL5285: {} must share folder geometry at 64px", name);
        }
        // BL9755: "image" has its own picture glyph (sun + mountains), not folder geometry.
        assert_ne!(svg_64("image"), Some(base),
            "BL9755: image must not render as a folder at 64px");
    }

    #[test]
    fn bl5285_trash_is_stroke_not_fill() {
        let trash = svg_24("trash").unwrap();
        assert!(trash.contains("stroke=\"currentColor\""),
            "BL5285: trash must be stroke-based per spec §2.3");
        assert!(trash.contains("fill=\"none\""),
            "BL5285: trash must have fill=none per spec §2.3");
    }

    #[test]
    fn bl5285_builtin_svg_returns_none_for_unknown() {
        assert!(builtin_svg("nonexistent-icon", 24).is_none());
        assert!(builtin_svg("nonexistent-icon", 64).is_none());
    }

    #[test]
    fn bl5285_has_reports_known_icons() {
        assert!(has("folder"));
        assert!(has("trash"));
        assert!(has("network"));
        assert!(!has("nonexistent"));
    }

    #[test]
    fn bl5285_size_bucket_selects_correct_variant() {
        // ≤32 should prefer 24px paths
        let small = builtin_svg("trash", 16).unwrap();
        assert!(small.contains("viewBox=\"0 0 24 24\""),
            "BL5285: 16px request must use 24px viewBox");
        // >32 should prefer 64px paths
        let large = builtin_svg("trash", 64).unwrap();
        assert!(large.contains("viewBox=\"0 0 64 64\""),
            "BL5285: 64px request must use 64px viewBox");
    }
}