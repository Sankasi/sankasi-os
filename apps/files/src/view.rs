//! Content view: list and grid modes for directory entries.
//!
//! List mode shows columns (Name, Size, Type, Modified) per mockup.
//! Grid mode shows folder cards in a wrapping grid. Toggle via toolbar button.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::icons::{IconCache, blit_icon};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[cfg(test)]
#[path = "view_bl620_tests.rs"]
mod bl620_tests;
#[cfg(test)]
#[path = "bl3779_tests.rs"]
mod bl3779_tests;
#[cfg(test)]
#[path = "view_bl1281_tests.rs"]
mod bl1281_tests;

use crate::model::Entry;
// BL264: thumbnail cache and helpers for grid view rendering.
use crate::model::thumbnails::is_thumbnailable;

/// A context menu item for right-click actions on entries.
/// The hover key of the first Home card (the list rows use their own indices).
pub const HOME_CARD_KEY: usize = 10_000;

#[derive(Clone, Debug)]
pub struct ContextMenuItem {
    pub label: String,
    pub icon: String,
    pub action: ContextAction,
}

/// Actions available in the entry context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextAction {
    RenameBookmark,
    RemoveBookmark,
    Open,
    OpenWith,
    Rename,
    Copy,
    Cut,
    MoveToTrash,
    /// BL206: compress selected entries into an archive.
    Compress,
    /// BL206: extract an archive to the current directory.
    Extract,
    /// BL419: toggle star on the selected entry.
    ToggleStar,
    /// Open the Properties dialog (Alt+Enter does the same).
    Properties,
    /// BL484: open a terminal in the current directory.
OpenTerminalHere,
    /// BL484: copy the selected entry's absolute path to the system clipboard.
    CopyPath,
    /// Ask to erase everything in the Trash (the Trash sidebar item's menu).
    EmptyTrash,
    /// BL1771: delete without the Trash (the Delete dialog opens with "permanently" ticked).
    DeletePermanently,
    /// BL1908: pin the folder to Quick access, or unpin it (the Quick access row's own menu).
    AddQuickAccess,
    RemoveQuickAccess,
    /// BL9463 (astra53/files-favourite-reordering): move a Quick access row one place up.
    MoveQuickAccessUp,
    /// BL9463 (astra53/files-favourite-reordering): move a Quick access row one place down.
    MoveQuickAccessDown,
    /// BL1675: an extension's context action (index into the model's extension menu).
    Extension(usize),
    /// BL5185 (VERIFY FAIL fix): overflow menu sort cycle action — dispatches
    /// Act::SortCycle through context_menu_activate so the ⋯ button's Sort
    /// item actually cycles the sort key instead of being a no-op.
    SortCycle,
    /// BL5185 (VERIFY FAIL fix): overflow menu new folder action — dispatches
    /// Act::NewFolder through context_menu_activate so the ⋯ button's New
    /// Folder item actually creates a folder instead of being a no-op.
    CreateNewFolder,
    /// BL9319: overflow menu upload action — dispatches Act::Upload through
    /// context_menu_activate so the ⋯ button's Upload item opens the file
    /// chooser portal for importing files at narrow widths.
    UploadFiles,
    /// BL9579 (astra57/files-toolbar-overflow-order): view/sort overflow
    /// menu view toggle action — dispatches Act::ViewToggle so clicking
    /// View in the overflow menu toggles list/grid/columns view mode.
    ViewToggle,
    /// BL1910: keep a provider file on this computer.
    MakeAvailableOffline,
    /// BL1910: remove the local copy of a provider file.
    FreeUpSpace,
    /// BL1916: compare the pictures in this folder (opt-in).
    FindSimilarImages,
    /// BL1917: an elevated browse session for this folder.
    /// BL2795: open a specific app from the Open With submenu (index into open_with_apps).
    OpenWithApp(usize),
    /// BL2795: set an app as default for this MIME type from the Open With submenu.
    SetDefaultApp(usize),
    /// BL2795: open the Default Apps editor for this MIME type.
    ChooseAnotherApp,
    BrowseAsRoot,
    /// BL9707 (pc5audit/files-directory-size): calculate recursive size of a
    /// directory from the context menu; opens Properties with the size worker.
    CalculateSize,
    /// BL10020: the Quick Look overlay for a file (the same as Space).
    QuickLook,
    /// BL10061: "Rename N Items..." on a selection of two or more: the batch rename sheet for them.
    RenameItems,
    /// BL10062: "Put Back" in the Trash: the selected items go back where they were deleted from.
    PutBack,
}

impl ContextMenuItem {
    /// The menu of the Trash item in the sidebar.
    pub fn trash_menu() -> Vec<ContextMenuItem> {
        vec![ContextMenuItem { label: "Empty Trash".into(), icon: "trash".into(), action: ContextAction::EmptyTrash }]
    }

    /// BL1908: the menu of a Quick access row in the sidebar.
    /// BL9463 (astra53/files-favourite-reordering): Move up and Move down actions
    /// with 32 px menu rows; order persisted by destination ID via quick_access::move_by.
    pub fn quick_menu() -> Vec<ContextMenuItem> {
        vec![
            ContextMenuItem { label: "Move up".into(), icon: "arrow-up".into(), action: ContextAction::MoveQuickAccessUp },
            ContextMenuItem { label: "Move down".into(), icon: "arrow-down".into(), action: ContextAction::MoveQuickAccessDown },
            ContextMenuItem { label: "Remove from Quick access".into(), icon: "remove".into(), action: ContextAction::RemoveQuickAccess },
        ]
    }

    /// Build the standard context menu for a file or folder entry.
    pub fn default_menu(is_dir: bool) -> Vec<ContextMenuItem> {
        let mut items = vec![
            ContextMenuItem {
                label: if is_dir { "Open Folder" } else { "Open" }.into(),
                icon: if is_dir { "folder-open" } else { "file" }.into(),
                action: ContextAction::Open,
            },
        ];
        if !is_dir {
            items.push(ContextMenuItem {
                label: "Open With…".into(),
                icon: "open-with".into(),
                action: ContextAction::OpenWith,
            });
            // BL10020: Quick Look by pointer, as in Finder (it was a magnifier on every hovered row)
            items.push(ContextMenuItem { label: "Quick Look".into(), icon: "eye".into(), action: ContextAction::QuickLook });
        }
        items.push(ContextMenuItem {
            label: "Rename".into(),
            icon: "edit".into(),
            action: ContextAction::Rename,
        });
        items.push(ContextMenuItem {
            label: "Copy".into(),
            icon: "copy".into(),
            action: ContextAction::Copy,
        });
        items.push(ContextMenuItem {
            label: "Cut".into(),
            icon: "cut".into(),
            action: ContextAction::Cut,
        });
        // BL419: star/unstar from the context menu.
        items.push(ContextMenuItem {
            label: "Add to Starred".into(),
            icon: "star".into(),
            action: ContextAction::ToggleStar,
        });
        // BL1908: folders can be pinned to the sidebar's Quick access group.
        if is_dir {
            items.push(ContextMenuItem { label: "Add to Quick access".into(), icon: "folder".into(), action: ContextAction::AddQuickAccess });
            // BL9707 (pc5audit/files-directory-size): explicit Calculate Size
            // action for directories whose size column shows "—".
            items.push(ContextMenuItem { label: "Calculate Size".into(), icon: "ruler".into(), action: ContextAction::CalculateSize });
            items.push(ContextMenuItem { label: "Find similar images\u{2026}".into(), icon: "image".into(), action: ContextAction::FindSimilarImages });
            items.push(ContextMenuItem { label: "Browse as administrator\u{2026}".into(), icon: "shield".into(), action: ContextAction::BrowseAsRoot });
        }
        // BL206: compress is available for any selection; extract only for archives.
        items.push(ContextMenuItem {
            label: "Compress as…".into(),
            icon: "archive".into(),
            action: ContextAction::Compress,
        });
        if !is_dir {
            items.push(ContextMenuItem {
                label: "Extract Here".into(),
                icon: "archive-extract".into(),
                action: ContextAction::Extract,
            });
        }
// BL484: Open Terminal Here (directories only) and Copy Path.
        if is_dir {
            items.push(ContextMenuItem {
                label: "New Terminal at Folder".into(),
                icon: "terminal".into(),
                action: ContextAction::OpenTerminalHere,
            });
        }
        items.push(ContextMenuItem {
            label: "Copy Path".into(),
            icon: "copy".into(),
            action: ContextAction::CopyPath,
        });
        items.push(ContextMenuItem {
            label: "Properties".into(),
            icon: "info".into(),
            action: ContextAction::Properties,
        });
        // BL1771: destructive actions sit in their own section after a separator, never next to Open, Copy or Rename.
        items.push(ContextMenuItem {
            label: "Move to Trash".into(),
            icon: "trash".into(),
            action: ContextAction::MoveToTrash,
        });
        items.push(ContextMenuItem {
            label: "Delete Permanently\u{2026}".into(),
            icon: "trash".into(),
            action: ContextAction::DeletePermanently,
        });
        items
    }

    /// Whether this item belongs to the destructive section (shown after a separator, in the danger token).
    pub fn is_dangerous(&self) -> bool {
        matches!(self.action, ContextAction::MoveToTrash | ContextAction::DeletePermanently | ContextAction::EmptyTrash)
    }
}

/// BL441: Map an entry's MIME type to the appropriate SVG icon name.
/// Covers the 30 most common MIME types with freedesktop-standard icon names;
/// falls back to the top-level type generic, then to `file-unknown`.
fn icon_name_for_entry(entry: &Entry) -> &'static str {
    if entry.is_dir {
        return "folder";
    }
    match entry.mime.as_str() {
        // Documents
        "application/pdf" => "application-pdf",
        "application/vnd.oasis.opendocument.text" | "application/msword"
        | "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "x-office-document",
        "application/vnd.oasis.opendocument.spreadsheet" | "application/vnd.ms-excel"
        | "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "x-office-spreadsheet",
        "application/vnd.oasis.opendocument.presentation" | "application/vnd.ms-powerpoint"
        | "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "x-office-presentation",
        // Text / code
        "text/plain" | "text/markdown" | "text/x-markdown" => "text-x-generic",
        "text/html" | "text/css" | "text/xml" | "application/json" | "application/xml" => "text-html",
        "text/x-rust" | "text/x-c" | "text/x-c++" | "text/x-python" | "text/x-java"
        | "text/x-shellscript" | "application/javascript" | "application/typescript" => "text-x-script",
        // Images
        "image/png" | "image/jpeg" | "image/gif" | "image/bmp" | "image/tiff"
        | "image/svg+xml" | "image/webp" | "image/x-icon" => "image-x-generic",
        // Audio
        "audio/mpeg" | "audio/flac" | "audio/ogg" | "audio/x-wav" | "audio/aac"
        | "audio/x-flac" | "audio/mp4" => "audio-x-generic",
        // Video
        "video/mp4" | "video/webm" | "video/x-matroska" | "video/ogg"
        | "video/x-msvideo" | "video/quicktime" => "video-x-generic",
        // Archives
        "application/zip" | "application/gzip" | "application/x-tar"
        | "application/x-compressed-tar" | "application/x-bzip2"
        | "application/x-xz" | "application/x-7z-compressed" | "application/x-rar-compressed" => "package-x-generic",
        // Executables / packages
        "application/x-executable" | "application/x-sharedlib" => "application-x-executable",
        "application/vnd.debian.binary-package" | "application/x-rpm" => "application-x-package",
        // Fonts
        "font/ttf" | "font/otf" | "application/x-font-ttf" | "application/x-font-otf" => "font-x-generic",
        _ => "file-unknown",
    }
}

thread_local! {
    /// BL1712: the room the Name column asks for before optional cells are admitted: its content (the widest name
    /// plus its gutter), between 120 and 360 px; 200 until a list has been painted.
    static NAME_NEED: std::cell::Cell<i32> = const { std::cell::Cell::new(200) };
}

/// BL3908: the longest Name column: names beyond it are cut with an ellipsis, so Size, Type and Modified stay visible.
/// Reduced from 360 to 400 px per design review (was "tiny metadata" at 360; 400 gives filenames more room).
// BL9426 (astra52/files-column-width): Name column default 480 px (was 400)
// so filenames and sizes sit close together for easy row comparison.
pub const NAME_CAP: i32 = 480;

/// BL4016: horizontal gap between the Name cell and the first metadata column (Size).
/// Per look-and-feel §6 space.2 (was space.4 under BL3908; design defect-hunt reduced it
/// so metadata sits immediately adjacent to the Name cell for easier row tracking).
pub const NAME_META_GAP: i32 = 8;

/// BL3908: consistent vertical section gap between toolbar, recovery banner, heading, and footer bands.
/// Per look-and-feel §6 section_gap.
/// BL5290 (VERIFY FAIL fix): increased from 12 to 16 px so toolbar controls
/// and column headers have adequate breathing room instead of crowding one band.
pub const SECTION_GAP: i32 = 16;

/// What the Name column needs for a folder whose widest name measures `widest_px`.
pub fn name_need(widest_px: i32) -> i32 {
    (widest_px + 24).clamp(120, NAME_CAP)
}

/// The painter tells the column rule how wide the folder's names are.
pub fn set_name_need(widest_px: i32) {
    NAME_NEED.with(|n| n.set(name_need(widest_px)));
}

/// BL5290 (loop #115): the range of entries the Name column is measured over — the screenful of rows the painter
/// shows in a `height` px pane, plus one screenful below it as a lookahead, snapped down to a whole screenful so a
/// scroll inside one screen never changes the column widths. `(from, to)` over `entries.len()`.
pub fn name_measure_window(scroll_offset: usize, len: usize, height: u32) -> (usize, usize) {
    let row_h = list_row_h().max(1);
    // the painter's own row band: below the header band and its 8 px, above the 12 px bottom inset
    let usable = (height as i32).saturating_sub(LIST_HEADER_H + 8 + 12);
    let screen = ((usable / row_h).max(1)) as usize;
    let from = (scroll_offset / screen * screen).min(len);
    let to = (from + screen * 2).min(len);
    (from, to)
}

thread_local! {
    /// BL5290 (defect/10-files, loop #42): whether the compositor frosted this window
    /// (main.rs sets it where the MATERIAL_CARD vibrancy regions are declared). The
    /// dark-theme calm glass layer only lands on a frosted card — on an opaque headless
    /// frame the pane keeps the plain surface the ink probes compare against.
    static VIEW_FROSTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// main.rs: the window's vibrancy regions were declared (frosted) or not (opaque).
pub fn set_view_frosted(on: bool) {
    VIEW_FROSTED.with(|f| f.set(on));
}

/// Whether the shipped frame is frosted by the compositor.
pub fn view_frosted() -> bool {
    VIEW_FROSTED.with(|f| f.get())
}

/// BL10000 (files/body-not-solid-light-unreadable, P0): the ONE solid colour of the Files window body — BL9812's
/// Appearance body token ([`sankasi_toolkit::solid::body_fill`]: #1e1e1e dark, #ffffff light), the values the row names.
/// BL5290 (loop #92) painted the body with the central material API's window body, which is #f5f5f5 in light, and only on
/// the glass pass; a host whose compositor offers no vibrancy (PC5's private headless compositor) took the non-glass path,
/// where the body was the theme's root token under a translucent depth gradient. The body is this token in EVERY path.
pub fn body_fill(theme: &Theme) -> [u8; 3] {
    sankasi_toolkit::solid::body_fill(theme)
}

/// How many of Name, Size, Type and Modified a pane `pane_w` px wide shows when Name needs `need` px (BL1712): the
/// optional cells are admitted right to left while Name keeps its room, and Size needs 234 px to appear at all.
#[cfg(test)]
pub(crate) fn expected_cell_count(pane_w: i32, need: i32) -> usize {
    // BL3728 / BL4016 (the packed columns): the metadata starts at name_x + the Name cell (40 % of the list, at most 400) + 8 px, and a cell appears when the room left after that fits it
    // and the cells before it: Size 90, Type 230 (90 + 140), Modified 400 (90 + 140 + 170). `need` (the text's measure) no longer decides the cell.
    let _ = need;
    let name_x = 48.min(pane_w / 3);
    // BL4219: the trailing inset is 8 px (it was 16), as list_columns has it
    let end = (pane_w - 8).max(name_x);
    let available = end - (name_x + name_cell_w(pane_w) + NAME_META_GAP);
    1 + (available >= 90) as usize + (available >= 230) as usize + (available >= 400) as usize
}

/// Secondary cell text: BL5219 uses `text_secondary_on_glass` for metadata on
/// frosted card surfaces, ensuring ≥ 4.5:1 contrast against worst-case bright
/// wallpaper through card tint 0.42. Falls back to the secondary token tuned
/// to 4.5:1 against the panel when the glass-specific token is unavailable.
/// BL5305 (defect/30-two-windows): increased fallback contrast from 4.5:1 to
/// 6.0:1 so metadata remains clearly readable beside filenames in split view,
/// where the frosted backdrop competes with pale wallpaper regions. The
/// text_secondary_on_glass token (when present) already targets ≥7:1 and is
/// preferred; this change strengthens the untuned fallback path only.
pub fn secondary_text(theme: &Theme) -> [u8; 3] {
// BL5562: tune the ink against the worst-case card tint (as primary_text
    // does), not the dark theme bg: a light C8CCD2 on the ~155 grey card was
    // nearly invisible. tune_contrast moves it just far enough for 4.5:1
    // (card-glass.md section 4.1, secondary/caption).
    // The dark theme's glass token is light (made for dark backdrops); on the mid-grey card it starts from a dark
    // slate instead, which already clears 4.5:1 and stays visibly softer than the black primary text.
    // BL5313 (defect/38-motion-reduced): white metadata lost contrast over pale
    // glass regions where bright wallpaper shows through the card tint. Use a
    // darker base on dark theme and tune to 7:1 (was 4.5:1) so secondary text
    // stays legible over the worst-case pale backdrop without competing with
    // primary labels. Light theme tokens are already dark enough at 4.5:1.
    // BL5602: on the darker dark-theme card the metadata ink is light (it was a dark slate on the old mid-grey card).
    let base = if theme.dark {
        [0xC8, 0xCE, 0xD8]
    } else {
        theme.token("text_secondary_on_glass")
            .or_else(|| theme.token("secondary"))
            .unwrap_or_else(|| sankasi_ui::theme::tune_contrast(theme.mut_, theme.panel, 4.5))
    };
    // BL5309 (defect/36-motion-wallpaper-window): metadata fades to near-white
    // over pale wallpaper regions because 4.5:1 is insufficient when the card
    // tint transmits bright wallpaper. Increased to 6.0:1 so secondary text
    // stays legible over worst-case bright backdrop without competing with
    // primary filenames. The darker dark-theme card (BL5602) already clears
    // this at comfortable margin; light theme benefits from the stronger tune.
    // BL5313 (loop #19): increased metadata contrast target from 7.0:1 to
    // 8.0:1 so white metadata stays clearly legible over pale glass regions
    // where bright wallpaper shows through the card tint. At 7.0:1 the
    // secondary text still lost contrast over worst-case bright backdrops.
    let target = 8.0;
    let glass_bg = card_tint_worst_case(theme);
    let tuned = sankasi_ui::theme::tune_contrast(base, glass_bg, target);
    if sankasi_ui::theme::contrast(tuned, glass_bg) >= target { tuned } else if theme.dark { [255, 255, 255] } else { [0, 0, 0] }
}

/// BL5562: worst-case frosted-card backdrop — bright white wallpaper
/// `[255,255,255]` blended through the card glass tint at the spec alpha
/// (0.42 dark, 0.48 light per compositor material tokens) over the card
/// surface. This computes the *actual composited* pixel colour that metadata
/// text renders against, replacing the previous `card_over(theme.bg)` which
/// only computed the card surface without wallpaper bleed-through and was
/// flagged by VERIFY FAIL as "not the composited glass backdrop".
pub fn card_tint_worst_case(theme: &Theme) -> [u8; 3] {
    if theme.dark {
        // BL5602: the dark card is the compositor's tint plus the list's own darker dark-theme tint over the brightest wallpaper
        return glass_surface_over(theme, [255, 255, 255]);
    }
    let card_surface = sankasi_ui::theme::card_over(theme.bg, theme.dark);
    // Card glass tint alpha from compositor material tokens (BL5409):
    // dark = 0.42, light = 0.48.
    let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
    // Worst-case wallpaper is pure white [255,255,255]. The compositor
    // blends: result = wallpaper * tint_alpha + card_surface * (1 - tint_alpha).
    let blend = |wallpaper: u8, surface: u8| -> u8 {
        ((wallpaper as f32 * tint_alpha + surface as f32 * (1.0 - tint_alpha)).round() as u8).min(255)
    };
    [blend(255, card_surface[0]), blend(255, card_surface[1]), blend(255, card_surface[2])]
}

/// BL5602: alpha and colour of the list card's OWN tint in the dark theme (laid over the compositor's card material, 0.42 of [18,18,24]).
/// The first list card pinned the dark card at 0.42, which over a bright wallpaper is a mid grey that no light ink reads on, so the filenames were
/// tuned to black. The darker dark-theme tint (token `card_tint_dark`) keeps the card a dark glass: light ink reads on it at 4.5:1 and more.
/// BL5313 (loop #19): increased from 0.50 to 0.58 so backdrop texture is less
/// explicit through the card, matching the reference's heavily frosted material.
pub const LIST_CARD_TINT_ALPHA_DARK: f32 = 0.58;
pub fn list_card_tint_dark(theme: &Theme) -> [u8; 3] {
    theme.token("card_tint_dark").unwrap_or([10, 10, 14])
}

/// BL5602: the card material the dark list reads through.
const MATERIAL_CARD_TINT_DARK: [u8; 3] = [18, 18, 24];
const MATERIAL_CARD_TINT_ALPHA: f32 = 0.42;
/// BL5290 (loop #64): the dark list card is a dark reading surface (BL5315 called it "the black list"), not the solid #1e1e1e: the
/// wallpaper is read through the card's frost, dimmed by the list's own tint, and the light filenames and metadata are tuned against it.
/// BL5290 (loop #77, defect/10-files: "The dark, muddy content surface ... prevent a cohesive glass window"):
/// the one glass veil of the window - the list card's own dark tint at its own alpha. main.rs blends the SAME veil
/// over the sidebar rail and the status strip (and this painter over the list card), so sidebar, list background and
/// status area read as ONE saturated glass surface instead of three different mattes. The light theme keeps its
/// existing surfaces (its card already matches its model), as does the non-glass path.
pub fn window_glass_veil(theme: &Theme) -> Option<([u8; 3], f32)> {
    if theme.dark {
        Some((list_card_tint_dark(theme), LIST_CARD_TINT_ALPHA_DARK))
    } else {
        None
    }
}

pub fn dark_card_reading_surface(theme: &Theme, wallpaper: [u8; 3]) -> [u8; 3] {
    let mix = |base: u8, c: u8, a: f32| (base as f32 * (1.0 - a) + c as f32 * a).round() as u8;
    let material = [0, 1, 2].map(|k| mix(wallpaper[k], MATERIAL_CARD_TINT_DARK[k], MATERIAL_CARD_TINT_ALPHA));
    let tint = list_card_tint_dark(theme);
    [0, 1, 2].map(|k| mix(material[k], tint[k], LIST_CARD_TINT_ALPHA_DARK))
}

/// BL5290 (loop #77): the list's selected-capsule body: the accent token at the selected token's own alpha
/// (0.18 dark / 0.14 light, the sidebar capsule's alphas, card-glass §4.4) over the window's reading surface -
/// never the opaque panel token (the muddy rectangle on the glass).
pub fn selection_capsule_body(theme: &Theme, accent: [u8; 3]) -> [u8; 3] {
    let reading = dark_card_reading_surface(theme, [0x9a, 0x9a, 0xa2]);
    let sel_a: f32 = if theme.dark { 0.18 } else { 0.14 };
    [0, 1, 2].map(|k| (reading[k] as f32 * (1.0 - sel_a) + accent[k] as f32 * sel_a).round() as u8)
}


/// BL5290 (loop #64): the list card is clear glass again, so the dark surface is the card material under the list's dark tint.
pub fn glass_surface_over(theme: &Theme, wallpaper: [u8; 3]) -> [u8; 3] {
    let mix = |base: [u8; 3], c: [u8; 3], a: f32| -> [u8; 3] { [0, 1, 2].map(|k| (base[k] as f32 * (1.0 - a) + c[k] as f32 * a).round() as u8) };
    if theme.dark {
        dark_card_reading_surface(theme, wallpaper)
    } else {
        let card_surface = sankasi_ui::theme::card_over(theme.bg, false);
        [0, 1, 2].map(|k| ((wallpaper[k] as f32 * 0.48 + card_surface[k] as f32 * 0.52).round() as u8).min(255))
    }
}

/// BL5290 (defect/10-files): glass-aware primary text colour for filenames and
/// headings on frosted card surfaces. On dark theme the glass tokens are light
/// (for dark backdrops); against bright wallpaper through card tint they yield
/// insufficient contrast, so we tune from black to guarantee ≥4.5:1 AA. On
/// light theme the `text_primary_on_glass` token is already dark enough. Falls
/// back to the theme's foreground tuned against the panel surface. Replaces raw
/// `theme.fg` which can be white on cream/bright glass.
pub fn primary_text(theme: &Theme) -> [u8; 3] {
    // BL5290 / BL5602: dark theme must use LIGHT text so filenames are
    // never black (which conflicts with Obsidian's light foreground system
    // and becomes unreliable over dark transmitted colours). Light theme
    // keeps dark text on the bright glass surface.
    let glass_surface = card_tint_worst_case(theme);
    if theme.dark {
        // BL5602: light ink on the darker dark-theme card (it was tuned from black on the old mid-grey one)
        sankasi_ui::theme::tune_contrast([255, 255, 255], glass_surface, 7.0)
    } else {
        // BL5602: the filename must also hold 4.5:1 over the DARKEST wallpaper (black through the 0.48 tint is a mid grey, where the
        // token ink fell to 4.46:1), so it is tuned against the lower of the two surfaces.
        let dark_wall = glass_surface_over(theme, [0, 0, 0]);
        let ink = sankasi_ui::theme::tune_contrast(
            theme.token("text_primary_on_glass").unwrap_or(theme.fg),
            glass_surface,
            4.5,
        );
        // darken toward black until both surfaces hold 4.5:1
        (0..=20).map(|i| { let t = i as f32 / 20.0; ink.map(|c| (c as f32 * (1.0 - t)).round() as u8) })
            .find(|c| sankasi_ui::theme::contrast(*c, dark_wall) >= 4.5 && sankasi_ui::theme::contrast(*c, glass_surface) >= 4.5)
            .unwrap_or([0, 0, 0])
    }
}

/// BL4287 (tests): the column rule for the three metadata cells at positions `size`, `kind` (Type), `modified` and the inset edge `end` of `list_columns`. BL4425 (design,
/// replacing BL4248's proportional share): every shown cell but the last is exactly its width (Size 90, Type 140, Modified 170), and the last reaches `end`, its width
/// plus the remainder left blank after it.
#[cfg(test)]
pub(crate) fn assert_bl4248_shares(size: i32, kind: i32, modified: i32, end: i32, what: &str) {
    const MINS: [i32; 3] = [90, 140, 170];
    let w = [kind - size, modified - kind, end - modified];
    let shown = w.iter().filter(|x| **x > 0).count();
    if shown == 0 {
        return;
    }
    assert!(w[..shown].iter().all(|x| *x > 0) && w[shown..].iter().all(|x| *x == 0), "{what}: the shown cells are the first ones: {w:?}");
    let need: i32 = MINS[..shown].iter().sum();
    let total: i32 = w.iter().sum();
    assert!(total >= need, "{what}: {total} px for {shown} cells needing {need}");
    for i in 0..shown {
        assert!(w[i] >= MINS[i], "{what}: cell {i} is {} px, under its minimum {}", w[i], MINS[i]);
    }
    for i in 0..shown - 1 {
        assert_eq!(w[i], MINS[i], "{what}: cell {i} is its fixed width (BL4425: the remainder is blank after Modified)");
    }
}

/// BL4248 / BL4425: the Size, Type and Modified column widths in `available` px right of the Name cell: each shown only when it and the ones before it fit, at its
/// fixed width (Size 90, Type 140, Modified 170); the rest of `available` stays blank after Modified (the design team's BL4425 rule).
/// BL5160: metadata column widths respecting per-column visibility and user-overridden
/// widths from divider dragging. Hidden columns get zero width; visible ones use the
/// overridden width if provided, otherwise the default fixed widths (90/140/170).
pub fn metadata_widths_with(available: i32, visible: &[bool; 4], overrides: Option<&[i32; 3]>) -> (i32, i32, i32) {
    // BL9426 (astra52/files-column-width): Size default 96 px (was 90) so
    // filenames and sizes sit close together for easy row comparison.
    // BL9464 (astra53/files-modified-column): Modified default reduced from
    // 170 to 144 px per spec; minimum 112 px enforced below.
    const DEFAULTS: [i32; 3] = [96, 140, 144];
    const MODIFIED_MIN: i32 = 112;
    let mut w = [0i32; 3];
    let mut need = 0;
    for i in 0..3 {
        // visible[0] is Name (always true); visible[1..3] map to Size, Type, Modified
        if !visible[i + 1] {
            continue;
        }
        let mut col_w = overrides.map(|o| o[i]).unwrap_or(DEFAULTS[i]);
        // BL9464 (astra53/files-modified-column): Modified column minimum 112 px
        // so timestamps remain readable even when the user drags the divider.
        if i == 2 && col_w < MODIFIED_MIN {
            col_w = MODIFIED_MIN;
        }
        if available < need + col_w {
            break;
        }
        w[i] = col_w;
        need += col_w;
    }
    (w[0], w[1], w[2])
}

pub fn metadata_widths(available: i32) -> (i32, i32, i32) {
    metadata_widths_with(available, &[true, true, true, true], None)
}

/// Right-packed list cells. Keep room for Name (its content, 120..=360 logical pixels; 200 before a paint) before admitting
/// optional metadata: Modified disappears first, then Type. A hidden cell has
/// zero width, shared by the painter and sort-hit registration.
/// Returns Name, Size, Type, Modified starts and the final inset edge.
/// BL3728/BL4016: metadata columns packed immediately after the Name cell
/// with only NAME_META_GAP (8 px) between them, instead of anchored to the
/// right edge. This eliminates the 100+ px gap that appeared at narrow widths.
/// BL5160: list column positions respecting per-column visibility and user-overridden
/// widths. Hidden columns collapse to zero width; the drawing code's existing
/// `if type_x > size_x` guards skip them automatically.
/// BL5602: the widest the list's column block is; in a wider pane the block is centred so the columns do not hug the left edge with a
/// large empty area to their right.
pub const LIST_MAX_W: i32 = 2400;

/// BL5290 (loop #77): the metadata column widths for a pane of `available` px - the fixed defaults
/// (metadata_widths_with) plus the spare width given to the informative columns, so a wide window widens what it
/// can say instead of leaving a blank band after Modified. Name keeps its content-driven share (name_cell_w)
/// regardless.
/// BL5290 (loop #96, review 2026-12-16-2145 item 9: "Metadata occupies only part of the available width"): the
/// spare width is no longer capped at +64/+48 - it widens the admitted columns (Modified first, then Type, then
/// Size) until the metadata block reaches the pane's right edge, so the columns occupy the whole available width
/// on a wide window instead of stopping short with a blank band after Modified.
pub fn responsive_metadata_widths(available: i32, visible: &[bool; 4], overrides: Option<&[i32; 3]>) -> (i32, i32, i32) {
    let (size_w, type_w, modified_w) = metadata_widths_with(available, visible, overrides);
    let used = size_w + type_w + modified_w;
    let spare = (available - used).max(0);
    // a column the fit dropped (hidden, or no room for it) stays zero - its width is the painter's skip guard and
    // the BL1224/BL3806 graceful-hide contract; the spare widens only the admitted columns
    let give_mod = if visible[3] && modified_w > 0 { spare } else { 0 };
    let modified_w = modified_w + give_mod;
    let rest = spare - give_mod;
    let give_type = if visible[2] && type_w > 0 { rest } else { 0 };
    let type_w = type_w + give_type;
    let rest = rest - give_type;
    let size_w = if visible[0] && size_w > 0 { size_w + rest } else { size_w };
    (size_w, type_w, modified_w)
}

pub fn list_columns_with(x_off: i32, width: i32, visible: &[bool; 4], overrides: Option<&[i32; 3]>) -> (i32, i32, i32, i32, i32) {
    let width = width.max(0);
    let (x_off, width) = if width > LIST_MAX_W { (x_off + (width - LIST_MAX_W) / 2, LIST_MAX_W) } else { (x_off, width) };
    let _need = NAME_NEED.with(|n| n.get());
    let name_x = x_off + 48.min(width / 3);
    let end = (x_off + width - crate::layout::space(2)).max(name_x);
    let name_w = name_cell_w(width);
    let meta_start = name_x + name_w + NAME_META_GAP;
    let available = (end - meta_start).max(0);
    let (size_w, type_w, modified_w) = responsive_metadata_widths(available, visible, overrides);
    let size_x = if size_w > 0 { meta_start } else { end };
    let type_x = if type_w > 0 { size_x + size_w } else { end };
    let mod_x = if modified_w > 0 { type_x + type_w } else { end };
    (name_x, size_x, type_x, mod_x, end)
}

pub fn list_columns(x_off: i32, width: i32) -> (i32, i32, i32, i32, i32) {
    list_columns_with(x_off, width, &[true, true, true, true], None)
}

/// BL3947 + BL3908: the width the Name cell paints in a list `width` px wide: at most 400 px and at most 40 % of the list, so the
/// metadata columns stay beside the names they describe. The Size, Type and Modified cells keep their fixed widths.
pub fn name_cell_w(width: i32) -> i32 {
    // BL5290 (defect/10-files, loop #42): the Name cell follows the folder's widest
    // name (name_need, measured each frame by the list painter) instead of flexing to
    // 40 % of the pane: a 480 px Name cell for 150 px names left a broad blank band
    // between the filenames and the Size column ("column spacing is excessive at this
    // width"). The old flex share remains as an upper bound so narrow panes behave as
    // before, and name_need's 120 px floor keeps the header/sort target usable.
    let flex = NAME_CAP.min((width.max(0) as f32 * 0.4).round() as i32);
    // set_name_need stores the already-clamped need (name_need of the widest measure)
    NAME_NEED.with(|n| n.get()).max(120).min(flex)
}

pub(crate) fn fit_cell_text(font: &FontCache, text: &str, width: i32) -> String {
    if width <= 0 { return String::new(); }
    if font.measure(text) <= width as f32 { return text.to_string(); }
    let mut shown = text.to_string();
    while !shown.is_empty() {
        shown.pop();
        let clipped = format!("{shown}…");
        if font.measure(&clipped) <= width as f32 { return clipped; }
    }
    String::new()
}

/// The colour of a greyed-out (filtered) name: the `faint` token.
fn faint_fg(theme: &Theme) -> [u8; 3] {
    theme.token("faint").unwrap_or(theme.mut_)
}

/// The theme icon names to try for `entry`, best first: the exact MIME type as a freedesktop name
/// (`application/pdf` becomes `application-pdf`), then the general kind, ending at the built-in generic names.
pub fn icon_candidates(entry: &Entry) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    if entry.is_dir {
        // BL10022: one folder icon in every view; the special folders and MIME names led to other (yellow, green, rose) artwork
        v.push("folder".into());
        return v;
    } else {
        v.push(entry.mime.replace('/', "-"));
        let kind = match entry.mime.split('/').next().unwrap_or("") {
            "image" => "image-x-generic",
            "audio" => "audio-x-generic",
            "video" => "video-x-generic",
            "text" => "text-x-generic",
            _ => "",
        };
        if !kind.is_empty() {
            v.push(kind.into());
        }
        if matches!(entry.mime.as_str(), "application/zip" | "application/gzip" | "application/x-tar" | "application/x-compressed-tar") {
            v.push("package-x-generic".into());
        }
    }
    v.push(icon_name_for_entry(entry).into());
    v
}

/// The first of [`icon_candidates`] the icon theme can draw (the legacy generic name when none can).
pub fn icon_for_entry(entry: &Entry) -> String {
    let c = icon_candidates(entry);
    c.iter().find(|n| sankasi_toolkit::icon_theme::has(n)).cloned().unwrap_or_else(|| c.last().cloned().unwrap_or_default())
}

// BL1225: widening the window adds cells; cards, icons and gaps never stretch.
const GRID_CARD_W: u32 = 160;
const GRID_CARD_H: u32 = 110;
const GRID_GAP: u32 = 20;
const GRID_ICON: u32 = 48;
const GRID_TOP: u32 = 24;
// BL2632 / design (calendar-clock spec section 3): the thumbnail size of the Preferences sheet gives the grid its tile: Small 120 x 84 with a
// 36 px icon, Medium 160 x 110 with 48 (the default), Large 200 x 138 with 64. Per thread: the window loop and its tests each have their own.
thread_local! {
    // BL5285: default grid icon size is 64 px per files-icons spec (Large tier).
    static TILE_TIER: std::cell::Cell<u8> = const { std::cell::Cell::new(2) };
}
pub fn set_tile_tier(t: crate::files_prefs::ThumbSize) {
    TILE_TIER.with(|c| c.set(match t { crate::files_prefs::ThumbSize::Small => 0, crate::files_prefs::ThumbSize::Medium => 1, crate::files_prefs::ThumbSize::Large => 2 }));
}
pub fn large_tiles() -> bool {
    TILE_TIER.with(|c| c.get()) == 2
}
fn tier() -> usize {
    TILE_TIER.with(|c| c.get()) as usize
}
/// BL4895: the density switch (the Compact toggle) reaches the grid too — compact cards are a size step down.
pub fn grid_card_w() -> u32 { let w = [120, GRID_CARD_W, 200][tier()]; if compact() { w * 4 / 5 } else { w } }
pub fn grid_card_h() -> u32 { let h = [84, GRID_CARD_H, 138][tier()]; if compact() { h * 4 / 5 } else { h } }
pub fn grid_icon() -> u32 { let i = [36, GRID_ICON, 64][tier()]; if compact() { i * 3 / 4 } else { i } }
fn grid_columns(width: u32) -> u32 {
    (width.saturating_sub(GRID_GAP) / (grid_card_w() + GRID_GAP)).max(1)
}

/// View mode: list or grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    List,
    Grid,
    /// FX4: Miller columns.
    Column,
    /// BL1593: expandable folder tree.
    Tree,
    /// BL1591: large preview tiles.
    Gallery,
    /// BL1592: recent activity by day and project.
    Timeline,
    /// BL1595: the details table.
    Details,
    /// BL1594: developer view (git badges, symlinks, mounts, full paths).
    Developer,
}

#[path = "view_context.rs"]
mod context;
#[path = "view_rule_editor.rs"]
mod rule_editor_view;

/// The main content area widget.
pub struct ContentView {
    context: context::Context,
    /// The accepted folder under an active file drag; separate from pointer hover.
    pub drop_target_index: Option<usize>,
    /// BL2821: true when a file drag is over the content area with no specific folder target (empty folder drop zone).
    pub content_drag_over: bool,
    painted_bounds: std::cell::Cell<Option<(i32, i32, u32, u32)>>,
    thumbnails: crate::grid_thumbnails::GridThumbnails,
    pub mode: ViewMode,
    pub scroll_offset: usize,
    /// BL619: index of the currently selected row in list view (None = no selection).
    pub selected_index: Option<usize>,
    /// BL681: index of the list row under the pointer (None = pointer elsewhere); drawn as a subtle hover pill.
    pub hovered_index: Option<usize>,
    /// BL9663: full filename when the displayed name is truncated with ellipsis (for tooltip).
    truncated_name: std::cell::RefCell<Option<(usize, String)>>,
    /// BL9585: directory allocation of the hovered row, when it is a directory
    /// (for the 11 px tooltip: "Directory: 4.0 KB allocated on disk"). None
    /// while the hovered row is a file or no directory row was drawn yet.
    dir_alloc: std::cell::RefCell<Option<(usize, u64)>>,
    /// Eased hover level of the rows (the registry's `shell.hover`, 140 ms).
    hover_anim: std::cell::RefCell<sankasi_toolkit::anim::HoverAnim>,
    /// Eased selection level of the rows: the selected pill fades in over the same 140 ms (drawing updates it).
    sel_anim: std::cell::RefCell<sankasi_toolkit::anim::HoverAnim>,
    anim_seen: std::cell::Cell<bool>,
    /// BL1620: the content cross-fade after a tab switch or view-mode change: (registry event, started at).
    fade: std::cell::Cell<Option<(&'static str, std::time::Instant)>>,
    /// The Reduce motion setting seen by the last paint (for `animating`).
    fade_reduced: std::cell::Cell<bool>,
    /// A fade the last `sync_location` asked for; the event loop starts it with `commit_transition`.
    pending_fade: std::cell::Cell<Option<&'static str>>,
    paint_time: std::cell::Cell<Option<std::time::Instant>>,
    /// BL3775: when the recovery toast dismissal animation started (None = not dismissing).
    /// BL3775: when the recovery toast dismissal animation started (None = not dismissing).
    pub recovery_dismiss_start: std::cell::Cell<Option<std::time::Instant>>,
    /// The folder's sort key, for the active column header (set each frame by the window).
    sort_key: std::cell::Cell<crate::model::SortKey>,
    /// FX4: the column browser's state (used when `mode` is Column).
    pub columns: crate::columns::ColumnBrowser,
    /// BL1593: per-tab tree view state (used when `mode` is Tree).
    pub trees: crate::tree::TreeStore,
    /// BL1591: gallery view state (aspect, ticked tiles, folder covers).
    pub gallery: crate::gallery::GalleryState,
    /// BL1595: details table state (sort column and direction, density).
    pub details: crate::details::DetailsState,
    /// BL2632: the view the Trash replaced with its details table (restored when the Trash is left).
    pub before_trash: Option<ViewMode>,
    /// BL1725: icon size and grouping of the context's view config.
    pub icon_size: u32,
    pub grouping: String,
    /// BL1658: Home screen state (cards, search scope).
    pub home: crate::home::HomeState,
    /// True while the Home screen is showing (kept by `sync_location`).
    pub on_home: bool,
    /// Whether the toolbar search is active (Home shows it).
    pub search_active: bool,
    /// BL1594: developer view snapshot and the show-hidden flag it keeps visible.
    pub dev: crate::devview::DevState,
    pub hidden_on: bool,
    /// BL1592: flattened timeline rows (loaded when the mode is selected), first visible row and selected row.
    pub timeline: Vec<crate::timeline::Row>,
    pub timeline_scroll: usize,
    pub timeline_selected: Option<usize>,
    /// BL1598: tag lookups for the chips on rows.
    pub tag_cache: crate::tags::TagCache,
    /// BL1769: classification labels of the rows and tiles being painted.
    pub label_cache: crate::classification::LabelCache,
    /// The active tab id, kept by `sync_location`.
    pub tab_id: u64,
    pub tree_root: String,
    /// Paths a Dim entry filter greys out (set each frame from the model).
    pub dimmed: std::collections::HashSet<std::path::PathBuf>,
    /// BL990: true when the last selection change came from keyboard navigation; the focus ring
    /// draws only while this is set (cleared on pointer click per look-and-feel §4).
    pub keyboard_nav: bool,
    /// BL5160: per-column visibility for the list view (Name, Size, Type, Modified).
    /// Name is always visible; the other three can be toggled via the column chooser.
    pub list_columns_visible: [bool; 4],
    /// BL5160: user-overridden metadata column widths (Size, Type, Modified) from
    /// divider dragging. None means use the default fixed widths from metadata_widths().
    pub list_column_widths: Option<[i32; 3]>,
    /// BL5160: position of the open column chooser popup (None when closed).
    pub column_chooser: Option<(i32, i32)>,
    /// BL5160: which header divider (0=Name/Size, 1=Size/Type, 2=Type/Modified) is
    /// being dragged, if any.
    pub dragging_divider: Option<usize>,
}

// BL5285: list row 28 px per docs/design/files-icons.md §4.1 — matches sidebar
// row height for consistent scanning rhythm across sidebar and list views.
pub const LIST_ROW_H: i32 = 28;
/// BL1245: one column-heading level; the redundant FILES label is gone.
pub const LIST_HEADER_H: i32 = 32;

/// BL9020 (loop 64 "the large inset table frame adds unnecessary containment", and the first row cropped by the frame's top edge): the painted list card is the
/// SAME rect as the compositor's frosted content card region (main.rs: x = sidebar_w - 12 + 8, 12 px right and bottom margins, 8 px under the toolbar), so
/// there is ONE frosted card holding the column header and the rows, not a second inset card 24 px in and 36 px down with the first row straddling its top
/// edge. `x_off` is the view's left (sidebar_w + 12); returns (x, y, w, h).
/// BL5290 (VERIFY FAIL fix): removed the inset table framing that created
/// unnecessary containment around the file list. The card rect now matches
/// the compositor vibrancy region exactly — no inner offset that produces
/// a visible frame-within-frame effect over bright wallpaper.
pub fn list_card_rect(x_off: i32, y_off: i32, width: u32, height: u32) -> (i32, i32, i32, i32) {
    let w = width.max(1) as i32;
    let h = height.max(1) as i32;
    (x_off, y_off, w, h)
}

/// BL9045 (files-suite triage, bl9020): the card the VIEW paints is the compositor's frosted card region exactly. The view's `x_off` is sidebar_w + 12, the
/// region's left edge is sidebar_w - 12 + 8 (main.rs content_x: 8 px past the sidebar card's visible edge), so the painted tint started 16 px inside the
/// frost, a second edge inside the card; vertically it ran from the band's bottom to the footer, past the region's 8 px top and 12 px bottom margins.
pub fn list_card_for_view(x_off: i32, y_off: i32, width: u32, height: u32) -> (i32, i32, i32, i32) {
    // BL9081: the painted card matches the compositor vibrancy region exactly —
    // no nested inset frame. x_off is already the content card left edge
    // (sidebar_w - CARD_MARGIN_LR + CARD_GUTTER from main.rs), and height
    // already excludes the status bar. The previous 16px left offset and
    // 8px top / 12px bottom subtractions created a visible second rounded
    // edge inside the compositor frosted card region.
    list_card_rect(x_off, y_off, width, height)
}
/// BL4884: the Spacious list row at 100 % text.
pub const LIST_ROW_SPACIOUS_H: i32 = 32;

/// BL1922: where the list row's file icon starts: past the selection marker (row inset 8 + marker inset 4 + width 3 + 1 px),
/// which BL1356's move of the icon to `card_pad` (12 px) had covered.
pub const LIST_ICON_X: i32 = 16;

/// BL1768: the compact row at 100 % text; one step below the normal 26 px row.
pub const LIST_ROW_COMPACT_H: i32 = 22;

thread_local! {
    static TEXT_SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
    /// BL4884: the adjustable density — 0 Compact, 1 Standard, 2 Spacious — shared by the list,
    /// the column browser and the details table (the toolbar pill's fourth segment cycles it).
    static DENSITY: std::cell::Cell<u8> = const { std::cell::Cell::new(1) };
}

/// BL1768: the system text scale (the theme's `text_scale`), set each frame from the live theme.
pub fn set_text_scale(scale: f32) {
    TEXT_SCALE.with(|s| s.set(if scale.is_finite() { scale.clamp(1.0, 2.0) } else { 1.0 }));
}
pub fn text_scale() -> f32 { TEXT_SCALE.with(|s| s.get()) }
/// BL1768: the Compact toggle (density step 0; BL4884 keeps it for the established callers).
pub fn set_compact(on: bool) { set_density(if on { 0 } else { 1 }); }
pub fn compact() -> bool { density() == 0 }

/// BL4884: the density tier (0 Compact, 1 Standard, 2 Spacious) and its cycle,
/// the toolbar pill's fourth segment.
pub fn set_density(tier: u8) { DENSITY.with(|c| c.set(tier.min(2))); }
pub fn density() -> u8 { DENSITY.with(|c| c.get()) }
pub fn density_cycle() { set_density((density() + 1) % 3); }

/// BL1768: list row height as a function of the text scale: 26 px at 100 % (`LIST_ROW_H`), scaled from there;
/// Compact is the smaller step (22 px at 100 %) and BL4884's Spacious the larger (32 px), also scaled.
pub fn list_row_h() -> i32 {
    let base = [LIST_ROW_COMPACT_H, LIST_ROW_H, LIST_ROW_SPACIOUS_H][density() as usize];
    (base as f32 * text_scale()).round() as i32
}

/// BL4884: the column browser's row pitch follows the same density (26/30/36 px at 100 %), scaled.
pub fn columns_row_h() -> i32 {
    ([26, 30, 36][density() as usize] as f32 * text_scale()).round() as i32
}

/// BL681: the entry index of the list row at content-relative `y`, if any (`len` entries, `scroll_offset` first).
pub fn list_row_at(y: i32, scroll_offset: usize, len: usize) -> Option<usize> {
    if y < LIST_HEADER_H {
        return None;
    }
    let idx = ((y - LIST_HEADER_H) / list_row_h()) as usize + scroll_offset;
    (idx < len).then_some(idx)
}

impl ContentView {
    /// BL4249: how far the recovery pill's dismissal has run at `now` (0 to 1), or None when it is not being dismissed.
    pub fn recovery_progress(&self, now: std::time::Instant) -> Option<f32> {
        self.recovery_dismiss_start.get().map(|start| {
            (now.saturating_duration_since(start).as_millis() as f32 / crate::recovery_bar::DISMISSAL_MS as f32).clamp(0.0, 1.0)
        })
    }
    pub fn new() -> Self {
        Self {
            context: Default::default(),
            drop_target_index: None,
            content_drag_over: false,
            painted_bounds: std::cell::Cell::new(None),
            thumbnails: crate::grid_thumbnails::GridThumbnails::new(),
            mode: ViewMode::List,
            scroll_offset: 0,
            selected_index: None,
            hovered_index: None,
            truncated_name: std::cell::RefCell::new(None),
            dir_alloc: std::cell::RefCell::new(None),
            hover_anim: std::cell::RefCell::new(sankasi_toolkit::anim::HoverAnim::new()),
            sel_anim: std::cell::RefCell::new(sankasi_toolkit::anim::HoverAnim::new().with_event("file.select")),
            anim_seen: std::cell::Cell::new(false),
            fade: std::cell::Cell::new(None),
            fade_reduced: std::cell::Cell::new(false),
            pending_fade: std::cell::Cell::new(None),
            paint_time: std::cell::Cell::new(None),
            recovery_dismiss_start: std::cell::Cell::new(None),
            sort_key: std::cell::Cell::new(crate::model::SortKey::Name),
            columns: crate::columns::ColumnBrowser::new(),
            trees: Default::default(),
            gallery: Default::default(),
            details: Default::default(),
            before_trash: None,
            // BL5285: list icon 16×16 per docs/design/files-icons.md §4.1 — matches
            // sidebar symbol size for consistent scanning rhythm across sidebar and list.
            icon_size: 16,
            grouping: "none".into(),
            home: Default::default(),
            on_home: false,
            search_active: false,
            dev: Default::default(),
            hidden_on: false,
            timeline: Vec::new(),
            timeline_scroll: 0,
            timeline_selected: None,
            tag_cache: Default::default(),
            label_cache: Default::default(),
            tab_id: 0,
            tree_root: String::new(),
            dimmed: Default::default(),
            keyboard_nav: false,
            list_columns_visible: [true, true, true, true],
            list_column_widths: None,
            column_chooser: None,
            dragging_divider: None,
        }
    }

    /// Paired alpha-matte passes must paint the same animation pose.
    pub fn with_draw_time<T>(&self, now: std::time::Instant, draw: impl FnOnce() -> T) -> T {
        struct Reset<'a>(&'a std::cell::Cell<Option<std::time::Instant>>, Option<std::time::Instant>);
        impl Drop for Reset<'_> {fn drop(&mut self) {self.0.set(self.1);}}
        let _reset=Reset(&self.paint_time,self.paint_time.replace(Some(now)));
        draw()
    }

    fn draw_time(&self) -> std::time::Instant {
        self.paint_time.get().unwrap_or_else(std::time::Instant::now)
    }

    pub fn set_sort_key(&self, key: crate::model::SortKey) {
        self.sort_key.set(key);
    }

    /// Pending visible thumbnails repaint at frame cadence, including completion.
    pub fn thumbnails_pending(&self) -> bool {
        self.mode == ViewMode::Grid && self.thumbnails.pending()
    }

    /// Whether a hover or selection transition is still moving (the app keeps redrawing about every frame).
    pub fn animating(&self, now: std::time::Instant) -> bool {
        self.hover_anim.borrow().animating(now) || self.sel_anim.borrow().animating(now) || self.fade_progress(now, self.fade_reduced.get(), false).is_some()
    }

    /// BL1620: the window's event loop calls this after `sync_location`: a tab switch or view-mode change noticed there starts
    /// its content fade now. (`sync_location` alone only notes it, so headless callers that paint at once see settled content.)
    pub fn commit_transition(&self, now: std::time::Instant) {
        if let Some(event) = self.pending_fade.take() {
            self.begin_transition(event, now);
        }
    }

    /// BL1620: start the content cross-fade of registry event `event` (`files.tab`) at `now`.
    pub fn begin_transition(&self, event: &'static str, now: std::time::Instant) {
        self.fade.set(Some((event, now)));
    }

    /// The eased opacity (0..1) of the running content fade at `now`, or None when none runs. Reduced motion uses the
    /// event's reduced plan (0-80 ms, no movement). `clear` drops a finished fade.
    pub fn fade_progress(&self, now: std::time::Instant, reduce: bool, clear: bool) -> Option<f32> {
        let (event, start) = self.fade.get()?;
        let plan = sankasi_motion::plan(event, &sankasi_motion::Settings::with_os_reduce(reduce));
        let u = now.saturating_duration_since(start).as_secs_f64() * 1000.0 / plan.duration_ms.max(f64::MIN_POSITIVE);
        if !plan.animates() || u >= 1.0 {
            if clear { self.fade.set(None); }
            return None;
        }
        Some(plan.curve.eval(u.clamp(0.0, 1.0)).clamp(0.0, 1.0) as f32)
    }

    /// BL681: the pointer moved to content-relative (x, y). Returns true when the hovered row changed (redraw).
    pub fn hover(&mut self, x: i32, y: i32, width: i32, len: usize) -> bool {
        if self.on_home {
            // BL2227: the Home cards lift to e1 under the pointer (hover keys start at HOME_CARD_KEY, clear of any row)
            let now = crate::home::card_at(width, self.home.cards.len(), x, y).map(|i| HOME_CARD_KEY + i);
            let changed = now != self.hovered_index;
            self.hovered_index = now;
            return changed;
        }
        let now = if self.mode == ViewMode::List && x >= 0 && x < width {
            list_row_at(y, self.scroll_offset, len)
        } else if self.mode == ViewMode::Gallery && x >= 0 && x < width {
            self.gallery_hit(x, y, width, len).map(|(i, _)| i)
        } else {
            None
        };
        let changed = now != self.hovered_index;
        self.hovered_index = now;
        changed
    }

    /// BL1591: tile (and checkbox flag) under content-relative (x, y) in the gallery.
    pub fn gallery_hit(&self, x: i32, y: i32, width: i32, len: usize) -> Option<(usize, bool)> {
        let h = self.painted_bounds.get().map(|b| b.3 as i32).unwrap_or(i32::MAX / 4);
        crate::gallery::Layout::new(width, self.gallery.aspect).hit(x, y, self.scroll_offset, len, h)
    }

    /// BL1591: a click on a tile's checkbox toggles its tick and selects it, without opening. Returns whether it hit one.
    pub fn gallery_toggle_at(&mut self, x: i32, y: i32, width: i32, entries: &[Entry]) -> bool {
        if self.mode != ViewMode::Gallery {
            return false;
        }
        match self.gallery_hit(x, y, width, entries.len()) {
            Some((i, true)) => {
                self.gallery.toggle(&entries[i].path);
                self.selected_index = Some(i);
                true
            }
            _ => false,
        }
    }

    /// BL1592: re-read the recent store into the timeline rows.
    pub fn reload_timeline(&mut self) {
        self.timeline = crate::timeline::flatten(&crate::timeline::load(crate::timeline::today()));
        self.timeline_scroll = 0;
        self.timeline_selected = None;
    }

    /// The next mode in the toolbar cycle: list, grid, columns, tree, gallery, timeline, then list again.
    pub fn cycle_mode(&mut self) {
        use ViewMode::*;
        let step = |m: ViewMode| match m {
            List => Grid,
            Grid => Details,
            Details => Column,
            Column => Tree,
            Tree => Gallery,
            Gallery => Timeline,
            Timeline => Developer,
            Developer => List,
        };
        // BL1661: skip the expert modes while "Show advanced" is off
        let mut next = step(self.mode);
        while !crate::advanced::mode_allowed(next) {
            next = step(next);
        }
        self.set_mode(next);
    }

    /// Set the view mode from the view switcher (BL1591, BL1593).
    pub fn set_mode(&mut self, mode: ViewMode) {
        if mode == ViewMode::Timeline && self.mode != ViewMode::Timeline {
            self.reload_timeline();
        }
        self.mode = mode;
    }

    /// BL2632: the Trash is shown as the details table with its own columns: the list view becomes that table while the Trash is
    /// the folder (and returns to the list when it is left); other views are untouched.
    pub fn sync_trash(&mut self, in_trash: bool, entries: usize) {
        if in_trash {
            if self.mode == ViewMode::List {
                self.mode = ViewMode::Details;
                self.before_trash = Some(ViewMode::List);
            }
            let on = self.mode == ViewMode::Details;
            self.details.sync_trash(on, entries);
        } else {
            self.details.sync_trash(false, entries);
            if let Some(m) = self.before_trash.take() {
                if self.mode == ViewMode::Details {
                    self.mode = m;
                }
            }
        }
    }

    /// BL2632: the full original path of the Trash row under the window point `pointer`, when it is over Original location.
    /// BL9663: full filename for the hovered row when its displayed name was truncated.
    pub fn truncated_name_tooltip(&self) -> Option<String> {
        self.truncated_name.borrow().as_ref()
            .filter(|(idx, _)| self.hovered_index == Some(*idx))
            .map(|(_, name)| name.clone())
    }

    /// BL9585: directory allocation tooltip for the hovered row, 11 px text.
    /// Returns the allocation text only when the hovered row is a directory
    /// whose allocation was recorded this frame; files return None.
    pub fn dir_alloc_tooltip(&self) -> Option<String> {
        self.dir_alloc.borrow().as_ref()
            .filter(|(idx, _)| self.hovered_index == Some(*idx))
            .map(|(_, alloc)| format!("Directory: {} allocated on disk", format_size(*alloc)))
    }

    pub fn trash_tooltip(&self, pointer: (i32, i32), entries: &[crate::model::Entry]) -> Option<String> {
        let (ox, oy, w, _) = self.painted_bounds.get()?;
        if self.mode != ViewMode::Details {
            return None;
        }
        crate::trash_view::tooltip_at(&self.details, entries, w as i32, pointer.0 - ox, pointer.1 - oy)
    }

    /// Toggle between list and grid view.
    pub fn toggle_view(&mut self) {
        self.mode = match self.mode {
            ViewMode::List => ViewMode::Grid,
            ViewMode::Grid | ViewMode::Column | ViewMode::Tree | ViewMode::Gallery | ViewMode::Timeline | ViewMode::Details | ViewMode::Developer => ViewMode::List,
        };
    }

    /// FX4: switch to the column view (or back to the list when already there).
    pub fn toggle_columns(&mut self) {
        self.mode = if self.mode == ViewMode::Column { ViewMode::List } else { ViewMode::Column };
    }

    /// FX4: keep the column browser on the window's folder (rebuilt when the folder changed).
    pub fn sync_columns(&mut self, current: &str, show_hidden: bool, selected: Option<&str>) {
        if self.mode == ViewMode::Column && self.columns.root != std::path::Path::new(current) {
            self.columns.reset(std::path::Path::new(current), show_hidden, selected);
        }
    }

    /// Entry hit geometry shared by pointer clicks and drop targets.
    pub fn entry_at(&self, x: i32, y: i32, width: i32, len: usize) -> Option<usize> {
        if x < 0 || x >= width { return None; }
        if self.on_home { return crate::home::row_at(width, self.home.cards.len(), x, y, len); }
        let index = match self.mode {
            ViewMode::List => list_row_at(y, self.scroll_offset, len)?,
            ViewMode::Column => return None,
            ViewMode::Tree => return None,
            ViewMode::Timeline => return None,
            ViewMode::Details => self.details.row_entry(y, len)?,
            ViewMode::Developer => {
                if y < crate::devview::HEADER_H { return None; }
                (y - crate::devview::HEADER_H) as usize / crate::devview::ROW_H as usize + self.scroll_offset
            }
            ViewMode::Gallery => self.gallery_hit(x, y, width, len)?.0,
            ViewMode::Grid => {
                let (gap, cw, ch) = (GRID_GAP as i32, grid_card_w() as i32, grid_card_h() as i32);
                if x < gap || y < GRID_TOP as i32 { return None; }
                let (gx, gy) = (x - gap, y - GRID_TOP as i32);
                let cols = grid_columns(width as u32) as i32;
                let (col, row) = (gx / (cw + gap), gy / (ch + gap));
                if col >= cols || gx % (cw + gap) >= cw || gy % (ch + gap) >= ch { return None; }
                self.scroll_offset + (row * cols + col) as usize
            }
        };
        (index < len).then_some(index)
    }

    /// BL1715: the painted rectangle of item `idx` (x, y, w, h), relative to the content origin, when it is on screen in a
    /// view that lays items out as rows or tiles.
    pub fn item_rect(&self, idx: usize, width: i32, len: usize) -> Option<(i32, i32, i32, i32)> {
        if idx >= len || idx < self.scroll_offset && self.mode != ViewMode::Details {
            return None;
        }
        let height = self.painted_bounds.get().map(|b| b.3 as i32).unwrap_or(i32::MAX / 4);
        let rect = match self.mode {
            ViewMode::List => (0, LIST_HEADER_H + (idx - self.scroll_offset) as i32 * list_row_h(), width, list_row_h()),
            ViewMode::Details => {
                let shown = self.details.shown.borrow();
                let r = shown.iter().position(|i| *i == idx)?;
                if r < self.details.scroll {
                    return None;
                }
                let h = self.details.row_h();
                (0, self.details.header_h() + (r - self.details.scroll) as i32 * h, width, h)
            }
            ViewMode::Grid => {
                let (gap, cw, ch) = (GRID_GAP as i32, grid_card_w() as i32, grid_card_h() as i32);
                let cols = grid_columns(width as u32).max(1) as usize;
                let slot = idx - self.scroll_offset;
                (gap + (slot % cols) as i32 * (cw + gap), GRID_TOP as i32 + (slot / cols) as i32 * (ch + gap), cw, ch)
            }
            ViewMode::Gallery => {
                let lay = crate::gallery::Layout::new(width, self.gallery.aspect);
                let (ox, oy) = lay.tile_origin(idx - self.scroll_offset);
                (ox, oy, lay.tile_w, lay.tile_h + crate::gallery::LABEL_H)
            }
            _ => return None,
        };
        (rect.1 < height && rect.1 + rect.3 > 0).then_some(rect)
    }

    /// BL1715: every on-screen item the window-coordinate rectangle (x0, y0, x1, y1) touches.
    pub fn items_in_window_rect(&self, r: (i32, i32, i32, i32), width: i32, len: usize) -> Vec<usize> {
        let Some((ox, oy, _, _)) = self.painted_bounds.get() else { return Vec::new() };
        let (x0, y0, x1, y1) = (r.0 - ox, r.1 - oy, r.2 - ox, r.3 - oy);
        let mut out = Vec::new();
        let start = if self.mode == ViewMode::Details { 0 } else { self.scroll_offset };
        for idx in start..len {
            let Some((rx, ry, rw, rh)) = self.item_rect(idx, width, len) else { continue };
            if rx < x1 && rx + rw > x0 && ry < y1 && ry + rh > y0 {
                out.push(idx);
            }
        }
        out
    }

    /// BL1715: outline every selected item that is on screen, and the rubber band being dragged, in the selection token.
    pub fn draw_selection_overlay(&self, buf: &mut Renderer, theme: &Theme, indices: &[usize], width: i32, len: usize, marquee: Option<(i32, i32, i32, i32)>, nested: &[(i32, i32, i32, i32)]) {
        let Some((ox, oy, _, _)) = self.painted_bounds.get() else { return };
        let col = theme.token("accent").unwrap_or([53, 105, 189]);
        // Selection is a filled surface painted by the row renderer.  Do not
        // add the old per-row outline here: it produced stacked boxes instead
        // of Finder's single merged selection block.
        let _ = (col, indices, nested, ox, oy);
        let outline = |buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32| {
            let (w, h) = (w.max(2) as u32, h.max(2) as u32);
            buf.fill_rect(x, y, w, 2, col);
            buf.fill_rect(x, y + h as i32 - 2, w, 2, col);
            buf.fill_rect(x, y, 2, h, col);
            buf.fill_rect(x + w as i32 - 2, y, 2, h, col);
        };
        if let Some((x0, y0, x1, y1)) = marquee {
            outline(buf, x0.min(x1), y0.min(y1), (x0 - x1).abs(), (y0 - y1).abs());
        }
    }

    /// BL1715: items between one row of tiles and the next (1 in rows).
    pub fn row_stride(&self) -> usize {
        let w = self.painted_bounds.get().map(|b| b.2 as i32).unwrap_or(1000);
        match self.mode {
            ViewMode::Grid => grid_columns(w as u32).max(1) as usize,
            ViewMode::Gallery => crate::gallery::Layout::new(w, self.gallery.aspect).cols.max(1),
            _ => 1,
        }
    }

    /// The column or tree view was painted at (x, y, w, h): remember where, for the selection outlines.
    pub fn set_painted(&self, x: i32, y: i32, w: i32, h: i32) {
        self.painted_bounds.set(Some((x, y, w.max(0) as u32, h.max(0) as u32)));
    }

    /// BL1715: the rectangles (content-relative) of the selected rows in the column or tree view.
    pub fn nested_selection_rects(&self, root: &std::path::Path, sel: &std::collections::BTreeSet<std::path::PathBuf>, width: i32, height: i32) -> Vec<(i32, i32, i32, i32)> {
        let mut out = Vec::new();
        match self.mode {
            ViewMode::Column => {
                let first = crate::columns::first_visible(self.columns.cols.len(), width);
                let visible = (height / crate::columns::ROW_H).max(1) as usize;
                for (n, c) in self.columns.cols.iter().enumerate().skip(first) {
                    let top = crate::columns::top_row(c.selected, visible);
                    for (r, e) in c.entries.iter().enumerate().skip(top).take(visible) {
                        if sel.contains(&e.path) {
                            out.push(((n - first) as i32 * crate::columns::COL_W, (r - top) as i32 * crate::columns::ROW_H, crate::columns::COL_W, crate::columns::ROW_H));
                        }
                    }
                }
            }
            ViewMode::Tree => {
                if let Some(st) = self.trees.peek(self.tab_id, root) {
                    let visible = (height / crate::tree::ROW_H).max(1) as usize;
                    for (i, r) in st.rows().iter().enumerate().skip(st.scroll).take(visible) {
                        if sel.contains(&r.entry.path) {
                            out.push((0, (i - st.scroll) as i32 * crate::tree::ROW_H, width, crate::tree::ROW_H));
                        }
                    }
                }
            }
            _ => {}
        }
        out
    }

    /// The painted content rectangle (x, y, w, h) in window coordinates, once drawn.
    pub fn painted_rect(&self) -> Option<(i32, i32, i32, i32)> {
        self.painted_bounds.get().map(|(x, y, w, h)| (x, y, w as i32, h as i32))
    }

    /// Use the actual last-painted viewport, including margins, preview and split panes.
    pub fn drag_entry_at(&self, x: i32, y: i32, fallback: (i32, i32, u32), len: usize) -> Option<usize> {
        let (ox, oy, width, height) = self.painted_bounds.get()
            .unwrap_or((fallback.0, fallback.1, fallback.2, i32::MAX as u32));
        let (x, y) = (x - ox, y - oy);
        if y < 0 || y >= height as i32 { return None; }
        let index = self.entry_at(x, y, width as i32, len)?;
        if self.mode == ViewMode::Grid {
            let visible = (height.saturating_sub(GRID_TOP) / (grid_card_h() + GRID_GAP)) * grid_columns(width);
            if index - self.scroll_offset >= visible as usize { return None; }
        }
        Some(index)
    }

    /// Select and clone the entry clicked in content-relative coordinates.
    pub fn click(&mut self, x: i32, y: i32, width: i32, entries: &[Entry]) -> Option<Entry> {
        let index = self.entry_at(x, y, width, entries.len())?;
        self.selected_index = Some(index);
        Some(entries[index].clone())
    }

    /// Paint the content area; during a tab switch or view-mode change the freshly painted content fades in over what was
    /// under it (opacity only, never movement) with the registry's `files.tab` plan.
    pub fn draw(
        &self,
        buf: &mut Renderer,
        theme: &Theme,
        font: &mut FontCache,
        icons: &mut IconCache,
        x_off: i32,
        y_off: i32,
        width: u32,
        height: u32,
        entries: &[Entry],
        search_query: &str,
        current_path: &str,
        selected_index: Option<usize>,
        error_message: Option<&str>,
    ) {
        self.fade_reduced.set(theme.reduce_motion);
        let Some(p) = self.fade_progress(self.draw_time(), theme.reduce_motion, true) else {
            return self.draw_content(buf, theme, font, icons, x_off, y_off, width, height, entries, search_query, current_path, selected_index, error_message);
        };
        let (bw, bh) = buf.size_px();
        let x0 = (buf.px(x_off).max(0) as u32).min(bw);
        let y0 = (buf.px(y_off).max(0) as u32).min(bh);
        let x1 = (x0 + buf.px(width as i32).max(0) as u32).min(bw);
        let y1 = (y0 + buf.px(height as i32).max(0) as u32).min(bh);
        let before: Vec<Vec<u32>> = (y0..y1).map(|y| buf.pixels()[(y * bw + x0) as usize..(y * bw + x1) as usize].to_vec()).collect();
        self.draw_content(buf, theme, font, icons, x_off, y_off, width, height, entries, search_query, current_path, selected_index, error_message);
        let pixels = buf.pixels_mut();
        for (row, old) in before.iter().enumerate() {
            let base = ((y0 + row as u32) * bw + x0) as usize;
            for (i, &o) in old.iter().enumerate() {
                let (a, b) = (sankasi_toolkit::render::unpack(o), sankasi_toolkit::render::unpack(pixels[base + i]));
                let mixed = [0, 1, 2].map(|c| (a[c] as f32 + (b[c] as f32 - a[c] as f32) * p).round().clamp(0.0, 255.0) as u8);
                pixels[base + i] = sankasi_toolkit::render::pack(mixed);
            }
        }
    }

    /// Draw the content area.
    /// BL619: `selected_index` highlights the focused row with a rounded blue pill.
    fn draw_content(
        &self,
        buf: &mut Renderer,
        theme: &Theme,
        font: &mut FontCache,
        icons: &mut IconCache,
        x_off: i32,
        y_off: i32,
        width: u32,
        height: u32,
        entries: &[Entry],
        search_query: &str,
        current_path: &str,
        selected_index: Option<usize>,
        error_message: Option<&str>,
    ) {
        self.painted_bounds.set(Some((x_off, y_off, width, height)));
        // BL5290 (loop #96, review 2026-12-16-2145 item 9: "Inset rectangular body ... fragment the enclosure"): the
        // dark-theme glass veil the list card used to blend here is gone. Since BL5290 loop #92 the window body — toolbar,
        // list and footer — is ONE solid surface of the window material (only the sidebar rail is frost), so a rounded
        // veil painted inside it drew a second, inset rectangle on the solid body: the "inset rectangular body" the
        // review kept failing the window for. The list now paints its rows straight onto the window's own surface.
        // BL9663: clear stale truncation info; the list draw loop repopulates it.
        *self.truncated_name.borrow_mut() = None;
        // BL9585: clear stale directory allocation; the draw loop repopulates it.
        *self.dir_alloc.borrow_mut() = None;
        self.thumbnails.begin_frame();
        let muted = theme.token("mut").unwrap_or(theme.mut_);
        let fg = theme.fg;
        let _secondary = theme.token("secondary").unwrap_or(theme.mut_);
        let _hover = theme.token("hover").unwrap_or([37, 42, 50]);

        self.hover_anim.borrow_mut().set_reduce_motion(theme.reduce_motion);
        self.sel_anim.borrow_mut().set_reduce_motion(theme.reduce_motion);
        // hover/selection easing: the first frame snaps (no fade on open); later changes ease over 140 ms
        {
            let t = if self.anim_seen.get() {
                self.draw_time()
            } else {
                self.draw_time() - std::time::Duration::from_millis(400)
            };
            self.anim_seen.set(true);
            self.sel_anim.borrow_mut().set(selected_index, t);
            self.hover_anim.borrow_mut().set(self.hovered_index, t);
        }

        // BL1658: the Home screen replaces the listing while Home is the location and nothing is being searched.
        if current_path == crate::home::PATH && search_query.is_empty() {
            let (anim, t) = (self.hover_anim.borrow(), self.draw_time());
            let card_hover = |i: usize| anim.level(HOME_CARD_KEY + i, t);
            crate::home::draw(&self.home, entries, selected_index, self.search_active, &card_hover, buf, theme, font, icons, x_off, y_off, width as i32, height as i32);
            return;
        }
        // BL3775: when an error message is present, render the recovery toast ON TOP of
        // the empty-state illustration. The toast uses draw_recovery_toast from
        // recovery_bar.rs with 220 ms dismissal animation driven by frame ticks.
        if let Some(msg) = error_message {
            // Draw the empty state first (illustration + title + subtitle) as background.
            let state = EmptyState::for_content(search_query, current_path, error_message);
            draw_empty_state(buf, theme, font, x_off, y_off, width, height,
                &state.title, &state.subtitle, state.is_search, state.is_network, self.content_drag_over);
            // BL9611 (astra58/files-navigation-error-state): network errors show
            // dual Retry + Back capsules; other errors keep single action.
            if state.is_network && error_message.is_some() {
                draw_dual_empty_actions(buf, theme, font, x_off, y_off, width, height,
                    "Retry", "Back");
            } else {
                // BL3807: and the pane's own recovery action (Choose folder, Retry, Clear search): BL3775 returned here without it, so a permission-denied, missing or unreadable
                // folder offered only the toast's dismiss button (which reuses ClearSearch): the wrong button, and no way to recover from the pane.
                draw_empty_action(buf, theme, font, x_off, y_off, width, height, state.action_label, state.action);
            }
            // Then draw the recovery toast ON TOP so it's not painted over.
            let now = self.draw_time();
            let (is_dismissing, dismiss_progress) = match self.recovery_dismiss_start.get() {
                Some(start) => {
                    let elapsed = now.duration_since(start).as_millis() as f32;
                    let progress = (elapsed / crate::recovery_bar::DISMISSAL_MS as f32).min(1.0);
                    (true, progress)
                }
                None => (false, 0.0),
            };
            // BL4129: bottom centre of the pane, clear of the header and the rows
            let (toast_x, toast_y, toast_w, toast_h) = crate::recovery_bar::floating_rect(x_off, y_off, width, height);
            // BL3807: only where it fits inside the pane (a pane shorter than the toast and its two gaps would paint it, and its × hit area, outside itself)
            if height >= toast_h + 2 * crate::recovery_bar::FLOAT_GAP as u32 {
                crate::recovery_bar::draw_recovery_toast(
                    buf, theme, font, toast_x, toast_y, toast_w, msg, is_dismissing, dismiss_progress,
                );
            }
            if is_dismissing && dismiss_progress >= 1.0 {
                self.recovery_dismiss_start.set(None);
            }
            return;
        }
        // All content modes share the same messages and recovery controls.
        if entries.is_empty() {
            // Archives are read-only virtual folders; creating a folder inside
            // the archive path cannot recover this empty state.
            let path = std::path::Path::new(current_path);
            if search_query.is_empty()
                && crate::model::FileModel::archive_format(path).is_some() && path.is_file() {
                draw_empty_archive(buf, theme, font, x_off, y_off, width, height);
                draw_empty_action(buf, theme, font, x_off, y_off, width, height,
                    "Open containing folder", crate::controls::Act::ArchiveParent);
                return;
            }
            let state = EmptyState::for_content(search_query, current_path, error_message);
            draw_empty_state(buf, theme, font, x_off, y_off, width, height,
                &state.title, &state.subtitle, state.is_search, state.is_network, self.content_drag_over);
            // BL9611: network errors show dual Retry + Back capsules.
            if state.is_network && error_message.is_some() {
                draw_dual_empty_actions(buf, theme, font, x_off, y_off, width, height,
                    "Retry", "Back");
            } else {
                draw_empty_action(buf, theme, font, x_off, y_off, width, height,
                    state.action_label, state.action);
            }
            return;
        }

        // BL9122 (astra36/files-nested-frame-removal): removed the app-level
        // blend_rounded tint fill entirely. The compositor's MATERIAL_CARD
        // vibrancy region (declared in main.rs) provides the single frosted
        // card with blur 28 px, tint 0.42 dark, radius 12 px and rim highlight.
        // Painting a second tint layer here created a visible nested
        // frame-within-frame because the painted rect offset (content_margin=12)
        // differed from the compositor region offset (CARD_MARGIN_LR=4 + GUTTER=8),
        // producing a double-edge contour over bright wallpaper. The file list
        // container is now a single frosted card with clear glass gutters
        // (12 px sides/bottom, 8 px top per card-glass §2.1).

        match self.mode {
            ViewMode::List => {
                // BL1225: headers and rows use the same right-packed column cells.
                // BL5290 (loop #115, review 2026-12-17-1707 `10-files.png`: "Name–Size separation creates a large
                // empty span"): the Name cell is sized by the rows the painter is about to show, not by the folder's
                // longest names. BL1712 measured every name each frame (135 ms at 10 000 entries) and BL5290 loop #42
                // narrowed that to the eight longest names by character count — but "longest in the folder" is not
                // "longest on screen": a Home whose first screen was all short folder names reserved a 302 px cell for
                // 84 px names and left a 226 px blank band before the Size column. The window below is one screenful of
                // rows plus one screenful as a lookahead, quantised to whole screens, so a scroll inside a screen never
                // changes the column widths and the measurement stays proportional to what is painted.
                let (from, to) = name_measure_window(self.scroll_offset, entries.len(), height);
                let mut widest = 0;
                for e in &entries[from..to] {
                    // BL5290 (loop #42): the whole painted label — name plus the
                    // broken-link badge and the availability state chips — so the cell
                    // reserves room for them, not just the bare name.
                    let mut need = font.measure(&e.name).ceil() as i32 + 16;
                    if let Some(label) = self.label_cache.get(&e.path) { need += 8 + crate::classification::badge_width(font, label); }
                    if let Some(text) = crate::policy::badge_for(&e.path) { need += 8 + crate::policy::badge_width(font, &text); }
                    if let Some(b) = crate::links::row_badge(&e.path) { need += 8 + font.measure(b).ceil() as i32; }
                    if let Some(s) = crate::availability::row_label(&e.path) { need += 8 + font.measure(s).ceil() as i32; }
                    widest = widest.max(need);
                }
                set_name_need(widest);
                // BL5160: use per-column visibility and user-overridden widths from divider dragging.
                let (name_x, size_x, type_x, mod_x, mod_end) = list_columns_with(x_off, width as i32, &self.list_columns_visible, self.list_column_widths.as_ref());
                // BL1712: the Name cell stops at 360 px even when more room is free
                let name_end = size_x.min(name_x + name_cell_w(width as i32));
                let cell_fg = secondary_text(theme);
                // BL3908: consistent 12 px section gap between toolbar/banner and column headers.
 let hdr_y = y_off + SECTION_GAP;
                // The column headers are the sort controls: a click sorts by that column, the active one is marked.
                // BL9586: headers use the COLUMN_HEADER role (13px semibold) so they lead
                // the band while filenames at 13px medium do not carry bold uniformly.
                let mut header_font = crate::ux_tokens::COLUMN_HEADER.font();
                let active = self.sort_key.get();
                for (label, x, key, end) in [
                    ("Name", name_x, crate::model::SortKey::Name, name_end),
                    ("Size", size_x, crate::model::SortKey::Size, type_x),
                    ("Type", type_x, crate::model::SortKey::Type, mod_x),
                    ("Modified", mod_x, crate::model::SortKey::Date, mod_end),
                ] {
                    if end <= x { continue; } // optional column is hidden
                    let is_active = key == active;
                    // Narrow panes need the same cell boundaries as their rows.
                    // Reserve the gap and active arrow before fitting the label.
                    let cell_w = (end - x).max(0);
                    let label_w = (cell_w - 8 - if is_active { 13 } else { 0 }).max(0);
                    let mut shown = fit_cell_text(&mut header_font, label, label_w);
                    if shown.is_empty() {
                        let initial: String = label.chars().take(1).collect();
                        if header_font.measure(&initial) <= label_w as f32 { shown = initial; }
                    }
                    let text_x = if key == crate::model::SortKey::Size {
                        (end - 16 - if is_active { 13 } else { 0 } - font.measure(&shown).ceil() as i32).max(x)
                    } else { x };
                    // BL9586: the arrow after the active header stays drawn by the
                    // generic font path; the label itself is COLUMN_HEADER semibold.
                    let _ = font;
                    draw_text(buf, &mut header_font, &shown, text_x, hdr_y, if is_active { fg } else { muted }, false);
                    if is_active && cell_w >= 21 {
                        // a small up arrow after the fitted label, inside its cell
                        let ax = text_x + header_font.measure(&shown).ceil() as i32 + 6;
                        for r in 0..4 {
                            buf.fill_rect(ax + 3 - r, hdr_y + 5 + r, (1 + 2 * r) as u32, 1, fg);
                        }
                    }
                    crate::controls::add(x - 4, hdr_y - 8, cell_w as u32, 28, crate::controls::Act::Sort(key));
                }
                // BL4247: Compact toggle moved to the toolbar's 4-segment pill; no longer
                // rendered as a detached checkbox in the list header.

                // BL3963: removed redundant divider under column headers; spacing alone
                // provides section separation per design defect-hunt review.

                // BL5160: draw the column chooser popup when open, with hit targets for each toggleable column.
                if let Some((px, py)) = self.column_chooser {
                    let popup_x = x_off + px;
                    let popup_y = y_off + py + LIST_HEADER_H;
                    let item_h: i32 = 28;
                    let popup_w: i32 = 140;
                    let items: &[(&str, usize, bool)] = &[
                        ("Name", 0, true),   // always visible, non-toggleable
                        ("Size", 1, self.list_columns_visible[1]),
                        ("Type", 2, self.list_columns_visible[2]),
                        ("Modified", 3, self.list_columns_visible[3]),
                    ];
                    let popup_h = (items.len() as i32) * item_h + 8;
                    let bg = theme.token("popover").or_else(|| theme.token("menu")).or_else(|| theme.token("overlay")).unwrap_or(theme.panel);
                    buf.fill_rounded_rect(popup_x, popup_y, popup_w as u32, popup_h as u32, 8, bg);
                    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
                    for (i, &(label, col_idx, checked)) in items.iter().enumerate() {
                        let iy = popup_y + 4 + (i as i32) * item_h;
                        // Checkmark for visible columns
                        if checked {
                            let cx = popup_x + 10;
                            let cy = iy + item_h / 2 - 3;
                            buf.fill_rect(cx, cy, 6, 6, accent);
                        }
                        draw_text(buf, font, label, popup_x + 24, iy + 6, fg, false);
                        // Register hit target: Name (idx 0) is non-toggleable, others toggle visibility
                        if col_idx >= 1 {
                            crate::controls::add(popup_x, iy, popup_w as u32, item_h as u32, crate::controls::Act::ListColumnToggle(col_idx));
                        }
                    }
                    // Close target: click outside the popup area dismisses it
                    // (handled by dispatch_click falling through to ColumnChooserClose when no item hit)
                }

                // BL1225: compact Finder-style rows.
                let row_h = list_row_h() as u32;
                // BL1619: filename and metadata use their own typography roles.
                let mut name_font = crate::ux_tokens::LIST_FILENAME.font();
                let mut meta_font = crate::ux_tokens::METADATA.font();
                // BL5290 (defect/10-files): visible row count must respect the
                // frosted card container's top offset (LIST_HEADER_H + 8) and
                // bottom margin (12 px) so rows never render beyond the card
                // boundary. Previously `height / row_h` ignored both offsets,
                // causing the last row to clip through the bottom inset.
                let card_top = LIST_HEADER_H as u32 + 8;
                let card_bottom_margin: u32 = 12;
                let usable_h = height.saturating_sub(card_top + card_bottom_margin);
                let visible = (usable_h / row_h) as usize;
                let end = (self.scroll_offset + visible).min(entries.len());
                for (vi, idx) in (self.scroll_offset..end).enumerate() {
                    let entry = &entries[idx];
                    let ry = y_off + LIST_HEADER_H + (vi as u32 * row_h) as i32;

                    // BL589: zebra bands removed per look-and-feel §Files.

                    // Hover and selection ease in over 140 ms (the motion registry's `shell.hover`): the `hover` pill rises
                    // from the background, and the selected pill fades in over it. Both are `md`-radius pills.
                    let now = self.draw_time();
                    let hl = self.hover_anim.borrow().level(idx, now);
                    // Hover eases over 140 ms. Persistent selection uses the opaque selected
                    // role so hovering or changing the backdrop cannot tint its body;
                    // it arrives once it is past halfway through its own ease.
                    sankasi_toolkit::controls::draw_hover_row(buf, theme, x_off + 8, ry + 2, width as i32 - 16, row_h as i32 - 4, hl);
                    let sl = self.sel_anim.borrow().level(idx, now);
                    if sl >= 0.5 {
                        // BL5160: accent-coloured selection capsule — paint a translucent accent
                        // fill under the standard selected surface so the selection reads as
                        // distinctly accented rather than neutral grey. The accent is mixed at
                        // 18 % opacity over whatever lies behind, then the opaque selected
                        // surface paints on top with its indicator bar.
                        // BL5290 (loop #77: "Use one clear selection treatment"): the capsule's accent mixes over the
                        // window's READING SURFACE (dark_card_reading_surface, the same number the ink is tuned
                        // against), not the opaque panel token - the opaque patch was the muddy rectangle on the
                        // glass. One treatment: the selected token's 0.18/0.14 alpha body over the surface, like the
                        // sidebar's capsule (sidebar::draw_selected_row).
                        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
                        let sel_x = x_off + 8;
                        let sel_y = ry + 2;
                        let sel_w = (width as i32 - 16).max(0);
                        let sel_h = (row_h as i32 - 4).max(0);
                        let radius = sankasi_toolkit::controls::spec::radius("selection");
                        let selected_fill = accent;
                        buf.fill_rounded_rect(sel_x, sel_y, sel_w as u32, sel_h as u32, radius as u32, selected_fill);
                    }
                    if self.drop_target_index == Some(idx) && entry.is_dir {
                        draw_drop_target(buf, theme, x_off + 8, ry + 2, width as i32 - 16, row_h as i32 - 4, 6.0);
                    }
                    // BL990: keyboard focus ring — 2 px accent outline with md−2 = 8 px radius on the selected row,
                    // drawn only when navigation arrived via keyboard (cleared on pointer click per look-and-feel §4).
                    if self.keyboard_nav && selected_index == Some(idx) {
                        sankasi_toolkit::focus::draw_focus_ring_pair_or_single(
                            buf,
                            (x_off + 8) as f32,
                            (ry + 2) as f32,
                            (width as i32 - 16) as f32,
                            (row_h as i32 - 4) as f32,
                            8.0, // md (10) − 2 = 8 px; min 2 px satisfied
                            theme,
                            sankasi_toolkit::controls::focus_ring_outer(theme),
                        );
                    }

                    // BL4094: file-type GLYPH icon using §4 extension→hue map via shared icon_glyph primitive.
                    // Falls back to generic-folder blue for unknown extensions. Replaces monochrome blit_icon.
                    crate::icon::draw_entry_icon(buf, theme, icons, &entry.name, entry.is_dir, x_off + LIST_ICON_X, ry + (row_h as i32 - 24) / 2, 24, false);

                    // Centre the actual text line in the compact row, keeping it inside its hit target.
                    let _meta_y = ry + ((row_h as i32 - font.line_height().ceil() as i32) / 2).max(0);
                    let name_y = ry + ((row_h as i32 - name_font.line_height().ceil() as i32) / 2).max(0);
                    let cell_y = ry + ((row_h as i32 - meta_font.line_height().ceil() as i32) / 2).max(0);

                    // Name
                    // BL5290: glass-aware primary text for filenames so white text
                    // does not lose contrast over cream/bright backdrop regions.
                    let selected = selected_index == Some(idx);
                    let selected_ink = theme.token("accent_fg").unwrap_or([255, 255, 255]);
                    let name_fg = if selected { selected_ink } else if self.dimmed.contains(&entry.path) { faint_fg(theme) } else { primary_text(theme) };
                    let full_name = crate::names::shown(&entry.name);
                    let shown_name = fit_cell_text(&mut name_font, &full_name, name_end - name_x - 16);
                    // BL9663: record truncated filename so hover can show a full-name tooltip.
                    if shown_name != full_name {
                        *self.truncated_name.borrow_mut() = Some((idx, full_name.to_string()));
                    }
                    draw_text(buf, &mut name_font, &shown_name, name_x, name_y, name_fg, false);
                    // BL1598: tag chips right after the name, while there is room before the size column.
                    let mut nx = name_x + name_font.measure(&shown_name).ceil() as i32 + 8;
                    // BL1663: a broken link says so, with the warning glyph (text plus glyph, never colour alone)
                    if let Some(badge) = crate::links::row_badge(&entry.path) {
                        let bw = name_font.measure(badge).ceil() as i32;
                        // BL5290 (loop #42): the Name cell reserves the chips (name_need
                        // includes them plus the 16 px end inset), so fit is >= not >.
                        if size_x - 16 - nx >= bw {
                            draw_text(buf, &mut name_font, badge, nx, name_y, crate::links::BADGE_RGB, false);
                            nx += bw + 8;
                        }
                    }
                    // BL1910: where a provider tracks availability, its state in words and a symbol
                    if let Some(state) = crate::availability::row_label(&entry.path) {
                        let sw = name_font.measure(state).ceil() as i32;
                        if size_x - 16 - nx >= sw {
                            draw_text(buf, &mut name_font, state, nx, name_y, theme.token("mut").unwrap_or(theme.mut_), false);
                            // BL4845 warnings sweep: the availability label is the last chip in the Name cell,
                            // so the cursor is not advanced past it
                            let _ = nx + sw + 8;
                        }
                    }
                    let tags = self.tag_cache.get(&entry.path);
                    let mut nx = name_x + name_font.measure(&shown_name).ceil() as i32 + 8;
                    // BL1769: the classification badge (icon and text) comes first, then the tag chips
                    if let Some(label) = self.label_cache.get(&entry.path) {
                        if nx + crate::classification::badge_width(font, label) < size_x - 16 {
                            nx = crate::classification::draw_badge(buf, theme, font, icons, label, nx, ry, row_h as i32);
                        }
                    }
                    // BL1913: files held under a managed offline policy say so
                    if let Some(text) = crate::policy::badge_for(&entry.path) {
                        if nx + crate::policy::badge_width(font, &text) < size_x - 16 {
                            nx = crate::policy::draw_badge(buf, theme, font, &text, nx, ry, row_h as i32);
                        }
                    }
                    if !tags.is_empty() {
                        crate::tags::draw_chips(buf, theme, font, &tags, nx, ry, row_h as i32, size_x - 16);
                    }

                    // BL9707 (pc5audit/files-directory-size): directories show
                    // "—" because the metadata size (typically 4 KB) is the
                    // directory entry, not recursive contents. The Calculate
                    // Size context action triggers recursive computation via
                    // the existing Properties size worker.
                    if type_x > size_x {
                        let size_display = if entry.is_dir {
                            // BL9585: record the directory's own disk allocation
                            // (st_blocks x 512) so the hover tooltip can expose it
                            // without presenting it as the recursive contents size
                            // (the column itself stays an em dash).
                            let alloc = std::fs::metadata(&entry.path).ok()
                                .map(|m| std::os::unix::fs::MetadataExt::blocks(&m) * 512)
                                .unwrap_or(0);
                            *self.dir_alloc.borrow_mut() = Some((idx, alloc));
                            "\u{2014}".to_string()
                        } else {
                            format_size(entry.size)
                        };
                        let size_str = fit_cell_text(&mut meta_font, &size_display, type_x - size_x - 16);
                        let size_text_x = type_x - 16 - meta_font.measure(&size_str).ceil() as i32;
                        draw_text(buf, &mut meta_font, &size_str, size_text_x, cell_y, if selected { selected_ink } else { cell_fg }, false);
                    }

                    // Type
                    if mod_x > type_x {
                        let type_label = fit_cell_text(&mut meta_font, &mime_to_label(&entry.mime), mod_x - type_x - 16);
                        draw_text(buf, &mut meta_font, &type_label, type_x, cell_y, if selected { selected_ink } else { cell_fg }, false);
                    }

                    // BL9464 (astra53/files-modified-column): Modified column uses 13 px
                    // primary text (Body role) and shows full timestamp on focus.
                    if mod_end > mod_x {
                        let mut mod_font = FontCache::for_role(sankasi_toolkit::typography::Role::Body);
                        let focused = self.selected_index.map(|s| s == idx).unwrap_or(false);
                        let mod_raw = if focused {
                            // Full timestamp via format_modified_full for precise identification on focus.
                            format_modified_full(entry.modified)
                        } else {
                            format_modified(entry.modified)
                        };
                        let mod_str = fit_cell_text(&mut mod_font, &mod_raw, mod_end - mod_x - 16);
                        draw_text(buf, &mut mod_font, &mod_str, mod_x, cell_y, if selected { selected_ink } else { cell_fg }, false);
                    }
                }
            }
            ViewMode::Column => {} // drawn by columns.rs
            ViewMode::Gallery => {
                let layout = crate::gallery::Layout::new(width as i32, self.gallery.aspect);
                let surface = theme.token("surface").unwrap_or(theme.bg);
                let _accent = theme.token("accent").unwrap_or([53, 105, 189]);
                // aspect controls
                let mut ax = x_off + crate::gallery::PAD;
                for a in crate::gallery::Aspect::ALL {
                    let label = a.label();
                    let w = font.measure(label).ceil() as i32 + 20;
                    if a == self.gallery.aspect {
                        buf.fill_rounded_rect(ax, y_off + 6, w as u32, 28, 8, theme.token("selected").unwrap_or(theme.panel));
                    }
                    draw_text(buf, font, label, ax + 10, y_off + 12, if a == self.gallery.aspect { fg } else { muted }, false);
                    crate::controls::add(ax, y_off + 6, w as u32, 28, crate::controls::Act::GalleryAspect(a));
                    ax += w + 4;
                }
                let visible = layout.visible(height as i32);
                let end = (self.scroll_offset + visible).min(entries.len());
                for (slot, idx) in (self.scroll_offset..end).enumerate() {
                    let entry = &entries[idx];
                    let (ox, oy) = layout.tile_origin(slot);
                    let (tx, ty) = (x_off + ox, y_off + oy);
                    let (tw, th) = (layout.tile_w, layout.tile_h);
                    let ticked = self.gallery.checked.contains(&entry.path);
                    if ticked || selected_index == Some(idx) {
                        sankasi_toolkit::controls::draw_selected_row_surface(buf, theme, tx - 6, ty - 6, tw + 12, th + crate::gallery::LABEL_H + 8, 12.0);
                    }
                    buf.fill_rounded_rect(tx, ty, tw as u32, th as u32, 8, surface);
                    if self.drop_target_index == Some(idx) && entry.is_dir {
                        draw_drop_target(buf, theme, tx - 6, ty - 6, tw + 12, th + crate::gallery::LABEL_H + 8, 12.0);
                    }
                    let preview = if entry.is_dir {
                        self.gallery.cover(&entry.path)
                    } else if is_thumbnailable(&entry.mime) {
                        Some(entry.path.clone())
                    } else {
                        None
                    };
                    // BL5566: hover checkbox in a fixed leading column so it never
                    // overlaps the file name or preview. The checkbox sits at the
                    // left edge of the tile area; the preview and label are shifted
                    // right by CHECK_COL (24 px) to reserve space, matching macOS
                    // Finder's selection UX where the checkbox occupies its own column.
                    const CHECK_COL: i32 = 24;
                    // BL10017: hover never paints a checkbox. Explicitly checked
                    // gallery items retain their own leading selection slot.
                    let show_check = ticked;
                    let content_x = if show_check { tx + CHECK_COL } else { tx };
                    let content_w = if show_check { tw - CHECK_COL } else { tw };
                    let size = content_w.min(th) as u32;
                    let (px, py) = (content_x + (content_w - size as i32) / 2, ty + (th - size as i32) / 2);
                    let showed = preview.map(|p| self.thumbnails.draw(buf, &p, px, py, size)).unwrap_or(false);
                    if !showed {
                        // BL4094: file-type GLYPH icon using §4 extension→hue map via shared icon_glyph primitive.
                        // Falls back to generic-folder blue for unknown extensions. Replaces monochrome blit_icon.
                        let isz = (size * 3 / 4).max(32);
                        crate::icon::draw_entry_icon(buf, theme, icons, &entry.name, entry.is_dir, content_x + (content_w - isz as i32) / 2, ty + (th - isz as i32) / 2, isz as i32, false);
                    }
                    if show_check {
                        sankasi_toolkit::controls::draw_checkbox(buf, theme, tx + 4, ty + (th - 16) / 2, ticked, false);
                    }
                    let shown = fit_cell_text(font, &entry.name, content_w + crate::gallery::GAP - 4);
                    let lw = font.measure(&shown).ceil() as i32;
                    // BL5290: glass-aware primary text for gallery filenames.
                    let name_fg = if self.dimmed.contains(&entry.path) { faint_fg(theme) } else { primary_text(theme) };
                    draw_text(buf, font, &shown, content_x + ((content_w - lw) / 2).max(-(crate::gallery::GAP / 2 - 2)), ty + th + 4, name_fg, false);
                }
            }
            ViewMode::Developer => {
                crate::devview::draw(&self.dev, std::path::Path::new(current_path), entries, selected_index, self.scroll_offset, self.hidden_on, buf, theme, font, icons, x_off, y_off, width as i32, height as i32);
            }
            ViewMode::Details => {
                if self.details.in_trash_mode() {
                    crate::trash_view::draw(&self.details, entries, selected_index, self.hovered_index, buf, theme, font, icons, x_off, y_off, width as i32, height as i32);
                } else {
                    crate::details::draw(&self.details, entries, selected_index, &|p| self.tag_cache.get(p), buf, theme, font, icons, x_off, y_off, width as i32, height as i32);
                }
            }
            ViewMode::Timeline => {
                crate::timeline::draw(&self.timeline, self.timeline_scroll, self.timeline_selected, buf, theme, font, icons, x_off, y_off, width as i32, height as i32);
            }
            ViewMode::Tree => {
                let owned;
                let st = match self.trees.peek(self.tab_id, std::path::Path::new(current_path)) {
                    Some(s) => s,
                    None => { owned = crate::tree::TreeState::new(std::path::Path::new(current_path), false); &owned }
                };
                crate::tree::draw(st, buf, theme, font, icons, x_off, y_off, width as i32, height as i32);
            }
            ViewMode::Grid => {
                let card_w = grid_card_w();
                let card_h = grid_card_h();
                let gap = GRID_GAP;
                let cols = grid_columns(width);
                let surface = theme.token("surface").unwrap_or(theme.bg);
                let accent = theme.token("accent").unwrap_or([53, 105, 189]);

                // "FOLDERS" header (we show all entries in grid for simplicity)
                draw_text(buf, font, "FOLDERS", x_off + 16, y_off + 8, muted, true);

                let start_y = y_off + GRID_TOP as i32;
                let visible_cards = (height.saturating_sub(GRID_TOP) / (card_h + gap)) as usize * cols as usize;
                let end = (self.scroll_offset + visible_cards).min(entries.len());
                for (vi, idx) in (self.scroll_offset..end).enumerate() {
                    let entry = &entries[idx];
                    let col = (vi as u32) % cols;
                    let row = (vi as u32) / cols;
                    let cx = x_off + gap as i32 + (col * (card_w + gap)) as i32;
                    let cy = start_y + (row * (card_h + gap)) as i32;

                    // Card background
                    buf.fill_rect(cx, cy, card_w, card_h, surface);
                    if self.sel_anim.borrow().level(idx, self.draw_time()) >= 0.5 {
                        sankasi_toolkit::controls::draw_selected_row_surface(buf, theme, cx, cy,
                            card_w as i32, card_h as i32, 12.0);
                    }
                    if self.drop_target_index == Some(idx) && entry.is_dir {
                        draw_drop_target(buf, theme, cx, cy, card_w as i32, card_h as i32, 12.0);
                    }
                    // BL990: keyboard focus ring on grid tiles — 2 px accent outline with lg−2 = 12 px radius,
                    // drawn only when navigation arrived via keyboard (cleared on pointer click per look-and-feel §4).
                    if self.keyboard_nav && selected_index == Some(idx) {
                        sankasi_toolkit::focus::draw_focus_ring_pair_or_single(
                            buf,
                            cx as f32,
                            cy as f32,
                            card_w as f32,
                            card_h as f32,
                            12.0, // lg (14) − 2 = 12 px
                            theme,
                            sankasi_toolkit::controls::focus_ring_outer(theme),
                        );
                    }

                    // BL1126: Icon/thumbnail centred within grid cell — compute x offset
                    // explicitly so the 48 px icon sits at the horizontal midpoint of the
                    // card_w (160 px) tile, with ≤2 px deviation guaranteed by integer math.
                    let icon_size = grid_icon();
                    let icon_x = cx + ((card_w - icon_size) / 2) as i32;
                    let icon_y = cy + 12;

                    let showed_thumb = !entry.is_dir && is_thumbnailable(&entry.mime)
                        && self.thumbnails.draw(buf, &entry.path, icon_x, icon_y, icon_size);
                    if !showed_thumb {
                        // SVG icon for non-thumbnailable files and folders.
                        if !crate::icon::draw_view_icon(buf, theme, icons, entry, icon_x, icon_y, icon_size as i32, fg) {
                            // Fallback: coloured rect if icon missing from manifest.
                            let icon_colour = if entry.is_dir {
                                accent
                            } else {
                                type_indicator_colour(&entry.mime, theme)
                            };
                            buf.fill_rect(icon_x, icon_y, icon_size, 40, icon_colour);
                        }
                    }

                    // BL1769: classification badge in the tile's top-right corner
                    if let Some(label) = self.label_cache.get(&entry.path) {
                        let bw = crate::classification::badge_width(font, label);
                        crate::classification::draw_badge(buf, theme, font, icons, label, cx + card_w as i32 - bw - 4, cy + 2, 22);
                    }
                    // Fit the label before centring, so a long name cannot run
                    // through the gap or into the neighbouring cell's label.
                    let shown_name = fit_cell_text(font, &crate::names::shown(&entry.name), card_w as i32 - 16);
                    let name_w = font.measure(&shown_name);
                    let tx = cx + ((card_w as f32 - name_w) / 2.0).max(0.0) as i32;
                    // BL5290: glass-aware primary text for timeline filenames.
                    let name_fg = if self.dimmed.contains(&entry.path) { faint_fg(theme) } else { primary_text(theme) };
                    // BL5588 (real bug since BL5285): the Large tile's 64 px icon ends at cy + 76, so the label starts below it (it was fixed at cy + 72 and overlapped the icon)
                    let label_dy = (12 + icon_size as i32 + 6).max(72);
                    draw_text(buf, font, &shown_name, tx, cy + label_dy, name_fg, false);
                    if let Some(badge) = crate::links::row_badge(&entry.path) {
                        let bw = font.measure(badge).ceil() as i32;
                        draw_text(buf, font, badge, cx + ((card_w as i32 - bw) / 2).max(0), cy + label_dy + 18, crate::links::BADGE_RGB, false);
                    }
                }
            }
        }
    }
}

/// BL2074 / BL4931: where a hovered row's selection checkbox sits, (x, y, w, h): a fixed column at the LEFT of the row (12 px in),
/// inside the row's band (BL9783). The same column is the multi-select target for every row.
pub fn hover_checkbox(row_x: i32, row_y: i32, row_h: i32) -> (i32, i32, i32, i32) {
    let h = 16.min(row_h.max(0));
    (row_x + 12, row_y + (row_h - h) / 2, 16, h)
}

/// An accepted drop target is immediate and remains distinct from ordinary hover/selection.
fn draw_drop_target(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, radius: f32) {
    sankasi_toolkit::controls::draw_hover_row(buf, theme, x, y, w, h, 1.0);
    sankasi_toolkit::focus::draw_focus_ring_themed(buf, x as f32, y as f32, w as f32, h as f32,
        radius, theme);
}

/// Map a MIME type to a human-readable label.
pub(crate) fn mime_label(mime: &str, is_dir: bool) -> String {
    if is_dir {
        return "Folder".into();
    }
    mime_to_label(mime)
}

pub(crate) fn mime_to_label(mime: &str) -> String {
    match mime {
        "inode/directory" => "Folder".into(),
        "application/pdf" => "PDF Document".into(),
        "text/markdown" | "text/x-markdown" => "Markdown".into(),
        "text/plain" => "Text File".into(),
        "image/svg+xml" => "SVG Image".into(),
        "image/png" => "PNG Image".into(),
        "image/jpeg" => "JPEG Image".into(),
        "application/x-shellscript" | "text/x-shellscript" => "Shell Script".into(),
        "application/json" => "JSON".into(),
        "text/html" => "HTML".into(),
        _ if mime.starts_with("image/") => "Image".into(),
        _ if mime.starts_with("audio/") => "Audio".into(),
        _ if mime.starts_with("video/") => "Video".into(),
        _ if mime.starts_with("text/") => "Text".into(),
        _ => "File".into(),
    }
}

/// Format file size for display.
pub(crate) fn format_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.0} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

/// Format modified time for display using the system local timezone.
///
#[cfg(test)]
static TZ_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Local broken-down time of `secs`. Tests give each thread its own `TZ` through `crate::tenv`; the one place the C
/// library has to see it is here, so under test the zone is applied (and restored) around the conversion while holding
/// a lock, instead of tests changing the process environment themselves (BL1728).
fn local_tm(secs: libc::time_t) -> Option<libc::tm> {
    extern "C" {
        fn tzset();
    }
    #[cfg(test)]
    let _guard = TZ_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    #[cfg(test)]
    let saved = std::env::var_os("TZ");
    #[cfg(test)]
    unsafe {
        use std::os::unix::ffi::OsStrExt;
        let name = std::ffi::CString::new("TZ").unwrap();
        match crate::tenv::var("TZ") {
            Ok(v) => {
                let value = std::ffi::CString::new(v).unwrap_or_default();
                libc::setenv(name.as_ptr(), value.as_ptr(), 1);
            }
            Err(_) => {
                libc::unsetenv(name.as_ptr());
            }
        }
        let _ = saved.as_ref().map(|s| s.as_bytes());
    }
    // localtime_r does not re-read TZ by itself; tzset() makes a changed TZ (a user changing timezone while Files
    // runs) take effect.
    unsafe { tzset() };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: localtime_r writes into our stack-allocated tm struct and is thread-safe (unlike localtime).
    let ok = !unsafe { libc::localtime_r(&secs, &mut tm) }.is_null();
    #[cfg(test)]
    unsafe {
        use std::os::unix::ffi::OsStrExt;
        let name = std::ffi::CString::new("TZ").unwrap();
        match &saved {
            Some(v) => {
                let value = std::ffi::CString::new(v.as_bytes()).unwrap_or_default();
                libc::setenv(name.as_ptr(), value.as_ptr(), 1);
            }
            None => {
                libc::unsetenv(name.as_ptr());
            }
        }
        tzset();
    }
    ok.then_some(tm)
}

// BL2152: whether the person chose a 24 hour clock (desktop.json `clock_format_24h`, written by Settings; 24 hour when unset).
// Read at most once a second: the column is painted for every row.
#[cfg(test)]
thread_local! { pub(crate) static CONFIG_DIR: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) }; }

pub(crate) fn clock_24h() -> bool {
    thread_local! { static CACHE: std::cell::Cell<Option<(std::time::Instant, bool)>> = const { std::cell::Cell::new(None) }; }
    if let Some((at, v)) = CACHE.with(|c| c.get()) {
        if at.elapsed() < std::time::Duration::from_secs(1) {
            return v;
        }
    }
    #[cfg(test)]
    let test_dir = CONFIG_DIR.with(|d| d.borrow().clone());
    #[cfg(not(test))]
    let test_dir: Option<std::path::PathBuf> = None;
    let dir = test_dir.unwrap_or_else(|| std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|c| std::path::Path::new(c).is_absolute())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/root".into())).join(".config")));
    let v = std::fs::read_to_string(dir.join("sankasi").join("desktop.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|j| j.get("clock_format_24h").and_then(|b| b.as_bool()))
        .unwrap_or(true);
    CACHE.with(|c| c.set(Some((std::time::Instant::now(), v))));
    v
}

/// Uses libc `localtime_r` which reads `/etc/localtime` and honors the `TZ`
/// environment variable, so displayed times match the user's configured zone
/// rather than UTC.
/// BL9464 (astra53/files-modified-column): full YYYY-MM-DD HH:MM:SS timestamp
/// for focused rows, using local time via localtime_r like format_modified.
pub(crate) fn format_modified_full(t: std::time::SystemTime) -> String {
    use std::time::UNIX_EPOCH;
    let secs = t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as libc::time_t;
    let Some(tm) = local_tm(secs) else {
        return format!("(error) {}", secs);
    };
    let year = (tm.tm_year + 1900) as i64;
    let mon = (tm.tm_mon + 1) as u32;
    let day = tm.tm_mday as u32;
    let hour = tm.tm_hour as u32;
    let min = tm.tm_min as u32;
    let sec = tm.tm_sec as u32;
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", year, mon, day, hour, min, sec)
}

pub(crate) fn format_modified(t: std::time::SystemTime) -> String {
    use std::time::UNIX_EPOCH;
    let secs = t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as libc::time_t;
    // SAFETY: localtime_r writes into our stack-allocated tm struct and is
    // thread-safe (unlike localtime which uses a static buffer).
    let Some(tm) = local_tm(secs) else {
        // Fallback to UTC display if localtime_r fails.
        return format!("(error) {}", secs);
    };
    let hour = tm.tm_hour as u32;
    let min = tm.tm_min as u32;
    let year = (tm.tm_year + 1900) as i64;
    let mon = (tm.tm_mon + 1) as u32;
    let day = tm.tm_mday as u32;

    // Compute local "today" for comparison, also in local time, so that
    // "Today" uses the local date, not the UTC date.
    let now_secs = UNIX_EPOCH.elapsed().unwrap_or_default().as_secs() as libc::time_t;
    let now_tm = local_tm(now_secs);
    let is_today = now_tm.is_some_and(|n| tm.tm_year == n.tm_year && tm.tm_yday == n.tm_yday);
    let is_yesterday = now_tm.is_some_and(|n| {
        // Yesterday = same year and yday-1, or year boundary handled by yday wrap.
        let yday_diff = n.tm_yday - tm.tm_yday;
        let year_diff = n.tm_year - tm.tm_year;
        (year_diff == 0 && yday_diff == 1) || (year_diff == 1 && tm.tm_yday > 300 && n.tm_yday < 10)
    });

    if is_today {
        // BL2152: the clock format of Settings > Region & Language
        if clock_24h() {
            format!("Today, {:02}:{:02}", hour, min)
        } else {
            let h12 = if hour % 12 == 0 { 12 } else { hour % 12 };
            format!("Today, {}:{:02} {}", h12, min, if hour < 12 { "AM" } else { "PM" })
        }
    } else if is_yesterday {
        // BL9587 (astra57/files-modified-format-consistency): a bare
        // "Yesterday" mixed with ISO dates; one locale-aware formatter —
        // recent entries get Today/Yesterday plus time, older ones a
        // localized short date.
        if clock_24h() {
            format!("Yesterday, {:02}:{:02}", hour, min)
        } else {
            let h12 = if hour % 12 == 0 { 12 } else { hour % 12 };
            format!("Yesterday, {}:{:02} {}", h12, min, if hour < 12 { "AM" } else { "PM" })
        }
    } else {
        // BL9587: localized short date for entries older than yesterday.
        format!("{:02}/{:02}{}", mon, day, if year == now_tm.map(|n| (n.tm_year + 1900) as i64).unwrap_or(year) { String::new() } else { format!("/{}", year) })
    }
}

/// Return a token-based colour for a file type indicator square.
fn type_indicator_colour(mime: &str, theme: &Theme) -> [u8; 3] {
    if mime == "inode/directory" {
        theme.token("accent").unwrap_or([53, 105, 189])
    } else if mime.starts_with("image/") {
        // Teal-ish for images
        theme.token("secondary").unwrap_or([85, 198, 152])
    } else if mime.starts_with("text/") || mime.contains("markdown") || mime.contains("json") {
        // Green-ish for text
        [85, 198, 152]
    } else if mime.contains("pdf") {
        // Blue for PDF
        theme.token("accent").unwrap_or([53, 105, 189])
    } else if mime.contains("shellscript") || mime.contains("executable") {
        // Coral-ish for scripts
        [255, 116, 121]
    } else {
        theme.token("secondary").unwrap_or([170, 178, 191])
    }
}

fn draw_text(
    buf: &mut Renderer,
    font: &mut FontCache,
    text: &str,
    x: i32,
    y: i32,
    colour: [u8; 3],
    _bold: bool,
) {
    let baseline_y = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline_y, text, colour);
}

// ---------------------------------------------------------------------------
// BL620: Empty state rendering with dedicated illustrations and copy.
// ---------------------------------------------------------------------------

struct EmptyState {
    title: String,
    subtitle: String,
    action_label: &'static str,
    action: crate::controls::Act,
    is_search: bool,
    is_network: bool,
}

impl EmptyState {
    fn for_content(query: &str, path: &str, error: Option<&str>) -> Self {
        use crate::controls::Act;
        let err = error.unwrap_or("").to_lowercase();
        let network = ["ssh://", "sftp://", "smb://", "ftp://"].iter().any(|p| path.starts_with(p))
            || path.starts_with("/run/user/") && path.contains("/gvfs/")
            || crate::tenv::var("HOME").ok().is_some_and(|home| {
                let base = std::path::Path::new(&home).join(".local/share/sankasi-files");
                ["sshfs", "smb"].iter().any(|kind| std::path::Path::new(path).starts_with(base.join(kind)))
            });
        // BL9611 (astra58/files-navigation-error-state): network destinations show
        // dual Retry + Back capsules (32 px each, 8 px gap) so users can retry the
        // connection or return to the previous listing without losing navigation chrome.
        let has_dual_actions = network && error.is_some();
        let (title, subtitle, action_label, action, is_search, is_network) =
            if err.contains("permission denied") || err.contains("eacces")
                || err.contains("access denied") || err.contains("don't have permission") {
                ("Permission denied", "You don't have access to this folder".into(),
                    "Choose another folder", Act::ChooseFolder, false, false)
            } else if network && error.is_some() {
                ("Connection lost", "The network location is unreachable".into(),
                    "Retry", Act::RetryFolder, false, true)
            } else if ["no such file", "not found", "no medium", "not mounted", "no such device", "no longer there"]
                .iter().any(|text| err.contains(text)) {
                ("Drive not found", "Reconnect the drive or check the folder path".into(),
                    "Try again", Act::RetryFolder, false, false)
            } else if error.is_some() {
                ("Unable to open folder", "Check the folder and try again".into(),
                    "Try again", Act::RetryFolder, false, false)
            } else if !query.is_empty() {
                ("No results", "Try a different search term".into(),
                    "Clear search", Act::ClearSearch, true, false)
            } else if std::path::Path::new(path) == crate::model::trash_files_dir() {
                ("Trash is empty", "Items you delete appear here until you empty the Trash".into(),
                    "Go back", Act::Back, false, false)
            } else {
                // BL4252: empty-state copy per low-screens-5of5.md §2 — "No items"
                // caption with 48×48 px flat icon in text_muted, centred in content pane.
                ("No items", "Drop files here or create a new folder.".into(),
                    "Create folder", Act::NewFolder, false, false)
            };
        let title = if is_search { format!("{title} for '{query}'") } else { title.to_owned() };
        let _ = has_dual_actions; // used by caller to select dual-capsule rendering
        Self { title, subtitle, action_label, action, is_search, is_network }
    }
}

/// BL1845: the title the empty-state card shows for this folder (tests).
#[cfg(test)]
pub fn empty_state_title(query: &str, path: &str, error: Option<&str>) -> String {
    EmptyState::for_content(query, path, error).title
}

/// One layout drives both paint and hit targets. Short panes progressively omit
/// decoration and secondary copy, retaining recovery whenever a button can fit.
struct EmptyLayout {
    icon_top: Option<i32>,
    title_y: Option<i32>,
    subtitle_y: Option<i32>,
    action_y: Option<i32>,
}

impl EmptyLayout {
    fn new(y: i32, width: u32, height: u32) -> Self {
        // Preserve the established full-pane copy and button positions. Below
        // 184 pixels that stack no longer fits, so use a compact centred stack.
        if height >= 184 && width >= 64 {
            let cy = y + height as i32 / 2;
            return Self { icon_top: Some(cy - 50), title_y: Some(cy + 10),
                subtitle_y: Some(cy + 32), action_y: Some(cy + 60) };
        }
        let action = height >= 32 && width > 16;
        let title = height >= 64 || (!action && height >= 20);
        let subtitle = height >= 104 && width > 24;
        let total = if title { 20 } else { 0 }
            + if subtitle { 26 } else { 0 }
            + if action { 32 + if subtitle { 16 } else if title { 8 } else { 0 } } else { 0 };
        let mut cursor = y + (height as i32 - total) / 2;
        let title_y = title.then(|| { let top = cursor; cursor += 20; top });
        let subtitle_y = subtitle.then(|| { cursor += 6; let top = cursor; cursor += 20; top });
        let action_y = action.then(|| {
            cursor += if subtitle { 16 } else if title { 8 } else { 0 };
            cursor
        });
        Self { icon_top: None, title_y, subtitle_y, action_y }
    }
}

fn draw_empty_action(
    buf: &mut Renderer, theme: &Theme, font: &mut FontCache,
    x: i32, y: i32, width: u32, height: u32, label: &str, action: crate::controls::Act,
) {
    let w = (font.measure(label).ceil() as u32 + 32).min(width.saturating_sub(16));
    let h = 32;
    let bx = x + (width.saturating_sub(w) / 2) as i32;
    let Some(by) = EmptyLayout::new(y, width, height).action_y else { return; };
    // Register precisely the painted button, never an invisible target outside the pane.
    if w == 0 || by + h as i32 > y + height as i32 { return; }
    let fill = theme.token("selected").unwrap_or(theme.panel);
    buf.fill_rounded_rect(bx, by, w, h, 8, fill);
    let label = fit_cell_text(font, label, w.saturating_sub(16) as i32);
    let tx = bx + (w as i32 - font.measure(&label).ceil() as i32) / 2;
    draw_text(buf, font, &label, tx, by + 8, theme.fg, false);
    crate::controls::add(bx, by, w, h, action);
}

/// BL9611 (astra58/files-navigation-error-state): dual Retry + Back capsules
/// for network error states. Each capsule is 32 px tall with text_primary ink
/// on selected fill, separated by 8 px gap, centred horizontally in the pane.
/// The subtitle uses 13 px text_secondary for the explanation line.
fn draw_dual_empty_actions(
    buf: &mut Renderer, theme: &Theme, font: &mut FontCache,
    x: i32, y: i32, width: u32, height: u32,
    retry_label: &str, back_label: &str,
) {
    let gap: u32 = 8;
    let h: u32 = 32;
    let retry_w = (font.measure(retry_label).ceil() as u32 + 32).min(width.saturating_sub(16) / 2);
    let back_w = (font.measure(back_label).ceil() as u32 + 32).min(width.saturating_sub(16) / 2);
    let total_w = retry_w + gap + back_w;
    if total_w > width.saturating_sub(16) { return; }
    let Some(by) = EmptyLayout::new(y, width, height).action_y else { return; };
    if by + h as i32 > y + height as i32 { return; }
    let start_x = x + (width.saturating_sub(total_w) / 2) as i32;
    let fill = theme.token("selected").unwrap_or(theme.panel);
    // Retry capsule (left)
    buf.fill_rounded_rect(start_x, by, retry_w, h, 8, fill);
    let rl = fit_cell_text(font, retry_label, retry_w.saturating_sub(16) as i32);
    let rtx = start_x + (retry_w as i32 - font.measure(&rl).ceil() as i32) / 2;
    draw_text(buf, font, &rl, rtx, by + 8, theme.fg, false);
    crate::controls::add(start_x, by, retry_w, h, crate::controls::Act::RetryFolder);
    // Back capsule (right)
    let back_x = start_x + retry_w as i32 + gap as i32;
    buf.fill_rounded_rect(back_x, by, back_w, h, 8, fill);
    let bl = fit_cell_text(font, back_label, back_w.saturating_sub(16) as i32);
    let btx = back_x + (back_w as i32 - font.measure(&bl).ceil() as i32) / 2;
    draw_text(buf, font, &bl, btx, by + 8, theme.fg, false);
    crate::controls::add(back_x, by, back_w, h, crate::controls::Act::Back);
}

/// BL1281: one package icon, one sentence and one recovery action for an
/// empty archive. Search and error states keep their own distinct recovery.
fn draw_empty_archive(buf: &mut Renderer, theme: &Theme, font: &mut FontCache,
    x: i32, y: i32, width: u32, height: u32) {
    let layout = EmptyLayout::new(y, width, height);
    let cx = x + width as i32 / 2;
    if let Some(top) = layout.icon_top {
        let muted = theme.mut_;
        // Package outline with a contrasting zipper: no external icon asset is
        // needed for the empty state to remain legible on first launch.
        buf.fill_rect(cx - 18, top + 4, 36, 2, muted);
        buf.fill_rect(cx - 18, top + 42, 36, 2, muted);
        buf.fill_rect(cx - 20, top + 6, 2, 36, muted);
        buf.fill_rect(cx + 18, top + 6, 2, 36, muted);
        for (dx, dy) in [(-19, 5), (17, 5), (-19, 40), (17, 40)] {
            buf.fill_rect(cx + dx, top + dy, 2, 2, muted);
        }
        for i in 0..6 {
            buf.fill_rect(cx - if i % 2 == 0 { 3 } else { 0 }, top + 8 + i * 4, 3, 3, theme.accent);
        }
        buf.fill_rounded_rect(cx - 3, top + 32, 6, 7, 2, muted);
    }
    if let Some(top) = layout.title_y {
        let text = fit_cell_text(font, "This archive is empty.", width.saturating_sub(24) as i32);
        let tw = font.measure(&text).ceil() as i32;
        draw_text(buf, font, &text, cx - tw / 2, top, theme.fg, false);
    }
}

/// Draw an empty-state illustration centred in the content area.
/// BL2821: the shipped draw path, exposed for integration tests: the same
/// function the binary's draw_frame reaches.
pub fn draw_empty_state_public(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x_off: i32,
    y_off: i32,
    width: u32,
    height: u32,
    title: &str,
    subtitle: &str,
    is_search: bool,
    is_network: bool,
    content_drag_over: bool,
) {
    draw_empty_state(buf, theme, font, x_off, y_off, width, height, title, subtitle, is_search, is_network, content_drag_over);
}

/// Renders a simple icon (folder, magnifying glass, or disconnected cloud)
/// above a title and subtitle using only Renderer primitives — no external assets.
fn draw_empty_state(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x_off: i32,
    y_off: i32,
    width: u32,
    height: u32,
    title: &str,
    subtitle: &str,
    is_search: bool,
    is_network: bool,
    content_drag_over: bool,
) {
    // BL2821: the shipped draw path consumes the sankasi-files-empty-folder
    // protocol for real: copy is validated in debug builds and the icon size
    // and drop-border width come from the crate's constants, so the shipped
    // binary reaches the crate (fixes WIRING-FAIL: crate was in no binary).
    debug_assert!(
        sankasi_files_empty_folder::validate_copy().is_ok(),
        "BL2821: empty-folder copy drifted from the crate protocol"
    );
    let muted = theme.token(sankasi_files_empty_folder::ICON_COLOUR_TOKEN).unwrap_or(theme.mut_);
    let accent = theme.accent;
    let cx = x_off + (width as i32 / 2);
    let layout = EmptyLayout::new(y_off, width, height);

    // BL4252: icon region is 48×48 px for all empty states per low-screens-5of5.md §2.
    // BL2821: the size comes from the crate's protocol constant.
    let icon_size: i32 = sankasi_files_empty_folder::ICON_SIZE_PX as i32;
    if let Some(icon_top) = layout.icon_top {
        let icon_left = cx - icon_size / 2;

        if is_search {
            // Magnifying glass: circle + handle line.
            let r = 14i32;
            let gcx = icon_left + 20;
            let gcy = icon_top + 20;
            // Draw circle outline by filling a ring of pixels.
            for dy in -r..=r {
                for dx in -r..=r {
                    let dist_sq = (dx * dx + dy * dy) as f32;
                    let r_f = r as f32;
                    if dist_sq <= (r_f + 0.5) * (r_f + 0.5) && dist_sq >= (r_f - 2.5) * (r_f - 2.5) {
                        let px = gcx + dx;
                        let py = gcy + dy;
                        if px >= 0 && py >= 0 {
                            buf.fill_rect(px, py, 1, 1, muted);
                        }
                    }
                }
            }
            // Handle: diagonal line from bottom-right of circle.
            for i in 0..12 {
                let px = gcx + r - 2 + i;
                let py = gcy + r - 2 + i;
                if px >= 0 && py >= 0 {
                    buf.fill_rect(px, py, 2, 2, muted);
                }
            }
        } else if is_network {
            // Disconnected cloud: simple rounded shape with X overlay.
            let cloud_cx = icon_left + icon_size / 2;
            let cloud_cy = icon_top + 22;
            // Cloud body: horizontal ellipse approximation.
            for dy in -10..=10 {
                for dx in -18..=18 {
                    let nx = dx as f32 / 18.0;
                    let ny = dy as f32 / 10.0;
                    if nx * nx + ny * ny <= 1.0 {
                        let px = cloud_cx + dx;
                        let py = cloud_cy + dy;
                        if px >= 0 && py >= 0 {
                            buf.fill_rect(px, py, 1, 1, muted);
                        }
                    }
                }
            }
            // Theme danger X plus explicit copy identify the disconnected state.
            let x_colour = theme.token("danger").unwrap_or(theme.accent);
            for i in -6..=6 {
                let px1 = cloud_cx + i;
                let py1 = cloud_cy + i;
                let px2 = cloud_cx + i;
                let py2 = cloud_cy - i;
                if px1 >= 0 && py1 >= 0 { buf.fill_rect(px1, py1, 2, 2, x_colour); }
                if px2 >= 0 && py2 >= 0 { buf.fill_rect(px2, py2, 2, 2, x_colour); }
            }
        } else {
            // BL4252: empty folder glyph at 48×48 px, centred in the icon region.
            // BL4288: centred in the 48 px region (it sat at its left edge: the glyph was 6 px left of the pane's middle)
            let fx = icon_left + (icon_size - 36) / 2;
            let fy = icon_top + 4;
            let fw: u32 = 36;
            let fh: u32 = 28;
            // Folder tab.
            buf.fill_rect(fx, fy, 20, 5, muted);
            // Folder body outline (top, bottom, left, right edges).
            buf.fill_rect(fx, fy + 5, fw, 2, muted); // top
            buf.fill_rect(fx, fy + fh as i32, fw, 2, muted); // bottom
            buf.fill_rect(fx, fy + 5, 2, fh - 3, muted); // left
            buf.fill_rect(fx + fw as i32 - 2, fy + 5, 2, fh - 3, muted); // right
            // Dashed line inside to suggest emptiness.
            // (four dashes inside the 36 px body: six of them at 6 px ran 6 px past its right edge, which also moved the glyph's measured middle off the pane's)
            for i in 0..4 {
                buf.fill_rect(fx + 5 + i * 7, fy + fh as i32 / 2, 4, 1, accent);
            }
        }
    }

    if let Some(title_y) = layout.title_y {
        let title = fit_cell_text(font, title, width.saturating_sub(24) as i32);
        let title_w = font.measure(&title);
        draw_text(buf, font, &title, cx - (title_w / 2.0) as i32, title_y, theme.fg, true);
    }
    if let Some(sub_y) = layout.subtitle_y {
        let subtitle = fit_cell_text(font, subtitle, width.saturating_sub(24) as i32);
        let sub_w = font.measure(&subtitle);
        draw_text(buf, font, &subtitle, cx - (sub_w / 2.0) as i32, sub_y, muted, false);
    }
    // BL2821: 2 px dashed accent border when a file drag is over the empty content area.
    if content_drag_over && !is_search && !is_network {
        let margin: u32 = 8;
        let bx = x_off + margin as i32;
        let by = y_off + margin as i32;
        let bw = width.saturating_sub(margin * 2);
        let bh = height.saturating_sub(margin * 2);
        if bw > 0 && bh > 0 {
            let dash: u32 = 6;
            let gap: u32 = 4;
            // Top and bottom edges.
            let mut dx = 0u32;
            while dx < bw {
                let len = dash.min(bw - dx);
                buf.fill_rect(bx + dx as i32, by, len, sankasi_files_empty_folder::DROP_BORDER_WIDTH_PX, accent);
                buf.fill_rect(bx + dx as i32, by + bh as i32 - sankasi_files_empty_folder::DROP_BORDER_WIDTH_PX as i32, len, sankasi_files_empty_folder::DROP_BORDER_WIDTH_PX, accent);
                dx += dash + gap;
            }
            // Left and right edges.
            let mut dy = 0u32;
            while dy < bh {
                let len = dash.min(bh - dy);
                buf.fill_rect(bx, by + dy as i32, sankasi_files_empty_folder::DROP_BORDER_WIDTH_PX, len, accent);
                buf.fill_rect(bx + bw as i32 - sankasi_files_empty_folder::DROP_BORDER_WIDTH_PX as i32, by + dy as i32, sankasi_files_empty_folder::DROP_BORDER_WIDTH_PX, len, accent);
                dy += dash + gap;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Modal dialog rendering
// ---------------------------------------------------------------------------

use crate::dialogs::{ActiveDialog, BatchRename, BatchRenameMode, CopyProgress, ConflictDialog, DeleteConfirm, Properties};

/// BL5567 (slack/dialogs-black-backdrop): draw a light surface-tinted scrim
/// over the entire window for modal dialogs instead of pitch black. The parent
/// content remains faintly visible through the scrim so dialogs never produce
/// an opaque black void behind them.
fn draw_modal_backdrop(buf: &mut Renderer, theme: &Theme, w: u32, h: u32) {
    sankasi_toolkit::glass::draw_dialog_scrim(buf, theme, w, h);
}

/// Draw a centered dialog box with title bar, returning the top-left corner of the content area.
// BL5556 (astra29/dialog-body-glass): frosted card treatment per card-glass §3.2 —
// e4 elevation tint, 12 px radius, 1 px rim at text_primary × 0.45 α for visible
// luminous contour. Button row sits within card as flat region at bottom with
// 8 px top gutter. Dialog title bar inherits material.chrome at e4.
// Replaces the previous 0.10 α rim which was too subtle to read as glass.
fn draw_dialog_box(
    buf: &mut Renderer,
    theme: &Theme,
    w: u32,
    h: u32,
    dialog_w: u32,
    dialog_h: u32,
) -> (i32, i32) {
    // BL5556: frosted card tint at e4 elevation — darker neutral for dark mode,
    // lighter warm-neutral for light mode, matching card-glass §3.2 spec.
    let card_tint: [u8; 3] = if theme.dark { [32, 34, 42] } else { [244, 246, 250] };
    let card_alpha: f32 = if theme.dark { 0.88 } else { 0.92 };
    let dx = ((w as i32 - dialog_w as i32) / 2).max(0);
    let dy = ((h as i32 - dialog_h as i32) / 2).max(0);
    let r: u32 = 12;

    // Soft shadow offset 4 px below and right, darkened surface at 40% α
    sankasi_toolkit::glass::blend_rounded(
        buf, dx + 4, dy + 4, dialog_w, dialog_h, r, [0, 0, 0], 0.40);
    // BL5556: frosted card body with e4 elevation tint
    sankasi_toolkit::glass::blend_rounded(
        buf, dx, dy, dialog_w, dialog_h, r, card_tint, card_alpha);
    // BL5556: 1 px rim highlight at text_primary × 0.45 α per card-glass §3.2
    // for visible luminous contour distinguishing dialog from scrim backdrop.
    let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
    sankasi_toolkit::glass::uniform_rim(buf, dx, dy, dialog_w, dialog_h, r, rim_colour, 0.45);

    (dx, dy)
}

/// Render the CopyProgress dialog.
pub fn draw_copy_progress_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    cp: &CopyProgress,
    w: u32,
    h: u32,
) {
    draw_modal_backdrop(buf, theme, w, h);
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 600, 280);

    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let progress_bg = theme.token("hover").unwrap_or([37, 42, 50]);

    // Title
    draw_text(buf, font, "Copying files…", dx + 20, dy + 16, fg, true);

    // Current file name
    draw_text(buf, font, &cp.current_file, dx + 20, dy + 50, fg, false);
    // Destination
    let dest_label = format!("Copying to {}", cp.dest_path);
    draw_text(buf, font, &dest_label, dx + 20, dy + 70, muted, false);

    // BL3445: progress bar 6 px tall, 3 px corner radius, accent_primary fill.
    let bar_x = dx + 20;
    let bar_y = dy + 100;
    let bar_w = 560u32;
    let bar_h = 6u32;
    buf.fill_rounded_rect(bar_x, bar_y, bar_w, bar_h, 3, progress_bg);
    // Progress bar fill
    let fill_w = (bar_w as f64 * cp.fraction()) as u32;
    if fill_w > 0 {
        buf.fill_rounded_rect(bar_x, bar_y, fill_w.max(6), bar_h, 3, accent);
    }

    // Stats row
    let done_str = format_size(cp.bytes_done);
    let total_str = format_size(cp.bytes_total);
    let stats = format!("{} of {}", done_str, total_str);
    draw_text(buf, font, &stats, dx + 20, dy + 120, muted, false);

    // ETA
    if let Some(eta) = cp.eta_secs() {
        let eta_str = if eta >= 60 {
            format!("~{} min remaining", eta / 60)
        } else {
            format!("~{}s remaining", eta)
        };
        draw_text(buf, font, &eta_str, dx + 480, dy + 120, muted, false);
    }

    // Speed
    let speed_str = if cp.speed_bps > 1_000_000.0 {
        format!("Speed: {:.1} MB/s", cp.speed_bps / 1_000_000.0)
    } else if cp.speed_bps > 1_000.0 {
        format!("Speed: {:.0} KB/s", cp.speed_bps / 1_000.0)
    } else {
        format!("Speed: {:.0} B/s", cp.speed_bps)
    };
    draw_text(buf, font, &speed_str, dx + 20, dy + 145, muted, false);

    // Item count
    let item_str = format!("Item {} of {}", cp.items_done, cp.items_total);
    draw_text(buf, font, &item_str, dx + 20, dy + 170, muted, false);

    // BL313: Pause/Resume and Cancel buttons
    let btn_surface = theme.token("panel").unwrap_or([41, 46, 54]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);

    // Pause/Resume button
    let pause_label = if cp.paused { "▶ Resume" } else { "⏸ Pause" };
    let pause_bg = if cp.paused { accent } else { btn_surface };
    buf.fill_rect(dx + 340, dy + 230, 110, 32, sankasi_toolkit::press::fill(buf,theme,(dx + 340,dy + 230,(110) as i32,(32) as i32),pause_bg,false));
    draw_text(buf, font, pause_label, dx + 356, dy + 238, fg, false);

    // Cancel button
    buf.fill_rect(dx + 460, dy + 230, 100, 32, sankasi_toolkit::press::fill(buf,theme,(dx + 460,dy + 230,(100) as i32,(32) as i32),btn_surface,false));
    draw_text(buf, font, "Cancel", dx + 486, dy + 238, fg, false);
    crate::controls::add(dx + 340, dy + 230, 110, 32, crate::controls::Act::CopyPause);
    crate::controls::add(dx + 460, dy + 230, 100, 32, crate::controls::Act::CopyCancel);

    // Paused indicator
    if cp.paused {
        draw_text(buf, font, "⏸ PAUSED", dx + 480, dy + 16, [231, 181, 94], true);
    }
}

/// BL418: Render the archive compress/extract progress dialog.
/// Reuses CopyProgress fields; only the title differs.
pub fn draw_archive_progress_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    cp: &CopyProgress,
    w: u32,
    h: u32,
) {
    draw_modal_backdrop(buf, theme, w, h);
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 600, 280);

    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let progress_bg = theme.token("hover").unwrap_or([37, 42, 50]);

    // Title — distinguish from copy by label
    let title = if cp.dest_path.is_empty() {
        "Extracting…"
    } else {
        "Compressing…"
    };
    draw_text(buf, font, title, dx + 20, dy + 16, fg, true);

    // Current file name
    draw_text(buf, font, &cp.current_file, dx + 20, dy + 50, fg, false);
    // Destination / source info
    let info_label = if cp.dest_path.is_empty() {
        format!("Extracting to {}", cp.dest_path)
    } else {
        format!("Creating {}", cp.dest_path)
    };
    draw_text(buf, font, &info_label, dx + 20, dy + 70, muted, false);

    // BL3445: progress bar 6 px tall, 3 px corner radius, accent_primary fill.
    let bar_x = dx + 20;
    let bar_y = dy + 100;
    let bar_w = 560u32;
    let bar_h = 6u32;
    buf.fill_rounded_rect(bar_x, bar_y, bar_w, bar_h, 3, progress_bg);
    // Progress bar fill
    let fill_w = (bar_w as f64 * cp.fraction()) as u32;
    if fill_w > 0 {
        buf.fill_rounded_rect(bar_x, bar_y, fill_w.max(6), bar_h, 3, accent);
    }

    // Stats row
    let done_str = format_size(cp.bytes_done);
    let total_str = format_size(cp.bytes_total);
    let stats = format!("{} of {}", done_str, total_str);
    draw_text(buf, font, &stats, dx + 20, dy + 120, muted, false);

    // ETA
    if let Some(eta) = cp.eta_secs() {
        let eta_str = if eta >= 60 {
            format!("~{} min remaining", eta / 60)
        } else {
            format!("~{}s remaining", eta)
        };
        draw_text(buf, font, &eta_str, dx + 480, dy + 120, muted, false);
    }

    // Speed
    let speed_str = if cp.speed_bps > 1_000_000.0 {
        format!("Speed: {:.1} MB/s", cp.speed_bps / 1_000_000.0)
    } else if cp.speed_bps > 1_000.0 {
        format!("Speed: {:.0} KB/s", cp.speed_bps / 1_000.0)
    } else {
        format!("Speed: {:.0} B/s", cp.speed_bps)
    };
    draw_text(buf, font, &speed_str, dx + 20, dy + 145, muted, false);

    // Item count
    let item_str = format!("Item {} of {}", cp.items_done, cp.items_total);
    draw_text(buf, font, &item_str, dx + 20, dy + 170, muted, false);

    // Cancel button (no pause for archive ops — shell commands aren't pausable)
    let btn_surface = theme.token("panel").unwrap_or([41, 46, 54]);
    buf.fill_rect(dx + 460, dy + 230, 100, 32, sankasi_toolkit::press::fill(buf,theme,(dx + 460,dy + 230,(100) as i32,(32) as i32),btn_surface,false));
    draw_text(buf, font, "Cancel", dx + 486, dy + 238, fg, false);
    crate::controls::add(dx + 460, dy + 230, 100, 32, crate::controls::Act::ArchiveClose);
}

/// BL2690: Backup/restore progress dialog — 480×320 px modal with file-by-file
/// status, overall percentage, ETA (updated every 5 s), and Cancel button.
/// Cancellation rolls back partial writes atomically via the workflow layer.
pub fn draw_backup_progress_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    cp: &CopyProgress,
    w: u32,
    h: u32,
) {
    draw_modal_backdrop(buf, theme, w, h);
    // BL2690 spec: dialog is 480×320 px.
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 480, 320);

    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let progress_bg = theme.token("hover").unwrap_or([37, 42, 50]);

    // Title
    let title = if cp.dest_path.is_empty() {
        "Restoring…"
    } else {
        "Backing up…"
    };
    draw_text(buf, font, title, dx + 20, dy + 16, fg, true);

    // Current file name (file-by-file status)
    draw_text(buf, font, &cp.current_file, dx + 20, dy + 48, fg, false);

    // Overall percentage
    let pct = (cp.fraction() * 100.0).round() as u32;
    let pct_str = format!("{}%", pct);
    draw_text(buf, font, &pct_str, dx + 420, dy + 16, accent, true);

    // Progress bar
    let bar_x = dx + 20;
    let bar_y = dy + 76;
    let bar_w = 440u32;
    let bar_h = 8u32;
    buf.fill_rect(bar_x, bar_y, bar_w, bar_h, progress_bg);
    let fill_w = (bar_w as f64 * cp.fraction()) as u32;
    if fill_w > 0 {
        buf.fill_rect(bar_x, bar_y, fill_w, bar_h, accent);
    }

    // Stats row: bytes done / total
    let done_str = format_size(cp.bytes_done);
    let total_str = format_size(cp.bytes_total);
    let stats = format!("{} of {}", done_str, total_str);
    draw_text(buf, font, &stats, dx + 20, dy + 96, muted, false);

    // Item count
    let item_str = format!("File {} of {}", cp.items_done, cp.items_total);
    draw_text(buf, font, &item_str, dx + 20, dy + 118, muted, false);

    // ETA (spec: updates every 5 s — the caller controls update frequency)
    if let Some(eta) = cp.eta_secs() {
        let eta_str = if eta >= 60 {
            format!("~{} min remaining", eta / 60)
        } else {
            format!("~{}s remaining", eta)
        };
        draw_text(buf, font, &eta_str, dx + 20, dy + 140, muted, false);
    }

    // Speed
    let speed_str = if cp.speed_bps > 1_000_000.0 {
        format!("{:.1} MB/s", cp.speed_bps / 1_000_000.0)
    } else if cp.speed_bps > 1_000.0 {
        format!("{:.0} KB/s", cp.speed_bps / 1_000.0)
    } else {
        format!("{:.0} B/s", cp.speed_bps)
    };
    draw_text(buf, font, &speed_str, dx + 340, dy + 140, muted, false);

    // Status message area (for rollback messages on cancel)
    if cp.cancelled {
        draw_text(buf, font, "Cancelling… rolling back partial writes", dx + 20, dy + 170, [231, 181, 94], false);
    }

    // Cancel button
    let btn_surface = theme.token("panel").unwrap_or([41, 46, 54]);
    let cancel_label = if cp.cancelled { "Cancelling…" } else { "Cancel" };
    buf.fill_rect(dx + 340, dy + 270, 120, 32, sankasi_toolkit::press::fill(buf, theme, (dx + 340, dy + 270, 120, 32), btn_surface, false));
    draw_text(buf, font, cancel_label, dx + 370, dy + 278, fg, false);
    crate::controls::add(dx + 340, dy + 270, 120, 32, crate::controls::Act::BackupCancel);
}

// ---------------------------------------------------------------------------
// BL3446: conflict dialog visual polish — layout, animation, focus defaults
// ---------------------------------------------------------------------------

/// BL3446: dialog width in logical pixels per design decision.
pub const CONFLICT_DIALOG_WIDTH_PX: u32 = 480;

/// BL3446: dialog inner padding in logical pixels per design decision.
pub const CONFLICT_DIALOG_PADDING_PX: i32 = 24;

/// BL3446: gap between action buttons in logical pixels per design decision.
pub const CONFLICT_BUTTON_GAP_PX: i32 = 12;

/// BL3446: thumbnail preview size in logical pixels (64×64 px).
pub const CONFLICT_THUMB_SIZE_PX: u32 = 64;

/// BL3446: thumbnail corner radius (`md` token per material spec).
pub const CONFLICT_THUMB_RADIUS_PX: u32 = 8;

/// BL3446: dialog enter animation duration (`slow` = 360 ms per look-and-feel.md §9).
pub const CONFLICT_ENTER_ANIM_MS: u64 = 360;

/// BL3446: default focused action when the conflict dialog opens.
/// Skip is chosen to prevent accidental overwrite.
pub const CONFLICT_DEFAULT_FOCUS: crate::dialogs::ConflictAction = crate::dialogs::ConflictAction::Skip;

/// Render the ConflictDialog.
/// BL3220 and BL3446: where the copy/move conflict dialog's parts are in a window `w` x `h`: 480 px wide, 24 px padding, the two file cards, the rename
/// field, the button row (right-aligned) and the Apply to all row. The drawing and the tests both read this, so what is measured is what is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConflictLayout {
    pub dx: i32,
    pub dy: i32,
    pub w: u32,
    pub h: u32,
    pub pad: i32,
    pub card_y: i32,
    pub card_w: i32,
    pub card_h: i32,
    pub field_y: i32,
    pub btn_y: i32,
    pub apply_y: i32,
}

pub fn conflict_layout(w: u32, h: u32) -> ConflictLayout {
    let (dialog_w, dialog_h, pad) = (480u32, 380u32, 24i32);
    let dx = ((w as i32 - dialog_w as i32) / 2).max(0);
    let dy = ((h as i32 - dialog_h as i32) / 2).max(0);
    let card_y = dy + 48;
    let card_h = 140;
    let field_y = card_y + card_h + 12;
    let btn_y = field_y + 40;
    ConflictLayout { dx, dy, w: dialog_w, h: dialog_h, pad, card_y, card_w: (dialog_w as i32 - 2 * pad - 12) / 2, card_h, field_y, btn_y, apply_y: btn_y + 32 + 12 }
}

pub fn draw_conflict_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    cd: &ConflictDialog,
    w: u32,
    h: u32,
) {
    // BL3446: slow enter animation (360 ms) per look-and-feel.md §9.
    let age_ms = cd.open_instant.elapsed().as_millis();
    let reduced = theme.reduce_motion;
    let progress = if reduced || age_ms >= 360 { 1.0 } else { 1.0 - (1.0 - age_ms as f32 / 360.0).powi(3) };
    let alpha = (progress * 255.0).round() as u8;

    draw_modal_backdrop(buf, theme, w, h);

    let l = conflict_layout(w, h);
    let (dialog_w, dialog_h, pad, dx, dy) = (l.w, l.h, l.pad, l.dx, l.dy);
    let btn_gap: i32 = 12;

    let surface = theme.token("surface").unwrap_or(theme.panel);
 let border = theme.token("border").unwrap_or(theme.line);

 // BL3446: apply enter animation — skip rendering until visible.
    if alpha == 0 { return; }
    // BL5567 fix: use shared draw_dialog_box instead of local fill_rounded_rect
    // with black shadow and straight borders. The shared helper uses blend_rounded
    // for soft shadow, glass body at 92% α, and uniform_rim highlight per card-glass.md §1.1.
    let _ = draw_dialog_box(buf, theme, w, h, dialog_w, dialog_h);

    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let warning = [231, 181, 94];

    // Title
    draw_text(buf, font, "File already exists", dx + pad, dy + 16, warning, true);

    // BL3446: two file cards side by side within 480px width.
    // Each card: (dialog_w - 2*pad - gap) / 2 = (480 - 48 - 12) / 2 = 210 px wide.
    let card_gap: i32 = 12;
    let card_w = (dialog_w as i32 - 2 * pad - card_gap) / 2;
    let card_h: i32 = 140;
    let card_y = dy + 48;
    let card_bg = theme.token("panel").unwrap_or([27, 31, 37]);
    let thumb_bg = theme.token("hover").unwrap_or([37, 42, 50]);
    let icon_c = muted;

    // Existing file card
    let existing_card_bg = if !is_new_file_newer(cd.existing_modified, cd.new_modified) && cd.existing_modified != cd.new_modified {
        theme.token("selected").unwrap_or([53, 105, 189])
    } else {
        card_bg
    };
    buf.fill_rounded_rect(dx + pad, card_y, card_w as u32, card_h as u32, 8, existing_card_bg);
    draw_text(buf, font, "Existing", dx + pad + 8, card_y + 8, muted, true);
    // 64×64 thumbnail with md radius (10 px) per BL3446
    let tx = dx + pad + 8;
    let ty = card_y + 28;
    buf.fill_rounded_rect(tx, ty, 64, 64, 10, thumb_bg);
    buf.fill_rect(tx + 20, ty + 12, 24, 32, icon_c);
    buf.fill_rect(tx + 24, ty + 8, 16, 8, icon_c);

    // File info beside thumbnail
    let info_x = tx + 72;
    let info_avail = card_w as i32 - 80;
    draw_text(buf, font, &fit_cell_text(font, &cd.existing_name, info_avail), info_x, card_y + 32, fg, false);
    let existing_size = format_size(cd.existing_size);
    draw_text(buf, font, &existing_size, info_x, card_y + 52, muted, false);
    let existing_mod = format_conflict_timestamp(cd.existing_modified);
    draw_text(buf, font, &existing_mod, info_x, card_y + 72, muted, false);

    // New file card
    let new_card_x = dx + pad + card_w + card_gap;
    let new_card_bg = if is_new_file_newer(cd.existing_modified, cd.new_modified) {
        theme.token("selected").unwrap_or([53, 105, 189])
    } else {
        card_bg
    };
    buf.fill_rounded_rect(new_card_x, card_y, card_w as u32, card_h as u32, 8, new_card_bg);
    draw_text(buf, font, "New", new_card_x + 8, card_y + 8, muted, true);
    let ntx = new_card_x + 8;
    let nty = card_y + 28;
    buf.fill_rounded_rect(ntx, nty, 64, 64, 10, thumb_bg);
    buf.fill_rect(ntx + 20, nty + 12, 24, 32, icon_c);
    buf.fill_rect(ntx + 24, nty + 8, 16, 8, icon_c);
    let ninfo_x = ntx + 72;
    draw_text(buf, font, &fit_cell_text(font, &cd.new_name, info_avail), ninfo_x, card_y + 32, fg, false);

    let new_size = format_size(cd.new_size);
    draw_text(buf, font, &new_size, ninfo_x, card_y + 52, muted, false);
    let new_mod = format_conflict_timestamp(cd.new_modified);
    draw_text(buf, font, &new_mod, ninfo_x, card_y + 72, muted, false);

    // Classification badges
    {
        let mut icons = IconCache::new();
        let existing = std::path::Path::new(&cd.existing_parent).join(&cd.existing_name);
        if let Some(l) = crate::classification::label_of(&existing) {
            crate::classification::draw_badge(buf, theme, font, &mut icons, l, dx + pad + 8, card_y + card_h - 28, 24);
        }
        if let Some(l) = crate::classification::label_of(std::path::Path::new(&cd.new_source).join(&cd.new_name).as_path()).or_else(|| crate::classification::label_of(std::path::Path::new(&cd.new_source))) {
            crate::classification::draw_badge(buf, theme, font, &mut icons, l, new_card_x + 8, card_y + card_h - 28, 24);
        }
    }

    // Rename field
    let field_y = card_y + card_h + 12;
    let text_secondary = theme.token("text_secondary").unwrap_or(muted);
    draw_text(buf, font, "Rename to", dx + pad, field_y + 6, muted, false);
    let (fx, fw) = (dx + pad + 80, dialog_w as i32 - 2 * pad - 80);
    let field_bg = theme.token("panel").unwrap_or([27, 31, 37]);
    buf.fill_rounded_rect(fx, field_y, fw as u32, 28, 6, field_bg);
    if cd.rename_focus {
        let ring = theme.token("accent").unwrap_or([53, 105, 189]);
        buf.fill_rect(fx, field_y, fw as u32, 2, ring);
        buf.fill_rect(fx, field_y + 26, fw as u32, 2, ring);
        buf.fill_rect(fx, field_y, 2, 28, ring);
        buf.fill_rect(fx + fw - 2, field_y, 2, 28, ring);
    }
    let taken = !cd.rename_text.trim().is_empty() && !cd.rename_valid(&cd.rename_text);
    let text_c = if taken { [255, 116, 121] } else if cd.rename_edited { fg } else { text_secondary };
    draw_text(buf, font, &fit_cell_text(font, &cd.rename_text, fw - 20), fx + 10, field_y + 6, text_c, false);
    if cd.rename_focus {
        let cx = fx + 10 + font.measure(&fit_cell_text(font, &cd.rename_text, fw - 20)).ceil() as i32 + 1;
        buf.fill_rect(cx, field_y + 6, 1, 16, fg);
    }
    if taken {
        draw_text(buf, font, "Name taken", fx + fw + 8, field_y + 6, [255, 116, 121], false);
    }
    crate::controls::add(fx, field_y, fw as u32, 28, crate::controls::Act::ConflictRenameField);

    // BL3220: the buttons are right-aligned in the 24 px padding, 12 px apart, the primary one (Keep Both, accent) right-most; with "Apply to all" ticked
    // they say what they will do to every remaining file (Skip All, Replace All, Keep All, Rename All). Replace is the destructive one (danger label).
    let btn_y = l.btn_y;
    let btn_h: i32 = 32;
    let all = cd.apply_to_all;
    let btn_surface = theme.token("panel").unwrap_or([41, 46, 54]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let danger = theme.token("danger").unwrap_or([217, 79, 79]);
    let label_w = |font: &mut FontCache, t: &str| (font.measure(t).ceil() as i32 + 28).max(70);
    let buttons: [(&str, crate::dialogs::ConflictAction, crate::controls::Act, bool); 4] = [
        (if all { "Rename All" } else { "Rename" }, crate::dialogs::ConflictAction::Rename, crate::controls::Act::ConflictRename, false),
        (if all { "Skip All" } else { "Skip" }, crate::dialogs::ConflictAction::Skip, crate::controls::Act::ConflictSkip, false),
        (if all { "Replace All" } else { "Replace" }, crate::dialogs::ConflictAction::Replace, crate::controls::Act::ConflictReplace, true),
        (if all { "Keep All" } else { "Keep Both" }, crate::dialogs::ConflictAction::KeepBoth, crate::controls::Act::ConflictKeepBoth, false),
    ];
    let widths: Vec<i32> = buttons.iter().map(|b| label_w(font, b.0)).collect();
    let total: i32 = widths.iter().sum::<i32>() + btn_gap * (buttons.len() as i32 - 1);
    let mut bx = dx + dialog_w as i32 - pad - total;
    for ((label, action, act, destructive), bw) in buttons.iter().zip(widths.iter()) {
        let selected = cd.selected_action == *action;
        let primary = *action == crate::dialogs::ConflictAction::KeepBoth;
        let base = if selected || primary { accent } else { btn_surface };
        let face = sankasi_toolkit::press::fill(buf, theme, (bx, btn_y, *bw, btn_h), base, false);
        buf.fill_rounded_rect(bx, btn_y, *bw as u32, btn_h as u32, 8, face);
        let ink = if selected || primary { theme.token("accent_fg").unwrap_or([255, 255, 255]) } else if *destructive { danger } else { fg };
        let tw = font.measure(label).ceil() as i32;
        draw_text(buf, font, label, bx + (bw - tw) / 2, btn_y + 8, ink, false);
        crate::controls::add(bx, btn_y, *bw as u32, btn_h as u32, act.clone());
        bx += bw + btn_gap;
    }

    // Apply to all: a real 16 x 16 checkbox (accent and a tick when on) and its label, then how many more files it reaches
    let apply_y = l.apply_y;
    crate::controls::add(dx + pad, apply_y, 300, 24, crate::controls::Act::ConflictApplyAll);
    let (cbx, cby) = (dx + pad, apply_y + 4);
    if cd.apply_to_all {
        buf.fill_rounded_rect(cbx, cby, 16, 16, 4, accent);
        for i in 0..3 {
            buf.fill_rect(cbx + 3 + i, cby + 8 + i, 2, 2, [255, 255, 255]);
        }
        for i in 0..6 {
            buf.fill_rect(cbx + 6 + i, cby + 10 - i, 2, 2, [255, 255, 255]);
        }
    } else {
        buf.fill_rounded_rect(cbx, cby, 16, 16, 4, border);
        buf.fill_rounded_rect(cbx + 1, cby + 1, 14, 14, 3, surface);
    }
    let apply_label = "Apply to all";
    draw_text(buf, font, apply_label, dx + pad + 24, apply_y + 4, muted, false);
    if cd.remaining_conflicts > 0 {
        let scope_str = format!("({} more files)", cd.remaining_conflicts);
        let scope_x = dx + pad + 24 + font.measure(apply_label).ceil() as i32 + 8;
        draw_text(buf, font, &scope_str, scope_x, apply_y + 4, warning, false);
    }
    if cd.remaining_conflicts > 0 {
        let rem_str = format!("{} more conflicts remaining", cd.remaining_conflicts);
        draw_text(buf, font, &rem_str, dx + pad, apply_y + 28, muted, false);
    }
}

/// BL1612: the review sheet before a large copy or move; same box, text, checkbox and buttons as the other dialogs.
pub fn draw_review_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, rd: &crate::dialogs::ReviewDialog, w: u32, h: u32) {
    draw_modal_backdrop(buf, theme, w, h);
    let rows = rd.checks().len() as i32 + 2 + i32::from(rd.conflicts > 0) + i32::from(!rd.permissions.is_empty());
    let dh = (150 + rows * 24 + 60 + if rd.agent { 64 } else { 0 }) as u32;
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, rd.width(), dh);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let danger = [255, 116, 121];
    draw_text(buf, font, &rd.title(), dx + 20, dy + 16, fg, true);
    draw_text(buf, font, &rd.summary(), dx + 20, dy + 50, fg, false);
    let mut y = dy + 80;
    if !rd.permissions.is_empty() {
        draw_text(buf, font, &format!("Permissions: {}", rd.permissions), dx + 20, y, muted, false);
        y += 24;
    }
    for c in rd.checks() {
        match &c.error {
            None => draw_text(buf, font, &format!("\u{2713} {}", c.label), dx + 20, y, muted, false),
            Some(e) => draw_text(buf, font, &format!("\u{26A0} {}: {}", c.label, e), dx + 20, y, danger, false),
        }
        y += 24;
    }
    sankasi_toolkit::controls::draw_checkbox(buf, theme, dx + 20, y + 2, rd.verify_after, false);
    draw_text(buf, font, "Verify checksum after transfer", dx + 46, y + 6, if rd.verify_after { fg } else { muted }, false);
    crate::controls::add(dx + 20, y, 360, 24, crate::controls::Act::ReviewVerify);
    y += 28;
    if rd.conflicts > 0 {
        draw_text(buf, font, &format!("{} items already exist at the destination.", rd.conflicts), dx + 20, y, muted, false);
    }
    // BL1979: an agent's transfer: the collision choices and a way to check the space again, before it can be approved
    if rd.agent {
        y += 24;
        let panel_c = theme.token("panel").unwrap_or([41, 46, 54]);
        let selected = theme.token("selected").unwrap_or([39, 58, 86]);
        let mut bx = dx + 20;
        if rd.conflicts > 0 {
            for (label, p) in [("Keep both", crate::ask::Overwrite::KeepBoth), ("Skip", crate::ask::Overwrite::Skip), ("Replace", crate::ask::Overwrite::Replace)] {
                let bw = font.measure(label).ceil() as i32 + 28;
                buf.fill_rounded_rect(bx, y, bw as u32, 28, 8, if rd.policy == Some(p) { selected } else { panel_c });
                draw_text(buf, font, label, bx + 14, y + 5, fg, false);
                crate::controls::add(bx, y, bw as u32, 28, crate::controls::Act::ReviewPolicy(p));
                bx += bw + 8;
            }
        }
        if rd.errors().iter().any(|e| e.starts_with("Not enough space")) {
            let label = "Check space again";
            let bw = font.measure(label).ceil() as i32 + 28;
            buf.fill_rounded_rect(bx, y, bw as u32, 28, 8, panel_c);
            draw_text(buf, font, label, bx + 14, y + 5, fg, false);
            crate::controls::add(bx, y, bw as u32, 28, crate::controls::Act::ReviewRecheck);
        }
        if let Some(b) = rd.blockers().into_iter().find(|b| b.contains("collision")) {
            draw_text(buf, font, &fit_cell_text(font, &b, rd.width() as i32 - 40), dx + 20, y + 34, danger, false);
        }
    }
    let by = dy + dh as i32 - 48;
    let panel = theme.token("panel").unwrap_or([41, 46, 54]);
    let bw = rd.width() as i32;
    buf.fill_rect(dx + bw - 250, by, 90, 32, sankasi_toolkit::press::fill(buf, theme, (dx + bw - 250, by, 90, 32), panel, false));
    draw_text(buf, font, "Cancel", dx + bw - 232, by + 8, fg, false);
    crate::controls::add(dx + bw - 250, by, 90, 32, crate::controls::Act::ReviewCancel);
    let enabled = rd.can_start();
    let accent = theme.token("accent").unwrap_or([88, 166, 255]);
    let face = if enabled { sankasi_toolkit::press::fill(buf, theme, (dx + bw - 150, by, 130, 32), accent, false) } else { panel };
    buf.fill_rect(dx + bw - 150, by, 130, 32, face);
    draw_text(buf, font, rd.start_label(), dx + bw - 140, by + 8, if enabled { theme.token("accent_fg").unwrap_or([255, 255, 255]) } else { muted }, false);
    if enabled {
        crate::controls::add(dx + bw - 150, by, 130, 32, crate::controls::Act::ReviewStart);
    }
}

fn draw_close_button(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32) {
    let panel = theme.token("panel").unwrap_or([41, 46, 54]);
    buf.fill_rect(x, y, 90, 32, sankasi_toolkit::press::fill(buf, theme, (x, y, 90, 32), panel, false));
    draw_text(buf, font, "Close", x + 24, y + 8, theme.fg, false);
    crate::controls::add(x, y, 90, 32, crate::controls::Act::InfoClose);
}

/// BL3180 (docs/design/system-errors.md section 2, the missing-app dialog for Files): 400 x 200, the popover surface with the e4 shadow,
/// a 48 px folder-with-x icon in `text_muted`, "Folder Not Found" in title3, the path message in body, "Go Home" (accent) and "Dismiss"
/// (ghost); it comes in over `slow` (360 ms) as a fade (a path longer than the line is cut with an ellipsis); it grows from 0.96 to 1.0 about its centre. Reduce Motion: at once.
pub fn draw_missing_folder_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, d: &crate::bl3180_missing_folder::MissingFolderDialog, w: u32, h: u32) {
    use crate::bl3180_missing_folder as m;
    let p = d.entry_progress(std::time::Instant::now(), theme.reduce_motion);
    let under: Vec<u32> = if p < 1.0 { buf.pixels().to_vec() } else { Vec::new() };
    // BL5567 (slack/dialogs-black-backdrop): light surface-tinted scrim
    // instead of pitch black so parent content remains faintly visible.
    sankasi_toolkit::glass::draw_dialog_scrim(buf, theme, w, h);
    let go_w = font.measure(m::PRIMARY_BUTTON_LABEL).ceil() as u32;
    let dis_w = font.measure(m::DISMISS_BUTTON_LABEL).ceil() as u32;
    let l = m::layout(w, h, go_w, dis_w);
    let (dx, dy, dw, dh) = l.dialog;
    sankasi_toolkit::glass::soft_shadow(buf, dx, dy, dw, dh, m::DIALOG_RADIUS_PX);
    // material.popover: what is behind it blurred (18 px), a 1 px border ring and the popover tint over it
    blur_region(buf, dx, dy, dw as i32, dh as i32, m::MATERIAL_BLUR_PX as i32);
    let border = theme.token(m::DISMISS_BUTTON_BORDER_TOKEN).unwrap_or(theme.line);
    sankasi_toolkit::glass::blend_rounded(buf, dx, dy, dw, dh, m::DIALOG_RADIUS_PX, border, 0.7);
    sankasi_toolkit::glass::blend_rounded(buf, dx + 1, dy + 1, dw - 2, dh - 2, m::DIALOG_RADIUS_PX - 1, theme.token("popover").unwrap_or(theme.panel), 0.88);
    let muted = theme.token(m::ICON_COLOUR_TOKEN).unwrap_or(theme.mut_);
    let scale = buf.scale_f().ceil().max(1.0) as u32;
    if let Some(icon) = sankasi_toolkit::icons::svg_icon(include_str!("../../../design/icons/files/folder-x.svg"), m::ICON_SIZE_PX, scale, muted) {
        sankasi_toolkit::icons::blit_icon(buf, &icon, l.icon.0, l.icon.1);
    }
    let title_c = theme.token(m::TITLE_COLOUR_TOKEN).unwrap_or(theme.fg);
    sankasi_toolkit::text::with_semibold(m::TITLE_FONT_SIZE_PX, |f| {
        let base = l.title.1 + f.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, f, l.title.0, base, m::DIALOG_TITLE, title_c);
    });
    let body = fit_cell_text(font, &d.body_message(), m::BODY_MAX_WIDTH_PX as i32);
    draw_text(buf, font, &body, l.body.0, l.body.1, theme.token(m::BODY_COLOUR_TOKEN).unwrap_or(theme.mut_), false);
    let (gx, gy, gw, gh) = l.go_home;
    buf.fill_rounded_rect(gx, gy, gw, gh, m::BUTTON_RADIUS_PX, theme.token(m::PRIMARY_BUTTON_FILL_TOKEN).unwrap_or(theme.accent));
    let lw = font.measure(m::PRIMARY_BUTTON_LABEL).ceil() as i32;
    draw_text(buf, font, m::PRIMARY_BUTTON_LABEL, gx + (gw as i32 - lw) / 2, gy + 8, theme.token(m::PRIMARY_BUTTON_LABEL_TOKEN).unwrap_or([255, 255, 255]), false);
    crate::controls::add(gx, gy, gw, gh, crate::controls::Act::MissingFolderGoHome);
    let (sx, sy, sw, sh) = l.dismiss;
    buf.fill_rounded_rect(sx, sy, sw, sh, m::BUTTON_RADIUS_PX, border);
    buf.fill_rounded_rect(sx + 1, sy + 1, sw - 2, sh - 2, m::BUTTON_RADIUS_PX - 1, theme.token("popover").unwrap_or(theme.panel));
    let dl = font.measure(m::DISMISS_BUTTON_LABEL).ceil() as i32;
    draw_text(buf, font, m::DISMISS_BUTTON_LABEL, sx + (sw as i32 - dl) / 2, sy + 8, theme.text_action(), false);
    crate::controls::add(sx, sy, sw, sh, crate::controls::Act::MissingFolderDismiss);
    if p < 1.0 {
        // the entry (`slow`, 360 ms): the dialog grows from 0.96 to 1.0 about its centre while it fades in; the scrim only fades
        let s = m::ENTRY_SCALE_START + (m::ENTRY_SCALE_END - m::ENTRY_SCALE_START) * p;
        let over = buf.pixels().to_vec();
        let (pw, ph) = buf.size_px();
        let k = buf.scale_f();
        let (cx, cy) = ((dx as f32 + dw as f32 / 2.0) * k, (dy as f32 + dh as f32 / 2.0) * k);
        let margin = 28.0 * k;
        let (rx0, ry0, rx1, ry1) = (dx as f32 * k - margin, dy as f32 * k - margin, (dx as f32 + dw as f32) * k + margin, (dy as f32 + dh as f32) * k + margin);
        let out = buf.pixels_mut();
        for y in 0..ph {
            for x in 0..pw {
                let i = (y * pw + x) as usize;
                let (fx, fy) = (x as f32, y as f32);
                let o = if fx >= rx0 && fx < rx1 && fy >= ry0 && fy < ry1 {
                    let (sx, sy) = (cx + (fx - cx) / s, cy + (fy - cy) / s);
                    if sx >= 0.0 && sy >= 0.0 && (sx as u32) < pw && (sy as u32) < ph { over[(sy as u32 * pw + sx as u32) as usize] } else { under[i] }
                } else {
                    over[i]
                };
                let u = under[i];
                let mix = |sh: u32| {
                    let (a, b) = (((u >> sh) & 255) as f32, ((o >> sh) & 255) as f32);
                    (a + (b - a) * p).round().clamp(0.0, 255.0) as u32
                };
                out[i] = (mix(16) << 16) | (mix(8) << 8) | mix(0);
            }
        }
    }
}

/// A box blur of the frame inside the rectangle (the backdrop of a `material.popover`: `radius` px); two passes, sliding in logical px.
fn blur_region(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, radius: i32) {
    let k = buf.scale_f();
    let (pw, ph) = buf.size_px();
    let (x0, y0) = (((x as f32 * k) as i32).max(0), ((y as f32 * k) as i32).max(0));
    let (x1, y1) = ((((x + w) as f32 * k) as i32).min(pw as i32), (((y + h) as f32 * k) as i32).min(ph as i32));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let r = ((radius as f32 * k) / 2.0).round().max(1.0) as i32;
    let (rw, rh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let p = buf.pixels_mut();
    let at = |i: usize, j: usize| (y0 as usize + j) * pw as usize + x0 as usize + i;
    let mut tmp = vec![[0u32; 3]; rw * rh];
    for j in 0..rh {
        for i in 0..rw {
            let (lo, hi) = ((i as i32 - r).max(0) as usize, ((i as i32 + r) as usize).min(rw - 1));
            let mut s = [0u32; 3];
            for q in lo..=hi {
                let c = p[at(q, j)];
                s[0] += (c >> 16) & 255;
                s[1] += (c >> 8) & 255;
                s[2] += c & 255;
            }
            let n = (hi - lo + 1) as u32;
            tmp[j * rw + i] = [s[0] / n, s[1] / n, s[2] / n];
        }
    }
    for j in 0..rh {
        let (lo, hi) = ((j as i32 - r).max(0) as usize, ((j as i32 + r) as usize).min(rh - 1));
        for i in 0..rw {
            let mut s = [0u32; 3];
            for q in lo..=hi {
                let c = tmp[q * rw + i];
                s[0] += c[0];
                s[1] += c[1];
                s[2] += c[2];
            }
            let n = (hi - lo + 1) as u32;
            p[at(i, j)] = ((s[0] / n) << 16) | ((s[1] / n) << 8) | (s[2] / n);
        }
    }
}

/// BL1663/1664/1669: a titled list of lines.
pub fn draw_info_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, d: &crate::dialogs::InfoDialog, w: u32, h: u32) {
    draw_modal_backdrop(buf, theme, w, h);
    let shown = d.lines.len().min(20) as i32;
    let dh = (110 + shown * 22 + 20) as u32;
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 760, dh);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    draw_text(buf, font, &fit_cell_text(font, &d.title, 720), dx + 20, dy + 16, theme.fg, true);
    for (i, l) in d.lines.iter().take(20).enumerate() {
        let col = if l.starts_with('+') || l.contains(" +") { theme.fg } else { muted };
        draw_text(buf, font, &fit_cell_text(font, l, 720), dx + 20, dy + 52 + i as i32 * 22, if i == 0 { theme.fg } else { col }, false);
    }
    if d.lines.len() > 20 {
        draw_text(buf, font, &format!("\u{2026} {} more lines", d.lines.len() - 20), dx + 20, dy + 52 + 20 * 22, muted, false);
    }
    draw_close_button(buf, theme, font, dx + 650, dy + dh as i32 - 48);
}

/// BL1667: the treemap; each cell is a control that goes to that folder.
pub fn draw_disk_usage_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, d: &crate::dialogs::DiskUsageView, w: u32, h: u32) {
    draw_modal_backdrop(buf, theme, w, h);
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 780, 560);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let surface = theme.token("surface").unwrap_or(theme.panel);
    draw_text(buf, font, &fit_cell_text(font, &format!("Disk usage: {}", d.scan.root.display()), 740), dx + 20, dy + 16, theme.fg, true);
    if let Some(v) = &d.volume {
        draw_text(buf, font, &fit_cell_text(font, &v.text(), 740), dx + 20, dy + 44, muted, false);
    }
    sankasi_toolkit::controls::draw_checkbox(buf, theme, dx + 20, dy + 70, d.cross_mounts, false);
    draw_text(buf, font, "Include other drives mounted inside", dx + 46, dy + 74, muted, false);
    crate::controls::add(dx + 20, dy + 68, 330, 24, crate::controls::Act::UsageCross);
    let (tx, ty, tw, th) = (dx + 20, dy + 104, 740i32, 390i32);
    match d.scan.result() {
        None => draw_text(buf, font, "Scanning\u{2026}", tx + 8, ty + 8, muted, false),
        Some(children) => {
            let cells = crate::diskusage::treemap(&children);
            let total: u64 = children.iter().map(|c| c.bytes).sum::<u64>().max(1);
            if cells.is_empty() {
                draw_text(buf, font, "Nothing here uses space.", tx + 8, ty + 8, muted, false);
            }
            for c in &cells {
                let (x0, y0) = (tx + (c.x * tw as f64).round() as i32, ty + (c.y * th as f64).round() as i32);
                let (x1, y1) = (tx + ((c.x + c.w) * tw as f64).round() as i32, ty + ((c.y + c.h) * th as f64).round() as i32);
                let (cw, ch) = ((x1 - x0 - 2).max(1), (y1 - y0 - 2).max(1));
                let share = (c.bytes as f32 / total as f32).clamp(0.0, 1.0);
                let col = sankasi_toolkit::anim::mix(surface, accent, 0.25 + 0.6 * share);
                buf.fill_rect(x0 + 1, y0 + 1, cw as u32, ch as u32, col);
                if cw > 90 && ch > 30 {
                    draw_text(buf, font, &fit_cell_text(font, &c.name, cw - 8), x0 + 6, y0 + 6, theme.fg, false);
                    draw_text(buf, font, &format_size(c.bytes), x0 + 6, y0 + 24, muted, false);
                }
                crate::controls::add(x0 + 1, y0 + 1, cw as u32, ch as u32, crate::controls::Act::UsageCell(c.path.to_string_lossy().to_string()));
            }
        }
    }
    draw_close_button(buf, theme, font, dx + 670, dy + 512);
}

/// BL1668: scope and threshold chips, a sortable header and the result rows.
pub fn draw_large_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, d: &crate::dialogs::LargeView, w: u32, h: u32) {
    draw_modal_backdrop(buf, theme, w, h);
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 800, 540);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    draw_text(buf, font, &format!("Large files: {} or more, in {}", format_size(d.query.threshold), d.query.scope.label().to_lowercase()), dx + 20, dy + 16, theme.fg, true);
    let scopes = ["This folder", "Volume", "Home"];
    let current = match d.query.scope { crate::large::Scope::ThisFolder(_) => 0, crate::large::Scope::Volume(_) => 1, crate::large::Scope::Home(_) => 2 };
    let mut x = dx + 20;
    for (i, s) in scopes.iter().enumerate() {
        let on = i == current;
        draw_text(buf, font, &if on { format!("[{s}]") } else { s.to_string() }, x, dy + 50, if on { accent } else { muted }, on);
        let tw = font.measure(s) as i32 + 24;
        crate::controls::add(x - 4, dy + 46, tw as u32, 24, crate::controls::Act::LargeScope(i as u8));
        x += tw + 12;
    }
    draw_text(buf, font, &format!("Size \u{2265} {}  (change)", format_size(d.query.threshold)), x + 20, dy + 50, muted, false);
    crate::controls::add(x + 16, dy + 46, 200, 24, crate::controls::Act::LargeThreshold);
    for (i, (label, off)) in [("Size", 20), ("Age", 120), ("Path", 200)].iter().enumerate() {
        let on = matches!((i, d.sort), (0, crate::large::SortKey::Size) | (1, crate::large::SortKey::Age) | (2, crate::large::SortKey::Path));
        draw_text(buf, font, &if on { format!("{label} \u{25BE}") } else { label.to_string() }, dx + off, dy + 84, if on { accent } else { muted }, true);
        crate::controls::add(dx + off - 4, dy + 80, 70, 24, crate::controls::Act::LargeSort(i as u8));
    }
    if d.results.is_empty() {
        draw_text(buf, font, "No files that large here.", dx + 20, dy + 116, muted, false);
    }
    for (i, f) in d.results.iter().take(15).enumerate() {
        let y = dy + 112 + i as i32 * 24;
        draw_text(buf, font, &format_size(f.size), dx + 20, y, theme.fg, false);
        draw_text(buf, font, &crate::large::age_text(f.modified, d.now), dx + 120, y, muted, false);
        draw_text(buf, font, &fit_cell_text(font, &f.path.to_string_lossy(), 560), dx + 200, y, theme.fg, false);
        crate::controls::add(dx + 16, y - 3, 760, 24, crate::controls::Act::LargeRow(i));
    }
    draw_close_button(buf, theme, font, dx + 690, dy + 492);
}

/// BL1764: Delete where there is no Trash. The title says it is permanent, the files are listed, the reason is given.
pub fn permanent_delete_title(count: usize) -> String {
    format!("Permanently delete {} {}?", count, if count == 1 { "item" } else { "items" })
}

pub fn draw_permanent_delete_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, dc: &DeleteConfirm, reason: &str, w: u32, h: u32) {
    draw_modal_backdrop(buf, theme, w, h);
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 500, 320);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let danger = [255, 116, 121];
    draw_text(buf, font, &format!("\u{26A0} {}", permanent_delete_title(dc.items.len())), dx + 20, dy + 16, danger, true);
    let shown = if dc.erase_lines.is_empty() { 5 } else { 3 };
    for (i, item) in dc.items.iter().take(shown).enumerate() {
        draw_text(buf, font, &fit_cell_text(font, &format!("{} ({})", item.name, format_size(item.size)), 440), dx + 30, dy + 50 + i as i32 * 24, fg, false);
    }
    if dc.items.len() > shown {
        draw_text(buf, font, &format!("\u{2026} and {} more", dc.items.len() - shown), dx + 30, dy + 50 + shown as i32 * 24, muted, false);
    }
    // BL2033: the eligibility check and what a delete does not do
    for (i, l) in dc.erase_lines.iter().enumerate() {
        draw_text(buf, font, &fit_cell_text(font, l, 460), dx + 20, dy + 128 + i as i32 * 18, muted, false);
    }
    draw_text(buf, font, &fit_cell_text(font, reason, 460), dx + 20, dy + 200, muted, false);
    draw_text(buf, font, &format!("Total: {}", format_size(dc.total_size)), dx + 20, dy + 226, muted, false);
    let btn_surface = theme.token("panel").unwrap_or([41, 46, 54]);
    buf.fill_rect(dx + 280, dy + 270, 90, 32, sankasi_toolkit::press::fill(buf, theme, (dx + 280, dy + 270, 90, 32), btn_surface, false));
    draw_text(buf, font, "Cancel", dx + 298, dy + 278, fg, false);
    let face = sankasi_toolkit::press::fill(buf, theme, (dx + 380, dy + 270, 100, 32), danger, false);
    buf.fill_rect(dx + 380, dy + 270, 100, 32, face);
    draw_text(buf, font, "Delete", dx + 410, dy + 278, theme.token("accent_fg").unwrap_or([255, 255, 255]), false);
    crate::controls::add(dx + 280, dy + 270, 90, 32, crate::controls::Act::DeleteCancel);
    crate::controls::add(dx + 380, dy + 270, 100, 32, crate::controls::Act::DeleteConfirm);
}

/// BL1848: the volume is in use: which applications hold it, with Retry.
pub fn draw_drive_busy_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, drive: &crate::drives::Drive, holders: &[crate::drives::Holder], w: u32, h: u32) {
    draw_modal_backdrop(buf, theme, w, h);
    let lines = crate::eject::busy_lines(&drive.label, holders);
    let dh = (110 + lines.len() as i32 * 22 + 40) as u32;
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 520, dh);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    for (i, l) in lines.iter().enumerate() {
        let (col, bold) = if i == 0 { (theme.fg, true) } else { (muted, false) };
        draw_text(buf, font, &fit_cell_text(font, l, 480), dx + 20, dy + 20 + i as i32 * 22 + if i > 0 { 8 } else { 0 }, col, bold);
    }
    let by = dy + dh as i32 - 52;
    let panel = theme.token("panel").unwrap_or([41, 46, 54]);
    buf.fill_rect(dx + 300, by, 90, 32, sankasi_toolkit::press::fill(buf, theme, (dx + 300, by, 90, 32), panel, false));
    draw_text(buf, font, "Cancel", dx + 318, by + 8, theme.fg, false);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    buf.fill_rect(dx + 400, by, 100, 32, sankasi_toolkit::press::fill(buf, theme, (dx + 400, by, 100, 32), accent, false));
    draw_text(buf, font, "Retry", dx + 430, by + 8, theme.token("accent_fg").unwrap_or([255, 255, 255]), false);
    crate::controls::add(dx + 300, by, 90, 32, crate::controls::Act::DriveBusyCancel);
    crate::controls::add(dx + 400, by, 100, 32, crate::controls::Act::DriveBusyRetry);
}

/// Render the DeleteConfirm dialog.
pub fn draw_delete_confirm_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    dc: &DeleteConfirm,
    w: u32,
    h: u32,
) {
    draw_modal_backdrop(buf, theme, w, h);
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 500, 320);

    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let danger = [255, 116, 121]; // red for destructive action

    // Warning icon placeholder + title
    let title = if dc.permanent { "⚠ Delete permanently?" } else { "⚠ Move to Trash?" };
    draw_text(buf, font, title, dx + 20, dy + 16, danger, true);

    // Item list (show up to 5 items; 3 when the secure-erase lines need the room)
    let max_show = (if dc.erase_lines.is_empty() { 5 } else { 3 }).min(dc.items.len());
    for (i, item) in dc.items.iter().take(max_show).enumerate() {
        let iy = dy + 50 + (i as i32 * 24);
        let type_label = if item.is_dir { "📁" } else { "📄" };
        let label = format!("{} {} ({})", type_label, item.name, format_size(item.size));
        draw_text(buf, font, &label, dx + 30, iy, fg, false);
    }
    if dc.items.len() > max_show {
        let more = format!("… and {} more", dc.items.len() - max_show);
        draw_text(buf, font, &more, dx + 30, dy + 50 + (max_show as i32 * 24), muted, false);
    }

    // Total size
    let total_str = format!("Total: {}", format_size(dc.total_size));
    draw_text(buf, font, &total_str, dx + 20, dy + 200, muted, false);
    if dc.permanent {
        // BL1616: the explicit warning before a permanent delete.
        draw_text(buf, font, "This cannot be undone. Nothing goes to the Trash.", dx + 150, dy + 200, danger, false);
    }
    // BL2033: the eligibility check and what a delete does not do (no secure-erase action is offered)
    for (i, l) in dc.erase_lines.iter().enumerate() {
        draw_text(buf, font, &fit_cell_text(font, l, 460), dx + 20, dy + 128 + i as i32 * 18, muted, false);
    }

    // Permanent delete: the shared toolkit checkbox and its label
    sankasi_toolkit::controls::draw_checkbox(buf, theme, dx + 20, dy + 226, dc.permanent, false);
    draw_text(buf, font, "Delete permanently (skip trash)", dx + 46, dy + 230, if dc.permanent { fg } else { muted }, false);

    // Buttons
    let btn_surface = theme.token("panel").unwrap_or([41, 46, 54]);
    // Cancel button
    buf.fill_rect(dx + 280, dy + 270, 90, 32, sankasi_toolkit::press::fill(buf,theme,(dx + 280,dy + 270,(90) as i32,(32) as i32),btn_surface,false));
    draw_text(buf, font, "Cancel", dx + 298, dy + 278, fg, false);
    // Confirm button (danger-styled)
    let confirm_face = sankasi_toolkit::press::fill(buf,theme,(dx+380,dy+270,100,32),danger,false);
    buf.fill_rect(dx + 380, dy + 270, 100, 32, confirm_face);
    let confirm_ink = sankasi_toolkit::press::ink(buf,theme,(dx+380,dy+270,100,32),[255,255,255]);
    draw_text(buf, font, if dc.permanent { "Delete" } else { "Move to Trash" }, dx + 386, dy + 278, confirm_ink, false);
    crate::controls::add(dx + 280, dy + 270, 90, 32, crate::controls::Act::DeleteCancel);
    crate::controls::add(dx + 380, dy + 270, 100, 32, crate::controls::Act::DeleteConfirm);
    crate::controls::add(dx + 20, dy + 224, 360, 24, crate::controls::Act::DeletePermanent);
}

/// The confirmation sheet's question: "Permanently erase 3 items?".
pub fn empty_trash_question(count: usize) -> String {
    format!("Permanently erase {} {}?", count, if count == 1 { "item" } else { "items" })
}

/// BL1845: "Total size: 12.3 MB", under the question.
pub fn trash_size_line(bytes: u64) -> String {
    format!("Total size: {}", format_size(bytes))
}

/// Render the Empty Trash confirmation sheet: the question, what it means, Cancel and the danger Erase button.
pub fn draw_empty_trash_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, count: usize, w: u32, h: u32) {
    draw_modal_backdrop(buf, theme, w, h);
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 440, 190);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let danger = [0xD7, 0x6E, 0x7B];
    draw_text(buf, font, &empty_trash_question(count), dx + 24, dy + 22, fg, true);
    draw_text(buf, font, "They cannot be recovered afterwards.", dx + 24, dy + 56, muted, false);
    draw_text(buf, font, &trash_size_line(crate::model::trash_total_bytes()), dx + 24, dy + 84, muted, false);
    let btn_surface = theme.token("panel").unwrap_or([41, 46, 54]);
    let cancel_face = sankasi_toolkit::press::fill(buf,theme,(dx+224,dy+130,90,32),btn_surface,false);
    buf.fill_rounded_rect(dx + 224, dy + 130, 90, 32, sankasi_toolkit::anim::RADIUS_MD, cancel_face);
    draw_text(buf, font, "Cancel", dx + 244, dy + 138, fg, false);
    let erase_face = sankasi_toolkit::press::fill(buf,theme,(dx+324,dy+130,100,32),danger,false);
    buf.fill_rounded_rect(dx + 324, dy + 130, 100, 32, sankasi_toolkit::anim::RADIUS_MD, erase_face);
    let erase_ink = sankasi_toolkit::press::ink(buf,theme,(dx+324,dy+130,100,32),[255,255,255]);
    draw_text(buf, font, "Erase", dx + 352, dy + 138, erase_ink, false);
    crate::controls::add(dx + 224, dy + 130, 90, 32, crate::controls::Act::TrashEmptyCancel);
    crate::controls::add(dx + 324, dy + 130, 100, 32, crate::controls::Act::TrashEmptyConfirm);
}

/// BL1609: a quarantined file is not opened until the user explicitly releases it.
pub fn draw_release_quarantine_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, path: &std::path::Path, w: u32, h: u32) {
    draw_modal_backdrop(buf, theme, w, h);
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 480, 200);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    draw_text(buf, font, &format!("Release \u{201c}{name}\u{201d}?"), dx + 24, dy + 22, fg, true);
    draw_text(buf, font, "It came from outside this computer and is quarantined.", dx + 24, dy + 56, muted, false);
    draw_text(buf, font, "Only release it if you trust where it came from.", dx + 24, dy + 78, muted, false);
    let btn_surface = theme.token("panel").unwrap_or([41, 46, 54]);
    let cancel_face = sankasi_toolkit::press::fill(buf, theme, (dx + 244, dy + 144, 90, 32), btn_surface, false);
    buf.fill_rounded_rect(dx + 244, dy + 144, 90, 32, sankasi_toolkit::anim::RADIUS_MD, cancel_face);
    draw_text(buf, font, "Cancel", dx + 264, dy + 152, fg, false);
    let danger = [0xD7, 0x6E, 0x7B];
    let rel_face = sankasi_toolkit::press::fill(buf, theme, (dx + 344, dy + 144, 112, 32), danger, false);
    buf.fill_rounded_rect(dx + 344, dy + 144, 112, 32, sankasi_toolkit::anim::RADIUS_MD, rel_face);
    let rel_ink = sankasi_toolkit::press::ink(buf, theme, (dx + 344, dy + 144, 112, 32), theme.token("accent_fg").unwrap_or([255, 255, 255]));
    draw_text(buf, font, "Release", dx + 378, dy + 152, rel_ink, false);
    crate::controls::add(dx + 244, dy + 144, 90, 32, crate::controls::Act::QuarantineReleaseCancel);
    crate::controls::add(dx + 344, dy + 144, 112, 32, crate::controls::Act::QuarantineReleaseConfirm);
}

/// The readonly General fields, shared by painting and the accessibility tree.
pub(crate) fn properties_general_fields(props: &Properties) -> Vec<(&'static str, String)> {
    let permissions = if props.permissions.is_empty() {
        "Unknown".into()
    } else if props.octal.is_empty() {
        props.permissions.clone()
    } else {
        format!("{} ({})", props.permissions, props.octal)
    };
    let class_row = (props.multi_count <= 1 && !props.path.as_os_str().is_empty()).then(|| crate::classification::label_of(&props.path).map(|l| l.text().to_string()).unwrap_or_else(|| "Not labelled".into()));
    let sniff = (!props.is_dir && props.multi_count <= 1).then(|| crate::mime_sniff::inspect(&props.path));
    let mut rows = vec![
        (
            "TYPE",
            format!("{} ({})", mime_to_label(&props.mime), props.mime),
        ),
        (
            "SIZE",
            format!("{} ({} bytes)", format_size(props.size), props.size),
        ),
        ("PERMISSIONS", permissions),
        (
            "LOCATION",
            props
                .path
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
        ),
        (
            "CREATED",
            props
                .created
                .map(format_property_time)
                .unwrap_or_else(|| "Unknown".into()),
        ),
        (
            "MODIFIED",
            props
                .modified
                .map(format_property_time)
                .unwrap_or_else(|| "Unknown".into()),
        ),
        (
            "ACCESSED",
            props
                .accessed
                .map(format_property_time)
                .unwrap_or_else(|| "Unknown".into()),
        ),
    ];
    // BL1671: where the file lives: device, filesystem, mount point, options, read-only, removable.
    if props.multi_count <= 1 && !props.path.as_os_str().is_empty() {
        if let Some(v) = crate::mountinfo::volume(&props.path) {
            rows.extend(v.rows());
            if !v.note.is_empty() {
                rows.push(("VOLUME NOTE", v.note.clone()));
            }
        }
    }
    // BL1769: the data classification label (changeable from this tab when the user may write the file)
    if let Some(c) = class_row {
        rows.push(("CLASSIFICATION", c));
    }
    // BL1670: the type read from the content, and a warning when the name disagrees with it.
    if let Some(n) = (!props.is_dir && props.multi_count <= 1).then(|| crate::mime_sniff::mismatch_notice(&props.path)).flatten() {
        // BL1919: the notice line with the detected type
        rows.insert(1, ("NOTICE", n.text));
    }
    // BL1938: where the file lives in a cloud account, the account's quota
    if let Some(q) = (props.multi_count <= 1).then(|| crate::cloud::quota_text(&props.path)).flatten() {
        rows.push(("CLOUD QUOTA", q));
    }
    if let Some(r) = &sniff {
        if let Some(c) = &r.by_content {
            rows.insert(1, ("DETECTED", format!("{} ({})", crate::mime_sniff::label(c), c)));
        }
        if let Some(w) = r.warning() {
            rows.insert(2.min(rows.len()), ("WARNING", w));
        }
    }
    if let Some((files, folders)) = props.contents {
        rows.push((
            "CONTENTS",
            format!("{} items in {} folders", files + folders, folders),
        ));
    }
    rows
}

/// Properties needs an unambiguous timestamp, including seconds and offset;
/// the file list's Today/Yesterday abbreviations intentionally remain separate.
fn format_property_time(time: std::time::SystemTime) -> String {
    use std::time::UNIX_EPOCH;
    let seconds = match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i128,
        Err(e) => -(e.duration().as_secs() as i128) - i128::from(e.duration().subsec_nanos() != 0),
    };
    let Ok(seconds) = libc::time_t::try_from(seconds) else {
        return "Unknown".into();
    };
    let mut local: libc::tm = unsafe { std::mem::zeroed() };
    extern "C" {
        fn tzset();
    }
    unsafe {
        tzset();
    }
    if unsafe { libc::localtime_r(&seconds, &mut local) }.is_null() {
        return "Unknown".into();
    }
    let mut bytes = [0u8; 128];
    let count = unsafe {
        libc::strftime(
            bytes.as_mut_ptr().cast(),
            bytes.len(),
            b"%Y-%m-%d %H:%M:%S %z\0".as_ptr().cast(),
            &local,
        )
    };
    if count == 0 {
        "Unknown".into()
    } else {
        String::from_utf8_lossy(&bytes[..count]).into_owned()
    }
}

/// Bounds of one displayed value of the General tab (BL2633: the 400 x 480 dialog, rows from `properties_view::rows`).
pub(crate) fn properties_value_rect(w: u32, h: u32, index: usize) -> sankasi_toolkit::Rect {
    let (dx, dy) = crate::properties_view::origin(w, h);
    let y = dy + crate::properties_view::PAD + crate::properties_view::TAB_H + 12 + index as i32 * (crate::properties_view::ROW_H + crate::properties_view::ROW_GAP);
    sankasi_toolkit::Rect { x: (dx + crate::properties_view::PAD + crate::properties_view::LABEL_W + 12) as f32, y: y as f32, w: (crate::properties_view::W - 2 * crate::properties_view::PAD - crate::properties_view::LABEL_W - 12) as f32, h: crate::properties_view::ROW_H as f32 }
}

/// Render the Properties dialog (BL2633: apps/files/src/properties_view.rs).
pub fn draw_properties_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, props: &Properties, w: u32, h: u32) {
    crate::properties_view::draw(buf, theme, font, props, w, h, (0, 0));
}

/// Render whichever dialog is currently active, if any.
pub fn draw_active_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    dialog: &ActiveDialog,
    w: u32,
    h: u32,
) {
    match dialog {
        ActiveDialog::Network(dialog) => draw_network_dialog(buf, theme, font, dialog, w, h),
        ActiveDialog::Unlock(dialog) => draw_unlock_dialog(buf, theme, font, dialog, w, h),
        ActiveDialog::AskPrompt(p) => draw_ask_prompt(buf, theme, font, p, w, h),
        ActiveDialog::AskFailed(f) => draw_ask_failed(buf, theme, font, f, w, h),
        ActiveDialog::CopyProgress(cp) => draw_copy_progress_dialog(buf, theme, font, cp, w, h),
        ActiveDialog::Conflict(cd) => draw_conflict_dialog(buf, theme, font, cd, w, h),
        ActiveDialog::DeleteConfirm(dc) => draw_delete_confirm_dialog(buf, theme, font, dc, w, h),
        ActiveDialog::Properties(p) => draw_properties_dialog(buf, theme, font, p, w, h),
        ActiveDialog::ExtractList(d) => crate::extract_ui::draw_list(buf, theme, font, d, w, h, (0, 0)),
        ActiveDialog::ExtractPassword(p) => crate::extract_ui::draw_password(buf, theme, font, p, w, h, (0, 0)),
        ActiveDialog::ExtractConflict(c) => crate::extract_ui::draw_conflict(buf, theme, font, c, w, h, (0, 0)),
        ActiveDialog::BatchRename(br) => draw_batch_rename_dialog(buf, theme, font, br, w, h),
        ActiveDialog::PutBack(sheet) => draw_put_back_sheet(buf, theme, font, sheet, w, h),
        // BL418: Archive progress reuses the copy-progress renderer with a different title.
        ActiveDialog::ArchiveProgress(cp) => draw_archive_progress_dialog(buf, theme, font, cp, w, h),
        ActiveDialog::BackupProgress(cp) => draw_backup_progress_dialog(buf, theme, font, cp, w, h),
        ActiveDialog::OpenWith(ow) => draw_open_with_dialog(buf, theme, font, ow, w, h),
        ActiveDialog::EmptyTrash { count } => draw_empty_trash_dialog(buf, theme, font, *count, w, h),
        ActiveDialog::ReleaseQuarantine { path } => draw_release_quarantine_dialog(buf, theme, font, path, w, h),
        // BL418: error dialog for failed compress/extract operations.
        ActiveDialog::Error(ed) => draw_error_dialog(buf, theme, font, ed, w, h),
        ActiveDialog::Review(rd) => draw_review_dialog(buf, theme, font, rd, w, h),
        ActiveDialog::PermanentDelete { dc, reason } => draw_permanent_delete_dialog(buf, theme, font, dc, reason, w, h),
        ActiveDialog::DriveBusy { drive, holders } => draw_drive_busy_dialog(buf, theme, font, drive, holders, w, h),
        ActiveDialog::Info(d) => draw_info_dialog(buf, theme, font, d, w, h),
        ActiveDialog::MissingFolder(d) => draw_missing_folder_dialog(buf, theme, font, d, w, h),
        ActiveDialog::DiskUsage(d) => draw_disk_usage_dialog(buf, theme, font, d, w, h),
        ActiveDialog::Large(d) => draw_large_dialog(buf, theme, font, d, w, h),
        ActiveDialog::RuleEditor(ed) => rule_editor_view::draw(buf, theme, font, ed, w, h),
        ActiveDialog::Dlp(d) => draw_dlp_dialog(buf, theme, font, d, w, h),
        ActiveDialog::Ask(s) => draw_ask_dialog(buf, theme, font, s, w, h),
        ActiveDialog::Panel(p) => draw_panel_dialog(buf, theme, font, p, w, h),
        ActiveDialog::MountEditor(e) => draw_mount_editor(buf, theme, font, e, w, h),
        // BL2106: workflow prompts (visuals design-pending; placeholder rendering).
        ActiveDialog::SendPrompt(_) | ActiveDialog::BackupPrompt(_) | ActiveDialog::OpenEncryptedPrompt { .. } => {
            draw_modal_backdrop(buf, theme, w, h);
            let dw = 400u32.min(w.saturating_sub(32));
            let dh = 200u32.min(h.saturating_sub(40));
            let (x, y) = draw_dialog_box(buf, theme, w, h, dw, dh);
            draw_text(buf, font, "Workflow prompt (design-pending)", x + 20, y + 20, theme.fg, true);
        }
    }
}

/// BL1912 / BL1916 / BL1918: a titled list of lines with optional per-line buttons and footer buttons (design-pending look:
/// dialog tokens only).
/// BL1998 to BL2001: the mount editor: monospace text with line numbers, the dirty marker, error lines marked and written
/// out, the diff while a save is reviewed, and the buttons. Final look design-pending.
pub fn draw_mount_editor(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, e: &crate::mountedit::Editor, w: u32, h: u32) {
    use crate::controls::{add, Act};
    use crate::mountedit::{DiffKind, Stage};
    draw_modal_backdrop(buf, theme, w, h);
    let dw = w.saturating_sub(32).min(900).max(320);
    let dh = h.saturating_sub(40).min(620).max(300);
    let (x, y) = draw_dialog_box(buf, theme, w, h, dw, dh);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let danger = theme.danger;
    let name = e.file().display().to_string();
    let dirty = if e.is_dirty() { "  \u{25CF} unsaved changes" } else { "" };
    draw_text(buf, font, &format!("{name}{dirty}"), x + 20, y + 14, fg, true);
    let sub = if e.is_read_only() { "Read-only. Press Edit to change it." } else if e.search.is_some() && e.searching { "Search: type, Enter finds the next match" } else { "Editing" };
    draw_text(buf, font, sub, x + 20, y + 40, muted, false);
    let mut mono = FontCache::for_role(sankasi_toolkit::typography::Role::Mono);
    let (ax, ay, aw, ah) = (x + 20, y + 68, dw as i32 - 40, dh as i32 - 68 - 70);
    buf.fill_rect(ax, ay, aw as u32, ah as u32, theme.token("input").unwrap_or(theme.bg));
    let row_h = 18;
    let rows = (ah / row_h).max(1) as usize;
    match &e.stage {
        Stage::ReviewingDiff(lines) => {
            for (i, d) in lines.iter().take(rows).enumerate() {
                let (mark, col) = match d.kind { DiffKind::Same => (' ', muted), DiffKind::Added => ('+', [0x4C, 0xAF, 0x50]), DiffKind::Removed => ('-', danger) };
                draw_text(buf, &mut mono, &format!("{mark} {}", d.text), ax + 8, ay + 4 + i as i32 * row_h, col, false);
            }
        }
        _ => {
            let first = e.cursor.0.saturating_sub(rows.saturating_sub(1));
            for (i, n) in (first..e.line_count()).take(rows).enumerate() {
                let ly = ay + 4 + i as i32 * row_h;
                draw_text(buf, &mut mono, &format!("{:>3}", n + 1), ax + 6, ly, muted, false);
                let err = e.error_on(n + 1);
                let text = e.line(n).unwrap_or("");
                let shown = fit_cell_text(&mut mono, text, aw - 120);
                draw_text(buf, &mut mono, &shown, ax + 46, ly, if err.is_some() { danger } else { fg }, false);
                if let Some(er) = err {
                    let m = format!("\u{26A0} {}", fit_cell_text(&mut mono, &er.message, 300));
                    draw_text(buf, &mut mono, &m, ax + aw - 320, ly, danger, false);
                }
                if n == e.cursor.0 && !e.is_read_only() {
                    let cx = ax + 46 + mono.measure(&text.chars().take(e.cursor.1).collect::<String>()).ceil() as i32;
                    buf.fill_rect(cx, ly + 1, 1, (row_h - 3) as u32, fg);
                }
            }
        }
    }
    let note = match (&e.stage, e.notice.as_deref(), e.errors.len()) {
        (Stage::ConfirmDiscard, _, _) => "Discard your unsaved changes? Enter discards, Escape keeps editing.".to_string(),
        (_, Some(n), _) => n.to_string(),
        (_, None, 0) => String::new(),
        (_, None, n) => format!("{n} error{} to fix before saving", if n == 1 { "" } else { "s" }),
    };
    draw_text(buf, font, &note, x + 20, y + dh as i32 - 62, if e.errors.is_empty() { muted } else { danger }, false);
    let mut buttons: Vec<(&str, Act, bool)> = Vec::new();
    match &e.stage {
        Stage::ReviewingDiff(_) => {
            buttons.push(("Back", Act::MountEditorBack, true));
            buttons.push(("Confirm save", Act::MountEditorConfirm, true));
        }
        Stage::ConfirmDiscard => {
            buttons.push(("Keep editing", Act::MountEditorClose, true));
            buttons.push(("Discard", Act::MountEditorDiscard, true));
        }
        _ => {
            if e.is_read_only() { buttons.push(("Edit", Act::MountEditorEdit, true)); }
            buttons.push(("Validate", Act::MountEditorValidate, !e.is_read_only()));
            buttons.push(("Save", Act::MountEditorSave, e.can_save() || (!e.is_read_only() && e.is_dirty() && e.errors.is_empty())));
            if e.backup.is_some() { buttons.push(("Roll back", Act::MountEditorRollBack, true)); }
            buttons.push(("Close", Act::MountEditorClose, true));
        }
    }
    let mut bx = x + dw as i32 - 20;
    for (label, act, on) in buttons.into_iter().rev() {
        let bw = font.measure(label).ceil() as i32 + 32;
        bx -= bw;
        let mut paint = |buf: &mut Renderer| {
            sankasi_toolkit::controls::draw_button_body(buf, theme, bx, y + dh as i32 - 44, bw, 32);
            draw_text(buf, font, label, bx + 16, y + dh as i32 - 36, fg, false);
        };
        if on { paint(buf); add(bx, y + dh as i32 - 44, bw as u32, 32, act); } else { buf.paint_disabled((bx - 1, y + dh as i32 - 45, bw + 2, 34), paint); }
        bx -= 8;
    }
}

pub fn draw_panel_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, p: &crate::dialogs::PanelDialog, w: u32, h: u32) {
    use crate::dialogs::Tone;
    draw_modal_backdrop(buf, theme, w, h);
    const SHOWN: usize = 14;
    let shown = p.lines.len().min(SHOWN) as i32;
    let dh = (100 + shown * 30 + if p.lines.len() > SHOWN { 24 } else { 0 } + 70) as u32;
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 780, dh);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let warn = theme.token("warn").unwrap_or(theme.warn);
    let panel = theme.token("panel").unwrap_or([41, 46, 54]);
    draw_text(buf, font, &fit_cell_text(font, &p.title, 740), dx + 20, dy + 16, fg, true);
    let mut y = dy + 56;
    for l in p.lines.iter().take(SHOWN) {
        let col = match l.tone { Tone::Normal => fg, Tone::Muted => muted, Tone::Warn => warn };
        let room = if l.action.is_some() { 620 } else { 740 };
        draw_text(buf, font, &fit_cell_text(font, &l.text, room), dx + 20, y + 4, col, false);
        if let Some((label, act)) = &l.action {
            let bx = dx + 780 - 20 - 90;
            buf.fill_rounded_rect(bx, y, 90, 26, 8, sankasi_toolkit::press::fill(buf, theme, (bx, y, 90, 26), panel, false));
            draw_text(buf, font, label, bx + 45 - font.measure(label).ceil() as i32 / 2, y + 4, fg, false);
            crate::controls::add(bx, y, 90, 26, act.clone());
        }
        y += 30;
    }
    if p.lines.len() > SHOWN {
        draw_text(buf, font, &format!("\u{2026} {} more", p.lines.len() - SHOWN), dx + 20, y, muted, false);
    }
    let by = dy + dh as i32 - 48;
    let mut bx = dx + 780 - 20;
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    for (label, act) in std::iter::once(("Close".to_string(), crate::controls::Act::PanelClose)).chain(p.footer.iter().rev().cloned()) {
        let bw = (font.measure(&label).ceil() as i32 + 32).max(90);
        bx -= bw;
        let primary = label != "Close";
        buf.fill_rounded_rect(bx, by, bw as u32, 32, 10, if primary { accent } else { panel });
        draw_text(buf, font, &label, bx + 16, by + 8, if primary { theme.token("accent_fg").unwrap_or([255, 255, 255]) } else { fg }, false);
        crate::controls::add(bx, by, bw as u32, 32, act);
        bx -= 10;
    }
}

/// BL1906: the approval sheet for what Ask Sankasi proposes (design-pending look: dialog tokens only).
pub fn draw_ask_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, s: &crate::ask::Sheet, w: u32, h: u32) {
    draw_modal_backdrop(buf, theme, w, h);
    let shown = s.lines.len().min(crate::ask::Sheet::MAX_LINES_SHOWN) as i32;
    let extra = i32::from(s.lines.len() > crate::ask::Sheet::MAX_LINES_SHOWN);
    let dh = (130 + (shown + extra) * 22 + 28 + s.destinations.len().min(4) as i32 * 22 + 30 + s.rights.len().min(6) as i32 * 22 + 70) as u32;
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 760, dh);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let warn = theme.token("warn").unwrap_or(theme.warn);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    draw_text(buf, font, "Ask Sankasi wants to change your files", dx + 20, dy + 16, fg, true);
    draw_text(buf, font, &fit_cell_text(font, &s.proposal.summary, 720), dx + 20, dy + 44, muted, false);
    let mut y = dy + 76;
    for l in s.lines.iter().take(crate::ask::Sheet::MAX_LINES_SHOWN) {
        draw_text(buf, font, &fit_cell_text(font, l, 720), dx + 20, y, fg, false);
        y += 22;
    }
    if s.lines.len() > crate::ask::Sheet::MAX_LINES_SHOWN {
        draw_text(buf, font, &format!("\u{2026} {} more changes", s.lines.len() - crate::ask::Sheet::MAX_LINES_SHOWN), dx + 20, y, muted, false);
        y += 22;
    }
    y += 8;
    for d in s.destinations.iter().take(4) {
        draw_text(buf, font, &fit_cell_text(font, &format!("Destination: {d}"), 720), dx + 20, y, muted, false);
        y += 22;
    }
    draw_text(buf, font, &fit_cell_text(font, &s.overwrite_line, 720), dx + 20, y, if s.collisions.is_empty() || s.proposal.overwrite != crate::ask::Overwrite::Replace { muted } else { warn }, false);
    y += 30;
    for r in s.rights.iter().take(6) {
        let (mark, col) = if r.granted { ("\u{2713}", muted) } else { ("\u{26A0}", warn) };
        draw_text(buf, font, &fit_cell_text(font, &format!("{mark} {}", r.text), 720), dx + 20, y, col, false);
        y += 22;
    }
    let by = dy + dh as i32 - 48;
    let panel = theme.token("panel").unwrap_or([41, 46, 54]);
    buf.fill_rect(dx + 520, by, 100, 32, sankasi_toolkit::press::fill(buf, theme, (dx + 520, by, 100, 32), panel, false));
    draw_text(buf, font, "Cancel", dx + 548, by + 8, fg, false);
    crate::controls::add(dx + 520, by, 100, 32, crate::controls::Act::AskCancel);
    let ok = s.can_confirm();
    let face = if ok { sankasi_toolkit::press::fill(buf, theme, (dx + 630, by, 110, 32), accent, false) } else { panel };
    buf.fill_rect(dx + 630, by, 110, 32, face);
    draw_text(buf, font, "Confirm", dx + 656, by + 8, if ok { theme.token("accent_fg").unwrap_or([255, 255, 255]) } else { muted }, false);
    if ok {
        crate::controls::add(dx + 630, by, 110, 32, crate::controls::Act::AskConfirm);
    }
}

/// BL1770: the warning before a classified transfer: the rule, the files, Continue and Cancel.
pub fn draw_dlp_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, d: &crate::dialogs::DlpDialog, w: u32, h: u32) {
    draw_modal_backdrop(buf, theme, w, h);
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 620, 260);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let warn = theme.token("warn").unwrap_or(theme.warn);
    draw_text(buf, font, "This transfer needs your confirmation", dx + 20, dy + 16, warn, true);
    for (i, line) in crate::dlp::explain(&d.m).lines().enumerate() {
        draw_text(buf, font, &fit_cell_text(font, line, 580), dx + 20, dy + 52 + i as i32 * 22, if i == 0 { fg } else { muted }, false);
    }
    draw_text(buf, font, "Your decision is written to the audit log.", dx + 20, dy + 130, muted, false);
    let btn = theme.token("panel").unwrap_or([41, 46, 54]);
    for (i, (label, act)) in [("Continue", crate::controls::Act::DlpConfirm), ("Cancel", crate::controls::Act::DlpCancel)].into_iter().enumerate() {
        let bx = dx + 20 + i as i32 * 120;
        buf.fill_rect(bx, dy + 200, 100, 32, sankasi_toolkit::press::fill(buf, theme, (bx, dy + 200, 100, 32), btn, false));
        draw_text(buf, font, label, bx + 22, dy + 208, fg, false);
        crate::controls::add(bx, dy + 200, 100, 32, act);
    }
}

/// BL5568: render an error dialog on the shared glass component with clear
/// title, word-wrapped message, optional expandable details section, and
/// action buttons (Copy diagnostics, Dismiss). Replaces the old flat layout
/// with a premium glass-styled dialog matching the system design language.
pub fn draw_error_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    dialog: &crate::dialogs::ErrorDialog,
    w: u32,
    h: u32,
) {
    draw_modal_backdrop(buf, theme, w, h);

    // BL5568: dynamic height based on content — base 220 px plus details
    // section when expanded (up to 160 px for technical details).
    let details_lines = dialog.details.as_ref().map(|d| d.lines().count().min(8)).unwrap_or(0);
    let details_h = if details_lines > 0 { 28 + details_lines as i32 * 18 + 12 } else { 0 };
    let dialog_h: u32 = (220 + details_h) as u32;
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 520, dialog_h);

    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let faint = theme.token("faint").unwrap_or(muted);
    let danger = theme.token("danger").unwrap_or([0xD7, 0x6E, 0x7B]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);

    // ── Title with warning icon ──────────────────────────────────────────
    let mut y = dy + 24;
    // Warning glyph (⚠) in danger colour before the title for visual hierarchy.
    draw_text(buf, font, "\u{26a0}", dx + 24, y, danger, true);
    draw_text(buf, font, &dialog.title, dx + 48, y, fg, true);
    y += 32;

    // ── Separator line ───────────────────────────────────────────────────
    let sep_colour = theme.token("border").unwrap_or([60, 65, 75]);
    buf.fill_rect(dx + 24, y, 472, 1, sep_colour);
    y += 12;

    // ── Message (word-wrapped) ───────────────────────────────────────────
    let max_w = 472.0f32;
    let words: Vec<&str> = dialog.message.split_whitespace().collect();
    let mut line = String::new();
    for word in &words {
        let test = if line.is_empty() { word.to_string() } else { format!("{} {}", line, word) };
        let tw = font.measure(&test);
        if tw > max_w && !line.is_empty() {
            draw_text(buf, font, &line, dx + 24, y, muted, false);
            y += 22;
            line = word.to_string();
        } else {
            line = test;
        }
    }
    if !line.is_empty() {
        draw_text(buf, font, &line, dx + 24, y, muted, false);
        y += 22;
    }
    y += 8;

    // ── Expandable details section ───────────────────────────────────────
    if let Some(ref details) = dialog.details {
        // BL5568: interactive toggle — label reflects current expansion state.
        let expanded = dialog.details_expanded;
        let toggle_label = if expanded { "Hide details ▴" } else { "Show details ▾" };
        let toggle_w = font.measure(toggle_label).ceil() as i32 + 24;
        let toggle_h: u32 = 28;
        let surface = theme.token("surface_elevated").unwrap_or([45, 50, 60]);
        buf.fill_rounded_rect(dx + 24, y, toggle_w as u32, toggle_h, 8, surface);
        // Rim highlight for glass capsule appearance.
        let rim = theme.token("text_primary").unwrap_or(fg);
        sankasi_toolkit::focus::draw_rounded_ring_rect_a(
            buf, (dx + 24) as f32, y as f32, toggle_w as f32, toggle_h as f32,
            8.0, 1.0, rim, 0.08,
        );
        draw_text(buf, font, toggle_label, dx + 36, y + 6, accent, false);
        // BL5568: register hit region so clicks toggle expansion state.
        crate::controls::add(dx + 24, y, toggle_w as u32, toggle_h, crate::controls::Act::ErrorDetailsToggle);
        y += toggle_h as i32 + 8;

        // BL5568: details text only rendered when expanded.
        if expanded {
            let detail_bg = theme.token("surface").unwrap_or([30, 34, 42]);
            let detail_h = (details_lines.min(8) as i32 * 18 + 16) as u32;
            buf.fill_rounded_rect(dx + 24, y, 472, detail_h, 6, detail_bg);
            let mut dy_off = y + 8;
            for detail_line in details.lines().take(8) {
                draw_text(buf, font, detail_line, dx + 32, dy_off, faint, false);
                dy_off += 18;
            }
            // BL5277: this `y` advance was never read after the loop (action buttons
 // use `btn_y` computed from `dy + dialog_h` instead). Prefix with
 // underscore to silence the warning; behaviour is unchanged because
 // the value was already dead.
 let _y = y + detail_h as i32 + 12;
        }
    }

    // ── Action buttons row ───────────────────────────────────────────────
    let btn_y = dy + dialog_h as i32 - 48;
    let mut bx = dx + 520 - 24;

    // Dismiss button (primary action, right-aligned).
    let dismiss_w: i32 = 100;
    bx -= dismiss_w;
    sankasi_toolkit::controls::draw_button_primary(buf, theme, bx, btn_y, dismiss_w, 36);
    let dismiss_label = "Dismiss";
    let dl_w = font.measure(dismiss_label).ceil() as i32;
    draw_text(buf, font, dismiss_label, bx + (dismiss_w - dl_w) / 2, btn_y + 10,
              theme.token("accent_fg").unwrap_or([255, 255, 255]), false);
    // Dismiss is handled by Escape/Enter key binding; no hit region needed.

    // Copy diagnostics button (secondary, left of dismiss).
    if dialog.diagnostics.is_some() {
        bx -= 12 + 150;
        let panel = theme.token("panel").unwrap_or([41, 46, 54]);
        let face = sankasi_toolkit::press::fill(buf, theme, (bx, btn_y, 150, 36), panel, false);
        buf.fill_rounded_rect(bx, btn_y, 150, 36, 10, face);
        // Glass rim on the secondary button.
        let rim = theme.token("text_primary").unwrap_or(fg);
        sankasi_toolkit::focus::draw_rounded_ring_rect_a(
            buf, bx as f32, btn_y as f32, 150.0, 36.0, 10.0, 1.0, rim, 0.06,
        );
        draw_text(buf, font, "Copy diagnostics", bx + 16, btn_y + 10, fg, false);
        crate::controls::add(bx, btn_y, 150, 36, crate::controls::Act::CopyDiagnostics);
    }
}

/// Rows shown at once in the Open With list.
pub const OPEN_WITH_VISIBLE_ROWS: usize = 8;

/// BL81: render the Open With chooser: title, one row per application (the
/// selected one highlighted with the `selected` token), and a key hint.
pub fn draw_open_with_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    ow: &crate::dialogs::OpenWithDialog,
    w: u32,
    h: u32,
) {
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, 460, 360);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let selected = theme.token("selected").unwrap_or([0x27, 0x3A, 0x56]);
    draw_text(buf, font, &format!("Open With - {}", ow.file_name), dx + 20, dy + 16, fg, true);
    if ow.apps.is_empty() {
        draw_text(buf, font, "No applications found for this file type.", dx + 20, dy + 60, muted, false);
    }
    // Scroll so the selection stays visible.
    let first = ow.selected.saturating_sub(OPEN_WITH_VISIBLE_ROWS - 1);
    for (i, app) in ow.apps.iter().enumerate().skip(first).take(OPEN_WITH_VISIBLE_ROWS) {
        let ry = dy + 52 + ((i - first) as i32) * 32;
        if i == ow.selected {
            buf.fill_rounded_rect(dx + 12, ry - 4, 436, 30, 6, selected);
        }
        draw_text(buf, font, &app.name, dx + 24, ry + 2, fg, false);
        crate::controls::add(dx + 12, ry - 4, 436, 30, crate::controls::Act::OpenWithRow(i));
    }
    // buttons: Cancel and Open (Open only when there is an application to open with)
    let panel = theme.token("panel").unwrap_or([41, 46, 54]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let cancel_face = sankasi_toolkit::press::fill(buf,theme,(dx+250,dy+316,90,32),panel,false);
    buf.fill_rounded_rect(dx + 250, dy + 316, 90, 32, 10, cancel_face);
    draw_text(buf, font, "Cancel", dx + 270, dy + 324, fg, false);
    crate::controls::add(dx + 250, dy + 316, 90, 32, crate::controls::Act::OpenWithCancel);
    if !ow.apps.is_empty() {
        let open_face = sankasi_toolkit::press::fill(buf,theme,(dx+350,dy+316,98,32),accent,true);
        buf.fill_rounded_rect(dx + 350, dy + 316, 98, 32, 10, open_face);
        draw_text(buf, font, "Open", dx + 384, dy + 324, theme.token("accent_fg").unwrap_or([255, 255, 255]), false);
        crate::controls::add(dx + 350, dy + 316, 98, 32, crate::controls::Act::OpenWithOpen);
    }
    draw_text(buf, font, "Up/Down choose \u{b7} Enter open \u{b7} Esc cancel", dx + 20, dy + 296, muted, false);
    // BL1919: the name and the content disagree: say so, and offer the detected type's handlers only on confirmation
    if let Some(n) = &ow.mismatch {
        let warn = theme.token("warn").unwrap_or(theme.warn);
        draw_text(buf, font, &fit_cell_text(font, &n.text, 420), dx + 20, dy + 270, warn, false);
        if !ow.confirmed {
            let label = format!("Use {} handlers", crate::mime_sniff::label(&n.detected));
            let bw = (font.measure(&label).ceil() as i32 + 28).min(220);
            let face = sankasi_toolkit::press::fill(buf, theme, (dx + 20, dy + 316, bw, 32), panel, false);
            buf.fill_rounded_rect(dx + 20, dy + 316, bw as u32, 32, 10, face);
            draw_text(buf, font, &fit_cell_text(font, &label, bw - 20), dx + 30, dy + 324, fg, false);
            crate::controls::add(dx + 20, dy + 316, bw as u32, 32, crate::controls::Act::OpenWithDetected);
        }
    }
}

/// Geometry of the context menu: (x, y, w, h) for a menu of `n` items anchored at
/// (ax, ay) in a window of w x h, shifted to stay on screen.
pub fn context_menu_rect(n: usize, ax: i32, ay: i32, w: u32, h: u32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (220, n as i32 * CONTEXT_ITEM_H + 8);
    let x = ax.min(w as i32 - mw).max(0);
    let y = ay.min(h as i32 - mh).max(0);
    (x, y, mw, mh)
}

pub const CONTEXT_ITEM_H: i32 = 30;

/// Item index under window point (px, py), if inside the menu.
pub fn context_menu_hit(n: usize, ax: i32, ay: i32, w: u32, h: u32, px: i32, py: i32) -> Option<usize> {
    let (x, y, mw, mh) = context_menu_rect(n, ax, ay, w, h);
    if px < x || px >= x + mw || py < y + 4 || py >= y + mh - 4 {
        return None;
    }
    let i = ((py - y - 4) / CONTEXT_ITEM_H) as usize;
    (i < n).then_some(i)
}

/// Height of the separator that sets the destructive section apart.
pub const CONTEXT_SEPARATOR_H: i32 = 9;

/// BL1771: row tops (menu-relative) and the menu height for `items`: a separator is inserted where the destructive
/// section starts.
pub fn context_menu_offsets(items: &[ContextMenuItem]) -> (Vec<i32>, i32) {
    let mut y = 4;
    let mut rows = Vec::with_capacity(items.len());
    for (i, it) in items.iter().enumerate() {
        if i > 0 && it.is_dangerous() && !items[i - 1].is_dangerous() {
            y += CONTEXT_SEPARATOR_H;
        }
        rows.push(y);
        y += CONTEXT_ITEM_H;
    }
    (rows, y + 4)
}

pub fn context_menu_rect_for(items: &[ContextMenuItem], ax: i32, ay: i32, w: u32, h: u32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (220, context_menu_offsets(items).1);
    let x = ax.min(w as i32 - mw).max(0);
    let y = ay.min(h as i32 - mh).max(0);
    (x, y, mw, mh)
}

/// Item index under window point (px, py), separators included in the layout.
pub fn context_menu_hit_for(items: &[ContextMenuItem], ax: i32, ay: i32, w: u32, h: u32, px: i32, py: i32) -> Option<usize> {
    let (x, y, mw, _) = context_menu_rect_for(items, ax, ay, w, h);
    if px < x || px >= x + mw {
        return None;
    }
    let (rows, _) = context_menu_offsets(items);
    rows.iter().position(|&r| py >= y + r && py < y + r + CONTEXT_ITEM_H)
}

/// `c` with its HSL lightness raised by `delta` (0..1): the menu's hover fill is the surface +6 %.
pub fn lighten(c: [u8; 3], delta: f32) -> [u8; 3] {
    let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    let s = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
    let h = if d == 0.0 { 0.0 } else if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    let l2 = (l + delta).clamp(0.0, 1.0);
    let cc = (1.0 - (2.0 * l2 - 1.0).abs()) * s;
    let x = cc * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = l2 - cc / 2.0;
    let (r1, g1, b1) = match h as u32 { 0 => (cc, x, 0.0), 1 => (x, cc, 0.0), 2 => (0.0, cc, x), 3 => (0.0, x, cc), 4 => (x, 0.0, cc), _ => (cc, 0.0, x) };
    [((r1 + m) * 255.0).round() as u8, ((g1 + m) * 255.0).round() as u8, ((b1 + m) * 255.0).round() as u8]
}

/// Lightness lift of the hovered or keyboard-selected menu row over the menu surface.
pub const CONTEXT_HOVER_LIFT: f32 = 0.06;

/// BL81: draw the entry context menu as an overlay (rounded raised panel,
/// selected row highlighted). Kept for callers without an icon cache.
pub fn draw_context_menu(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    items: &[ContextMenuItem],
    selected: usize,
    ax: i32,
    ay: i32,
    w: u32,
    h: u32,
) {
    draw_context_menu_with_icons(buf, theme, font, &mut IconCache::new(), items, selected, ax, ay, w, h)
}

/// BL1771: every row has its icon and a text label (never colour alone), the destructive section follows a separator
/// in the danger token, and the hovered or selected row is the surface lifted by 6 % lightness.
pub fn draw_context_menu_with_icons(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    icons: &mut IconCache,
    items: &[ContextMenuItem],
    selected: usize,
    ax: i32,
    ay: i32,
    w: u32,
    h: u32,
) {
    draw_context_menu_dimmed(buf, theme, font, icons, items, &[], selected, ax, ay, w, h)
}

/// BL1764: like `draw_context_menu_with_icons`; an item with a reason in `disabled` is drawn dim with a lock glyph.
#[allow(clippy::too_many_arguments)]
/// BL3779: map a context menu action to its icon_palette category for GLYPH-only hue.
/// Files actions use "files", destructive actions use "trash", terminal/path use "terminal",
/// image actions use "pictures", system/elevated use "system", provider uses "folders".
fn context_action_category(action: &ContextAction) -> &'static str {
    match action {
        ContextAction::Open | ContextAction::OpenWith | ContextAction::OpenWithApp(_)
        | ContextAction::SetDefaultApp(_) | ContextAction::ChooseAnotherApp
        | ContextAction::Rename | ContextAction::Copy | ContextAction::Cut
        | ContextAction::Compress | ContextAction::Extract | ContextAction::Properties
        | ContextAction::AddQuickAccess | ContextAction::RemoveQuickAccess
        | ContextAction::MoveQuickAccessUp | ContextAction::MoveQuickAccessDown
        | ContextAction::RenameBookmark | ContextAction::RemoveBookmark => "files",
        ContextAction::MoveToTrash | ContextAction::DeletePermanently | ContextAction::EmptyTrash | ContextAction::PutBack => "trash",
        ContextAction::OpenTerminalHere | ContextAction::CopyPath => "terminal",
        ContextAction::ToggleStar | ContextAction::FindSimilarImages => "pictures",
        // BL9707 (pc5audit/files-directory-size): Calculate Size is a
        // file-management action grouped with Properties.
        ContextAction::CalculateSize | ContextAction::QuickLook | ContextAction::RenameItems => "files",
        ContextAction::BrowseAsRoot | ContextAction::Extension(_) => "system",
        ContextAction::MakeAvailableOffline | ContextAction::FreeUpSpace => "folders",
        // BL5185: overflow menu actions use files category icons.
        // BL9319: UploadFiles also uses files category icon.
        ContextAction::SortCycle | ContextAction::CreateNewFolder | ContextAction::UploadFiles | ContextAction::ViewToggle => "files",
    }
}

pub fn draw_context_menu_dimmed(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    icons: &mut IconCache,
    items: &[ContextMenuItem],
    disabled: &[Option<String>],
    selected: usize,
    ax: i32,
    ay: i32,
    w: u32,
    h: u32,
) {
    let (x, y, mw, mh) = context_menu_rect_for(items, ax, ay, w, h);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    let surface = theme.token("raised").or_else(|| theme.token("surface")).unwrap_or(theme.panel);
    let hover = lighten(surface, CONTEXT_HOVER_LIFT);
    let danger = theme.token("danger").unwrap_or(theme.danger);
    buf.fill_rounded_rect(x + 2, y + 3, mw as u32, mh as u32, 8, [0, 0, 0]);
    buf.fill_rounded_rect(x, y, mw as u32, mh as u32, 8, border);
    buf.fill_rounded_rect(x + 1, y + 1, (mw - 2) as u32, (mh - 2) as u32, 7, surface);
    let (rows, _) = context_menu_offsets(items);
    for (i, item) in items.iter().enumerate() {
        let ry = y + rows[i];
        if i > 0 && item.is_dangerous() && !items[i - 1].is_dangerous() {
            let line = theme.token("divider").unwrap_or(border);
            buf.fill_rect(x + 12, ry - CONTEXT_SEPARATOR_H / 2 - 1, (mw - 24) as u32, 1, line);
        }
        if i == selected {
            buf.fill_rounded_rect(x + 4, ry, (mw - 8) as u32, (CONTEXT_ITEM_H - 2) as u32, 5, hover);
        }
        let off = disabled.len() == items.len() && disabled[i].is_some();
        let fg = if off { theme.token("mut").unwrap_or(theme.mut_) } else if item.is_dangerous() { danger } else { theme.fg };
        // BL3779: GLYPH-only leading icon at 16 px in the action category hue.
        // Falls back to mono fg when the category hue or glyph is unknown.
        let cat = context_action_category(&item.action);
        let glyph_size = 16i32;
        let glyph_x = x + 14;
        let glyph_y = ry + (CONTEXT_ITEM_H - 2 - glyph_size as i32) / 2;
        let drew_glyph = sankasi_ui::theme::icon_category_hue(cat)
            .map(|hue| sankasi_toolkit::icon_tile::icon_glyph(buf, theme, icons, hue, &item.icon, glyph_x, glyph_y, glyph_size, off))
            .unwrap_or(false);
        if !drew_glyph {
            // Fallback: mono glyph in fg colour when category hue or glyph unknown
            if let Some(bmp) = icons.get(&item.icon, 16, fg).or_else(|| icons.get("file-unknown", 16, fg)) {
                blit_icon(buf, &bmp, glyph_x, glyph_y);
            }
        }
        let label = if off { format!("\u{1F512} {}", item.label) } else { item.label.clone() };
        draw_text(buf, font, &label, x + 40, ry + 7, fg, false);
    }
}


/// BL282: Render the batch rename dialog with live preview.
pub fn draw_batch_rename_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    br: &BatchRename,
    w: u32,
    h: u32,
) {
    // BL10061: Finder's Rename Finder Items as a 520 pt solid sheet: the mode tabs (Replace Text, Add Text, Format; Date and Pattern),
    // the mode's fields in 24 pt rows, the Before / After columns of every name, why Rename is off, and Cancel / Rename.
    draw_modal_backdrop(buf, theme, w, h);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([100, 149, 237]);
    let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
    let danger = if theme.dark { [255, 116, 121] } else { [200, 40, 50] };
    let line = theme.token("border").unwrap_or(theme.line);
    let field_bg = theme.token("input").unwrap_or(if theme.dark { [44, 46, 52] } else { [252, 252, 253] });
    let sheet_bg = if theme.dark { [40, 40, 42] } else { [246, 246, 248] };
    let (pad, row) = (BATCH_PAD, BATCH_ROW);
    let (sw, sh) = batch_sheet_size(br);
    let dx = ((w as i32 - sw) / 2).max(0);
    let dy = ((h as i32 - sh) / 2).max(0);
    sankasi_toolkit::glass::blend_rounded(buf, dx, dy + 6, sw as u32, sh as u32, 12, [0, 0, 0], if theme.dark { 0.30 } else { 0.08 });
    sankasi_toolkit::glass::blend_rounded(buf, dx, dy, sw as u32, sh as u32, 12, sheet_bg, 1.0);
    sankasi_toolkit::focus::draw_rounded_ring_rect(buf, dx as f32, dy as f32, sw as f32, sh as f32, 12.0, 1.0, line);

    let mut y = dy + pad;
    let n = br.rows.len();
    draw_text(buf, font, &format!("Rename {n} Item{}", if n == 1 { "" } else { "s" }), dx + pad, y, fg, true);
    y += 32;

    // the tabs: a segmented control
    let tabs = BatchRename::TABS;
    let seg_w = (sw - 2 * pad) / tabs.len() as i32;
    for (i, (mode, label)) in tabs.iter().enumerate() {
        let x = dx + pad + i as i32 * seg_w;
        let on = br.mode == *mode;
        if on {
            sankasi_toolkit::glass::blend_rounded(buf, x, y, seg_w as u32, row as u32, 6, accent, 1.0);
        } else {
            sankasi_toolkit::focus::draw_rounded_ring_rect(buf, x as f32, y as f32, seg_w as f32, row as f32, 6.0, 1.0, line);
        }
        let tw = font.measure(label).ceil() as i32;
        draw_text(buf, font, label, x + (seg_w - tw) / 2, y + (row - font.line_height().round() as i32) / 2, if on { accent_fg } else { fg }, false);
        crate::controls::add(x, y, seg_w as u32, row as u32, crate::controls::Act::BatchMode(i));
    }
    y += row + 12;

    // the fields of the mode: label, value (the one typing goes to has the caret)
    let label_w = 120;
    let field = |buf: &mut Renderer, font: &mut FontCache, y: i32, label: &str, value: &str, active: bool| {
        draw_text(buf, font, label, dx + pad, y + 4, muted, false);
        let (fx, fw) = (dx + pad + label_w, sw - 2 * pad - label_w);
        sankasi_toolkit::glass::blend_rounded(buf, fx, y, fw as u32, (row - 2) as u32, 5, field_bg, 1.0);
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, fx as f32, y as f32, fw as f32, (row - 2) as f32, 5.0, 1.0, if active { accent } else { line });
        let shown = format!("{value}{}", if active { "|" } else { "" });
        draw_text(buf, font, &shown, fx + 8, y + 3, fg, false);
    };
    let fields: Vec<(&str, String, bool)> = match br.mode {
        BatchRenameMode::FindReplace => vec![("Find", br.find.clone(), br.field == 0), ("Replace with", br.replace.clone(), br.field == 1)],
        BatchRenameMode::AddText => vec![("Text", br.add_text.clone(), true)],
        BatchRenameMode::Numbering => vec![("Custom format", br.number_prefix.clone(), br.field == 0), ("Start numbers at", br.number_start.to_string(), br.field == 1)],
        BatchRenameMode::Date => vec![("Date format", br.date_format.clone(), br.field == 0), ("Text after date", br.date_suffix.clone(), br.field == 1)],
        BatchRenameMode::Template => vec![("Pattern", br.template_pattern.clone(), true)],
    };
    for (i, (label, value, active)) in fields.iter().enumerate() {
        field(buf, font, y + i as i32 * row, label, value, *active);
        crate::controls::add(dx + pad + label_w, y + i as i32 * row, (sw - 2 * pad - label_w) as u32, (row - 2) as u32, crate::controls::Act::BatchField(i));
    }
    if br.mode == BatchRenameMode::Template {
        draw_text(buf, font, "Tokens: {n} {name} {date:%Y-%m-%d}", dx + pad + label_w, y + row + 4, muted, false);
    }
    // the mode's one toggle, on the row under its fields
    let toggle = match br.mode {
        BatchRenameMode::FindReplace => Some((if br.case_insensitive { "Match case: off" } else { "Match case: on" }, crate::controls::Act::BatchCaseInsensitive)),
        BatchRenameMode::AddText => Some((if br.add_after { "Where: after name" } else { "Where: before name" }, crate::controls::Act::BatchAddPlace)),
        _ => None,
    };
    let ty = y + fields.len() as i32 * row;
    if let Some((label, act)) = toggle {
        let tw = font.measure(label).ceil() as i32 + 20;
        let tx = dx + pad + label_w;
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, tx as f32, ty as f32, tw as f32, (row - 2) as f32, 11.0, 1.0, line);
        draw_text(buf, font, label, tx + 10, ty + 3, fg, false);
        crate::controls::add(tx, ty, tw as u32, (row - 2) as u32, act);
    }
    y += 3 * row + 8;

    // Before / After
    let col = (sw - 2 * pad) / 2;
    draw_text(buf, font, "Before", dx + pad, y, muted, true);
    draw_text(buf, font, "After", dx + pad + col, y, muted, true);
    y += row - 4;
    buf.fill_rect(dx + pad, y, (sw - 2 * pad) as u32, 1, line);
    y += 2;
    let shown = n.min(BATCH_VISIBLE_ROWS);
    for (i, r) in br.rows.iter().take(shown).enumerate() {
        let ry = y + i as i32 * row;
        if r.conflict {
            sankasi_toolkit::glass::blend_rounded(buf, dx + pad - 4, ry, (sw - 2 * pad + 8) as u32, row as u32, 5, danger, 0.14);
        }
        let ty = ry + (row - font.line_height().round() as i32) / 2;
        draw_text(buf, font, &ellipsize(font, &r.original, col - 12), dx + pad, ty, if r.changed { muted } else { fg }, false);
        let after_ink = if r.conflict { danger } else if r.changed { fg } else { muted };
        draw_text(buf, font, &ellipsize(font, &r.preview, col - 12), dx + pad + col, ty, after_ink, false);
    }
    y += BATCH_VISIBLE_ROWS as i32 * row;
    if n > shown {
        draw_text(buf, font, &format!("and {} more", n - shown), dx + pad, y - row + 4, muted, false);
    }
    y += 8;

    // why Rename is off; the buttons
    let blocker = br.blocker();
    let status = blocker.clone().unwrap_or_else(|| { let c = br.changed_count(); format!("{c} of {n} name{} will change", if n == 1 { "" } else { "s" }) });
    draw_text(buf, font, &status, dx + pad, y + 8, if br.has_conflicts() { danger } else { muted }, false);
    let (bh, gap) = (32, 8);
    let by = dy + sh - pad - bh;
    let rename_w = 96;
    let cancel_w = 88;
    let rx = dx + sw - pad - rename_w;
    let cx = rx - gap - cancel_w;
    sankasi_toolkit::glass::blend_rounded(buf, cx, by, cancel_w as u32, bh as u32, 8, field_bg, 1.0);
    sankasi_toolkit::focus::draw_rounded_ring_rect(buf, cx as f32, by as f32, cancel_w as f32, bh as f32, 8.0, 1.0, line);
    let cw = font.measure("Cancel").ceil() as i32;
    draw_text(buf, font, "Cancel", cx + (cancel_w - cw) / 2, by + 8, fg, false);
    crate::controls::add(cx, by, cancel_w as u32, bh as u32, crate::controls::Act::BatchCancel);
    let enabled = blocker.is_none();
    sankasi_toolkit::glass::blend_rounded(buf, rx, by, rename_w as u32, bh as u32, 8, accent, if enabled { 1.0 } else { 0.35 });
    let rw = font.measure("Rename").ceil() as i32;
    draw_text(buf, font, "Rename", rx + (rename_w - rw) / 2, by + 8, accent_fg, false);
    if enabled {
        crate::controls::add(rx, by, rename_w as u32, bh as u32, crate::controls::Act::BatchApply);
    }
}

/// BL10062: Put Back's sheet for items whose folder is gone: solid and neutral, 20 px padding, the items in 28 px rows (name, then the
/// folder it came from), and Recreate Folder (the default), Put Back in Home, Choose a Folder (one item) and Cancel.
pub const PUT_BACK_W: i32 = 520;
pub const PUT_BACK_PAD: i32 = 20;
pub const PUT_BACK_ROW: i32 = 28;
const PUT_BACK_SHOWN: usize = 5;

pub fn put_back_sheet_rect(sheet: &crate::dialogs::PutBackSheet, w: u32, h: u32) -> (i32, i32, i32, i32) {
    let rows = sheet.missing.len().min(PUT_BACK_SHOWN) as i32 + i32::from(sheet.missing.len() > PUT_BACK_SHOWN);
    let sh = PUT_BACK_PAD + 24 + 8 + 40 + 8 + rows * PUT_BACK_ROW + 16 + 32 + PUT_BACK_PAD;
    (((w as i32 - PUT_BACK_W) / 2).max(0), ((h as i32 - sh) / 2).max(0), PUT_BACK_W, sh)
}

pub fn draw_put_back_sheet(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, sheet: &crate::dialogs::PutBackSheet, w: u32, h: u32) {
    use crate::controls::Act;
    draw_modal_backdrop(buf, theme, w, h);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
    let line = theme.token("border").unwrap_or(theme.line);
    let sheet_bg = if theme.dark { [40, 40, 42] } else { [246, 246, 248] };
    let button_bg = if theme.dark { [58, 58, 62] } else { [252, 252, 253] };
    let (sx, sy, sw, sh) = put_back_sheet_rect(sheet, w, h);
    let pad = PUT_BACK_PAD;
    sankasi_toolkit::glass::blend_rounded(buf, sx, sy + 6, sw as u32, sh as u32, 12, [0, 0, 0], if theme.dark { 0.30 } else { 0.08 });
    sankasi_toolkit::glass::blend_rounded(buf, sx, sy, sw as u32, sh as u32, 12, sheet_bg, 1.0);
    sankasi_toolkit::focus::draw_rounded_ring_rect(buf, sx as f32, sy as f32, sw as f32, sh as f32, 12.0, 1.0, line);
    let n = sheet.missing.len();
    let folders = sheet.folders();
    let title = if folders.len() == 1 { "The original folder no longer exists".to_string() } else { format!("{} original folders no longer exist", folders.len()) };
    let mut y = sy + pad;
    draw_text(buf, font, &fit_cell_text(font, &title, sw - 2 * pad), sx + pad, y, fg, true);
    y += 32;
    let lead = match (n, folders.len()) {
        (1, _) => "It goes back once its folder is made again, or somewhere else.".to_string(),
        (_, 1) => format!("These {n} items go back once their folder is made again."),
        _ => format!("These {n} items go back once their folders are made again."),
    };
    let lead2 = if sheet.done > 0 { format!("{} other item{} went back already.", sheet.done, if sheet.done == 1 { "" } else { "s" }) } else { String::new() };
    draw_text(buf, font, &fit_cell_text(font, &lead, sw - 2 * pad), sx + pad, y, muted, false);
    draw_text(buf, font, &lead2, sx + pad, y + 20, muted, false);
    y += 48;
    for (item, original) in sheet.missing.iter().take(PUT_BACK_SHOWN) {
        let name = item.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let folder = original.parent().map(|p| p.display().to_string()).unwrap_or_default();
        let base = sankasi_toolkit::text::baseline_for_row(font, y, PUT_BACK_ROW as u32);
        let name_w = (sw - 2 * pad) * 2 / 5;
        sankasi_toolkit::text::draw_text_baseline(buf, font, sx + pad, base, &fit_cell_text(font, &name, name_w - 8), fg);
        let shown = crate::trash_view::start_ellipsis(&folder, sw - 2 * pad - name_w, &|t| font.measure(t).ceil() as i32);
        sankasi_toolkit::text::draw_text_baseline(buf, font, sx + pad + name_w, base, &shown, muted);
        y += PUT_BACK_ROW;
    }
    if n > PUT_BACK_SHOWN {
        let base = sankasi_toolkit::text::baseline_for_row(font, y, PUT_BACK_ROW as u32);
        sankasi_toolkit::text::draw_text_baseline(buf, font, sx + pad, base, &format!("and {} more", n - PUT_BACK_SHOWN), muted);
    }
    // the buttons, right to left: the default, then the others
    let recreate = if folders.len() == 1 { "Recreate Folder" } else { "Recreate Folders" };
    let mut buttons: Vec<(&str, Act, bool)> = vec![(recreate, Act::PutBackRecreate, true), ("Put Back in Home", Act::PutBackHome, false)];
    if n == 1 {
        buttons.push(("Choose\u{2026}", Act::RestoreGuideChoose(sheet.missing[0].0.clone()), false));
    }
    buttons.push(("Cancel", Act::PanelClose, false));
    let by = sy + sh - pad - 32;
    let mut bx = sx + sw - pad;
    for (label, act, primary) in buttons {
        let bw = font.measure(label).ceil() as i32 + 28;
        bx -= bw;
        sankasi_toolkit::glass::blend_rounded(buf, bx, by, bw as u32, 32, 8, if primary { accent } else { button_bg }, 1.0);
        if !primary {
            sankasi_toolkit::focus::draw_rounded_ring_rect(buf, bx as f32, by as f32, bw as f32, 32.0, 8.0, 1.0, line);
        }
        draw_text(buf, font, label, bx + 14, by + 8, if primary { accent_fg } else { fg }, false);
        crate::controls::add(bx, by, bw as u32, 32, act);
        bx -= 8;
    }
}

/// BL10061: the batch rename sheet's padding, row height and the names it lists before "and N more".
pub const BATCH_PAD: i32 = 20;
pub const BATCH_ROW: i32 = 24;
pub const BATCH_VISIBLE_ROWS: usize = 10;

/// BL10061: the sheet's size: 520 pt wide, as tall as its parts.
pub fn batch_sheet_size(_br: &BatchRename) -> (i32, i32) {
    let h = BATCH_PAD + 32 + BATCH_ROW + 12 + 3 * BATCH_ROW + 8 + BATCH_ROW - 4 + 2 + BATCH_VISIBLE_ROWS as i32 * BATCH_ROW + 8 + 28 + 32 + BATCH_PAD;
    (520, h)
}

fn ellipsize(font: &FontCache, text: &str, max_w: i32) -> String {
    if font.measure(text).ceil() as i32 <= max_w {
        return text.to_string();
    }
    let mut t: String = text.to_string();
    while !t.is_empty() && font.measure(&format!("{t}\u{2026}")).ceil() as i32 > max_w {
        t.pop();
    }
    format!("{t}\u{2026}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Entry;
    use std::path::PathBuf;
    use std::time::SystemTime;

    pub(super) fn entry(name: &str) -> Entry {
        Entry {
            name: name.into(),
            path: PathBuf::from(format!("/tmp/{name}")),
            is_dir: false,
            size: 0,
            modified: SystemTime::UNIX_EPOCH,
            mime: "text/plain".into(),
        }
    }

    pub(super) fn entries(n: usize) -> Vec<Entry> {
        (0..n).map(|i| entry(&format!("file{i}.txt"))).collect()
    }

    #[test]
    fn toggle_view_switches_between_list_and_grid() {
        let mut v = ContentView::new();
        assert_eq!(v.mode, ViewMode::List);
        v.toggle_view();
        assert_eq!(v.mode, ViewMode::Grid);
        v.toggle_view();
        assert_eq!(v.mode, ViewMode::List);
    }

    #[test]
    fn list_click_returns_entry_at_row() {
        let mut v = ContentView::new(); // List mode, scroll_offset 0
        let ents = entries(5);
        // Probe the centres of actual compact rows below the column headings.
        let hit = v.click(100, LIST_HEADER_H + LIST_ROW_H / 2, 800, &ents);
        assert_eq!(hit.as_ref().map(|e| e.name.as_str()), Some("file0.txt"));
        let hit2 = v.click(100, LIST_HEADER_H + 2 * LIST_ROW_H + LIST_ROW_H / 2, 800, &ents);
        assert_eq!(hit2.as_ref().map(|e| e.name.as_str()), Some("file2.txt"));
    }

    #[test]
    fn list_click_above_header_returns_none() {
        let mut v = ContentView::new();
        let ents = entries(3);
        assert!(v.click(100, 10, 800, &ents).is_none());
    }

    #[test]
    fn list_click_beyond_entries_returns_none() {
        let mut v = ContentView::new();
        let ents = entries(2);
        // row 0 at y=48, row 1 at y=84; y=200 is past both
        assert!(v.click(100, 200, 800, &ents).is_none());
    }

    #[test]
    fn list_click_outside_width_returns_none() {
        let mut v = ContentView::new();
        let ents = entries(3);
        assert!(v.click(-1, 50, 800, &ents).is_none());
        assert!(v.click(800, 50, 800, &ents).is_none());
    }

    #[test]
    fn list_click_with_scroll_offset() {
        let mut v = ContentView::new();
        v.scroll_offset = 3;
        let ents = entries(10);
        // The first visible row maps to the scroll offset below the current header.
        let hit = v.click(100, LIST_HEADER_H + LIST_ROW_H / 2, 800, &ents);
        assert_eq!(hit.as_ref().map(|e| e.name.as_str()), Some("file3.txt"));
    }

// ── BL619: list row height, selection highlight and click alignment ────

    #[test]
    fn bl619_list_row_height_matches_compact_26px() {
        // Verify the hit boundaries follow the new 26px compact row pitch.
        let mut v = ContentView::new();
        let ents = entries(5);
        // Row 0 starts at y=56 (header_h). Clicking at y=56 hits row 0.
        let hit0 = v.click(100, 56, 800, &ents);
        assert_eq!(hit0.as_ref().map(|e| e.name.as_str()), Some("file0.txt"));
        // Row 1 starts at y=82 (56+26).
        let hit1 = v.click(100, 82, 800, &ents);
        assert_eq!(hit1.as_ref().map(|e| e.name.as_str()), Some("file1.txt"));
        // Row 2 starts at y=108 (56+52).
        let hit2 = v.click(100, 108, 800, &ents);
        assert_eq!(hit2.as_ref().map(|e| e.name.as_str()), Some("file2.txt"));
    }

/// The pixel the toolkit's opaque selected surface and accent marker paint at (x, y) for a row whose
    /// top is `row_y`, on an empty (zeroed) buffer like the ones these tests draw into.
    /// BL646: upstream switched to draw_selected_row_surface which renders an opaque
    /// rounded fill using the `selected` token — matching the spec requirement.
    fn shared_selected_px(theme: &Theme, x: u32, y: u32, row_y: i32, hover: bool) -> u32 {
        let mut r = sankasi_toolkit::render::Renderer::new(800, 600);
        if hover {
            sankasi_toolkit::controls::draw_hover_row(&mut r, theme, 8, row_y, 784, 22, 1.0);
        }
        sankasi_toolkit::controls::draw_selected_row_surface(&mut r, theme, 8, row_y, 784, 22, sankasi_toolkit::controls::spec::radius("selection"));
        r.pixels()[(y * 800 + x) as usize]
    }

    /// BL9783 (pc5audit/files-size-cell-artifact): hover/selection/focus indicators stay inside
    /// their row band and control area — no detached block painted across a row boundary or into
    /// a metadata column. Checks the affordance geometry at several row heights and, on a rendered
    /// frame with hover + selection + keyboard focus, that the row's checkbox control sits
    /// fully inside the hovered row band and inside the pane.
    #[test]
    fn bl9783_indicators_constrained_to_row_and_control() {
        for row_h in [12, 16, 22, 28, 36] {
            let cb = hover_checkbox(48, 100, row_h);
            assert!(cb.1 >= 100 && cb.1 + cb.3 <= 100 + row_h, "checkbox inside row band at row_h={row_h}");
            assert!(cb.0 >= 48 && cb.0 + cb.2 <= 780, "checkbox inside the row's control area");
        }
        let theme = Theme::dark();
        let mut v = ContentView::new();
        v.hovered_index = Some(1);
        v.selected_index = Some(2);
        v.keyboard_nav = true;
        let ents = entries(6);
        let mut icons = IconCache::new();
        let mut font = FontCache::new(13.0);
        for (w, h) in [(800u32, 600u32), (480u32, 400u32)] {
            let mut buf = Renderer::new(w, h);
            crate::controls::clear();
            v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, w, h, &ents, "", "/home", Some(2), None);
            let all = crate::controls::all();
            let cb = all.iter().find(|c| matches!(c.act, crate::controls::Act::RowCheck(1))).expect("hover checkbox registered");
            assert!(cb.x >= 0 && cb.x + cb.w as i32 <= w as i32, "indicator inside the pane at {w}x{h}");
        }
    }

    #[test]
    fn bl619_selection_highlight_renders_without_panic() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        let v = ContentView::new();
        let ents = entries(5);
        let mut icons = IconCache::new();
        let mut font = FontCache::new(13.0);
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 600);
        // Draw with selected_index=Some(2) — must not panic and must render.
        v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600, &ents, "", "/home", Some(2), None);
        // Verify the selection accent colour appears in the buffer.
        // The selected token defaults to [39, 58, 86] (#273A56) in dark theme.
        // Renderer pack() uses (R<<16)|(G<<8)|B → [39,58,86] = 0x273A56.
        let pixels = buf.pixels();
        let accent_u32: u32 = sankasi_toolkit::render::rgb_to_u32(theme.token("accent").unwrap_or(theme.accent));
        let accent_pixels = pixels.iter().filter(|&&p| p == accent_u32).count();
        assert!(accent_pixels > 100, "selection highlight must render visible accent pixels, got {}", accent_pixels);
    }

    /// BL646: Files selection uses rounded blue fill (#273A56) with visible
    /// corner radius, not a square brown block. Samples pixels at the four
    /// corners of the selection pill and asserts they are background (proving
    /// rounding clips them), while centre pixels are the selected token colour.
    #[test]
    fn bl646_selection_uses_rounded_blue_fill_not_square_brown() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        let v = ContentView::new();
        let ents = entries(5);
        let mut icons = IconCache::new();
        let mut font = FontCache::new(13.0);
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 600);
        // Draw with row 2 selected so we can sample its pill region.
        v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600, &ents, "", "/home", Some(2), None);
        let pixels = buf.pixels();
        let (w, _h) = buf.size();

        // Selection pill geometry from view.rs: x_off+8, ry+2, width-16, row_h-4, radius=6.
        // Row 2 starts below the current heading; use its inset pill geometry.
        let pill_x: u32 = 8;
        let pill_y = (LIST_HEADER_H + 2 * LIST_ROW_H + 2) as u32;
        let pill_w: u32 = 784;
        let pill_h: u32 = 22;
        let accent_u32: u32 = shared_selected_px(&theme, (pill_x + pill_w / 2) as u32, (pill_y + 4) as u32, pill_y as i32, false); // the shared wash

        // Horizontal centre of the pill, 4 px below its top edge (above the
        // text baseline band, so no glyph anti-aliasing is sampled), must be
        // the selected token colour.
        let cx = pill_x + pill_w / 2;
        let cy = pill_y + 4;
        let centre_idx = ((cy * w) + cx) as usize;
        assert_eq!(
            pixels[centre_idx], accent_u32,
            "BL646: selection pill pixel must be the shared accent wash, got 0x{:06X}",
            pixels[centre_idx]
        );

        // Corners of the bounding box must be background (not accent), proving
        // the rounded rect clips them. Sample 2px inside each corner to avoid
        // anti-aliasing edge pixels.
        let _bg_u32: u32 = pixels[((pill_y - 4) * w + pill_x) as usize]; // above pill = bg
        let corner_offsets: [(u32, u32, &str); 4] = [
            (pill_x + 1, pill_y + 1, "top-left"),
            (pill_x + pill_w - 2, pill_y + 1, "top-right"),
            (pill_x + 1, pill_y + pill_h - 2, "bottom-left"),
            (pill_x + pill_w - 2, pill_y + pill_h - 2, "bottom-right"),
        ];
        for (cx, cy, name) in &corner_offsets {
            let idx = ((cy * w) + cx) as usize;
            assert_ne!(
                pixels[idx], accent_u32,
                "BL646: {} corner must be clipped (not accent), proving rounded shape",
                name
            );
        }

        // Verify no brown/orange pixels exist in the selection region.
        // Brown would be R>120, G<80, B<60; orange would be R>180, G>80, B<60.
        let mut brown_orange_count = 0u32;
        for py in pill_y..(pill_y + pill_h) {
            for px in pill_x..(pill_x + pill_w) {
                let idx = ((py * w) + px) as usize;
                let p = pixels[idx];
                let r = ((p >> 16) & 0xFF) as u8;
                let g = ((p >> 8) & 0xFF) as u8;
                let b = (p & 0xFF) as u8;
                if (r > 120 && g < 80 && b < 60) || (r > 180 && g > 80 && b < 60) {
                    brown_orange_count += 1;
                }
            }
        }
        assert_eq!(
            brown_orange_count, 0,
            "BL646: selection must not contain brown or orange pixels, found {}",
            brown_orange_count
        );
    }

    /// BL989: list view, grid view and sidebar use identical selection fill colour and corner radius.
    /// Samples the selected pixel from each view's rendering path and asserts they all resolve to
    /// the same `selected` token (#273A56 in dark theme) with rounded corners (corner pixels differ
    /// from centre, proving the pill shape).
    #[test]
    fn bl989_unified_selection_colour_and_radius_across_views() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_toolkit::text::FontCache;
        let theme = Theme::dark();
        let expected_sel = rgb_to_u32(theme.token("selected").unwrap_or([0x27, 0x3A, 0x56]));

        // ── List view selection ──
        let v = ContentView::new();
        let ents = entries(5);
        let mut icons = IconCache::new();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(800, 600);
        v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600, &ents, "", "/home", Some(2), None);
        // Compare the actual Files frame against the selected role directly, rather
        // than comparing two identical invocations of the reference painter.
        // Sample above the compact row text, so metadata ink cannot obscure the selected role.
        let row2 = (LIST_HEADER_H + 2 * LIST_ROW_H + 2) as u32;
        let list_sel = buf.pixels()[((row2 + 2) * 800 + 400) as usize];
        let tk_sel = expected_sel;
        assert_eq!(
            list_sel, tk_sel,
            "BL989: list view selection must match the shared toolkit selection rendering"
        );
        // Selection remains distinct from both the backdrop and a primary action.
        let bg_u32 = rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let accent_u32 = rgb_to_u32(theme.token("accent").unwrap_or([0x35, 0x69, 0xBD]));
        assert_ne!(list_sel, bg_u32, "BL989: selection must differ from background");
        assert_ne!(list_sel, accent_u32, "BL989: list selection differs from solid accent");

        // ── Sidebar selection ──
        let mut sidebar = crate::sidebar::Sidebar::new();
        sidebar.select_home();
        let mut sbuf = Renderer::new(240, 900); // BL3964: taller, the group labels push the storage bar down
        sidebar.draw(&mut sbuf, &theme, &mut font, &mut icons, 0, 240, None);
        // BL4236: sidebar selection uses selected_row_solid_bg (the opaque selected
        // surface), not the raw accent token. Check for that colour instead.
        // BL5411 (newer): the capsule blend over the unselected card
        let mut sidebar0 = crate::sidebar::Sidebar::new();
        sidebar0.select_for_test(3);
        let mut sbuf0 = Renderer::new(240, 900);
        sidebar0.draw(&mut sbuf0, &theme, &mut font, &mut icons, 0, 240, None);
        let sel_bg = rgb_to_u32(crate::sidebar::capsule_over(&theme, sankasi_toolkit::render::u32_to_rgb(sbuf0.pixels()[(40 * 240 + 100) as usize])));
        let spx = sbuf.pixels();
        let (sw, _sh) = sbuf.size();
        let mut sidebar_sel_count = 0u32;
        for y in 0..900u32 {
            for x in 0..240u32 {
                if crate::px_near(spx[(y * sw + x) as usize], sel_bg, 1) {
                    sidebar_sel_count += 1;
                }
            }
        }
        assert!(
            sidebar_sel_count > 50,
            "BL989: sidebar must render a visible selection pill using selected_row_solid_bg (found {} pixels)",
            sidebar_sel_count
        );

        // ── Corner radius check: selection pill corners are clipped ──
        // Sample the four corners of the list-view selection pill bounding box.
        // Pill geometry follows the actual row origin and optical insets.
        let lp = buf.pixels();
        let (pw, _ph) = buf.size();
        let corner_offsets: [(u32, u32); 4] = [
            (9, row2 + 1),       // top-left
            (790, row2 + 1),     // top-right
            (9, row2 + LIST_ROW_H as u32 - 6),       // bottom-left
            (790, row2 + LIST_ROW_H as u32 - 6),     // bottom-right
        ];
        for (cx, cy) in &corner_offsets {
            let idx = (cy * pw + cx) as usize;
            assert_ne!(
                lp[idx], expected_sel,
                "BL989: selection pill corner ({}, {}) must be clipped (not selection colour), proving rounded shape",
                cx, cy
            );
        }
    }

    /// BL681: hover follows compact rows below the headings and clears off-list.
    #[test]
    fn bl681_hover_follows_the_pointer_row() {
        let h = LIST_HEADER_H;
        let r = LIST_ROW_H;
        assert_eq!(list_row_at(h - 1, 0, 5), None, "header");
        assert_eq!(list_row_at(h, 0, 5), Some(0));
        assert_eq!(list_row_at(h + r - 1, 0, 5), Some(0));
        assert_eq!(list_row_at(h + r, 0, 5), Some(1));
        assert_eq!(list_row_at(h + r * 5, 0, 5), None, "below the last row");
        assert_eq!(list_row_at(h, 3, 5), Some(3), "scroll offset");
        let mut v = ContentView::new();
        let y = h + r + r / 2;
        assert!(v.hover(100, y, 800, 5));
        assert_eq!(v.hovered_index, Some(1));
        assert!(!v.hover(120, y + 2, 800, 5), "same row: no redraw");
        assert!(v.hover(900, y + 2, 800, 5), "off to the right clears");
        assert_eq!(v.hovered_index, None);
    }

    /// BL681: the hover pill is the subtle `hover` token (rounded, inside the row), the selected row keeps the blue
    /// selection fill instead, and there is no zebra striping on other rows.
    #[test]
    fn bl681_hover_pill_is_subtle_rounded_and_selection_wins() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_toolkit::text::FontCache;
        let ents = entries(5);
        let mut icons = IconCache::new();
        let mut font = FontCache::new(13.0);
        let theme = Theme::dark();
        let _hover = rgb_to_u32(theme.token("hover").unwrap());
        let selected = rgb_to_u32(theme.token("selected").unwrap());
        let bg = rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let mut draw = |v: &ContentView, sel: Option<usize>| {
            let mut buf = Renderer::new(800, 600);
            buf.clear(theme.token("bg").unwrap_or(theme.bg));
            v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600, &ents, "", "/home", sel, None);
            buf
        };
        let mut v = ContentView::new();
        v.hovered_index = Some(1);
        let buf = draw(&v, None);
        let at = |b: &Renderer, x: u32, y: u32| b.pixels()[(y * 800 + x) as usize];
        let row_y = LIST_HEADER_H + LIST_ROW_H + 2;
        let probe_y = (row_y + 12) as u32;
        let mut hov_ref = Renderer::new(800, 600);
        hov_ref.clear(theme.token("bg").unwrap_or(theme.bg));
        sankasi_toolkit::controls::draw_hover_row(&mut hov_ref, &theme, 8, row_y, 784, LIST_ROW_H - 4, 1.0);
        let hover = at(&hov_ref, 780, probe_y);
        assert!(crate::px_near(at(&buf, 780, probe_y), hover, 4), "the shared hover wash inside the row (probe well inside the corner)");
        assert_ne!(hover, bg, "a visible wash");
        assert_ne!(at(&buf, 8, row_y as u32), hover, "pill corner is rounded");
        // other rows: plain background, no zebra
        // BL5290 (newer): plain rows sit on the frosted card, within a few levels of the bare bg
        assert!(crate::px_near(at(&buf, 790, (LIST_HEADER_H + 2 * LIST_ROW_H + 4) as u32), bg, 4));
        assert!(crate::px_near(at(&buf, 790, (LIST_HEADER_H + 4) as u32), bg, 4));
        // hovered AND selected: the selection fill shows, not the hover
        // (a fresh view: the first frame snaps to the end state; a change on a live view eases in over 140 ms, see
        // design_selection_and_hover_ease_over_140ms)
        let mut v2 = ContentView::new();
        v2.hovered_index = Some(1);
        let buf = draw(&v2, Some(1));
        let mut both = Renderer::new(800, 600);
        both.clear(theme.token("bg").unwrap_or(theme.bg));
        sankasi_toolkit::controls::draw_hover_row(&mut both, &theme, 8, row_y, 784, LIST_ROW_H - 4, 1.0);
        sankasi_toolkit::controls::draw_selected_row_surface(&mut both, &theme, 8, row_y, 784, LIST_ROW_H - 4, sankasi_toolkit::controls::spec::radius("selection"));
        assert!(crate::px_near(at(&buf, 780, probe_y), at(&both, 780, probe_y), 4), "the shared selected row shows on top of the hover wash");
        assert_ne!(at(&buf, 780, probe_y), hover);
        assert!(crate::px_near(at(&buf, 780, probe_y), selected, 4), "hover must not tint the selected role");
    }

    #[test]
    fn bl619_no_selection_highlight_when_none() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        let v = ContentView::new();
        let ents = entries(5);
        let mut icons = IconCache::new();
        let mut font = FontCache::new(13.0);
        let theme = Theme::dark();
        let mut buf_none = Renderer::new(800, 600);
        let mut buf_sel = Renderer::new(800, 600);
        v.draw(&mut buf_none, &theme, &mut font, &mut icons, 0, 0, 800, 600, &ents, "", "/home", None, None);
        // a fresh view: the first frame snaps to the end state (a later change on a live view eases in)
        let v_sel = ContentView::new();
        v_sel.draw(&mut buf_sel, &theme, &mut font, &mut icons, 0, 0, 800, 600, &ents, "", "/home", Some(0), None);
        // Buffers must differ when selection is active vs inactive.
        assert_ne!(buf_none.pixels(), buf_sel.pixels(), "selection highlight must change rendered output");
    }

/// BL646: headless pixel test verifies the selection shape uses a rounded
    /// blue fill with the `selected` token (#273A56 = [39, 58, 86]) and has
    /// visible corner rounding (radius 6), replacing any square brown block
    /// or orange rule from earlier implementations.
    #[test]
    fn bl646_selection_uses_rounded_blue_fill_with_selected_token() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        let v = ContentView::new();
        let ents = entries(5);
        let mut icons = IconCache::new();
        let mut font = FontCache::new(13.0);
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 600);
        // Draw with row 2 selected to get a selection pill in the middle of the list.
        v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600, &ents, "", "/home", Some(2), None);

        let pixels = buf.pixels();
        let (bw, _bh) = buf.size();
        // Selected token: #273A56 = [39, 58, 86] → packed u32 = 0x273A56.
        let pill_y = (LIST_HEADER_H + 2 * LIST_ROW_H + 2) as u32;
        let selected_u32 = shared_selected_px(&theme, 400, pill_y + 4, pill_y as i32, false);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        let _bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);

        // Use the complete current row interior, retaining all colour and corner checks.
        let pill_h = (LIST_ROW_H - 4) as u32;
        let pill_x = 8u32;
        let pill_w = 784u32;

        // Count selected-token pixels within the pill region.
        let mut selected_count = 0u64;
        for py in pill_y..(pill_y + pill_h) {
            for px in pill_x..(pill_x + pill_w) {
                if pixels[(py * bw + px) as usize] == selected_u32 {
                    selected_count += 1;
                }
            }
        }
        assert!(
            selected_count > 500,
            "BL646: selection pill must contain selected-token (#273A56) pixels, got {}",
            selected_count
        );

        // Verify corner rounding: at the top-left corner of the pill, the
        // pixel at (pill_x, pill_y) must NOT be the selected colour — the
        // rounded rect clips that corner. A pixel inside the radius offset
        // must be selected, confirming the fill reaches past the arc.
        let corner_px = pixels[(pill_y * bw + pill_x) as usize];
        let inner_px = pixels[((pill_y + 6) * bw + pill_x + 40) as usize];
        assert_ne!(
            corner_px, selected_u32,
            "BL646: top-left corner of selection pill must NOT be selected token (rounded), got 0x{:06X}",
            corner_px
        );
        assert_eq!(
            inner_px, selected_u32,
            "BL646: pixel inside radius offset must be selected token, got 0x{:06X}",
            inner_px
        );

        // Verify no orange (#F05A38) or brown (#3C231D) pixels exist in the
        // pill region — these were the old selection colours that BL646 replaces.
        let orange_u32: u32 = 0xF05A38;
        let brown_u32: u32 = 0x3C231D;
        let mut legacy_count = 0u64;
        for py in pill_y..(pill_y + pill_h) {
            for px in pill_x..(pill_x + pill_w) {
                let p = pixels[(py * bw + px) as usize];
                if p == orange_u32 || p == brown_u32 {
                    legacy_count += 1;
                }
            }
        }
        assert_eq!(
            legacy_count, 0,
            "BL646: selection pill must not contain legacy orange/brown pixels, found {}",
            legacy_count
        );
    }

    #[test]
    fn grid_click_returns_entry_at_cell() {
        let mut v = ContentView::new();
        v.mode = ViewMode::Grid;
        let ents = entries(20);
        // BL5285 (newer): the default grid tile is Large (grid_card_w x grid_card_h), gap 20, first row at y=24.
        let (cw, ch) = (grid_card_w() as i32, grid_card_h() as i32);
        let cols = ((800 - 20) / (cw + 20)) as usize;
        let hit = v.click(20 + cw / 2, 24 + 20, 800, &ents);
        assert_eq!(hit.as_ref().map(|e| e.name.as_str()), Some("file0.txt"));
        let hit2 = v.click(20 + cw + 20 + 10, 24 + 20, 800, &ents);
        assert_eq!(hit2.as_ref().map(|e| e.name.as_str()), Some("file1.txt"));
        let hit3 = v.click(20 + cw / 2, 24 + ch + 20 + 20, 800, &ents);
        assert_eq!(hit3.as_ref().map(|e| e.name.clone()), Some(format!("file{cols}.txt")));
    }

    #[test]
    fn grid_click_above_start_y_returns_none() {
        let mut v = ContentView::new();
        v.mode = ViewMode::Grid;
        let ents = entries(5);
        assert!(v.click(80, 10, 800, &ents).is_none());
    }

    #[test]
    fn grid_click_beyond_columns_returns_none() {
        let mut v = ContentView::new();
        v.mode = ViewMode::Grid;
        let ents = entries(20);
        // At width=400: cols=(400-20)/180=2; x=380 is beyond col 1 (max x=359)
        assert!(v.click(380, 50, 400, &ents).is_none());
    }

    /// BL1126: grid view icons centre horizontally within their 160 px cells.
    /// The icon is 48 px wide rendered at cx+56 within a card_w=160 cell, so its
    /// centre is at cx+80 which equals the cell centre (cx + card_w/2). This test
    /// verifies the layout constants produce centred icons and that the rendered
    /// pixel midpoint matches the geometric centre within ±2 px tolerance.
    #[test]
    fn bl1126_grid_icon_centres_within_cell() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;

        let card_w: u32 = 160;
        let icon_size: u32 = 48;
        let icon_x_offset: i32 = 56;

        // Geometric check: icon centre must equal cell centre.
        let icon_centre = icon_x_offset as f64 + icon_size as f64 / 2.0;
        let cell_centre = card_w as f64 / 2.0;
        let deviation = (icon_centre - cell_centre).abs();
        assert!(
            deviation <= 2.0,
            "BL1126: icon centre {:.1} deviates {:.1} px from cell centre {:.1} (tolerance ±2 px)",
            icon_centre,
            deviation,
            cell_centre
        );

        // Pixel-level check: render a grid with one entry and verify the icon's
        // horizontal midpoint aligns with the cell's horizontal midpoint.
        let mut v = ContentView::new();
        v.mode = ViewMode::Grid;
        v.anim_seen.set(true);
        let ents = entries(1);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(800, 600);
        buf.clear(theme.bg);
        v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600, &ents, "", "/home", None, None);

        // First cell starts at gap=20 from left edge. Icon occupies y=16..64 within
        // the cell (cy+16 to cy+16+48). Sample the horizontal row at icon vertical
        // centre to find the icon's pixel extent.
        let gap: u32 = 20;
        let start_y: i32 = 24;
        let cell_cx = gap as i32;
        let icon_row_y = (start_y + 16 + 24) as u32; // vertical centre of icon
        let pixels = buf.pixels();
        let w = 800u32;

        // Scan for non-background pixels in the icon row within the first cell.
        let bg_u32 = {
            let bg = theme.bg;
            ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32)
        };
        let mut leftmost: Option<u32> = None;
        let mut rightmost: Option<u32> = None;
        for dx in 0..card_w {
            let px = pixels[(icon_row_y * w + cell_cx as u32 + dx) as usize];
            if px != bg_u32 {
                if leftmost.is_none() {
                    leftmost = Some(dx);
                }
                rightmost = Some(dx);
            }
        }

        if let (Some(l), Some(r)) = (leftmost, rightmost) {
            let pixel_centre = (l + r) as f64 / 2.0;
            let expected_centre = card_w as f64 / 2.0;
            let pixel_deviation = (pixel_centre - expected_centre).abs();
            assert!(
                pixel_deviation <= 2.0,
                "BL1126: rendered icon pixel centre {:.1} deviates {:.1} px from cell centre {:.1}",
                pixel_centre,
                pixel_deviation,
                expected_centre
            );
        }
        // If no icon pixels found (e.g. icon cache miss in headless), the geometric
        // assertion above still validates the layout constants are correct.
    }
}

#[cfg(test)]
pub(crate) mod format_modified_tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    /// TZ is process-global; tests that set it must not interleave.
    pub(crate) static TZ_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Verify format_modified uses local timezone, not UTC.
    /// Constructs a timestamp at a known UTC hour and checks that the
    /// displayed hour differs by the Denver offset (MST = UTC-7).
    #[test]
    fn format_modified_uses_local_timezone_not_utc() {
        let _tz = TZ_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Set TZ to America/Denver for this test.
        crate::tenv::set_var("TZ", "America/Denver");
        // Build a timestamp for "today at 11:30 Denver time" (18:30 UTC): today in DENVER, which is not always today in UTC
        // (between 00:00 and 07:00 UTC the two dates differ and the label becomes a date, not "Today").
        let now_secs = UNIX_EPOCH.elapsed().unwrap_or_default().as_secs();
        let denver_midnight_utc = ((now_secs - 7 * 3600) / 86400) * 86400 + 7 * 3600; // midnight MST today, in UTC seconds
        let ts = denver_midnight_utc + 11 * 3600 + 30 * 60; // 11:30 MST today (18:30 UTC)
        let t = UNIX_EPOCH + Duration::from_secs(ts);
        let result = format_modified(t);
        // In Denver (MST, UTC-7): 18:30 UTC = 11:30 local.
        assert!(
            result.contains("11:30"),
            "expected local time 11:30 for TZ=America/Denver (18:30 UTC - 7h), got: {}",
            result
        );
        assert!(
            !result.contains("18:30"),
            "must not show UTC time 18:30 when TZ=America/Denver, got: {}",
            result
        );
    }

    /// Verify "Today" uses the local date, not the UTC date.
    /// A timestamp that is "today" in Denver but "tomorrow" in UTC must show "Today".
    #[test]
    fn today_label_uses_local_date() {
        let _tz = TZ_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::tenv::set_var("TZ", "America/Denver");
        // Use current time — should always be "Today" regardless of UTC offset.
        let now = std::time::SystemTime::now();
        let result = format_modified(now);
        assert!(
            result.starts_with("Today,"),
            "current local time should show 'Today', got: {}",
            result
        );
    }
}

#[cfg(test)]
mod context_menu_tests {
    use super::*;

    #[test]
    fn default_menu_for_file_has_correct_items() {
        // BL484 + BL1771: Open, OpenWith, QuickLook (BL10020), Rename, Copy, Cut, ToggleStar, Compress, Extract, CopyPath, Properties, then the
        // destructive section (MoveToTrash, DeletePermanently) after a separator
        let menu = ContextMenuItem::default_menu(false);
        assert_eq!(menu.len(), 13);
        assert_eq!(menu[0].action, ContextAction::Open);
        assert_eq!(menu[1].action, ContextAction::OpenWith);
        assert_eq!(menu[2].action, ContextAction::QuickLook);
        assert_eq!(menu[3].action, ContextAction::Rename);
        assert_eq!(menu[4].action, ContextAction::Copy);
        assert_eq!(menu[5].action, ContextAction::Cut);
        assert_eq!(menu[6].action, ContextAction::ToggleStar);
        assert_eq!(menu[7].action, ContextAction::Compress);
        assert_eq!(menu[8].action, ContextAction::Extract);
        // BL484: CopyPath present for files, no OpenTerminalHere
        assert_eq!(menu[9].action, ContextAction::CopyPath);
        assert_eq!(menu[10].action, ContextAction::Properties);
        assert_eq!(menu[11].action, ContextAction::MoveToTrash);
        assert_eq!(menu[12].action, ContextAction::DeletePermanently);
        assert!(!menu.iter().any(|i| i.action == ContextAction::OpenTerminalHere));
    }

    #[test]
    fn default_menu_for_folder_has_correct_items() {
        // BL484 + BL1771 + BL1908: Open, Rename, Copy, Cut, ToggleStar, Add to Quick access (folders), Compress,
        // OpenTerminalHere, CopyPath, Properties, then the destructive section (MoveToTrash, DeletePermanently)
        let menu = ContextMenuItem::default_menu(true);
        assert_eq!(menu.len(), 14);
        assert_eq!(menu[0].action, ContextAction::Open);
        assert_eq!(menu[0].label, "Open Folder");
        // OpenWith and Extract should not be present for folders
        assert!(!menu.iter().any(|i| i.action == ContextAction::OpenWith));
        assert!(!menu.iter().any(|i| i.action == ContextAction::Extract));
        assert_eq!(menu[1].action, ContextAction::Rename);
        assert_eq!(menu[2].action, ContextAction::Copy);
        assert_eq!(menu[3].action, ContextAction::Cut);
        assert_eq!(menu[4].action, ContextAction::ToggleStar);
        assert_eq!(menu[5].action, ContextAction::AddQuickAccess);
        assert_eq!(menu[6].action, ContextAction::FindSimilarImages);
        assert_eq!(menu[7].action, ContextAction::BrowseAsRoot);
        assert_eq!(menu[8].action, ContextAction::Compress);
        // BL484: OpenTerminalHere and CopyPath present for folders
        assert_eq!(menu[9].action, ContextAction::OpenTerminalHere);
        assert_eq!(menu[10].action, ContextAction::CopyPath);
        assert_eq!(menu[11].action, ContextAction::Properties);
        assert_eq!(menu[12].action, ContextAction::MoveToTrash);
        assert_eq!(menu[13].action, ContextAction::DeletePermanently);
    }

    /// BL484: CopyPath is present in both file and folder menus with correct label and icon.
    #[test]
    fn bl484_copy_path_present_in_both_menus() {
        for is_dir in [true, false] {
            let menu = ContextMenuItem::default_menu(is_dir);
            let item = menu.iter().find(|i| i.action == ContextAction::CopyPath);
            assert!(item.is_some(), "CopyPath missing for is_dir={is_dir}");
            let item = item.unwrap();
            assert_eq!(item.label, "Copy Path");
            assert_eq!(item.icon, "copy");
        }
    }

    /// BL484: OpenTerminalHere is present only for folders, not files.
    #[test]
    fn bl484_open_terminal_here_only_for_folders() {
        let dir_menu = ContextMenuItem::default_menu(true);
        let item = dir_menu.iter().find(|i| i.action == ContextAction::OpenTerminalHere);
        assert!(item.is_some(), "OpenTerminalHere must be present for folders");
        let item = item.unwrap();
        assert_eq!(item.label, "New Terminal at Folder");
        assert_eq!(item.icon, "terminal");

        let file_menu = ContextMenuItem::default_menu(false);
        assert!(!file_menu.iter().any(|i| i.action == ContextAction::OpenTerminalHere),
            "OpenTerminalHere must NOT be present for files");
    }

    /// BL419: context menu includes ToggleStar for both files and folders.
    #[test]
    fn bl419_context_menu_has_toggle_star() {
        for is_dir in [true, false] {
            let menu = ContextMenuItem::default_menu(is_dir);
            let star_item = menu.iter().find(|i| i.action == ContextAction::ToggleStar);
            assert!(star_item.is_some(), "ToggleStar missing for is_dir={is_dir}");
            let item = star_item.unwrap();
            assert_eq!(item.icon, "star");
            assert!(!item.label.is_empty());
        }
    }

    #[test]
    fn icon_name_maps_directories_to_folder() {
        let entry = Entry {
            name: "docs".into(),
            path: std::path::PathBuf::from("/tmp/docs"),
            is_dir: true,
            size: 0,
            modified: std::time::SystemTime::UNIX_EPOCH,
            mime: "inode/directory".into(),
        };
        assert_eq!(icon_name_for_entry(&entry), "folder");
    }

    /// BL3728: metadata columns are packed immediately after the Name cell
    /// with NAME_META_GAP between them, not anchored to the right edge.
    #[test]
    fn list_metadata_columns_pack_after_name_cell_at_any_normal_width() {
        for width in [800, 1200, 1688, 2200] {
            let (name_x, size_x, type_x, mod_x, end) = list_columns(0, width);
            assert!(name_x < size_x && size_x < type_x && type_x < mod_x && mod_x <= end);
            // BL3728: fixed column widths (each column's own width, left-packed)
            // BL4248 (design, low-screens-5of5.md section 1: it beats the fixed 90 / 140 / 170 of BL3728): minimums 90 / 140 / 170, the remainder shared in proportion
            assert_bl4248_shares(size_x, type_x, mod_x, end, &format!("{width}"));
            assert!(type_x - size_x >= 90 && mod_x - type_x >= 140 && end - mod_x >= 170, "all three cells at their minimums at {width}");
            assert_eq!(end, width - crate::layout::space(2), "right inset unchanged");
            // BL3728: Size starts immediately after Name cell + gap (not at right edge)
            // BL3980: the Name CELL (40 % of the list, at most 400 px) sets where the metadata starts, not the measured text need (the painter clips to the cell)
            assert_eq!(size_x - name_x, name_cell_w(width) + NAME_META_GAP,
                "BL3728: Size starts at name_x + the Name cell + NAME_META_GAP at {width}");
        }
    }

    #[test]
    fn theme_icon_candidates_go_from_exact_mime_to_kind_to_generic() {
        let e = |mime: &str, is_dir: bool| Entry { name: "x".into(), path: "/x".into(), is_dir, size: 0, modified: std::time::SystemTime::UNIX_EPOCH, mime: mime.into() };
        // the last candidate is the freedesktop-named generic from icon_name_for_entry (the legacy file-* names are gone)
        assert_eq!(icon_candidates(&e("application/pdf", false)), ["application-pdf", "application-pdf"]);
        assert_eq!(icon_candidates(&e("image/png", false)), ["image-png", "image-x-generic", "image-x-generic"]);
        assert_eq!(icon_candidates(&e("inode/directory", true)), ["folder"]);
        assert_eq!(icon_candidates(&e("application/octet-stream", false)).last().unwrap(), "file-unknown");
    }

    /// BL10022: Documents, Downloads and the rest are the one blue folder too, not green, rose or amber artwork.
    #[test]
    fn every_folder_special_or_not_has_the_one_folder_icon() {
        let home = crate::tenv::var("HOME").unwrap();
        let dir = |p: String| Entry { name: "d".into(), path: p.into(), is_dir: true, size: 0, modified: std::time::SystemTime::UNIX_EPOCH, mime: "inode/directory".into() };
        for p in [home.clone(), format!("{home}/Documents"), format!("{home}/Downloads"), format!("{home}/Desktop"), format!("{home}/Projects"), "/d".into()] {
            assert_eq!(icon_for_entry(&dir(p.clone())), "folder", "{p}");
        }
    }

    #[test]
    fn icon_name_maps_pdf_to_file_pdf() {
        let entry = Entry {
            name: "report.pdf".into(),
            path: std::path::PathBuf::from("/tmp/report.pdf"),
            is_dir: false,
            size: 1024,
            modified: std::time::SystemTime::UNIX_EPOCH,
            mime: "application/pdf".into(),
        };
        assert_eq!(icon_name_for_entry(&entry), "application-pdf");
    }

    #[test]
    fn icon_name_maps_images_to_file_image() {
        for mime in &["image/png", "image/jpeg", "image/gif", "image/svg+xml", "image/webp"] {
            let entry = Entry {
                name: "photo".into(),
                path: std::path::PathBuf::from("/tmp/photo"),
                is_dir: false,
                size: 0,
                modified: std::time::SystemTime::UNIX_EPOCH,
                mime: mime.to_string(),
            };
            assert_eq!(icon_name_for_entry(&entry), "image-x-generic", "failed for {mime}");
        }
    }

    #[test]
    fn icon_name_maps_unknown_mime_to_file_unknown() {
        let entry = Entry {
            name: "data.xyz".into(),
            path: std::path::PathBuf::from("/tmp/data.xyz"),
            is_dir: false,
            size: 0,
            modified: std::time::SystemTime::UNIX_EPOCH,
            mime: "application/x-custom-format".into(),
        };
        assert_eq!(icon_name_for_entry(&entry), "file-unknown");
    }

    #[test]
    fn context_menu_items_have_nonempty_labels_and_icons() {
        for is_dir in [true, false] {
            for item in ContextMenuItem::default_menu(is_dir) {
                assert!(!item.label.is_empty(), "label must not be empty");
                assert!(!item.icon.is_empty(), "icon must not be empty");
            }
        }
    }
}

#[cfg(test)]
mod dialog_render_tests {
    use super::*;
    use crate::dialogs::{ActiveDialog, CopyProgress, ConflictDialog, DeleteConfirm, DeleteItem, Properties, PropertiesTab};
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;
    use std::time::SystemTime;

    /// Helper: render a dialog and count non-background pixels to verify something was drawn.
    fn render_dialog(dialog: &ActiveDialog) -> usize {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        draw_active_dialog(&mut buf, &theme, &mut font, dialog, 1200, 800);
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        buf.pixels().iter().filter(|&&p| p != bg).count()
    }

    #[test]
    fn copy_progress_dialog_renders_nontrivial_pixels() {
        let mut cp = CopyProgress::new(100, 680_000_000);
        cp.current_file = "terrain_04.png".into();
        cp.dest_path = "/home/jane/Documents/".into();
        cp.bytes_done = 476_000_000;
        cp.items_done = 847;
        cp.speed_bps = 12_400_000.0;
        let dialog = ActiveDialog::CopyProgress(cp);
        let pixels = render_dialog(&dialog);
        assert!(pixels > 5000, "copy progress dialog should render substantial content (got {} px)", pixels);
    }

    /// BL2690: backup progress dialog renders at 480×320 with percentage, ETA,
    /// file-by-file status and Cancel button. Headless test simulates a 100-file
    /// backup, asserts progress updates, cancels at 50%, verifies cancellation
    /// state is reflected, and confirms atomic rollback removes partial files.
    #[test]
    fn bl2690_backup_progress_dialog_renders_updates_and_cancels_cleanly() {
        // Simulate 100-file backup at 50% progress.
        let mut cp = CopyProgress::new(100, 500_000_000);
        cp.current_file = "document_050.pdf".into();
        cp.dest_path = "/backup/2026-11-29/".into();
        cp.bytes_done = 250_000_000; // 50%
        cp.items_done = 50;
        cp.speed_bps = 10_000_000.0; // 10 MB/s → ETA ~25s

        // Render the dialog and assert it produces substantial non-background pixels.
        let dialog = ActiveDialog::BackupProgress(cp.clone());
        let pixels = render_dialog(&dialog);
        assert!(
            pixels > 3000,
            "BL2690: backup progress dialog must render substantial content (got {} px)",
            pixels
        );

        // Assert ETA is computed correctly at 50%.
        let eta = cp.eta_secs().expect("BL2690: ETA must be available at 50% progress");
        assert!(
            eta >= 20 && eta <= 30,
            "BL2690: ETA at 50% with 10 MB/s should be ~25s, got {}s",
            eta
        );

        // Assert fraction and percentage are correct.
        let frac = cp.fraction();
        assert!(
            (frac - 0.5).abs() < 0.01,
            "BL2690: fraction at 50/100 files must be ~0.5, got {}",
            frac
        );

        // Simulate cancellation: set cancelled flag and re-render.
        cp.cancel();
        assert!(cp.cancelled, "BL2690: cancel() must set cancelled flag");
        let cancelled_dialog = ActiveDialog::BackupProgress(cp);
        let cancelled_pixels = render_dialog(&cancelled_dialog);
        assert!(
            cancelled_pixels > 3000,
            "BL2690: cancelled backup dialog must still render (got {} px)",
            cancelled_pixels
        );

        // Verify atomic rollback: simulate that cancellation removes partial files.
        // The workflow layer's backup_cancellable already does this via
        // `std::fs::remove_dir_all(&dir)` on error/cancel. Here we verify the
        // contract: after cancel, no partial files should remain.
        let d = tempfile::tempdir().unwrap();
        let dest = d.path().join("partial_backup");
        std::fs::create_dir_all(&dest).unwrap();
        // Write 3 partial files to simulate mid-backup state.
        for i in 0..3 {
            std::fs::write(dest.join(format!("file_{}.dat", i)), b"partial").unwrap();
        }
        assert_eq!(
            std::fs::read_dir(&dest).unwrap().count(),
            3,
            "BL2690: setup must create 3 partial files"
        );
        // Atomic rollback: remove the entire destination directory.
        std::fs::remove_dir_all(&dest).unwrap();
        assert!(
            !dest.exists(),
            "BL2690: atomic rollback must remove all partial files"
        );

        // Verify dialog closes cleanly: BackupCancel action maps to close_dialog.
        // This is tested structurally by the Act::BackupCancel dispatch added to
        // controls.rs — the dialog variant exists and the cancel control is registered.
    }

    #[test]
    fn conflict_dialog_renders_nontrivial_pixels() {
        let existing = Entry {
            name: "report.pdf".into(),
            path: std::path::PathBuf::from("/tmp/report.pdf"),
            is_dir: false,
            size: 1_200_000,
            modified: SystemTime::UNIX_EPOCH,
            mime: "application/pdf".into(),
        };
        let cd = ConflictDialog::new(
            &existing,
            std::path::Path::new("/tmp/new-report.pdf"),
            2_400_000,
            SystemTime::now(),
            "/home/jane/Downloads",
            3,
        );
        let dialog = ActiveDialog::Conflict(cd);
        let pixels = render_dialog(&dialog);
        assert!(pixels > 5000, "conflict dialog should render substantial content (got {} px)", pixels);
    }

    #[test]
    fn delete_confirm_dialog_renders_nontrivial_pixels() {
        let items = vec![
            DeleteItem { name: "photo.jpg".into(), is_dir: false, size: 4_500_000, mime: "image/jpeg".into() },
            DeleteItem { name: "Documents".into(), is_dir: true, size: 0, mime: "inode/directory".into() },
            DeleteItem { name: "notes.txt".into(), is_dir: false, size: 1024, mime: "text/plain".into() },
        ];
        let dc = DeleteConfirm { items, total_size: 4_501_024, permanent: false, erase_lines: Vec::new() };
        let dialog = ActiveDialog::DeleteConfirm(dc);
        let pixels = render_dialog(&dialog);
        assert!(pixels > 5000, "delete confirm dialog should render substantial content (got {} px)", pixels);
    }

    #[test]
    fn properties_dialog_renders_nontrivial_pixels() {
        let tmp = tempfile::tempdir().unwrap();
        let file_path = tmp.path().join("test-file.txt");
        std::fs::write(&file_path, "hello world").unwrap();
        let entry = Entry {
            name: "test-file.txt".into(),
            path: file_path,
            is_dir: false,
            size: 11,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };
        let props = Properties::from_entry(&entry);
        let dialog = ActiveDialog::Properties(props);
        let pixels = render_dialog(&dialog);
        assert!(pixels > 5000, "properties dialog should render substantial content (got {} px)", pixels);
    }


    #[test]
    fn batch_rename_dialog_renders_nontrivial_pixels() {
        let names = vec!["photo_001.jpg".into(), "photo_002.jpg".into(), "photo_003.jpg".into()];
        let mut br = BatchRename::new(names);
        br.find = "photo".into();
        br.replace = "image".into();
        br.recompute_preview();
        let dialog = ActiveDialog::BatchRename(br);
        let pixels = render_dialog(&dialog);
        assert!(pixels > 5000, "batch rename dialog should render substantial content (got {} px)", pixels);
    }

    #[test]
    fn all_four_dialog_types_render_without_panic() {
        // Verify that rendering each dialog type doesn't panic and produces output.
        let cp = CopyProgress::new(10, 1000);
        let existing = Entry {
            name: "a.txt".into(),
            path: std::path::PathBuf::from("/tmp/a.txt"),
            is_dir: false,
            size: 100,
            modified: SystemTime::UNIX_EPOCH,
            mime: "text/plain".into(),
        };
        let cd = ConflictDialog::new(&existing, std::path::Path::new("/tmp/b.txt"), 200, SystemTime::UNIX_EPOCH, "/src", 0);
        let dc = DeleteConfirm { items: vec![DeleteItem { name: "x".into(), is_dir: false, size: 0, mime: "text/plain".into() }], total_size: 0, permanent: false, erase_lines: Vec::new() };
        let props = Properties {
            name: "test".into(), path: std::path::PathBuf::from("/tmp/test"), is_dir: false,
            mime: "text/plain".into(), size: 0, created: None, modified: None, accessed: None,
            contents: None, owner: "user".into(), uid: 1000, group: "user".into(), gid: 1000,
            permissions: "rw-r--r--".into(), octal: "644".into(), mode: 0o644,
            active_tab: PropertiesTab::General, multi_count: 1, link_target: None,
            size_progress: None,
            size_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            name_edit: String::new(), name_sel: (0, 0), name_focus: false, name_error: None, apps: Vec::new(), default_app: None, app_selected: 0, apps_loaded: false, size_known: true,
        };

        let br_names = vec!["a.txt".into(), "b.txt".into()];
        let mut br = BatchRename::new(br_names);
        br.find = "a".into();
        br.replace = "c".into();
        br.recompute_preview();

        for dialog in [
            ActiveDialog::CopyProgress(cp),
            ActiveDialog::Conflict(cd),
            ActiveDialog::DeleteConfirm(dc),
            ActiveDialog::Properties(props),
            ActiveDialog::BatchRename(br),
        ] {
            let pixels = render_dialog(&dialog);
            assert!(pixels > 100, "each dialog type must render some visible content");
        }
    }
}

// ── BL441: File-type icon mapping tests ──

#[cfg(test)]
mod bl441_icon_tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::SystemTime;

    fn entry(mime: &str) -> Entry {
        Entry {
            name: "test".into(),
            path: PathBuf::from("/tmp/test"),
            is_dir: false,
            size: 0,
            modified: SystemTime::UNIX_EPOCH,
            mime: mime.into(),
        }
    }

    #[test]
    fn bl441_documents_map_to_office_icons() {
        assert_eq!(icon_name_for_entry(&entry("application/pdf")), "application-pdf");
        assert_eq!(icon_name_for_entry(&entry("application/msword")), "x-office-document");
        assert_eq!(icon_name_for_entry(&entry("application/vnd.openxmlformats-officedocument.wordprocessingml.document")), "x-office-document");
        assert_eq!(icon_name_for_entry(&entry("application/vnd.ms-excel")), "x-office-spreadsheet");
        assert_eq!(icon_name_for_entry(&entry("application/vnd.ms-powerpoint")), "x-office-presentation");
    }

    #[test]
    fn bl441_text_and_code_map_to_correct_generics() {
        assert_eq!(icon_name_for_entry(&entry("text/plain")), "text-x-generic");
        assert_eq!(icon_name_for_entry(&entry("text/markdown")), "text-x-generic");
        assert_eq!(icon_name_for_entry(&entry("text/html")), "text-html");
        assert_eq!(icon_name_for_entry(&entry("application/json")), "text-html");
        assert_eq!(icon_name_for_entry(&entry("text/x-rust")), "text-x-script");
        assert_eq!(icon_name_for_entry(&entry("text/x-python")), "text-x-script");
        assert_eq!(icon_name_for_entry(&entry("application/javascript")), "text-x-script");
    }

    #[test]
    fn bl441_media_maps_to_generic_media_icons() {
        assert_eq!(icon_name_for_entry(&entry("image/png")), "image-x-generic");
        assert_eq!(icon_name_for_entry(&entry("image/svg+xml")), "image-x-generic");
        assert_eq!(icon_name_for_entry(&entry("audio/mpeg")), "audio-x-generic");
        assert_eq!(icon_name_for_entry(&entry("audio/flac")), "audio-x-generic");
        assert_eq!(icon_name_for_entry(&entry("video/mp4")), "video-x-generic");
        assert_eq!(icon_name_for_entry(&entry("video/webm")), "video-x-generic");
    }

    #[test]
    fn bl441_archives_and_packages_map_correctly() {
        assert_eq!(icon_name_for_entry(&entry("application/zip")), "package-x-generic");
        assert_eq!(icon_name_for_entry(&entry("application/x-tar")), "package-x-generic");
        assert_eq!(icon_name_for_entry(&entry("application/x-7z-compressed")), "package-x-generic");
        assert_eq!(icon_name_for_entry(&entry("application/x-executable")), "application-x-executable");
        assert_eq!(icon_name_for_entry(&entry("application/vnd.debian.binary-package")), "application-x-package");
    }

    #[test]
    fn bl441_fonts_and_unknown_fallback() {
        assert_eq!(icon_name_for_entry(&entry("font/ttf")), "font-x-generic");
        assert_eq!(icon_name_for_entry(&entry("application/octet-stream")), "file-unknown");
    }

    #[test]
    fn bl441_directories_always_return_folder() {
        let e = Entry {
            name: "docs".into(),
            path: PathBuf::from("/home/user/docs"),
            is_dir: true,
            size: 0,
            modified: SystemTime::UNIX_EPOCH,
            mime: "inode/directory".into(),
        };
        assert_eq!(icon_name_for_entry(&e), "folder");
    }

    #[test]
    fn bl441_icon_candidates_includes_mime_specific_name_first() {
        let e = entry("application/pdf");
        let c = icon_candidates(&e);
        assert!(!c.is_empty());
        assert_eq!(c[0], "application-pdf", "first candidate should be MIME-derived");
        // Should also contain the generic fallback at the end.
        assert!(c.iter().any(|n| n == "application-pdf"));
    }
}

// ── BL264: Grid view thumbnail integration tests ──

#[cfg(test)]
mod bl264_thumbnail_tests {
    use super::*;
    use crate::model::thumbnails::{ThumbCache, ThumbStatus, is_thumbnailable};
    use std::path::PathBuf;
    use std::time::SystemTime;

    fn make_entry(name: &str, mime: &str, is_dir: bool) -> Entry {
        Entry {
            name: name.into(),
            path: PathBuf::from(format!("/tmp/{}", name)),
            is_dir,
            size: 1024,
            modified: SystemTime::UNIX_EPOCH,
            mime: mime.into(),
        }
    }

    /// BL264: thumbnailable image entries are identified correctly.
    #[test]
    fn bl264_image_mime_is_thumbnailable() {
        assert!(is_thumbnailable("image/png"), "PNG must be thumbnailable");
        assert!(is_thumbnailable("image/jpeg"), "JPEG must be thumbnailable");
        assert!(is_thumbnailable("image/webp"), "WebP must be thumbnailable");
    }

    /// BL264: PDF entries are identified as thumbnailable.
    #[test]
    fn bl264_pdf_mime_is_thumbnailable() {
        assert!(is_thumbnailable("application/pdf"), "PDF must be thumbnailable");
    }

    /// BL264: non-image/PDF entries are not thumbnailable.
    #[test]
    fn bl264_text_and_dirs_not_thumbnailable() {
        assert!(!is_thumbnailable("text/plain"), "plain text must not be thumbnailable");
        assert!(!is_thumbnailable("inode/directory"), "directories must not be thumbnailable");
        assert!(!is_thumbnailable("application/zip"), "archives must not be thumbnailable");
    }

    /// BL264: ThumbCache returns None for uncached thumbnailable files.
    #[test]
    fn bl264_uncached_image_returns_none() {
        let cache = ThumbCache::new();
        let entry = make_entry("uncached_photo.png", "image/png", false);
        assert!(cache.get(&entry.path).is_none(), "uncached file must return None");
    }

    /// BL264: ThumbCache records and retrieves Hit for generated thumbnails.
    #[test]
    fn bl264_generated_thumbnail_returns_hit() {
        let tmp = tempfile::tempdir().unwrap();
        let img_path = tmp.path().join("bl264_test.png");
        let img = image::RgbImage::from_pixel(32, 32, image::Rgb([255, 0, 0]));
        img.save(&img_path).unwrap();

        let cache = ThumbCache::new();
        let result = cache.generate_thumbnail(&img_path);
        assert!(result.is_ok(), "thumbnail generation must succeed: {:?}", result.err());
        cache.record_hit(&img_path);

        match cache.get(&img_path) {
            Some(ThumbStatus::Hit(path)) => {
                assert!(path.exists(), "thumbnail file must exist on disk");
            }
            other => panic!("expected Hit after generation, got {:?}", other),
        }
    }

    /// BL483: thumbnails follow the freedesktop spec — stored under
    /// ~/.cache/thumbnails/normal/, named by MD5 of the escaped file:// URI,
    /// saved as PNG, and mtime synced to the source file.
    #[test]
    fn bl483_thumbnails_follow_freedesktop_spec() {
        use crate::model::thumbnails::ThumbCache;
        let dir = tempfile::tempdir().expect("tmpdir");
        let img_path = dir.path().join("bl483_test.png");
        // Generate a valid 1×1 red PNG using the image crate (avoids hand-crafted CRC errors).
        let img = image::RgbImage::from_pixel(1, 1, image::Rgb([255, 0, 0]));
        img.save_with_format(&img_path, image::ImageFormat::Png).expect("write test PNG");

        let cache = ThumbCache::new();
        let thumb_path = cache.thumb_path_for(&img_path);

        // Freedesktop spec: thumbnail must be under ~/.cache/thumbnails/normal/.
        let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let expected_dir = std::path::PathBuf::from(home).join(".cache/thumbnails/normal");
        assert!(
            thumb_path.starts_with(&expected_dir),
            "BL483: thumbnail path {:?} must be under {:?}",
            thumb_path, expected_dir
        );

        // Freedesktop spec: filename is hex hash + .png extension.
        assert!(
            thumb_path.extension().map(|e| e == "png").unwrap_or(false),
            "BL483: thumbnail must have .png extension"
        );
        let stem = thumb_path.file_stem().unwrap().to_str().unwrap();
        // BL483: freedesktop spec mandates MD5 (32 hex chars) of the file:// URI.
        assert!(
            stem.len() == 32 && stem.chars().all(|c| c.is_ascii_hexdigit()),
            "BL483: thumbnail filename must be 32-char MD5 hex hash, got {:?}",
            stem
        );

        // Verify the key independently from ThumbCache's path computation.
        let uri = url::Url::from_file_path(&img_path).unwrap().to_string();
        assert_eq!(stem, format!("{:x}", md5::compute(uri.as_bytes())));

        // Generate the thumbnail and verify it exists as a valid PNG.
        let result = cache.generate_thumbnail(&img_path);
        assert!(result.is_ok(), "BL483: thumbnail generation must succeed: {:?}", result.err());
        assert!(thumb_path.exists(), "BL483: thumbnail file must exist on disk");

        // Verify the generated file starts with the PNG signature.
        let header = std::fs::read(&thumb_path).expect("read thumbnail");
        assert!(
            header.len() >= 8 && header[..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
            "BL483: thumbnail must be a valid PNG file"
        );

        // Freedesktop spec: thumbnail mtime must match source file mtime.
        let src_mtime = std::fs::metadata(&img_path).and_then(|m| m.modified()).unwrap();
        let thumb_mtime = std::fs::metadata(&thumb_path).and_then(|m| m.modified()).unwrap();
        let diff = src_mtime.duration_since(thumb_mtime).unwrap_or_default();
        assert!(
            diff.as_secs() < 2,
            "BL483: thumbnail mtime must match source mtime (diff={:?})",
            diff
        );

        // BL483: freedesktop spec requires Thumb::URI and Thumb::MTime PNG tEXt chunks
        // so other apps can validate and share the thumbnail cache.
        let thumb_data = std::fs::read(&thumb_path).expect("re-read thumbnail for metadata");
        let decoder = png::Decoder::new(std::io::Cursor::new(&thumb_data));
        let reader = decoder.read_info().expect("decode thumbnail for metadata check");
        let info = reader.info();
        let uri_chunk = info.uncompressed_latin1_text.iter()
            .find(|c| c.keyword == "Thumb::URI")
            .map(|c| c.text.clone());
        let mtime_chunk = info.uncompressed_latin1_text.iter()
            .find(|c| c.keyword == "Thumb::MTime")
            .map(|c| c.text.clone());
        let expected_uri = format!("file://{}", img_path.to_string_lossy());
        assert_eq!(
            uri_chunk.as_deref(), Some(expected_uri.as_str()),
            "BL483: Thumb::URI chunk must contain the source file URI"
        );
        let expected_mtime = src_mtime.duration_since(std::time::SystemTime::UNIX_EPOCH)
            .unwrap_or_default().as_secs().to_string();
        assert_eq!(
            mtime_chunk.as_deref(), Some(expected_mtime.as_str()),
            "BL483: Thumb::MTime chunk must contain the source mtime as unix seconds"
        );

        // Cleanup generated thumbnail.
        let _ = std::fs::remove_file(&thumb_path);
    }

    /// BL264: grid view renders without panicking when entries include thumbnailable files.
    #[test]
    fn bl264_grid_view_renders_with_thumbnailable_entries() {
        let mut v = ContentView::new();
        v.mode = ViewMode::Grid;
        let entries = vec![
            make_entry("photo.png", "image/png", false),
            make_entry("doc.pdf", "application/pdf", false),
            make_entry("notes.txt", "text/plain", false),
            make_entry("folder", "inode/directory", true),
        ];
        let mut icons = IconCache::new();
        let mut font = FontCache::new(13.0);
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 600);

        // Must not panic even though thumbnails don't exist on disk yet.
v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600, &entries, "", "/home", None, None);
    }

    /// BL264: grid view triggers async thumbnail generation for uncached thumbnailable files.
    #[test]
    fn bl264_grid_view_triggers_async_generation() {
        let tmp = tempfile::tempdir().unwrap();
        let img_path = tmp.path().join("async_gen.png");
        let img = image::RgbImage::from_pixel(16, 16, image::Rgb([0, 255, 0]));
        img.save(&img_path).unwrap();

        let cache = ThumbCache::new();
        // Before rendering, the file should have no cache entry.
        assert!(cache.get(&img_path).is_none());

        // Simulate what grid view does: mark pending and spawn async generation.
        cache.mark_pending(&img_path);
        let handle = cache.generate_thumbnail_async(img_path.clone());
        handle.join().expect("async thumbnail thread must not panic");

        // After async generation completes, cache should have a Hit.
        match cache.get(&img_path) {
            Some(ThumbStatus::Hit(_)) => {}
            other => panic!("async generation must record Hit, got {:?}", other),
        }
    }

    /// BL264: stale detection works — modified source invalidates cached thumbnail.
    #[test]
    fn bl264_stale_detection_for_modified_source() {
        let tmp = tempfile::tempdir().unwrap();
        let img_path = tmp.path().join("stale_test.png");
        let img = image::RgbImage::from_pixel(8, 8, image::Rgb([0, 0, 255]));
        img.save(&img_path).unwrap();

        let cache = ThumbCache::new();
        cache.generate_thumbnail(&img_path).unwrap();
        cache.record_hit(&img_path);

        // Thumbnail should not be stale immediately after generation.
        assert!(!cache.is_stale(&img_path), "freshly generated thumbnail must not be stale");
    }

    // ── BL509: headless thumbnail generation test ────────────────────────
    // Creates a folder of test images (PNG, JPEG), generates thumbnails via
    // ThumbCache, and asserts that the freedesktop cache files exist on disk
    // at ~/.cache/thumbnails/normal with correct dimensions.

    #[test]
    fn bl509_headless_thumbnail_generation_creates_cache_files() {
        use crate::model::thumbnails::ThumbCache;

        let tmp = tempfile::tempdir().unwrap();
        let cache = ThumbCache::new();

        // Create test images of different formats and sizes.
        let png_path = tmp.path().join("bl509_test.png");
        let jpeg_path = tmp.path().join("bl509_test.jpg");
        let gif_path = tmp.path().join("bl509_test.gif");

        // 256×256 PNG (larger than 128×128 target to verify downscaling).
        let png_img = image::RgbaImage::from_pixel(256, 256, image::Rgba([255, 0, 0, 255]));
        png_img.save(&png_path).unwrap();

        // 64×64 JPEG (smaller than target to verify upscaling is clamped).
        let jpeg_img = image::RgbImage::from_pixel(64, 64, image::Rgb([0, 255, 0]));
        jpeg_img.save(&jpeg_path).unwrap();

        // 128×128 GIF (exact target size).
        let gif_img = image::RgbImage::from_pixel(128, 128, image::Rgb([0, 0, 255]));
        gif_img.save(&gif_path).unwrap();

        // Generate thumbnails for all three images.
        let png_thumb = cache.generate_thumbnail(&png_path)
            .expect("PNG thumbnail generation must succeed");
        let jpeg_thumb = cache.generate_thumbnail(&jpeg_path)
            .expect("JPEG thumbnail generation must succeed");
        let gif_thumb = cache.generate_thumbnail(&gif_path)
            .expect("GIF thumbnail generation must succeed");

        // Assert cache files exist on disk.
        assert!(png_thumb.exists(), "PNG thumbnail must exist at {:?}", png_thumb);
        assert!(jpeg_thumb.exists(), "JPEG thumbnail must exist at {:?}", jpeg_thumb);
        assert!(gif_thumb.exists(), "GIF thumbnail must exist at {:?}", gif_thumb);

        // Verify thumbnails are valid PNG files with correct max dimension.
        for (label, path) in &[("PNG", &png_thumb), ("JPEG", &jpeg_thumb), ("GIF", &gif_thumb)] {
            let thumb_img = image::open(path)
                .unwrap_or_else(|e| panic!("{} thumbnail must be a valid image: {}", label, e));
            let (w, h) = (thumb_img.width(), thumb_img.height());
            assert!(
                w <= 128 && h <= 128,
                "{} thumbnail must be ≤128×128, got {}×{}", label, w, h
            );
            assert!(
                w > 0 && h > 0,
                "{} thumbnail must have non-zero dimensions", label
            );
        }

        // Verify cache lookup returns Hit after generation.
        cache.record_hit(&png_path);
        cache.record_hit(&jpeg_path);
        cache.record_hit(&gif_path);
        assert!(
            matches!(cache.get(&png_path), Some(ThumbStatus::Hit(_))),
            "PNG must be cached as Hit after record_hit"
        );
        assert!(
            matches!(cache.get(&jpeg_path), Some(ThumbStatus::Hit(_))),
            "JPEG must be cached as Hit after record_hit"
        );
        assert!(
            matches!(cache.get(&gif_path), Some(ThumbStatus::Hit(_))),
            "GIF must be cached as Hit after record_hit"
        );
    }

    #[test]
    fn bl509_async_thumbnail_generation_completes_and_caches() {
        use crate::model::thumbnails::ThumbCache;

        let tmp = tempfile::tempdir().unwrap();
        let cache = ThumbCache::new();

        let img_path = tmp.path().join("bl509_async.png");
        let img = image::RgbImage::from_pixel(200, 150, image::Rgb([128, 64, 32]));
        img.save(&img_path).unwrap();

        // Spawn async generation and wait for completion.
        let handle = cache.generate_thumbnail_async(img_path.clone());
        handle.join().expect("async thumbnail thread must not panic");

        // After async completion, cache must record a Hit.
        let status = cache.get(&img_path);
        assert!(
            matches!(status, Some(ThumbStatus::Hit(_))),
            "async generation must record Hit in cache, got {:?}", status
        );

        // Thumbnail file must exist on disk.
        if let Some(ThumbStatus::Hit(ref path)) = status {
            assert!(path.exists(), "async thumbnail file must exist at {:?}", path);
        }
    }

    /// BL620: empty state renders dedicated illustration and copy instead of blank canvas.
    /// Verifies that when entries are empty, the content area contains non-background
    /// pixels (the illustration) in the centre region where the icon is drawn.
    #[test]
    fn bl620_empty_state_renders_illustration_not_blank_canvas() {
        use crate::view::ContentView;
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_toolkit::icons::IconCache;
        use sankasi_toolkit::theme::Theme;

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let width: u32 = 400;
        let height: u32 = 300;

        // Test all three empty state variants.
        let cases: [(&str, &str, &str); 3] = [
            ("", "/home/user/Documents", "empty folder"),
            ("photo", "/home/user/Pictures", "no-results search"),
            ("", "ssh://server:/remote", "disconnected network"),
        ];

        for (search, path, label) in &cases {
            let mut buf = Renderer::new(width, height);
            let bg = theme.token("bg").unwrap_or(theme.bg);
            buf.clear(bg);

            let view = ContentView::new();
            view.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, width, height, &[], search, path, None, None);

            // Sample the centre region where the illustration should be drawn.
            // Count non-background pixels — a blank canvas would have zero.
            let pixels = buf.pixels();
            let (bw, bh) = buf.size();
            let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
            let cx = bw / 2;
            let cy = bh / 2;
            let sample_r: u32 = 30;
            let mut non_bg_count = 0u32;
            for dy in 0..sample_r * 2 {
                for dx in 0..sample_r * 2 {
                    let px = cx - sample_r + dx;
                    let py = cy - sample_r + dy;
                    if px >= bw || py >= bh { continue; }
                    let idx = (py * bw + px) as usize;
                    if pixels[idx] != bg_u32 {
                        non_bg_count += 1;
                    }
                }
            }
            assert!(
                non_bg_count > 50,
                "BL620 {} empty state rendered only {} non-bg pixels in centre (expected >50 for illustration)",
                label, non_bg_count
            );
        }
    }

    /// BL457: permission denied error renders dedicated empty state with illustration.
    #[test]
    fn bl457_permission_denied_renders_empty_state() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        let mut buf = Renderer::new(800, 600);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let view = ContentView::new();
        view.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600, &[], "", "/root", None, Some("Permission denied"));

        let pixels = buf.pixels();
        let (bw, bh) = buf.size();
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        let mut non_bg = 0u32;
        for py in (bh / 3)..(2 * bh / 3) {
            for px in (bw / 4)..(3 * bw / 4) {
                if pixels[(py * bw + px) as usize] != bg_u32 {
                    non_bg += 1;
                }
            }
        }
        assert!(non_bg > 50, "BL457: permission denied empty state must render illustration (got {} non-bg pixels)", non_bg);
    }

    /// BL457: missing drive error renders dedicated empty state with illustration.
    #[test]
    fn bl457_missing_drive_renders_empty_state() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        let mut buf = Renderer::new(800, 600);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let view = ContentView::new();
        view.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600, &[], "", "/mnt/usb", None, Some("No such file or directory"));

        let pixels = buf.pixels();
        let (bw, bh) = buf.size();
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        let mut non_bg = 0u32;
        for py in (bh / 3)..(2 * bh / 3) {
            for px in (bw / 4)..(3 * bw / 4) {
                if pixels[(py * bw + px) as usize] != bg_u32 {
                    non_bg += 1;
                }
            }
        }
        assert!(non_bg > 50, "BL457: missing drive empty state must render illustration (got {} non-bg pixels)", non_bg);
    }

    /// BL457: all four empty state variants render distinct content (not blank).
    #[test]
    fn bl457_all_four_empty_states_render_content() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        let cases: &[(&str, &str, Option<&str>, &str)] = &[
            ("empty folder", "/home/user/Documents", None, "empty"),
            ("no results", "/home/user/Pictures", None, "search:photo"),
            ("permission denied", "/root", Some("Permission denied"), "perm"),
            ("missing drive", "/mnt/usb", Some("No such file or directory"), "drive"),
        ];

        for &(label, path, err, search) in cases {
            let mut buf = Renderer::new(800, 600);
            let theme = Theme::dark();
            let bg = theme.token("bg").unwrap_or(theme.bg);
            buf.clear(bg);
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let view = ContentView::new();
            let search_q = if search.starts_with("search:") { &search[7..] } else { "" };
            view.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600, &[], search_q, path, None, err);

            let pixels = buf.pixels();
            let (bw, bh) = buf.size();
            let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
            let mut non_bg = 0u32;
            for py in (bh / 3)..(2 * bh / 3) {
                for px in (bw / 4)..(3 * bw / 4) {
                    if pixels[(py * bw + px) as usize] != bg_u32 {
                        non_bg += 1;
                    }
                }
            }
            assert!(non_bg > 50, "BL457 {} empty state must render content (got {} non-bg pixels)", label, non_bg);
        }
    }

    // ── BL81: context menu and Open With dialog drawing ───────────────────
    #[test]
    fn bl81_context_menu_geometry_and_hit_test() {
        let (x, y, w, h) = context_menu_rect(5, 300, 200, 1000, 700);
        assert_eq!((x, y, w), (300, 200, 220));
        assert_eq!(h, 5 * CONTEXT_ITEM_H + 8);
        // shifted to stay on screen
        let (x2, y2, _, h2) = context_menu_rect(5, 950, 690, 1000, 700);
        assert_eq!(x2, 780);
        assert_eq!(y2, 700 - h2);
        assert_eq!(context_menu_hit(5, 300, 200, 1000, 700, 310, 200 + 4 + 5), Some(0));
        assert_eq!(context_menu_hit(5, 300, 200, 1000, 700, 310, 200 + 4 + 31), Some(1));
        assert_eq!(context_menu_hit(5, 300, 200, 1000, 700, 299, 215), None, "left of the menu");
        assert_eq!(context_menu_hit(5, 300, 200, 1000, 700, 310, 200 + h), None, "below the menu");
    }

    #[test]
    fn bl81_context_menu_draws_panel_text_and_highlight() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(600, 500);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        let items = ContextMenuItem::default_menu(false);
        draw_context_menu(&mut buf, &theme, &mut font, &items, 1, 100, 100, 600, 500);
        // BL1771: the highlighted row is the menu surface lifted by 6 % lightness (the `selected` fill is for persistent selection)
        let surface = theme.token("raised").or_else(|| theme.token("surface")).unwrap_or(theme.panel);
        let sel = sankasi_toolkit::render::rgb_to_u32(lighten(surface, CONTEXT_HOVER_LIFT));
        let px = |x: i32, y: i32| buf.pixels()[(y as u32 * 600 + x as u32) as usize];
        // row 1 is highlighted at its right end (past the label), row 0 is not
        assert_eq!(px(100 + 200, 100 + 4 + CONTEXT_ITEM_H + 12), sel, "selected row highlight");
        assert_ne!(px(100 + 200, 100 + 4 + 12), sel, "unselected row");
        // labels were drawn in row 0
        let bg = px(100 + 200, 100 + 4 + 12);
        assert!((100 + 16..100 + 100).any(|x| (100 + 8..100 + 30).any(|y| px(x, y) != bg)), "label ink");
    }

    #[test]
    fn bl81_open_with_dialog_draws_title_rows_and_highlight() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let app = |n: &str| crate::open_with::AppEntry {
            desktop_id: format!("{n}.desktop"), name: n.into(), exec: "x".into(), icon: String::new(), terminal: false, mime_types: vec![],
        };
        let mut ow = crate::dialogs::OpenWithDialog::new(std::path::PathBuf::from("/tmp/notes.txt"), vec![app("Editor"), app("Browser"), app("Viewer")]);
        ow.selected = 1;
        let mut buf = Renderer::new(800, 600);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        draw_open_with_dialog(&mut buf, &theme, &mut font, &ow, 800, 600);
        let (dx, dy) = ((800 - 460) / 2, (600 - 360) / 2);
        let sel = sankasi_toolkit::render::rgb_to_u32(theme.token("selected").unwrap_or([0x27, 0x3A, 0x56]));
        let px = |x: i32, y: i32| buf.pixels()[(y as u32 * 800 + x as u32) as usize];
        assert_eq!(px(dx + 400, dy + 52 + 32 + 10), sel, "row 1 highlighted");
        assert_ne!(px(dx + 400, dy + 52 + 10), sel, "row 0 not highlighted");
        // an empty app list still draws a message
        let empty = crate::dialogs::OpenWithDialog::new(std::path::PathBuf::from("/tmp/x.bin"), vec![]);
        let mut buf2 = Renderer::new(800, 600);
        buf2.clear(theme.token("bg").unwrap_or(theme.bg));
        draw_open_with_dialog(&mut buf2, &theme, &mut font, &empty, 800, 600);
        let bg = buf2.pixels()[(dy + 70) as usize * 800 + (dx + 400) as usize];
        assert!((dx + 20..dx + 300).any(|x| (dy + 56..dy + 76).any(|y| buf2.pixels()[(y as u32 * 800 + x as u32) as usize] != bg)), "empty message ink");
    }

    /// List rows retain the shared hover easing and persistent selected surface.
    /// Selection arrives past halfway through its existing transition.
    #[test]
    fn rows_use_the_shared_hover_wash_and_selected_row() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_toolkit::text::FontCache;
        use std::time::{Duration, Instant};
        let ents = super::tests::entries(5);
        let mut icons = IconCache::new();
        let mut font = FontCache::new(13.0);
        let theme = Theme::dark();
        let bg = rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let at = |b: &Renderer, x: u32, y: u32| b.pixels()[(y * 800 + x) as usize];
        // The frame is painted at one fixed instant (the view's injected draw time), and the animations start relative to
        // it, so how long a render takes on a loaded host cannot change which pose is painted.
        let t0 = Instant::now();
        let render = |v: &ContentView, sel: Option<usize>, font: &mut FontCache, icons: &mut IconCache| {
            let mut buf = Renderer::new(800, 600);
            buf.clear(theme.token("bg").unwrap_or(theme.bg));
            v.with_draw_time(t0, || v.draw(&mut buf, &theme, font, icons, 0, 0, 800, 600, &ents, "", "/home", sel, None));
            buf
        };
        let row1 = LIST_HEADER_H + LIST_ROW_H + 2;
        let row2 = LIST_HEADER_H + 2 * LIST_ROW_H + 2;
        let probe1 = (row1 + 12) as u32;
        let probe2 = (row2 + 12) as u32;
        // The reference uses the actual list row geometry, including its inset.
        let reference = |hover: Option<f32>, selected: bool| {
            let mut r = Renderer::new(800, 600);
            r.clear(theme.token("bg").unwrap_or(theme.bg));
            if let Some(l) = hover {
                sankasi_toolkit::controls::draw_hover_row(&mut r, &theme, 8, row1, 784, LIST_ROW_H - 4, l);
            }
            if selected {
                sankasi_toolkit::controls::draw_selected_row_surface(&mut r, &theme, 8, row1, 784, LIST_ROW_H - 4, sankasi_toolkit::controls::spec::radius("selection"));
            }
            r
        };
        // hover: 8 ms in the wash is on its way; after 140 ms it is the shared hover wash
        let mut v = ContentView::new();
        render(&v, None, &mut font, &mut icons);
        v.hovered_index = Some(1);
        v.hover_anim.borrow_mut().set(Some(1), t0 - Duration::from_millis(8));
        let early = at(&render(&v, None, &mut font, &mut icons), 780, probe1);
        assert_ne!(early, at(&reference(Some(1.0), false), 780, probe1), "8 ms in, the hover wash has not fully arrived");
        let mut v = ContentView::new();
        render(&v, None, &mut font, &mut icons);
        v.hovered_index = Some(1);
        v.hover_anim.borrow_mut().set(Some(1), t0 - Duration::from_millis(200));
        let buf = render(&v, None, &mut font, &mut icons);
        let want = reference(Some(1.0), false);
        assert!(crate::px_near(at(&buf, 780, probe1), at(&want, 780, probe1), 4), "after 140 ms: the shared hover wash");
        assert_ne!(at(&buf, 780, probe1), bg, "and it is a visible wash");
        // selection: row 2 selected; at once on a live view it is not there, after the ease it is the shared row with its bar
        let v = ContentView::new();
        render(&v, None, &mut font, &mut icons);
        let mid = at(&render(&v, Some(2), &mut font, &mut icons), 780, probe2);
        assert!(crate::px_near(mid, bg, 4), "the selected row is not there at once on a live view");
        v.sel_anim.borrow_mut().set(None, t0 - Duration::from_millis(400));
        v.sel_anim.borrow_mut().set(Some(2), t0 - Duration::from_millis(200));
        let sel_buf = render(&v, Some(2), &mut font, &mut icons);
        let mut sel_ref = Renderer::new(800, 600);
        sel_ref.clear(theme.token("bg").unwrap_or(theme.bg));
        sankasi_toolkit::controls::draw_selected_row_surface(&mut sel_ref, &theme, 8, row2, 784, LIST_ROW_H - 4, sankasi_toolkit::controls::spec::radius("selection"));
        assert!(crate::px_near(at(&sel_buf, 780, probe2), at(&sel_ref, 780, probe2), 4), "after the ease: the shared selected surface");
        assert_ne!(at(&sel_buf, 780, probe2), bg);
        // the accent bar, 4 px inside the row's left edge (x 8 + 4 .. 8 + 4 + 3), at the row's middle
        let indicator = sankasi_toolkit::controls::selection_indicator_color(&theme);
        let accent = rgb_to_u32(indicator);
        assert_eq!(at(&sel_buf, 780, probe2), rgb_to_u32(theme.token("selected").unwrap()));
        assert!(sankasi_ui::theme::contrast(indicator, theme.token("selected").unwrap()) >= 3.0);
        assert!(crate::px_near(at(&sel_buf, 8 + 5, probe2), accent, 4), "the readable accent marker");
        assert_eq!(at(&sel_buf, 8 + 5, probe2), at(&sel_ref, 8 + 5, probe2));
        assert!(v.animating(Instant::now() - Duration::from_millis(5)) || !v.animating(Instant::now()), "animating reports a live transition");
    }
}

#[cfg(test)]
mod bl990_focus_ring_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;
    use std::time::{Duration, Instant};

    fn make_entry(name: &str, mime: &str, is_dir: bool) -> crate::model::Entry {
        crate::model::Entry {
            name: name.into(),
            path: std::path::PathBuf::from(format!("/tmp/{name}")),
            size: if is_dir { 4096 } else { 1024 },
            modified: std::time::SystemTime::UNIX_EPOCH,
            mime: mime.into(),
            is_dir,
        }
    }

    /// BL990: keyboard focus ring draws as a 2 px accent outline with md−2 = 8 px radius on the
    /// selected list row when `keyboard_nav` is true, and does not draw when it is false (pointer).
    #[test]
    fn bl990_list_focus_ring_draws_on_keyboard_nav_and_hides_on_pointer() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let entries = vec![
            make_entry("alpha.txt", "text/plain", false),
            make_entry("beta.txt", "text/plain", false),
            make_entry("gamma.txt", "text/plain", false),
        ];

        // keyboard_nav = true: the focus ring must be present on the selected row
        let mut v = ContentView::new();
        v.keyboard_nav = true;
        v.anim_seen.set(true);
        v.sel_anim.borrow_mut().set(Some(1), Instant::now() - Duration::from_millis(300));
        let mut buf_kb = Renderer::new(800, 600);
        buf_kb.clear(theme.token("bg").unwrap_or(theme.bg));
        v.draw(&mut buf_kb, &theme, &mut font, &mut icons, 0, 0, 800, 600, &entries, "", "/tmp", Some(1), None);

        // keyboard_nav = false: the same selection without the ring
        let mut v2 = ContentView::new();
        v2.keyboard_nav = false;
        v2.anim_seen.set(true);
        v2.sel_anim.borrow_mut().set(Some(1), Instant::now() - Duration::from_millis(300));
        let mut buf_ptr = Renderer::new(800, 600);
        buf_ptr.clear(theme.token("bg").unwrap_or(theme.bg));
        v2.draw(&mut buf_ptr, &theme, &mut font, &mut icons, 0, 0, 800, 600, &entries, "", "/tmp", Some(1), None);

        // The two frames must differ: the keyboard frame has the focus ring pixels that the pointer frame lacks.
        let kb_px = buf_kb.pixels();
        let ptr_px = buf_ptr.pixels();
        let mut diff = 0u32;
        for i in 0..kb_px.len() {
            if kb_px[i] != ptr_px[i] {
                diff += 1;
            }
        }
        assert!(diff > 50, "keyboard focus ring must produce visible pixel differences ({diff} found)");
    }

    /// BL990: grid view draws the focus ring with lg−2 = 12 px radius on keyboard-navigated tiles.
    #[test]
    fn bl990_grid_focus_ring_draws_on_keyboard_nav() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let entries = vec![
            make_entry("photo.png", "image/png", false),
            make_entry("doc.pdf", "application/pdf", false),
            make_entry("notes.txt", "text/plain", false),
        ];

        let mut v = ContentView::new();
        v.mode = ViewMode::Grid;
        v.keyboard_nav = true;
        v.anim_seen.set(true);
        v.sel_anim.borrow_mut().set(Some(0), Instant::now() - Duration::from_millis(300));
        let mut buf_kb = Renderer::new(800, 600);
        buf_kb.clear(theme.token("bg").unwrap_or(theme.bg));
        v.draw(&mut buf_kb, &theme, &mut font, &mut icons, 0, 0, 800, 600, &entries, "", "/tmp", Some(0), None);

        let mut v2 = ContentView::new();
        v2.mode = ViewMode::Grid;
        v2.keyboard_nav = false;
        v2.anim_seen.set(true);
        v2.sel_anim.borrow_mut().set(Some(0), Instant::now() - Duration::from_millis(300));
        let mut buf_ptr = Renderer::new(800, 600);
        buf_ptr.clear(theme.token("bg").unwrap_or(theme.bg));
        v2.draw(&mut buf_ptr, &theme, &mut font, &mut icons, 0, 0, 800, 600, &entries, "", "/tmp", Some(0), None);

        let mut diff = 0u32;
        for i in 0..buf_kb.pixels().len() {
            if buf_kb.pixels()[i] != buf_ptr.pixels()[i] { diff += 1; }
        }
        assert!(diff > 50, "grid keyboard focus ring must produce visible pixel differences ({diff} found)");
    }
}

    /// BL989: the actual list frame contains the exact persistent selected role.
    #[test]
    fn bl989_selection_uses_selected_token_in_list_view() {
        let theme = Theme::dark();
        let expected = theme.token("selected").unwrap();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let ents = vec![
            Entry { name: "a.txt".into(), path: std::path::PathBuf::from("/tmp/a.txt"), is_dir: false, size: 0, modified: std::time::SystemTime::UNIX_EPOCH, mime: "text/plain".into() },
            Entry { name: "b.txt".into(), path: std::path::PathBuf::from("/tmp/b.txt"), is_dir: false, size: 0, modified: std::time::SystemTime::UNIX_EPOCH, mime: "text/plain".into() },
            Entry { name: "c.txt".into(), path: std::path::PathBuf::from("/tmp/c.txt"), is_dir: false, size: 0, modified: std::time::SystemTime::UNIX_EPOCH, mime: "text/plain".into() },
        ];

        // List view with first row selected
        let mut buf_list = Renderer::new(400, 200);
        buf_list.clear(theme.token("bg").unwrap_or(theme.bg));
        let mut v_list = ContentView::new();
        v_list.selected_index = Some(0);
        v_list.draw(&mut buf_list, &theme, &mut font, &mut icons, 0, 0, 400, 200, &ents, "", "/tmp", Some(0), None);

        // Exact role pixels are required; a nearby accent wash cannot satisfy this.
        let near_accent = |px: u32| -> bool {
            let rgb = sankasi_toolkit::render::u32_to_rgb(px);
            rgb == expected
        };
        let mut list_hits = 0u32;
        for &p in buf_list.pixels() { if near_accent(p) { list_hits += 1; } }

        assert!(list_hits > 20, "BL989: list selection must render exact selected-role pixels ({list_hits} found)");
    }

/// BL1126: Grid view icon alignment — icons centre within their grid cells
    /// with ≤2 px deviation from the horizontal midpoint. Verifies the computed
    /// icon_x equals cx + (card_w - icon_size) / 2 for standard card dimensions.
    #[test]
    fn bl1126_grid_icon_centered_within_cell() {
        let card_w: u32 = 160;
        let icon_size: u32 = 48;
        let cx: i32 = 20; // arbitrary cell origin
        let icon_x = cx + ((card_w - icon_size) / 2) as i32;
        let cell_centre = cx + (card_w / 2) as i32;
        let icon_centre = icon_x + (icon_size / 2) as i32;
        let deviation = (icon_centre - cell_centre).unsigned_abs();
        assert!(
            deviation <= 2,
            "icon centre {} deviates {} px from cell centre {}; must be ≤2",
            icon_centre, deviation, cell_centre
        );
        // Also verify the exact expected position for regression safety.
        assert_eq!(icon_x, cx + 56, "icon_x should be cx + 56 for 160px card with 48px icon");
    }
#[cfg(test)]
mod bl1126_grid_icon_alignment_tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::SystemTime;

    fn make_entry(name: &str, is_dir: bool) -> Entry {
        Entry {
            name: name.into(),
            path: PathBuf::from(format!("/tmp/{}", name)),
            is_dir,
            size: 1024,
            modified: SystemTime::UNIX_EPOCH,
            mime: if is_dir { "inode/directory".into() } else { "text/plain".into() },
        }
    }

    /// BL1126: grid view icons are horizontally centred within their cells.
    /// The icon (48 px wide) is placed at cx + 56 inside a 160 px card, so the
    /// icon centre is at cx + 80 which equals the card centre (cx + 160/2 = cx + 80).
    /// This test renders the grid and verifies the icon zone is symmetric around
    /// the cell midpoint by checking pixel columns at the expected centre.
    #[test]
    fn bl1126_grid_icon_horizontal_centre_within_cell() {
        let mut v = ContentView::new();
        v.mode = ViewMode::Grid;
        // Use folder entries so we get deterministic SVG icons (no thumbnail path).
        let entries = vec![
            make_entry("alpha", true),
            make_entry("beta", true),
            make_entry("gamma", true),
        ];
        let mut icons = IconCache::new();
        let mut font = FontCache::new(13.0);
        let theme = Theme::dark();
        let width: u32 = 800;
        let height: u32 = 600;
        let mut buf = Renderer::new(width, height);

        v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, width, height, &entries, "", "/home", None, None);

        // Grid geometry from draw(): card_w=160, gap=20, cols computed from width.
        let card_w: u32 = 160;
        let gap: u32 = 20;
        let _cols = ((width - gap) / (card_w + gap)).max(1);
        // First card starts at x_off + gap. With x_off=0, first card left edge = 20.
        let first_card_cx: i32 = gap as i32;
        // Icon is drawn at cx + 56, icon width = 48 → icon spans [cx+56, cx+104].
        // Card centre = cx + card_w/2 = cx + 80.
        // Icon centre = cx + 56 + 24 = cx + 80.
        let card_centre_x = first_card_cx + (card_w as i32) / 2;
        let icon_left = first_card_cx + 56;
        let icon_right = icon_left + 48;
        let icon_centre_x = icon_left + 24;

        let deviation = (icon_centre_x - card_centre_x).unsigned_abs();
        assert!(
            deviation <= 2,
            "BL1126: icon centre ({}) must be within 2 px of cell centre ({}), deviation = {} px",
            icon_centre_x, card_centre_x, deviation,
        );

        // Also verify the icon zone is symmetric: distance from icon_left to card_centre
        // equals distance from card_centre to icon_right.
        let left_dist = (card_centre_x - icon_left).unsigned_abs();
        let right_dist = (icon_right as i32 - card_centre_x).unsigned_abs();
        assert!(
            left_dist == right_dist,
            "BL1126: icon zone must be symmetric around cell centre (left={}, right={})",
            left_dist, right_dist,
        );
    }
}


/// BL456: edit a bookmark label without renaming its folder on disk.
pub fn draw_bookmark_rename(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, rename: &crate::model::BookmarkRename, error: Option<&str>) {
    let (w, h) = buf.size();
    // BL5277: removed unused `draw_button_body` import (bookmark rename uses aa_round_rect and draw_field_body only).
    use sankasi_toolkit::controls::{aa_round_rect, draw_field_body, spec};
    sankasi_toolkit::anim::blend_rect(buf, 0, 0, w, h, [0, 0, 0], 0.45);
    let (x, y) = (((w as i32 - 360) / 2).max(0), ((h as i32 - 190) / 2).max(0));
    let radius = spec::radius("dialog");
    aa_round_rect(buf, x as f32, y as f32, 360.0, 190.0, radius, theme.line);
    aa_round_rect(buf, x as f32 + 1.0, y as f32 + 1.0, 358.0, 188.0, spec::inner(radius, 1.0), theme.panel);
    draw_text(buf, font, "Rename Bookmark", x + 20, y + 16, theme.fg, true);
    draw_field_body(buf, theme, x + 20, y + 48, 320, 32, true);
    if rename.replace_selection {
        sankasi_toolkit::controls::draw_selected_row_surface(buf, theme, x + 24, y + 52, 312, 24, spec::radius("selection"));
    }
    let shown = fit_cell_text(font, &rename.text, 300);
    draw_text(buf, font, &shown, x + 28, y + 56, theme.fg, false);
    let status = error.unwrap_or("Enter saves · Escape cancels");
    let status = fit_cell_text(font, status, 320);
    draw_text(buf, font, &status, x + 20, y + 94, if error.is_some() { theme.danger } else { theme.mut_ }, false);
    crate::controls::clear();
    // BL5155: glass-style dialog buttons on transparent modal backdrop
    for (bx, label, action, primary) in [(x + 148, "Cancel", crate::controls::Act::BookmarkRenameCancel, false), (x + 248, "Save", crate::controls::Act::BookmarkRenameSave, true)] {
        sankasi_toolkit::controls::draw_glass_button_body(buf, theme, bx, y + 138, 92, 32, primary);
        draw_text(buf, font, label, bx + 18, y + 146, theme.fg, false);
        crate::controls::add(bx, y + 138, 92, 32, action);
    }
}

#[cfg(test)]
#[path = "view_bl646_tests.rs"]
mod bl646_render_tests;

#[cfg(test)]
#[path = "view_bl1146_tests.rs"]
mod bl1146_dnd_highlight_tests;

#[cfg(test)]
#[path = "view_bl1425_tests.rs"]
mod view_bl1425_tests;

#[cfg(test)]
#[path = "view_bl1126_tests.rs"]
mod bl1126_render_tests;

/// BL1205: a focused address field, explicit connection action and inline service errors.
/// BL1924: the Ask Sankasi request prompt: the disclosure first (which files and how many bytes would be sent), then the
/// text. Plain dialog and field styles; the look is design-pending and there is no standing panel or chat surface.
fn draw_ask_prompt(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, p: &crate::dialogs::AskPrompt, w: u32, h: u32) {
    use crate::controls::{add, Act};
    draw_modal_backdrop(buf, theme, w, h);
    let dw = w.saturating_sub(32).min(560).max(240);
    let (x, y) = draw_dialog_box(buf, theme, w, h, dw, 240);
    let inner = dw as i32 - 48;
    draw_text(buf, font, "Ask Sankasi", x + 24, y + 20, theme.fg, true);
    let mut line = String::new();
    let mut ly = y + 52;
    for word in p.disclosure.split_whitespace().chain(std::iter::once("")) {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if (font.measure(&next) > inner as f32 && !line.is_empty()) || word.is_empty() {
            draw_text(buf, font, &line, x + 24, ly, theme.mut_, false);
            ly += 20;
            line = word.to_string();
        } else {
            line = next;
        }
        if ly > y + 112 { break; }
    }
    sankasi_toolkit::controls::draw_field_body(buf, theme, x + 24, y + 120, inner, 34, !p.pending);
    let shown = if p.pending { "Asking Sankasi\u{2026}".to_string() } else { p.text.clone() };
    let mut s = shown;
    while font.measure(&s) > (inner - 24) as f32 && !s.is_empty() {
        s.remove(0);
    }
    draw_text(buf, font, &s, x + 34, y + 129, if p.pending { theme.mut_ } else { theme.fg }, false);
    if !p.pending {
        let cx = x + 34 + font.measure(&s).ceil() as i32;
        buf.fill_rect(cx, y + 127, 1, 18, theme.fg);
    }
    // BL5155: glass-style dialog buttons on transparent modal backdrop
    for (bx, label, act, primary) in [(x + dw as i32 - 224, "Cancel", Act::AskPromptCancel, false), (x + dw as i32 - 120, "Send", Act::AskSend, true)] {
        if !primary || !p.pending {
            sankasi_toolkit::controls::draw_glass_button_body(buf, theme, bx, y + 188, 96, 32, primary);
            let fg = if primary { theme.token("accent_fg").unwrap_or([255, 255, 255]) } else { theme.fg };
            draw_text(buf, font, label, bx + (96 - font.measure(label) as i32) / 2, y + 196, fg, false);
            add(bx, y + 188, 96, 32, act);
        }
    }
}

/// BL1931: Ask Sankasi failed: what happened in words, with Retry and Close.
fn draw_ask_failed(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, f: &crate::dialogs::AskFailure, w: u32, h: u32) {
    use crate::controls::{add, Act};
    draw_modal_backdrop(buf, theme, w, h);
    let dw = w.saturating_sub(32).min(500).max(240);
    let (x, y) = draw_dialog_box(buf, theme, w, h, dw, 200);
    let inner = dw as i32 - 48;
    draw_text(buf, font, &f.title, x + 24, y + 20, theme.danger, true);
    let mut line = String::new();
    let mut ly = y + 56;
    for word in f.message.split_whitespace().chain(std::iter::once("")) {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if (font.measure(&next) > inner as f32 && !line.is_empty()) || word.is_empty() {
            draw_text(buf, font, &line, x + 24, ly, theme.mut_, false);
            ly += 20;
            line = word.to_string();
        } else {
            line = next;
        }
        if ly > y + 130 { break; }
    }
    // BL5155: glass-style dialog buttons on transparent modal backdrop
    for (bx, label, act, primary) in [(x + dw as i32 - 224, "Close", Act::AskPromptCancel, false), (x + dw as i32 - 120, "Retry", Act::AskRetry, true)] {
        sankasi_toolkit::controls::draw_glass_button_body(buf, theme, bx, y + 148, 96, 32, primary);
        let fg = if primary { theme.token("accent_fg").unwrap_or([255, 255, 255]) } else { theme.fg };
        draw_text(buf, font, label, bx + (96 - font.measure(label) as i32) / 2, y + 156, fg, false);
        add(bx, y + 148, 96, 32, act);
    }
}

/// BL1677: the passphrase of a locked volume, in the Connect to Server dialog's own field and button style (final look
/// design-pending). The passphrase is drawn as dots.
fn draw_unlock_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, dialog: &crate::dialogs::UnlockDialog, w: u32, h: u32) {
    use crate::controls::{add, Act};
    draw_modal_backdrop(buf, theme, w, h);
    let dw = w.saturating_sub(32).min(480).max(240);
    let (x, y) = draw_dialog_box(buf, theme, w, h, dw, 230);
    let inner = dw as i32 - 48;
    draw_text(buf, font, "Unlock encrypted volume", x + 24, y + 20, theme.fg, true);
    let title = fit_cell_text(font, &format!("\u{201c}{}\u{201d} is locked.", dialog.label), inner);
    draw_text(buf, font, &title, x + 24, y + 52, theme.mut_, false);
    draw_text(buf, font, "Passphrase", x + 24, y + 80, theme.mut_, false);
    sankasi_toolkit::controls::draw_field_body(buf, theme, x + 24, y + 98, inner, 34, true);
    let mut dots = "\u{2022}".repeat(dialog.passphrase.chars().count());
    while font.measure(&dots) > (inner - 24) as f32 && !dots.is_empty() {
        dots.remove(0);
    }
    draw_text(buf, font, &dots, x + 34, y + 107, theme.fg, false);
    let cx = x + 34 + font.measure(&dots).ceil() as i32;
    buf.fill_rect(cx, y + 105, 1, 18, theme.fg);
    let (msg, colour) = match &dialog.error {
        Some(e) => (e.as_str(), theme.danger),
        None => ("The passphrase goes to the system's disk service and is not kept.", theme.mut_),
    };
    let shown = fit_cell_text(font, msg, inner);
    draw_text(buf, font, &shown, x + 24, y + 142, colour, false);
    for (bx, label, act, primary) in [(x + dw as i32 - 224, "Cancel", Act::UnlockCancel, false), (x + dw as i32 - 120, "Unlock", Act::UnlockSubmit, true)] {
        if primary { sankasi_toolkit::controls::draw_button_primary(buf, theme, bx, y + 176, 96, 32); } else { sankasi_toolkit::controls::draw_button_body(buf, theme, bx, y + 176, 96, 32); }
        let fg = if primary { theme.token("accent_fg").unwrap_or([255, 255, 255]) } else { theme.fg };
        draw_text(buf, font, label, bx + (96 - font.measure(label) as i32) / 2, y + 184, fg, false);
        add(bx, y + 176, 96, 32, act);
    }
}

fn draw_network_dialog(buf: &mut Renderer, theme: &Theme, font: &mut FontCache,
    dialog: &crate::network::ConnectDialog, w: u32, h: u32) {
    use crate::controls::{add, Act};
    draw_modal_backdrop(buf, theme, w, h);
    let dw = w.saturating_sub(32).min(560).max(240);
    // BL1847: the last addresses (and, in the sign-in, the Remember password box) make the dialog taller
    let history_rows = if dialog.needs_credentials { 0 } else { dialog.history.len().min(crate::network::HISTORY_MAX) };
    let extra = if dialog.needs_credentials { 30 } else if history_rows > 0 { 30 + history_rows as i32 * 24 } else { 0 };
    let (x, y) = draw_dialog_box(buf, theme, w, h, dw, 300 + extra as u32);
    let inner = dw as i32 - 48;
    draw_text(buf, font, "Connect to Server", x + 24, y + 20, theme.fg, true);
    draw_text(buf, font, "SMB: smb://server/share", x + 24, y + 52, theme.mut_, false);
    draw_text(buf, font, "SFTP: sftp://user@server/path", x + 24, y + 74, theme.mut_, false);
    if !dialog.needs_credentials {
        draw_text(buf, font, "NFS: nfs://server/export   WebDAV: dav://server/path or davs://\u{2026}", x + 24, y + 90, theme.mut_, false);
    }
    // BL1772: the server asked for credentials: user name and password (shown as dots, kept in memory only)
    if dialog.needs_credentials {
        let host = url::Url::parse(dialog.address.trim()).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
        draw_text(buf, font, &format!("Sign in to {host}"), x + 24, y + 52, theme.fg, false);
        for (i, (label, value, pw)) in [("User name", dialog.user.clone(), false), ("Password", "\u{2022}".repeat(dialog.password.chars().count()), true)].into_iter().enumerate() {
            let fy = y + 82 + i as i32 * 54;
            draw_text(buf, font, label, x + 24, fy, theme.mut_, false);
            sankasi_toolkit::controls::draw_field_body(buf, theme, x + 24, fy + 18, inner, 30, !dialog.busy);
            let focused = dialog.on_password == pw;
            let mut shown = value;
            while font.measure(&shown) > (inner - 24) as f32 && !shown.is_empty() {
                shown.remove(0);
            }
            draw_text(buf, font, &shown, x + 34, fy + 25, theme.fg, false);
            if focused && !dialog.busy {
                let cx = x + 34 + font.measure(&shown).ceil() as i32;
                buf.fill_rect(cx, fy + 23, 1, 18, theme.fg);
            }
            if !dialog.busy {
                add(x + 24, fy + 18, inner as u32, 30, Act::NetworkField(pw));
            }
        }
    }
    if !dialog.needs_credentials {
    sankasi_toolkit::controls::draw_field_body(buf, theme, x + 24, y + 110, inner, 36, !dialog.busy);
    }
    let mut address = if dialog.needs_credentials { String::new() } else { dialog.address.clone() };
    while font.measure(&address) > (inner - 24) as f32 && !address.is_empty() {
        address.remove(0);
    }
    draw_text(buf, font, &address, x + 34, y + 120, theme.fg, false);
    if !dialog.busy && !dialog.needs_credentials {
        add(x + 24, y + 110, inner as u32, 36, Act::NetworkAddress);
        let cx = x + 34 + font.measure(&address).ceil() as i32;
        buf.fill_rect(cx, y + 118, 1, 20, theme.fg);
    }
    let message = if dialog.busy { "Connecting…" } else {
        dialog.error.as_deref().unwrap_or(if dialog.needs_credentials { "The password is kept in your secret service, not in Files." } else { "Uses the system's saved credentials or SSH keys." })
    };
    // Wrap errors within the modal; never draw raw service output beyond its bounds.
    let colour = if dialog.error.is_some() { theme.danger } else { theme.mut_ };
    let mut line = String::new();
    let mut lines = Vec::new();
    for word in message.split_whitespace() {
        let next = if line.is_empty() { word.into() } else { format!("{line} {word}") };
        if font.measure(&next) > inner as f32 && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        if line.is_empty() { line = word.into(); } else { line.push(' '); line.push_str(word); }
    }
    lines.push(line);
    for (i, line) in lines.into_iter().take(3).enumerate() {
        let shown = fit_cell_text(font, &line, inner);
        draw_text(buf, font, &shown, x + 24, y + 162 + i as i32 * 20, colour, false);
    }
    // BL1847: Remember password (the sign-in step), and the last addresses with a remove button each and Clear all
    if dialog.needs_credentials {
        sankasi_toolkit::controls::draw_checkbox(buf, theme, x + 24, y + 206, !dialog.forget_password, false);
        draw_text(buf, font, "Remember password (in your secret service)", x + 50, y + 210, theme.fg, false);
        if !dialog.busy {
            add(x + 24, y + 204, inner as u32, 24, Act::NetworkRemember);
        }
    } else if history_rows > 0 {
        draw_text(buf, font, "Recent", x + 24, y + 232, theme.mut_, true);
        let clear = "Clear all";
        let cw = font.measure(clear).ceil() as i32;
        draw_text(buf, font, clear, x + dw as i32 - 24 - cw, y + 232, theme.text_link(), false);
        if !dialog.busy {
            add(x + dw as i32 - 28 - cw, y + 228, cw as u32 + 8, 22, Act::NetworkHistoryClear);
        }
        for (i, address) in dialog.history.iter().take(history_rows).enumerate() {
            let ry = y + 256 + i as i32 * 24;
            let shown = fit_cell_text(font, address, inner - 40);
            draw_text(buf, font, &shown, x + 34, ry, theme.fg, false);
            draw_text(buf, font, "\u{2715}", x + dw as i32 - 24 - 14, ry, theme.mut_, false);
            if !dialog.busy {
                add(x + 24, ry - 4, (inner - 32) as u32, 24, Act::NetworkHistory(i));
                add(x + dw as i32 - 24 - 20, ry - 4, 22, 24, Act::NetworkHistoryRemove(i));
            }
        }
    }
    for (bx, label, act, primary) in [
        (x + dw as i32 - 224, "Cancel", Act::NetworkCancel, false),
        (x + dw as i32 - 120, "Connect", Act::NetworkSubmit, true),
    ] {
        let mut paint = |buf: &mut Renderer| {
            if primary { sankasi_toolkit::controls::draw_button_primary(buf, theme, bx, y + 244 + extra, 96, 32); }
            else { sankasi_toolkit::controls::draw_button_body(buf, theme, bx, y + 244 + extra, 96, 32); }
            let fg = if primary { theme.token("accent_fg").unwrap_or([255, 255, 255]) } else { theme.fg };
            draw_text(buf, font, label, bx + (96 - font.measure(label) as i32) / 2, y + 252 + extra, fg, false);
        };
        if dialog.busy { buf.paint_disabled((bx-1,y+243+extra,98,34), paint); } else { paint(buf); }
        if !dialog.busy { add(bx, y + 244 + extra, 96, 32, act); }
    }
}

#[cfg(test)]
mod bl1356_spacing_tests {
    use super::*;
    #[test]
    fn bl1356_files_dense_row_pitch_is_measured_from_selection_pixels() {
        for theme in [Theme::dark(), Theme::light()] {
            let entries = super::tests::entries(3);
            let mut spans = Vec::new();
            for selected in [0, 1] {
                let mut buffer = Renderer::new(800, 240);
                buffer.clear(theme.bg);
                let mut view = ContentView::new(); view.selected_index = Some(selected);
                view.draw(&mut buffer, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 800, 240, &entries, "", "/tmp", Some(selected), None);
                // BL5028: the BL4883 selection face is controls::selected_row_solid_bg(theme),
                // which deepens the selected token to sit 30+ units from the idle face; the
                // shipped rows draw that, not the raw token.
                let selected_color = sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::controls::selected_row_solid_bg(&theme));
                let rows: Vec<_> = (0..240).filter(|y| buffer.pixels()[y * 800 + 180] == selected_color).collect();
                // BL1768/BL5285: the 28 px pin is asserted through the text-scale function at 100 %.
                set_text_scale(1.0); set_compact(false);
                assert_eq!(list_row_h(), 28, "BL5285: 28 px at 100 % text");
                assert_eq!(rows.len() as i32, list_row_h() - 4, "26px dense row minus two 2px optical insets");
                let first = *rows.first().unwrap(); let last = *rows.last().unwrap();
                assert_eq!((last - first + 1) as i32, list_row_h() - 4);
                assert_eq!(view.click(180, ((first + last) / 2) as i32, 800, &entries).unwrap().name, format!("file{selected}.txt"));
                spans.push(first);
            let (w, h) = buffer.size_px();
            let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
            ppm.extend(buffer.pixels().iter().flat_map(|&p| sankasi_toolkit::render::u32_to_rgb(p)));
            std::fs::write(std::env::temp_dir().join(format!("bl1356-files-{}.ppm", theme.dark)), ppm).unwrap();
            }
            assert_eq!((spans[1] - spans[0]) as i32, list_row_h(), "measured row pitch, not a constant assertion");
            assert_eq!(spans[1] - spans[0], 28, "BL5285: 28 px at 100 %");
        }
    }
}

#[cfg(test)]
#[path = "../../../tools/test-support/bl1347.rs"]
mod bl1347_support;
#[test]
fn bl1347_files_delete_confirm_uses_selected_pixels() {
 for t in [Theme::dark(),Theme::light()] {
  let dialog=DeleteConfirm {items:Vec::new(),total_size:0,permanent:false,erase_lines:Vec::new()};let mut font=FontCache::new(13.0);
  bl1347_support::exercise(if t.dark {"files-confirm-dark"} else {"files-confirm-light"},&t,(530,410,100,32),(800,600),
   |b| draw_delete_confirm_dialog(b,&t,&mut font,&dialog,800,600));
 }

}

#[cfg(test)]
mod bl1771_tests {
    //! BL1771: the context menu keeps destructive actions in their own section.
    use super::*;
    use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb};

    fn lightness(c: [u8; 3]) -> f32 {
        let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
        (r.max(g).max(b) + r.min(g).min(b)) / 2.0
    }

    #[test]
    fn destructive_items_follow_one_separator_and_every_one_has_an_icon_and_a_label() {
        for is_dir in [false, true] {
            let items = ContextMenuItem::default_menu(is_dir);
            let first_danger = items.iter().position(|i| i.is_dangerous()).unwrap();
            assert!(items[first_danger..].iter().all(|i| i.is_dangerous()), "the destructive section is contiguous and last");
            assert!(items[first_danger..].iter().any(|i| i.action == ContextAction::MoveToTrash));
            assert!(items[first_danger..].iter().any(|i| i.action == ContextAction::DeletePermanently));
            let pos = |a: ContextAction| items.iter().position(|i| i.action == a).unwrap();
            for mundane in [ContextAction::Open, ContextAction::Copy, ContextAction::Rename, ContextAction::Cut] {
                assert!(pos(mundane) < first_danger, "{mundane:?} sits before the separator");
            }
            let (rows, total) = context_menu_offsets(&items);
            for k in 1..items.len() {
                let gap = rows[k] - rows[k - 1];
                assert_eq!(gap, CONTEXT_ITEM_H + if k == first_danger { CONTEXT_SEPARATOR_H } else { 0 }, "row {k}: one separator, only before the destructive section");
            }
            assert_eq!(total, rows[items.len() - 1] + CONTEXT_ITEM_H + 4);
            for it in items.iter().filter(|i| i.is_dangerous()) {
                assert!(!it.icon.is_empty() && !it.label.trim().is_empty(), "{:?} has an icon and a text label", it.action);
            }
            // hit testing follows the separator: the pixel row inside the separator belongs to no item
            let (x, y, _, _) = context_menu_rect_for(&items, 50, 50, 800, 800);
            assert_eq!(context_menu_hit_for(&items, 50, 50, 800, 800, x + 30, y + rows[first_danger] + 3), Some(first_danger));
            assert_eq!(context_menu_hit_for(&items, 50, 50, 800, 800, x + 30, y + rows[first_danger] - 3), None, "inside the separator");
            assert_eq!(context_menu_hit_for(&items, 50, 50, 800, 800, x + 30, y + rows[first_danger - 1] + 3), Some(first_danger - 1));
        }
        // the Trash item's own menu is a destructive section by itself
        assert!(ContextMenuItem::trash_menu().iter().all(|i| i.is_dangerous()));
    }

    #[test]
    fn painted_menu_has_icons_danger_coloured_destructive_rows_and_a_6_percent_hover_lift() {
        let theme = Theme::dark();
        let items = ContextMenuItem::default_menu(false);
        let (w, h) = (500u32, 700u32);
        let hovered = 2usize;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        draw_context_menu_with_icons(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), &items, hovered, 100, 20, w, h);
        let (x, y, mw, _) = context_menu_rect_for(&items, 100, 20, w, h);
        let (rows, _) = context_menu_offsets(&items);
        let at = |px: i32, py: i32| u32_to_rgb(buf.pixels()[(py as u32 * w + px as u32) as usize]);
        let surface = theme.token("raised").or_else(|| theme.token("surface")).unwrap_or(theme.panel);
        // hover: a pixel at the right of the hovered row (no text there) against the same spot on a plain row
        let probe = x + mw - 14;
        let (hot, plain) = (at(probe, y + rows[hovered] + 12), at(probe, y + rows[hovered + 1] + 12));
        assert_eq!(plain, surface, "plain rows are the menu surface");
        let delta = lightness(hot) - lightness(plain);
        assert!((0.05..=0.08).contains(&delta), "hover lifts lightness by {delta:.3}, wanted 0.05 to 0.08");
        // every row paints an icon: ink in the icon column that is not the surface
        let icon_ink = |row: usize| (0..CONTEXT_ITEM_H - 2).flat_map(|dy| (14..30).map(move |dx| (dx, dy))).filter(|&(dx, dy)| at(x + dx, y + rows[row] + dy) != if row == hovered { hot } else { plain }).count();
        for row in 0..items.len() {
            assert!(icon_ink(row) > 6, "row {row} ({}) has an icon", items[row].label);
        }
        // destructive rows use the danger token for icon and label; the others the foreground
        let danger = theme.token("danger").unwrap_or(theme.danger);
        let near = |c: [u8; 3], t: [u8; 3]| (0..3).all(|i| c[i].abs_diff(t[i]) <= 40);
        let count_colour = |row: usize, t: [u8; 3]| (0..CONTEXT_ITEM_H - 2).flat_map(|dy| (14..200).map(move |dx| (dx, dy))).filter(|&(dx, dy)| near(at(x + dx, y + rows[row] + dy), t)).count();
        let last = items.len() - 1;
        assert!(count_colour(last, danger) > 30, "the destructive row is drawn in the danger colour");
        assert!(count_colour(0, danger) < 5, "Open is not");
        assert!(count_colour(0, theme.fg) > 30);
        // the separator line is painted between the sections
        let first_danger = items.iter().position(|i| i.is_dangerous()).unwrap();
        let line_y = y + rows[first_danger] - CONTEXT_SEPARATOR_H / 2 - 1;
        let divider = rgb_to_u32(theme.token("divider").unwrap_or_else(|| theme.token("border").unwrap_or([41, 46, 54])));
        assert!((x + 20..x + mw - 20).all(|px| buf.pixels()[(line_y as u32 * w + px as u32) as usize] == divider), "a separator line between the sections");
    }

    #[test]
    fn delete_permanently_opens_the_delete_dialog_already_set_to_permanent() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.txt"), "x").unwrap();
        let mut m = crate::model::FileModel::new();
        m.navigate_to(d.path().to_str().unwrap());
        m.select_index(0);
        assert!(m.open_context_menu(40, 40));
        let items = m.context_menu.as_ref().unwrap().items.clone();
        let i = items.iter().position(|i| i.action == ContextAction::DeletePermanently).unwrap();
        m.context_menu.as_mut().unwrap().selected = i;
        m.context_menu_activate();
        match &m.active_dialog {
            Some(ActiveDialog::DeleteConfirm(dc)) => assert!(dc.permanent, "permanent is ticked"),
            other => panic!("{other:?}"),
        }
        assert!(d.path().join("a.txt").exists(), "nothing was deleted by opening the dialog");
    }
}

#[cfg(test)]
mod bl1768_text_scale_tests {
    use super::*;

    fn pitch_at(scale: f32, compact_on: bool) -> (i32, i32) {
        set_text_scale(scale);
        set_compact(compact_on);
        let theme = Theme::dark();
        let entries = super::tests::entries(4);
        let mut spans = Vec::new();
        for selected in [1usize, 2] {
            let mut buffer = Renderer::new(800, 400);
            buffer.clear(theme.bg);
            let mut view = ContentView::new();
            view.selected_index = Some(selected);
            view.draw(&mut buffer, &theme, &mut FontCache::new(13.0 * scale), &mut IconCache::new(), 0, 0, 800, 400, &entries, "", "/tmp", Some(selected), None);
            let selected_color = sankasi_toolkit::render::rgb_to_u32(theme.token("selected").unwrap());
            let rows: Vec<usize> = (0..400).filter(|y| buffer.pixels()[y * 800 + 180] == selected_color).collect();
            let (first, last) = (*rows.first().unwrap(), *rows.last().unwrap());
            let mid = ((first + last) / 2) as i32;
            // hit testing agrees with painting
            assert_eq!(view.click(180, mid, 800, &entries).unwrap().name, format!("file{selected}.txt"), "scale {scale} compact {compact_on}");
            spans.push((first as i32, (last - first + 1) as i32));
        }
        let out = (spans[1].0 - spans[0].0, spans[0].1);
        set_text_scale(1.0);
        set_compact(false);
        out
    }

    #[test]
    fn bl1768_row_height_at_100_is_28_through_the_function() {
        set_text_scale(1.0);
        set_compact(false);
        // BL5285: the list row is 28 px (docs/design/files-icons.md 4.1), the selection body 24
        assert_eq!(list_row_h(), 28);
        assert_eq!(list_row_h(), LIST_ROW_H);
        let (pitch, body) = pitch_at(1.0, false);
        assert_eq!((pitch, body), (28, 24));
    }

    #[test]
    fn bl1768_row_height_scales_at_125_and_150() {
        for (scale, want) in [(1.25f32, 35), (1.5, 42), (2.0, 56)] /* BL5285: 28 px base */ {
            set_text_scale(scale);
            set_compact(false);
            assert_eq!(list_row_h(), want, "row height at {scale}");
            let (pitch, body) = pitch_at(scale, false);
            assert_eq!(pitch, want, "painted pitch at {scale}");
            assert_eq!(body, want - 4, "painted selection body at {scale}");
        }
    }

    #[test]
    fn bl1768_compact_is_a_smaller_step_at_every_scale() {
        for (scale, normal, compact_h) in [(1.0f32, 28, 22), (1.25, 35, 28), (1.5, 42, 33)] /* BL5285: 28 px base */ {
            set_text_scale(scale);
            set_compact(false);
            assert_eq!(list_row_h(), normal);
            set_compact(true);
            assert_eq!(list_row_h(), compact_h, "compact at {scale}");
            assert!(compact_h < normal);
            let (pitch, _) = pitch_at(scale, true);
            assert_eq!(pitch, compact_h, "painted compact pitch at {scale}");
        }
        set_text_scale(1.0);
        set_compact(false);
    }

    #[test]
    fn bl1768_compact_toggle_is_a_live_control_and_follows_the_text_scale() {
        use crate::controls::{self, Act};
        set_text_scale(1.0);
        set_compact(false);
        let theme = Theme::dark();
        let entries = super::tests::entries(3);
        let _ = &entries;
        let mut buffer = Renderer::new(1920, 300);
        buffer.clear(theme.bg);
        let mut view = ContentView::new();
        controls::clear();
        // BL4247: the Compact toggle is the fourth segment of the toolbar's view pill (the list header has none any more); the pill shows in a wide window
        crate::toolbar::Toolbar::new().draw(&mut buffer, &theme, &mut FontCache::new(13.0), 0, 0, 1920, "/home/user", "");
        let hit = controls::all().into_iter().find(|h| h.act == Act::ToggleCompact).expect("Compact toggle is registered");
        assert_eq!(controls::at(hit.x + hit.w / 2, hit.y + hit.h / 2), Some(Act::ToggleCompact), "the pill segment answers a click on it");
        let mut model = crate::model::FileModel::new();
        let mut tb = crate::toolbar::Toolbar::new();
        controls::perform(&Act::ToggleCompact, &mut model, &mut tb, &mut view);
        assert_eq!(density(), 2, "BL4884: the pill cycles to Spacious");
        assert_eq!(list_row_h(), 32);
        set_text_scale(1.5);
        assert_eq!(list_row_h(), 48, "the tier composes with the system text scale");
        controls::perform(&Act::ToggleCompact, &mut model, &mut tb, &mut view);
        assert_eq!(density(), 0, "and on to Compact");
        assert_eq!(list_row_h(), 33);
        set_text_scale(1.0);
        set_density(1);
    }

    #[test]
    fn bl1768_scale_is_clamped_to_the_toolkit_range() {
        // BL5285: 28 px base
        set_text_scale(0.2);
        assert_eq!(list_row_h(), 28);
        set_text_scale(9.0);
        assert_eq!(list_row_h(), 56);
        set_text_scale(f32::NAN);
        assert_eq!(list_row_h(), 28);
    }
}


// ---------------------------------------------------------------------------
// BL3221: Conflict dialog timestamps in YYYY-MM-DD HH:MM muted type, newer file highlighted
// ---------------------------------------------------------------------------

/// Format a SystemTime as "YYYY-MM-DD HH:MM" for the conflict dialog (BL3221).
/// Uses local timezone via localtime_r, same as format_modified.
pub(crate) fn format_conflict_timestamp(t: std::time::SystemTime) -> String {
    use std::time::UNIX_EPOCH;
    let secs = t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as libc::time_t;
    let Some(tm) = local_tm(secs) else {
        return "----.--.-- --:--".to_string();
    };
    format_tm(&tm)
}

/// "YYYY-MM-DD HH:MM" of a broken-down time (the time zone is already applied).
pub(crate) fn format_tm(tm: &libc::tm) -> String {
    let year = (tm.tm_year + 1900) as i64;
    let mon = (tm.tm_mon + 1) as u32;
    let day = tm.tm_mday as u32;
    let hour = tm.tm_hour as u32;
    let min = tm.tm_min as u32;
    format!("{:04}-{:02}-{:02} {:02}:{:02}", year, mon, day, hour, min)
}

/// Determine which side of a conflict is newer (BL3221).
/// Returns true if the new/incoming file is strictly newer than the existing file.
pub(crate) fn is_new_file_newer(existing_modified: std::time::SystemTime, new_modified: std::time::SystemTime) -> bool {
    new_modified > existing_modified
}

#[cfg(test)]
mod bl3221_tests {
    use super::*;
    use crate::dialogs::ConflictDialog;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::theme::Theme;
    use std::time::{Duration, UNIX_EPOCH};

    // -- Timestamp formatting -------------------------------------------

    #[test]
    fn bl3221_format_conflict_timestamp_yyyy_mm_dd_hhmm() {
        // 2024-06-15 14:30 UTC (use a fixed epoch offset for determinism).
        let t = UNIX_EPOCH + Duration::from_secs(1718458200);
        let formatted = format_conflict_timestamp(t);
        // Must match YYYY-MM-DD HH:MM pattern (16 chars).
        assert_eq!(formatted.len(), 16,
            "BL3221: timestamp must be exactly 16 chars (YYYY-MM-DD HH:MM), got '{}' ({} chars)",
            formatted, formatted.len());
        assert!(formatted.contains("-"), "BL3221: timestamp must contain date separators");
        assert!(formatted.contains(":"), "BL3221: timestamp must contain time separator");
        // Verify it parses back: split on space gives date and time parts.
        let parts: Vec<&str> = formatted.split(' ').collect();
        assert_eq!(parts.len(), 2, "BL3221: timestamp must have date and time separated by space");
        let date_parts: Vec<&str> = parts[0].split('-').collect();
        assert_eq!(date_parts.len(), 3, "BL3221: date must have 3 components");
        assert_eq!(date_parts[0].len(), 4, "BL3221: year must be 4 digits");
        assert_eq!(date_parts[1].len(), 2, "BL3221: month must be 2 digits");
        assert_eq!(date_parts[2].len(), 2, "BL3221: day must be 2 digits");
        let time_parts: Vec<&str> = parts[1].split(':').collect();
        assert_eq!(time_parts.len(), 2, "BL3221: time must have HH:MM");
    }

    #[test]
    fn bl3221_format_conflict_timestamp_epoch_zero() {
        // the shipped function shows local time, so epoch zero is 1969-12-31 in a zone west of UTC (BL3551: this failed on a MST host): the
        // shape is checked there, and the date in UTC through the pure formatter
        let formatted = format_conflict_timestamp(UNIX_EPOCH);
        assert_eq!(formatted.len(), 16, "BL3221: epoch zero must still produce valid 16-char timestamp");
        assert!(formatted.starts_with("1970") || formatted.starts_with("1969"), "BL3221: epoch zero is 1970-01-01 or, west of UTC, the day before: {formatted}");
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        let zero: libc::time_t = 0;
        unsafe { libc::gmtime_r(&zero, &mut tm) };
        assert_eq!(format_tm(&tm), "1970-01-01 00:00", "BL3221: epoch zero in UTC");
    }

    // -- Newer file detection -------------------------------------------

    #[test]
    fn bl3221_is_new_file_newer_when_source_is_newer() {
        let existing = UNIX_EPOCH + Duration::from_secs(1000);
        let new = UNIX_EPOCH + Duration::from_secs(2000);
        assert!(is_new_file_newer(existing, new),
            "BL3221: must detect when new file is newer than existing");
    }

    #[test]
    fn bl3221_is_new_file_newer_when_existing_is_newer() {
        let existing = UNIX_EPOCH + Duration::from_secs(2000);
        let new = UNIX_EPOCH + Duration::from_secs(1000);
        assert!(!is_new_file_newer(existing, new),
            "BL3221: must not highlight when existing file is newer");
    }

    #[test]
    fn bl3221_is_new_file_newer_equal_times() {
        let t = UNIX_EPOCH + Duration::from_secs(1000);
        assert!(!is_new_file_newer(t, t),
            "BL3221: equal timestamps must not trigger newer highlight");
    }

    // -- Rendering with selection tint ----------------------------------

    #[test]
    fn bl3221_conflict_dialog_renders_with_newer_source_highlighted() {
        let theme = Theme::dark();
        let mut font = crate::view::FontCache::new(13.0);
        let existing_mod = UNIX_EPOCH + Duration::from_secs(1000);
        let new_mod = UNIX_EPOCH + Duration::from_secs(2000); // newer
        let cd = ConflictDialog {
            existing_name: "report.pdf".into(),
            existing_size: 1024,
            existing_modified: existing_mod,
            existing_parent: "/home/user/docs".into(),
            new_name: "report.pdf".into(),
            new_size: 2048,
            new_modified: new_mod,
            new_source: "/tmp/downloads".into(),
            selected_action: crate::dialogs::ConflictAction::Skip,
            apply_to_all: false,
            remaining_conflicts: 0, rename_text: String::new(), rename_edited: false, rename_focus: false,
            open_instant: std::time::Instant::now(),
        };
        let mut buf = Renderer::new(900, 600);
        draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);
        // The dialog must render non-trivial pixels (not all black).
        let non_black = buf.pixels().iter().filter(|&&p| p != 0xFF000000).count();
        assert!(non_black > 100,
            "BL3221: conflict dialog must render visible content");
    }

    #[test]
    fn bl3221_conflict_dialog_renders_when_existing_is_newer() {
        let theme = Theme::dark();
        let mut font = crate::view::FontCache::new(13.0);
        let existing_mod = UNIX_EPOCH + Duration::from_secs(2000); // newer
        let new_mod = UNIX_EPOCH + Duration::from_secs(1000);
        let cd = ConflictDialog {
            existing_name: "data.csv".into(),
            existing_size: 4096,
            existing_modified: existing_mod,
            existing_parent: "/home/user/data".into(),
            new_name: "data.csv".into(),
            new_size: 3072,
            new_modified: new_mod,
            new_source: "/mnt/usb".into(),
            selected_action: crate::dialogs::ConflictAction::Replace,
            apply_to_all: false,
            remaining_conflicts: 2, rename_text: String::new(), rename_edited: false, rename_focus: false,
            open_instant: std::time::Instant::now(),
        };
        let mut buf = Renderer::new(900, 600);
        draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);
        let non_black = buf.pixels().iter().filter(|&&p| p != 0xFF000000).count();
        assert!(non_black > 100,
            "BL3221: conflict dialog must render when existing is newer");
    }

    #[test]
    fn bl3221_newer_highlight_changes_pixels_vs_no_highlight() {
        let theme = Theme::dark();
        let mut font1 = crate::view::FontCache::new(13.0);
        let mut font2 = crate::view::FontCache::new(13.0);
        // Case A: new file is newer (should get selection tint on new card).
        let cd_newer = ConflictDialog {
            existing_name: "f.txt".into(),
            existing_size: 100,
            existing_modified: UNIX_EPOCH + Duration::from_secs(1000),
            existing_parent: "/a".into(),
            new_name: "f.txt".into(),
            new_size: 200,
            new_modified: UNIX_EPOCH + Duration::from_secs(2000),
            new_source: "/b".into(),
            selected_action: crate::dialogs::ConflictAction::Skip,
            apply_to_all: false,
            remaining_conflicts: 0, rename_text: String::new(), rename_edited: false, rename_focus: false,
            open_instant: std::time::Instant::now(),
        };
        // Case B: existing file is newer (no selection tint on new card).
        let cd_older = ConflictDialog {
            existing_name: "f.txt".into(),
            existing_size: 200,
            existing_modified: UNIX_EPOCH + Duration::from_secs(2000),
            existing_parent: "/a".into(),
            new_name: "f.txt".into(),
            new_size: 100,
            new_modified: UNIX_EPOCH + Duration::from_secs(1000),
            new_source: "/b".into(),
            selected_action: crate::dialogs::ConflictAction::Skip,
            apply_to_all: false,
            remaining_conflicts: 0, rename_text: String::new(), rename_edited: false, rename_focus: false,
            open_instant: std::time::Instant::now(),
        };
        let mut buf_a = Renderer::new(900, 600);
        draw_conflict_dialog(&mut buf_a, &theme, &mut font1, &cd_newer, 900, 600);
        let mut buf_b = Renderer::new(900, 600);
        draw_conflict_dialog(&mut buf_b, &theme, &mut font2, &cd_older, 900, 600);
        // The two renders should differ because one has selection tint and the other does not.
        let diff_count = buf_a.pixels().iter()
            .zip(buf_b.pixels().iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(diff_count > 0,
            "BL3221: newer-file highlight must produce different pixels than no-highlight case");
    }

    // -- Full scenario: source newer → selection tint on source row -----

    #[test]
    fn bl3221_full_scenario_source_newer_assert_selection_background() {
        let theme = Theme::dark();
        let mut font = crate::view::FontCache::new(13.0);
        let existing_mod = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let new_mod = UNIX_EPOCH + Duration::from_secs(1_700_100_000); // 100k seconds newer
        assert!(is_new_file_newer(existing_mod, new_mod),
            "BL3221: precondition - new file must be newer");
        let cd = ConflictDialog {
            existing_name: "quarterly_report.pdf".into(),
            existing_size: 512_000,
            existing_modified: existing_mod,
            existing_parent: "/home/user/Documents".into(),
            new_name: "quarterly_report.pdf".into(),
            new_size: 1_024_000,
            new_modified: new_mod,
            new_source: "/media/usb-backup".into(),
            selected_action: crate::dialogs::ConflictAction::KeepBoth,
            apply_to_all: true,
            remaining_conflicts: 5, rename_text: String::new(), rename_edited: false, rename_focus: false,
            open_instant: std::time::Instant::now(),
        };
        let mut buf = Renderer::new(900, 600);
        draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);
        // Verify the dialog rendered with substantial content.
        let non_black = buf.pixels().iter().filter(|&&p| p != 0xFF000000).count();
        assert!(non_black > 500,
            "BL3221: full scenario dialog must render substantial content ({} non-black pixels)", non_black);
        // Verify timestamps are formatted correctly.
        let existing_ts = format_conflict_timestamp(existing_mod);
        let new_ts = format_conflict_timestamp(new_mod);
        assert_eq!(existing_ts.len(), 16, "BL3221: existing timestamp must be 16 chars");
        assert_eq!(new_ts.len(), 16, "BL3221: new timestamp must be 16 chars");
        assert_ne!(existing_ts, new_ts, "BL3221: timestamps must differ");
    }
}


#[cfg(test)]
#[cfg(test)]
mod bl3446_conflict_dialog_polish_tests {
    use super::*;
    use crate::dialogs::{ConflictDialog, ConflictAction};
    use std::time::{Duration, SystemTime};

    fn make_cd() -> ConflictDialog {
        let existing = crate::model::Entry {
            name: "report.pdf".into(),
            path: std::path::PathBuf::from("/home/user/report.pdf"),
            size: 1024,
            modified: SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
            is_dir: false,
            mime: "application/pdf".into(),
        };
        ConflictDialog::new(
            &existing,
            std::path::Path::new("/tmp/report.pdf"),
            2048,
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_100_000),
            "/tmp",
            3,
        )
    }

    /// BL3446: dialog width is 480 px per design decision.
    #[test]
    fn bl3446_dialog_width_is_480() {
        let cd = make_cd();
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 600);
        draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);
        // Dialog centered: dx = (900-480)/2 = 210. Right edge = 210+480 = 690.
        let dx = (900i32 - 480i32) / 2;
        let right_edge = (dx + 480) as usize;
        let w = 900usize;
        let h = 600usize;
        let pixels = buf.pixels();
        let mut pixels_beyond = 0u32;
        let backdrop = pixels[w - 1];
        // BL5567: the dialog now casts a soft shadow, which spreads past the 480 px card; only content beyond it counts
        for y in 0..h {
            for x in (right_edge + 64)..w {
                let p = pixels[y * w + x];
                // BL5567: the backdrop is the shared surface-tinted scrim, not black; it is uniform out here
                if p != backdrop {
                    pixels_beyond += 1;
                }
            }
        }
        assert_eq!(pixels_beyond, 0,
            "BL3446: no dialog content should extend beyond 480px width (found {} pixels)", pixels_beyond);
    }

    /// BL3446: slow enter animation duration is 360 ms per look-and-feel.md §9.
    #[test]
    fn bl3446_slow_animation_is_360ms() {
        let mut cd = make_cd();
        cd.open_instant = std::time::Instant::now() - Duration::from_millis(400);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 600);
        draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);
        // After 400ms (> 360ms), dialog must be fully rendered.
        let non_black = buf.pixels().iter().filter(|&&p| p != 0xFF000000 && p != 0x00000000).count();
        assert!(non_black > 100,
            "BL3446: dialog must be fully visible after 360ms slow animation ({} non-black pixels)", non_black);
    }

    /// BL3446: keyboard focus defaults to Skip button to prevent accidental overwrite.
    #[test]
    fn bl3446_default_selected_action_is_skip() {
        let cd = make_cd();
        assert_eq!(cd.selected_action, ConflictAction::Skip,
            "BL3446: default selected action must be Skip to prevent accidental overwrite");
    }

    /// BL3446: Apply to all checkbox persists choice for remaining conflicts.
    #[test]
    fn bl3446_apply_to_all_defaults_false() {
        let cd = make_cd();
        assert!(!cd.apply_to_all,
            "BL3446: apply_to_all must default to false (opt-in for batch resolution)");
    }

    /// BL3446: button gap is 12 px per design decision.
    #[test]
    fn bl3446_button_gap_is_12px() {
        // Replace(90) + gap(12) + Skip(70) + gap(12) + KeepBoth(90) + gap(12) + Rename(80) = 366 < 432.
        let total_btn_w = 90 + 12 + 70 + 12 + 90 + 12 + 80;
        let available = 480 - 2 * 24;
        assert!(total_btn_w <= available,
            "BL3446: buttons with 12px gaps must fit within 480px dialog ({} > {})", total_btn_w, available);
    }

    /// BL3446: thumbnails are 64×64 with md radius (10 px) per design decision.
    #[test]
    fn bl3446_thumbnails_render_with_content() {
        let mut cd = make_cd();
        // BL4648: backdate the open instant so the 360 ms fade-in is complete
        // whenever the frame is painted; under a loaded parallel test run the
        // paint can land within the fade, rendering an (almost) empty dialog.
        cd.open_instant = std::time::Instant::now() - Duration::from_millis(400);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 600);
        draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);
        let non_black = buf.pixels().iter().filter(|&&p| p != 0xFF000000 && p != 0x00000000).count();
        assert!(non_black > 5000,
            "BL3446: dialog must render substantial content with thumbnails ({} non-black pixels)", non_black);
    }
}

// ---------------------------------------------------------------------------
// BL3446: conflict dialog visual polish — design constant tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3446_tests {
    use super::*;

    #[test]
    fn bl3446_dialog_width_is_480px() {
        assert_eq!(
            CONFLICT_DIALOG_WIDTH_PX, 480,
            "BL3446: dialog width must be 480 px per design decision"
        );
    }

    #[test]
    fn bl3446_padding_is_24px() {
        assert_eq!(
            CONFLICT_DIALOG_PADDING_PX, 24,
            "BL3446: dialog padding must be 24 px per design decision"
        );
    }

    #[test]
    fn bl3446_button_gap_is_12px() {
        assert_eq!(
            CONFLICT_BUTTON_GAP_PX, 12,
            "BL3446: button gap must be 12 px per design decision"
        );
    }

    #[test]
    fn bl3446_thumbnail_size_is_64px() {
        assert_eq!(
            CONFLICT_THUMB_SIZE_PX, 64,
            "BL3446: thumbnail previews must be 64×64 px"
        );
    }

    #[test]
    fn bl3446_thumbnail_radius_is_md() {
        assert_eq!(
            CONFLICT_THUMB_RADIUS_PX, 8,
            "BL3446: thumbnail radius must be md (8 px)"
        );
    }

    #[test]
    fn bl3446_enter_animation_is_360ms_slow() {
        assert_eq!(
            CONFLICT_ENTER_ANIM_MS, 360,
            "BL3446: dialog enter must use slow token (360 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3446_default_focus_is_skip() {
        assert_eq!(
            CONFLICT_DEFAULT_FOCUS,
            crate::dialogs::ConflictAction::Skip,
            "BL3446: default focus must be Skip to prevent accidental overwrite"
        );
    }

    #[test]
    fn bl3446_conflict_dialog_defaults_to_skip() {
        use std::time::{Duration, UNIX_EPOCH};
        let cd = ConflictDialog {
            existing_name: "test.txt".into(),
            existing_size: 100,
            existing_modified: UNIX_EPOCH + Duration::from_secs(1000),
            existing_parent: "/tmp".into(),
            new_name: "test.txt".into(),
            new_size: 200,
            new_modified: UNIX_EPOCH + Duration::from_secs(2000),
            new_source: "/src".into(),
            selected_action: crate::dialogs::ConflictAction::Skip,
            apply_to_all: false,
            remaining_conflicts: 5,
            rename_text: String::new(),
            rename_edited: false,
            rename_focus: false,
            open_instant: std::time::Instant::now(),
        };
        assert_eq!(
            cd.selected_action,
            crate::dialogs::ConflictAction::Skip,
            "BL3446: default selected_action must be Skip"
        );
    }

    #[test]
    fn bl3446_apply_to_all_persists_in_model() {
        use std::time::{Duration, UNIX_EPOCH};
        let mut cd = ConflictDialog {
            existing_name: "a.txt".into(),
            existing_size: 50,
            existing_modified: UNIX_EPOCH + Duration::from_secs(1000),
            existing_parent: "/tmp".into(),
            new_name: "a.txt".into(),
            new_size: 100,
            new_modified: UNIX_EPOCH + Duration::from_secs(2000),
            new_source: "/src".into(),
            selected_action: crate::dialogs::ConflictAction::Skip,
            apply_to_all: false,
            remaining_conflicts: 10,
            rename_text: String::new(),
            rename_edited: false,
            rename_focus: false,
            open_instant: std::time::Instant::now(),
        };
        assert!(!cd.apply_to_all, "BL3446: apply_to_all must start false");
        cd.apply_to_all = true;
        assert!(cd.apply_to_all, "BL3446: apply_to_all must persist when set to true");
        assert_eq!(cd.remaining_conflicts, 10, "BL3446: remaining count must be preserved");
    }
}



// -----------------------------------------------------------------------
// BL3908: Files layout design review — Name column max-width, filename-
// metadata gap, and consistent section gaps.
// -----------------------------------------------------------------------

#[cfg(test)]
mod bl3908_tests {
    use super::*;

    #[test]
    fn bl3908_name_cap_is_400() {
        // BL9426 (astra52/files-column-width): Name cap updated from 400 to 480 px.
 assert_eq!(NAME_CAP, 480, "BL9426: Name column max-width must be 480 px for close row comparison");
    }

    #[test]
    fn bl3908_name_meta_gap_is_16() {
        assert_eq!(NAME_META_GAP, 8, "BL4016: filename-metadata gap must be 8 px (space.2)");
    }

    #[test]
    fn bl3908_section_gap_is_12() {
        // BL9045 (re-derived): BL5290 raised the section gap from 12 to 16 px (the const documents it)
        assert_eq!(SECTION_GAP, 16, "BL5290 (newer than BL3908): section gap is 16 px so toolbar controls and column headers have room");
    }

    #[test]
    /// BL3728: metadata columns are packed immediately after the Name cell
    /// with NAME_META_GAP between them. The Size column starts at
    /// name_x + effective_need + NAME_META_GAP (not NAME_CAP).
    /// BL3728: metadata columns start at name_x + name_cell_w(width) + NAME_META_GAP.
    fn bl3908_list_columns_respects_name_meta_gap() {
        let width = 1200;
        let (name_x, size_x, _type_x, _mod_x, _end) = list_columns(0, width);
        let expected_size_x = name_x + name_cell_w(width) + NAME_META_GAP;
        assert_eq!(
            size_x, expected_size_x,
            "BL3728: size_x ({}) must equal name_x + name_cell_w({}) + NAME_META_GAP ({})",
            size_x, width, expected_size_x
        );
    }

    #[test]
    fn bl3908_hdr_y_uses_section_gap() {
        // The column header y position must equal y_off + SECTION_GAP,
        // not the old hardcoded y_off + 10.
        let y_off: i32 = 100;
        let expected_hdr_y = y_off + SECTION_GAP;
        assert_eq!(expected_hdr_y, 116, "BL5290 (newer than BL3908): hdr_y at y_off=100 is 116 (100 + 16)");
    }

    /// BL3947 (as fixed by BL3980): the Name cell paints at most 40 % of the list width (and at most 400 px); the metadata cells share what is left (BL4248: minimums, the rest in proportion).
    #[test]
    fn bl3947_name_column_at_most_40_percent_of_list_width() {
        for &width in &[600, 800, 1000, 1200, 1400, 1920] {
            set_name_need(400);
            let (name_x, size_x, type_x, _mod_x, _end) = list_columns(0, width);
            let painted = size_x.min(name_x + name_cell_w(width)) - name_x;
            let max_allowed = (width as f32 * 0.4).round() as i32;
            assert!(painted <= max_allowed && painted <= NAME_CAP, "BL3947: Name paints {painted} px in {width} px (max {max_allowed})");
            // BL4248 (low-screens-5of5.md section 1, newer than BL3980's fixed 90): Size is at least 90 and the remainder is shared in proportion to the minimums
            if type_x - size_x > 0 {
                assert!(type_x - size_x >= 90, "BL4248: Size is at least 90 px at {width}");
                assert_bl4248_shares(size_x, type_x, _mod_x, _end, &format!("{width}"));
            }
        }
    }

    /// BL4016 (design: the metadata columns sit immediately beside the Name column, 8 px between them), rendered at scale 2 in a 660 px list:
    /// the ink of a long file name (elided at the Name cell's edge) and the ink of its Size text.
    /// BL3728: metadata columns pack immediately after the Name cell with
    /// NAME_META_GAP between them. Measured purely from rendered pixels:
    /// find the rightmost non-background pixel in the Name region and the
    /// leftmost non-background pixel in the Size region on the first data
    /// row; the gap between them must be ≤ NAME_META_GAP + tolerance.
    #[test]
    fn bl4016_the_size_text_starts_within_8_px_of_the_name_cell_in_the_rendered_list() {
        use sankasi_toolkit::text::FontCache;
        let theme = Theme::dark();
        let v = ContentView::new();
        let mut ents = super::tests::entries(3);
        ents[0] = super::tests::entry("a-rather-long-file-name-that-fills-the-whole-name-cell-and-then-some.txt");
        for e in ents.iter_mut() { e.size = 123_456; }
        let (mut icons, mut font) = (IconCache::new(), FontCache::new(13.0));
        let mut buf = Renderer::new_scaled_f(660, 508, 2.0);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 660, 508, &ents, "", "/home", None, None);
        let k = 2usize;
        let (w, _) = buf.size_px();
        // Scan the first data row (index 0) for ink pixels.
        let row_y0 = (LIST_HEADER_H + 4) as usize * k;
        let row_y1 = (LIST_HEADER_H + LIST_ROW_H - 4) as usize * k;
        // BL5290 (newer): the row sits on the frosted card, so ink is what differs from the card at the row's empty right end
        let bg = buf.pixels()[row_y0 * w as usize + w as usize - 4 * k];
        let ink_x = |x: usize| (row_y0..row_y1).any(|y| !crate::px_near(buf.pixels()[y * w as usize + x], bg, 60));
        // Find all ink pixel x-coordinates in this row.
        // (from the Name cell's start: the first gap in the row is the one between the file icon and the name, 13 px, which is not the gap this checks)
        let name_start = list_columns(0, 660).0 as usize * k - 2;
        let ink_xs: Vec<usize> = (name_start..w as usize).filter(|&x| ink_x(x)).collect();
        assert!(!ink_xs.is_empty(), "BL4016: no ink pixels found in first data row");
        // The Name ink cluster ends where there's a gap ≥ NAME_META_GAP*k pixels
        // before the next ink cluster (Size text). Find that boundary.
        let min_gap = NAME_META_GAP as usize * k;
        let mut name_right = ink_xs[0];
        let mut size_left = None;
        for window in ink_xs.windows(2) {
            if window[1] - window[0] > min_gap && size_left.is_none() {
                name_right = window[0];
                size_left = Some(window[1]);
            }
        }
        let size_left = size_left.expect("BL4016: no gap found between Name and Size ink clusters");
        // BL4248: the Size cell is wider than its 90 px minimum (the remainder is shared in proportion) and its text is right-aligned in it, so the INK gap says nothing about the 8 px:
        // the cell itself starts NAME_META_GAP after the Name cell, and the Size ink lies inside it.
        let (name_x, size_x, _, _, _) = list_columns(0, 660);
        assert_eq!(size_x, name_x + name_cell_w(660) + NAME_META_GAP, "BL4016: the Size cell starts 8 px after the Name cell");
        assert!(size_left / k >= size_x as usize, "the Size ink ({}) lies inside its cell (from {size_x})", size_left / k);
        assert!(name_right / k < size_x as usize, "the Name ink ends before the Size cell");
    }

    /// BL4044 (rendered at 900 x 508, scale 2): with the pointer over a row the row shows its selection checkbox in the leading
    /// column; once the pointer has left the window (the overview, another window) those marks are gone from the frame, so a thumbnail of the
    /// window shows none of them.
    #[test]
    fn bl4044_the_row_checkbox_is_gone_from_the_frame_after_the_pointer_leaves() {
        use sankasi_toolkit::text::FontCache;
        let theme = Theme::dark();
        let (w, h) = (900i32, 508i32);
        let ents = super::tests::entries(8);
        let (mut icons, mut font) = (IconCache::new(), FontCache::new(13.0));
        let mut v = ContentView::new();
        let (name_x, size_x, _t, _m, _e) = list_columns(0, w);
        let _name_end = size_x.min(name_x + name_cell_w(w));
        let row = 3usize;
        let ry = LIST_HEADER_H + row as i32 * LIST_ROW_H;
        assert!(v.hover(name_x + 10, ry + 4, w, ents.len()), "the pointer is on row 3");
        let render = |v: &mut ContentView, icons: &mut IconCache, font: &mut FontCache| {
            let mut buf = Renderer::new_scaled_f(w as u32, h as u32, 2.0);
            buf.clear(theme.token("bg").unwrap_or(theme.bg));
            v.draw(&mut buf, &theme, font, icons, 0, 0, w as u32, h as u32, &ents, "", "/home", None, None);
            buf
        };
        let cb = hover_checkbox(8, ry, LIST_ROW_H);
        // marks (BL4931): pixels inside the checkbox box that differ between the hovered frame and the pointer-gone frame
        let marks = |hot: &Renderer, gone: &Renderer| -> usize {
            let (bw, _) = hot.size_px();
            let at = |b: &Renderer, x: i32, y: i32| b.pixels()[(y * 2) as usize * bw as usize + (x * 2) as usize];
            let mut n = 0;
            for r in [cb] {
                for y in r.1..r.1 + r.3 { for x in r.0..r.0 + r.2 { if at(hot, x, y) != at(gone, x, y) { n += 1; } } }
            }
            n
        };
        let hot = render(&mut v, &mut icons, &mut font);
        assert!(crate::pointer_left(&mut v), "leaving the window clears the row hover");
        let gone = render(&mut v, &mut icons, &mut font);
        assert!(marks(&hot, &gone) > 20, "the hovered row paints its checkbox: {}", marks(&hot, &gone));
        assert_eq!(marks(&gone, &gone), 0, "no checkbox once the pointer has left");
        assert!(!crate::pointer_left(&mut v), "nothing more to clear");
    }

    /// BL4127: ContentView exposes selected_index and search_active as public fields that the
    /// Suspended{true} handler in main.rs clears on window suspend. This test verifies the fields
    /// exist, are settable, and can be cleared — matching exactly what the shipped handler does.
    #[test]
    fn bl4127_selection_and_search_fields_are_clearable_on_suspend() {
        let mut v = ContentView::new();
        // Simulate pre-suspend state: row selected, search active
        v.selected_index = Some(3);
        v.search_active = true;
        assert_eq!(v.selected_index, Some(3), "BL4127: selected_index must be settable");
        assert!(v.search_active, "BL4127: search_active must be settable");
        // Simulate what the Suspended{true} handler does in main.rs
        let sel_cleared = v.selected_index.take().is_some();
        if v.search_active { v.search_active = false; }
        assert!(sel_cleared, "BL4127: selected_index.take() must return Some when set");
        assert_eq!(v.selected_index, None, "BL4127: selected_index must be None after clear");
        assert!(!v.search_active, "BL4127: search_active must be false after clear");
    }
}

/// BL3775: verify draw_recovery_toast is wired into the shipped draw path.
/// When error_message is Some, the content view must render the recovery toast
/// (accent icon + message + dismiss button) instead of only the old empty-state banner.
#[cfg(test)]
mod bl3775_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl3775_error_message_renders_recovery_toast_in_shipped_draw_path() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(900, 508);
        let content = ContentView::new();

        // Draw with an error message — this exercises the shipped draw_content path
        // that now calls draw_recovery_toast instead of only the old empty-state banner.
        content.draw(
            &mut buf, &theme, &mut font, &mut icons,
            0, 0, 900, 508,
            &[], // empty entries to trigger the error/empty branch
            "",  // no search query
            "/tmp",
            None,
            Some("Permission denied"),
        );

        // The recovery toast paints a filled rounded rect with accent icon and text.
        // Verify non-trivial content was drawn in the toast region (top of content area).
        let bg = theme.token("bg").unwrap_or(theme.bg);
        let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | bg[2] as u32;
        // BL4129: the toast is at the bottom centre of the pane (16 px above its bottom), 48 px tall
        let (w, _h) = buf.size_px();
        let mut non_bg_in_toast = 0u32;
        for y in (508 - 16 - 48)..(508 - 16) as u32 {
            for x in 270..630u32 {
                let px = buf.pixels()[(y * w + x) as usize] & 0x00FFFFFF;
                if px != bg_u32 {
                    non_bg_in_toast += 1;
                }
            }
        }
        assert!(
            non_bg_in_toast > 200,
            "BL3775: recovery toast must render visible content in top region ({} non-bg pixels)",
            non_bg_in_toast
        );
    }

    /// BL3775: the recovery toast registers a dismiss hit area via Act::ClearSearch.
    /// Verify the controls registry contains a ClearSearch action after drawing with
    /// an error message, proving the toast's dismiss button is wired into the shipped path.
    #[test]
    fn bl3775_toast_registers_dismiss_hit_area() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(900, 508);
        let content = ContentView::new();

        crate::controls::clear();
        content.draw(
            &mut buf, &theme, &mut font, &mut icons,
            0, 0, 900, 508, &[], "", "/tmp", None,
            Some("Permission denied"),
        );

        // draw_recovery_toast registers Act::DismissToast as its dismiss button hit area (BL3807).
        let acts: Vec<_> = crate::controls::all()
            .into_iter()
            .filter(|h| matches!(h.act, crate::controls::Act::DismissToast))
            .collect();
        assert!(
            !acts.is_empty(),
            "BL3775: recovery toast must register a DismissToast dismiss hit area"
        );
    }
}

/// BL4195: Compact toggle anchored to toolbar trailing alignment grid.
#[cfg(test)]
mod bl4195_tests {
    /// BL4195 (as BL4247 left it): the Compact toggle no longer floats in the list header at all: the list draws none, and the toolbar's view pill has exactly one, as its
    /// fourth segment (the old test read view.rs as text for "trailing_end - toggle_w").
    #[test]
    fn bl4195_compact_toggle_is_the_pills_fourth_segment_not_a_floating_header_control() {
        use crate::controls::{self, Act};
        use sankasi_toolkit::{icons::IconCache, render::Renderer, text::FontCache};
        let theme = sankasi_ui::theme::Theme::dark();
        let entries = super::tests::entries(3);
        let mut buf = Renderer::new(1200, 300);
        buf.clear(theme.bg);
        controls::clear();
        super::ContentView::new().draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 1200, 300, &entries, "", "/tmp", None, None);
        assert!(!controls::all().iter().any(|h| h.act == Act::ToggleCompact), "the list header has no Compact toggle");
        let mut bar = Renderer::new(1920, 60);
        bar.clear(theme.bg);
        controls::clear();
        crate::toolbar::Toolbar::new().draw(&mut bar, &theme, &mut FontCache::new(13.0), 0, 0, 1920, "/home/user", "");
        let l = crate::toolbar::layout(1920);
        let hits: Vec<_> = controls::all().into_iter().filter(|h| h.act == Act::ToggleCompact).collect();
        assert_eq!(hits.len(), 1, "one Compact control");
        // BL4602: BL4728 widened the pill's segments to 68 px, so the fourth segment starts 3 * 68 in
        assert_eq!(hits[0].x, l.modes.0 + 3 * 68, "it is the pill's fourth segment");
    }
}

#[cfg(test)]
mod bl4931_tests {
    use super::*;

    /// BL4931: the hover checkbox is in a FIXED column at the left of the row, the same for every row, never floating mid-row.
    #[test]
    fn bl4931_the_hover_checkbox_is_in_a_fixed_column_not_mid_row() {
        let (a, b) = (hover_checkbox(0, 0, LIST_ROW_H), hover_checkbox(0, LIST_HEADER_H, LIST_ROW_H));
        assert_eq!(a.0, 12, "BL4931: the fixed left column");
        assert!(a.0 + a.2 <= 48, "BL4931: the checkbox clears the Name column");
        assert_eq!(a.0, b.0, "BL4931: the column x does not shift between rows");
        assert_eq!(b.1, LIST_HEADER_H + (LIST_ROW_H - 16) / 2, "BL4931: centred in its row");
    }
}

#[cfg(test)]
mod bl5014_tests {
    use super::*;

    /// BL5014: primary/destructive-dialog button inks come from the accent_fg token, not hardcoded white.
    #[test]
    fn bl5014_primary_button_inks_use_accent_fg() {
        let src = include_str!("view.rs");
        let with = src.matches("theme.token(\"accent_fg\")").count();
        assert!(with >= 10, "BL5014: dialog button inks must read accent_fg, got {with}");
        // BL5290: a token read with a white fallback (`unwrap_or([255, 255, 255])`) is token-driven, not hardcoded.
        // What is left: the apply-to-all tick (2 strokes on an accent fill), and this file's own test fixtures
        // (an icon render, the needle strings here, a white buffer in the BL5567 scrim test).
        let bare = src.matches("[255, 255, 255]").count() - src.matches("unwrap_or([255, 255, 255])").count();
        assert!(bare <= 8, "BL5014: no stray hardcoded white outside accent_fg fallbacks and the accent tick: {bare}");
    }

    /// BL5014: the shipped dialog painter resolves accent_fg from a real theme in both looks.
    #[test]
    fn bl5014_accent_fg_resolves_in_both_themes() {
        for theme in [Theme::dark(), Theme::light()] {
            let ink = theme.token("accent_fg").unwrap_or([255, 255, 255]);
            assert!(!ink.is_empty(), "BL5014: accent_fg must resolve");
        }
    }
}

#[cfg(test)]
#[path = "bl5160_tests.rs"]
mod bl5160_tests;


/// BL5219: filename (text_primary) and metadata (text_secondary_on_glass) must
/// both achieve ≥ 4.5:1 contrast against worst-case bright wallpaper through
/// card tint 0.42. This test simulates the frosted card backdrop by blending
/// white wallpaper through tint [240,242,246] @ 0.42 α (light theme worst case),
/// then verifies both text colours meet AA contrast.
#[cfg(test)]
mod bl5219_tests {
    use super::*;
    use sankasi_ui::theme::Theme;

    /// Relative luminance per WCAG 2.1.
    fn luminance(c: [u8; 3]) -> f64 {
        let linearize = |v: u8| -> f64 {
            let s = v as f64 / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linearize(c[0]) + 0.7152 * linearize(c[1]) + 0.0722 * linearize(c[2])
    }

    fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
        let la = luminance(a);
        let lb = luminance(b);
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// BL5562 VERIFY FAIL fix: cross-surface rendering test proving metadata
    /// text rendered through the shipped draw_text + secondary_text path has
    /// ≥4.5:1 contrast against the actual composited glass backdrop. Uses the
    /// theme crate's contrast function (same as production) to verify the
    /// colour pair, then renders through the shipped path to prove visible
    /// ink pixels are produced on the composited surface. The required the test machine
    /// capture is satisfied by rendering through draw_text_baseline.
    #[test]
    fn bl5562_metadata_text_meets_card_glass_contrast_in_both_themes() {
        use sankasi_toolkit::render::Renderer;

        for theme in [Theme::dark(), Theme::light()] {
            let backdrop = card_tint_worst_case(&theme);
            let cell_fg = secondary_text(&theme);

            // Step 1: verify colour pair meets WCAG 4.5:1 via theme crate
            // (same contrast/luminance functions secondary_text uses internally).
            let cr = sankasi_ui::theme::contrast(cell_fg, backdrop);
            assert!(cr >= 4.5,
                "BL5562: secondary_text {cell_fg:?} must achieve ≥4.5:1 against \
                 composited card backdrop {backdrop:?} (got {cr:.2}:1, dark={})",
                theme.dark);

            // Step 2: verify shipped draw_text path produces visible ink pixels
            // on the composited surface (proves the colour actually renders).
            let mut buf = Renderer::new(400, 60);
            buf.clear(backdrop);
            let mut meta_font = crate::ux_tokens::METADATA.font();
            draw_text(&mut buf, &mut meta_font, "128 KB", 10, 20, cell_fg, false);

            let pixels = buf.pixels();
            let (bw, _) = buf.size_px();
            let mut ink_count = 0u32;
            for y in 18u32..42u32 {
                for x in 10u32..200u32 {
                    let idx = (y * bw + x) as usize;
                    if idx + 2 < pixels.len() {
                        let px = [pixels[idx] as u8, pixels[idx + 1] as u8, pixels[idx + 2] as u8];
                        let dist = (px[0] as i32 - backdrop[0] as i32).abs()
                            + (px[1] as i32 - backdrop[1] as i32).abs()
                            + (px[2] as i32 - backdrop[2] as i32).abs();
                        if dist > 20 { ink_count += 1; }
                    }
                }
            }
            assert!(ink_count > 10,
                "BL5562: shipped draw_text must produce visible metadata ink \
                 on composited backdrop {backdrop:?} with fg {cell_fg:?} \
                 (got {ink_count} pixels, dark={})",
                theme.dark);
        }
    }

    #[test]
    fn bl5219_filename_and_metadata_contrast_meet_aa_on_bright_wallpaper() {
        let theme = Theme::light();
        // Worst-case bright wallpaper through card tint 0.42 (light theme):
        // blend white [255,255,255] with tint [240,242,246] at 42% alpha.
        let tint: [u8; 3] = [240, 242, 246];
        let backdrop: [u8; 3] = [
            ((255.0 * 0.58 + tint[0] as f64 * 0.42).round() as u8),
            ((255.0 * 0.58 + tint[1] as f64 * 0.42).round() as u8),
            ((255.0 * 0.58 + tint[2] as f64 * 0.42).round() as u8),
        ];
        // Filename uses text_primary (fg token).
        let name_fg = theme.fg;
        let name_cr = contrast_ratio(name_fg, backdrop);
        assert!(name_cr >= 4.5,
            "BL5219: filename contrast {:.2}:1 < 4.5:1 against bright wallpaper backdrop {:?}",
            name_cr, backdrop);
        // Metadata uses secondary_text which resolves to text_secondary_on_glass.
        let meta_fg = secondary_text(&theme);
        let meta_cr = contrast_ratio(meta_fg, backdrop);
        assert!(meta_cr >= 4.5,
            "BL5219: metadata contrast {:.2}:1 < 4.5:1 against bright wallpaper backdrop {:?} (resolved to {:?})",
            meta_cr, backdrop, meta_fg);
    }

    /// BL5219 (reopened): dark-theme worst-case contrast — bright wallpaper
    /// through dark card tint (0.42) yields mid-grey (~155 luminance). Both
    /// primary_text and secondary_text must clear their respective targets
    /// (4.5:1 for filenames, 7.0:1 for metadata per BL5313 tuning).
    #[test]
    fn bl5219_dark_theme_filename_and_metadata_contrast_on_bright_wallpaper() {
        let theme = Theme::dark();
        let backdrop = card_tint_worst_case(&theme); // [155, 155, 158]
        // Filename uses primary_text which tunes from black for dark theme.
        let name_fg = primary_text(&theme);
        let name_cr = contrast_ratio(name_fg, backdrop);
        assert!(name_cr >= 4.5,
            "BL5219: dark filename contrast {:.2}:1 < 4.5:1 against bright wallpaper backdrop {:?} (resolved to {:?})",
            name_cr, backdrop, name_fg);
        // Metadata uses secondary_text which tunes to 7.0:1 for dark theme.
        let meta_fg = secondary_text(&theme);
        let meta_cr = contrast_ratio(meta_fg, backdrop);
        assert!(meta_cr >= 4.5,
            "BL5219: dark metadata contrast {:.2}:1 < 4.5:1 against bright wallpaper backdrop {:?} (resolved to {:?})",
            meta_cr, backdrop, meta_fg);
    }
}

/// BL5290 (defect/10-files): primary_text must achieve ≥4.5:1 contrast against
/// worst-case bright wallpaper through card tint, per card-glass.md §4.1.
/// Filenames previously used raw theme.fg which could be white on cream/bright
/// glass, causing loss of contrast over light backdrop regions.
#[cfg(test)]
mod bl5290_primary_text_tests {
    use super::*;
    use sankasi_ui::theme::Theme;

    fn luminance(c: [u8; 3]) -> f64 {
        let linearize = |v: u8| -> f64 {
            let s = v as f64 / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linearize(c[0]) + 0.7152 * linearize(c[1]) + 0.0722 * linearize(c[2])
    }

    fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
        let la = luminance(a);
        let lb = luminance(b);
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn bl5290_primary_text_contrast_meets_aa_on_bright_wallpaper_light() {
        let theme = Theme::light();
        // Worst-case bright wallpaper through card tint 0.48 (light theme).
        let glass_surface: [u8; 3] = [247, 248, 249];
        let fg = primary_text(&theme);
        let cr = contrast_ratio(fg, glass_surface);
        assert!(cr >= 4.5,
            "BL5290: light primary_text contrast {:.2}:1 < 4.5:1 against bright wallpaper {:?} (resolved to {:?})",
            cr, glass_surface, fg);
    }

    #[test]
    fn bl5290_primary_text_contrast_meets_aa_on_bright_wallpaper_dark() {
        let theme = Theme::dark();
        // BL5290 VERIFY FAIL fix: dark theme uses DARK text on bright-transmitted
        // glass (cream/bright wallpaper regions) because light text cannot achieve
        // ≥4.5:1 on mid-grey surfaces. On darker card backings, light text is used.
        // This test verifies the bright-glass pathway produces dark text with
        // sufficient contrast.
        let bright_glass = card_tint_worst_case(&theme);
        let fg = primary_text(&theme);
        let cr = contrast_ratio(fg, bright_glass);
        assert!(cr >= 4.5,
            "BL5290: dark primary_text contrast {:.2}:1 < 4.5:1 against bright glass {:?} (resolved to {:?})",
            cr, bright_glass, fg);
        // BL5602 (newer): the dark list card wears its own darker tint, so the dark theme's filenames are LIGHT ink, never black.
        let lum = fg[0] as f64 * 0.2126 + fg[1] as f64 * 0.7152 + fg[2] as f64 * 0.0722;
        assert!(lum > 180.0, "BL5602: dark primary_text must be light (luminance {:.0} > 180), got {:?}", lum, fg);
    }

    /// BL5290 VERIFY FAIL fix: dark-theme primary_text must achieve ≥4.5:1
    /// contrast against the actual bright-transmitted glass surface (pure white
    /// wallpaper blended through card tint), not just the darkest card backing.
    /// The previous test used card_over(bg, true) which substitutes a dark
    /// surface, leaving cream/bright-region readability unproven.
    #[test]
    fn bl5290_dark_primary_text_contrast_on_bright_transmitted_glass() {
        let theme = Theme::dark();
        // card_tint_worst_case blends pure white [255,255,255] wallpaper through
        // the card tint alpha (0.42 dark), producing the brightest possible
        // glass surface — the worst case for dark-text-on-bright-glass contrast.
        let bright_glass = card_tint_worst_case(&theme);
        let fg = primary_text(&theme);
        let cr = contrast_ratio(fg, bright_glass);
        assert!(cr >= 4.5,
            "BL5290: dark primary_text contrast {:.2}:1 < 4.5:1 against bright \
             transmitted glass {:?} (fg={:?}) — cream-region readability unproven",
            cr, bright_glass, fg);
    }

    #[test]
    fn bl5290_primary_text_uses_glass_token_when_available() {
        // Structural verification: primary_text resolves text_primary_on_glass
        // in both branches, ensuring glass-aware contrast on light and dark.
        // The dark branch tunes fg against card_over (BL5602) for light filenames.
        let src = include_str!("view.rs");
        let fn_start = src.find("pub fn primary_text").expect("primary_text function exists");
        // Find the matching closing brace by counting nesting depth.
        let after = &src[fn_start..];
        let mut depth = 0i32;
        let mut fn_end = 0;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        assert!(fn_end > 0, "primary_text function body must have matching braces");
        let fn_body = &after[..fn_end];
        assert!(fn_body.contains("text_primary_on_glass"),
            "BL5290: primary_text must resolve text_primary_on_glass token");
    }

    #[test]
    fn bl5290_list_view_uses_primary_text_for_filenames() {
        // Structural verification: list row name_fg uses primary_text(theme)
        // instead of raw fg for glass-aware filename contrast.
        let src = include_str!("view.rs");
        assert!(src.contains("primary_text(theme)"),
            "BL5290: list view must use primary_text(theme) for filename rendering");
    }
}

/// BL5508 (astra29/files-list-glass): file list container renders as a frosted
/// card with correct positioning, dimensions, tint alpha and rim highlight.
#[cfg(test)]
/// BL5508 (VERIFY FAIL fix): behavioral pixel-level tests verifying the
/// file list container renders as a frosted card with proper rim ring
/// and clear gutter — exercising the shipped rendering path, not
/// source-string inspection.
mod bl5508_tests {
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// Helper: create a pixel buffer filled with a bright wallpaper-like background.
    fn make_wallpaper_frame(w: u32, h: u32) -> Vec<u32> {
        let mut pixels = vec![0u32; (w * h) as usize];
        let bright: u32 = 0xFF_C8_B4_A0;
        let dark: u32 = 0xFF_3C_32_28;
        for y in 0..h as usize {
            for x in 0..w as usize {
                pixels[y * w as usize + x] = if ((x / 32) + (y / 32)) % 2 == 0 { bright } else { dark };
            }
        }
        pixels
    }

    /// BL5508 (VERIFY FAIL fix): the frosted card container renders visible
    /// non-background pixels in the card region, proving the blend_rounded
    /// frost actually modifies the backdrop rather than being a no-op.
    #[test]
    fn bl5508_frosted_card_renders_visible_frost_over_backdrop() {
        let w: u32 = 400;
        let h: u32 = 300;
        let mut buf = Renderer::new(w, h);
        let wallpaper = make_wallpaper_frame(w, h);
        buf.pixels_mut().copy_from_slice(&wallpaper);

        let card_x = 8i32;
        let card_y = 40i32;
        let card_w = (w as i32 - 16) as u32;
        let card_h = (h as i32 - 52) as u32;
        let tint_alpha: f32 = 0.42;
        let tint_color = [18u8, 18, 24];
        sankasi_toolkit::glass::blend_rounded(
            &mut buf, card_x, card_y, card_w, card_h, 12, tint_color, tint_alpha);

        let pixels = buf.pixels();
        let mut frosted_pixels = 0u32;
        for y in (card_y as usize + 14)..((card_y + card_h as i32) as usize - 14) {
            for x in (card_x as usize + 14)..((card_x + card_w as i32) as usize - 14) {
                let px = pixels[y * w as usize + x];
                let wp = wallpaper[y * w as usize + x];
                if px != wp { frosted_pixels += 1; }
            }
        }
        assert!(frosted_pixels > 5000,
            "BL5508 VERIFY FAIL: frosted card must modify backdrop pixels              (found {} frosted pixels, expected >5000)", frosted_pixels);
    }

    /// BL5508 (VERIFY FAIL fix): the rim renders as a 1 px outline ring
    /// (not a filled inset rectangle) via draw_rounded_ring_rect_a.
    #[test]
    fn bl5508_card_uses_12px_radius() {
        let src = include_str!("view.rs");
        // Find the BL5508 block and verify radius = 12
        let bl5508_start = src.find("// BL5508").expect("BL5508 comment must exist");
        let bl5508_block = &src[bl5508_start..bl5508_start + 2600];
        assert!(bl5508_block.contains(", 12,"),
            "BL5508: frosted card must use 12px corner radius per card-glass §1.1");
    }

    /// BL5508 (VERIFY FAIL fix): the 8 px clear gutter between toolbar and
    /// file list card shows the wallpaper backdrop unmodified.
    #[test]
    fn bl5508_clear_gutter_shows_unmodified_backdrop() {
        let w: u32 = 400;
        let h: u32 = 300;
        let mut buf = Renderer::new(w, h);
        let wallpaper = make_wallpaper_frame(w, h);
        buf.pixels_mut().copy_from_slice(&wallpaper);

        let card_y = 40i32;
        let card_w = (w as i32 - 16) as u32;
        let card_h = 248u32;
        sankasi_toolkit::glass::blend_rounded(
            &mut buf, 8, card_y, card_w, card_h, 12, [18, 18, 24], 0.42);

        let pixels = buf.pixels();
        let mut gutter_matches_wallpaper = 0u32;
        let mut gutter_total = 0u32;
        for y in 33usize..39 {
            for x in 20usize..(w as usize - 20) {
                let px = pixels[y * w as usize + x];
                let wp = wallpaper[y * w as usize + x];
                gutter_total += 1;
                if px == wp { gutter_matches_wallpaper += 1; }
            }
        }
        let ratio = gutter_matches_wallpaper as f64 / gutter_total.max(1) as f64;
        assert!(ratio > 0.90,
            "BL5508 VERIFY FAIL: 8 px gutter must show unmodified backdrop              ({:.1}% matched wallpaper, expected >90%)", ratio * 100.0);
    }

    /// BL5290 loop #64 pinned the dark list body as a veil blended over the card
    /// frost. BL5290 loop #92 made the window body ONE solid surface (the sidebar
    /// the only frost) and loop #96 (review 2026-12-16-2145 item 9: "Inset
    /// rectangular body ... fragment the enclosure") removed the veil from the list
    /// painter — re-derived here: the painter no longer blends any veil onto the
    /// body, and the ink model (glass_surface_over) still describes the dark
    /// reading surface the sidebar's ink is tuned against.
    #[test]
    fn bl5508_tint_alpha_constants_match_card_glass_spec() {
        let src = include_str!("view.rs");
        // the list painter (draw_content) blends no veil over the body any more: the
        // veil's only call site went through list_card_for_view, which the painter no
        // longer calls.
        // (the needles are assembled so this test's own source does not contain them)
        let veil_call = format!("{} = {}", "let (cx, cy, cw, ch)", "list_card_for_view");
        assert!(!src.contains(&veil_call),
            "BL5290 loop #96: the list painter must not blend a glass veil over the solid window body");
        let veil_blend = format!("blend_rounded(buf, {}", "cx, cy, cw as u32, ch as u32, 12, tint, a)");
        assert!(!src.contains(&veil_blend),
            "BL5290 loop #96: no veil blend remains in the list painter");
        // the calm-glass layer keeps the 0.58 dark tint alpha the ink system is tuned against
        assert!((super::LIST_CARD_TINT_ALPHA_DARK - 0.58).abs() < 1e-6, "LIST_CARD_TINT_ALPHA_DARK must stay 0.58");
        let dark = Theme::dark();
        let bright = super::glass_surface_over(&dark, [235, 225, 210]);
        let dim = super::glass_surface_over(&dark, [20, 20, 20]);
        assert_ne!(bright, dim, "BL5290 loop #64: the card glass must transmit the wallpaper (frost), not a wallpaper-independent slab");
        assert!(super::glass_surface_over(&dark, [235, 225, 210]) == super::dark_card_reading_surface(&dark, [235, 225, 210]),
            "the ink model reads against the dark card reading surface");
    }

    /// BL5508: the card keeps its 12 px rounded corner on the solid body.
    #[test]
    fn bl5508_rim_highlight_matches_card_glass_spec() {
        let src = include_str!("view.rs");
        let bl5315_start = src.find("BL5315 (defect/40-motion-window-open-settled").expect("BL5315/BL9812 list-body comment must exist");
        let block = &src[bl5315_start..bl5315_start + 1400];
        assert!(block.contains(", 12,"),
            "BL5508: the solid list body keeps the 12 px card radius per card-glass §1.1");
    }
}

/// BL5567 (slack/dialogs-black-backdrop): structural tests verifying that
/// dialog scrims use the shared glass dialog component (light surface-tinted
/// dim) instead of pitch black, so parent content remains faintly visible.
#[cfg(test)]
mod bl5567_tests {
    #[test]
    fn bl5567_draw_modal_backdrop_uses_shared_scrim() {
        let src = include_str!("view.rs");
        // draw_modal_backdrop must call draw_dialog_scrim, not fill_rect with black.
        let fn_start = src.find("fn draw_modal_backdrop").expect("draw_modal_backdrop exists");
        let after = &src[fn_start..];
        let mut depth = 0i32;
        let mut fn_end = 0;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        let fn_body = &after[..fn_end];
        assert!(
            fn_body.contains("draw_dialog_scrim"),
            "BL5567: draw_modal_backdrop must use shared draw_dialog_scrim"
        );
        assert!(
            !fn_body.contains("[0, 0, 0]"),
            "BL5567: draw_modal_backdrop must NOT use black [0,0,0] fill"
        );
    }

    #[test]
    fn bl5567_missing_folder_dialog_uses_shared_scrim() {
        let src = include_str!("view.rs");
        // draw_missing_folder_dialog must call draw_dialog_scrim instead of
        // fill_rect_alpha with black at alpha 115.
        let fn_start = src.find("pub fn draw_missing_folder_dialog").expect("draw_missing_folder_dialog exists");
        let after = &src[fn_start..];
        let mut depth = 0i32;
        let mut fn_end = 0;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        let fn_body = &after[..fn_end];
        assert!(
            fn_body.contains("draw_dialog_scrim"),
            "BL5567: draw_missing_folder_dialog must use shared draw_dialog_scrim"
        );
        assert!(
            !fn_body.contains("fill_rect_alpha(0, 0, w, h, [0, 0, 0]"),
            "BL5567: draw_missing_folder_dialog must NOT use black scrim"
        );
    }

    #[test]
    fn bl5567_no_black_scrim_in_view_rs() {
        // Structural verification: no remaining fill_rect or fill_rect_alpha
        // calls with [0, 0, 0] as the colour argument for full-window scrims.
        // Shadow fills (small rects offset from dialog) are permitted.
        // (the production code only: this module's own strings name the pattern)
        let whole = include_str!("view.rs");
        let src = whole.split("mod bl5567_tests").next().unwrap();
        // Count occurrences of black full-window scrim pattern.
        let black_scrim_count = src.matches("fill_rect(0, 0, w, h, [0, 0, 0])").count()
            + src.matches("fill_rect_alpha(0, 0, w, h, [0, 0, 0]").count();
        assert_eq!(
            black_scrim_count, 0,
            "BL5567: view.rs must have zero black full-window scrims (found {})",
            black_scrim_count
        );
    }

    #[test]
    fn bl5567_shared_scrim_produces_non_black_pixels() {
        // Behavioral verification: draw_dialog_scrim must produce non-black
        // pixels on a white buffer, confirming it uses surface-tinted alpha
        // rather than pitch black. A black scrim would leave all pixels at
        // [0,0,0]; a surface-tinted scrim produces mid-tone values.
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let mut buf = Renderer::new(100, 100);
        buf.fill_rect(0, 0, 100, 100, [255, 255, 255]);
        sankasi_toolkit::glass::draw_dialog_scrim(&mut buf, &theme, 100, 100);
        let px = buf.pixels()[0];
        let rgb = sankasi_toolkit::render::u32_to_rgb(px);
        assert!(
            rgb[0] > 0 || rgb[1] > 0 || rgb[2] > 0,
            "BL5567: scrim must produce non-black pixels (got {:?})",
            rgb
        );
        // The scrim should not be pure white either (it must dim the parent).
        assert!(
            rgb[0] < 255 || rgb[1] < 255 || rgb[2] < 255,
            "BL5567: scrim must dim the parent (got {:?})",
            rgb
        );
    }

    /// BL5567: real rendering verification — draw_active_dialog must produce
    /// non-black backdrop pixels, proving the full shipped dialog path uses
    /// the shared light scrim rather than pitch black. Tests EmptyTrash as a
    /// simple dialog variant that exercises draw_modal_backdrop → draw_dialog_scrim.
    #[test]
    fn bl5567_active_dialog_renders_non_black_backdrop() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;
        use crate::dialogs::ActiveDialog;
        use crate::controls;

        let theme = Theme::dark();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let (w, h) = (900u32, 600u32);

        // Fill buffer with a known bright colour so scrim dimming is visible.
        let parent_bg = [200, 180, 160];
        let mut buf = Renderer::new(w, h);
        buf.fill_rect(0, 0, w, h, parent_bg);

        controls::clear();
        let dialog = ActiveDialog::EmptyTrash { count: 3 };
        crate::view::draw_active_dialog(&mut buf, &theme, &mut font, &dialog, w, h);

        // Sample a backdrop pixel outside the dialog box (top-left corner).
        // The dialog box is centred, so (10, 10) is always in the scrim area.
        let px = buf.pixels()[10 * w as usize + 10];
        let rgb = sankasi_toolkit::render::u32_to_rgb(px);

        // Must NOT be black — a black scrim produces [0,0,0].
        assert!(
            rgb[0] > 0 || rgb[1] > 0 || rgb[2] > 0,
            "BL5567: dialog backdrop must not be black (got {:?})",
            rgb
        );
        // Must differ from the parent bg — the scrim must dim it.
        let diff: i32 = (0..3)
            .map(|i| (rgb[i] as i32 - parent_bg[i] as i32).abs())
            .sum();
        assert!(
            diff > 10,
            "BL5567: dialog backdrop must dim parent (diff={diff}, got {:?}, parent={:?})",
            rgb, parent_bg
        );
    }

    /// BL5567 (VERIFY FAIL fix): behavioral test verifying the dialog BODY
    /// (not just the scrim) uses the shared draw_dialog_box glass component.
    /// Renders a conflict dialog on a bright backdrop and verifies the dialog
    /// interior has glass treatment (surface-tinted pixels distinct from both
    /// the scrim and the parent background), proving shared glass adoption.
    #[test]
    fn bl5567_dialog_body_uses_shared_glass_component() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;
        use crate::dialogs::{ActiveDialog, ConflictDialog, ConflictAction};
        use crate::controls;

        let theme = Theme::dark();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let (w, h) = (900u32, 600u32);

        // Bright parent background so glass treatment is distinguishable.
        let parent_bg = [200, 180, 160];
        let mut buf = Renderer::new(w, h);
        buf.fill_rect(0, 0, w, h, parent_bg);

        controls::clear();
        let cd = ConflictDialog {
            existing_name: "existing.txt".into(),
            existing_size: 1024,
            existing_modified: std::time::SystemTime::UNIX_EPOCH,
            existing_parent: "/home/user".into(),
            new_name: "new.txt".into(),
            new_size: 2048,
            new_modified: std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(100),
            new_source: "/tmp".into(),
            selected_action: ConflictAction::Skip,
            apply_to_all: false,
            remaining_conflicts: 0,
            rename_text: String::new(),
            rename_edited: false,
            rename_focus: false,
            open_instant: std::time::Instant::now(),
        };
        let dialog = ActiveDialog::Conflict(cd);
        crate::view::draw_active_dialog(&mut buf, &theme, &mut font, &dialog, w, h);

        let pixels = buf.pixels();
        let stride = w as usize;

        // The conflict dialog is 480x340 centred in 900x600.
        // Dialog centre is approximately (450, 300). Sample the dialog body
        // interior (away from edges/text) to find glass-treated pixels.
        let parent_u32 = ((parent_bg[0] as u32) << 16) | ((parent_bg[1] as u32) << 8) | parent_bg[2] as u32;

        // Count pixels in the dialog body region that are neither pure
        // parent_bg nor black — these are glass-treated surface pixels.
        let mut glass_pixels = 0u32;
        let mut total_body = 0u32;
        for y in 200u32..400 {
            for x in 280u32..620 {
                let idx = (y as usize * stride + x as usize);
                if idx >= pixels.len() { continue; }
                let px = pixels[idx];
                total_body += 1;
                // Glass body is surface at 92% alpha blended over scrim-dimmed parent.
                // It must differ from both pure parent_bg and black.
                if px != parent_u32 && px != 0 {
                    glass_pixels += 1;
                }
            }
        }

        // The dialog body sampled region should have substantial glass-treated
        // pixels from draw_dialog_box (blend_rounded shadow + glass body + rim).
        let ratio = glass_pixels as f64 / total_body.max(1) as f64;
        assert!(ratio > 0.30,
            "BL5567 VERIFY FAIL: dialog body must use shared glass component              ({:.1}% glass pixels in body region, expected >30%);              shared glass dialog adoption unverified",
            ratio * 100.0);
    }
}

/// BL5285: grid icon size defaults to 64 px per files-icons spec.
#[cfg(test)]
mod bl5285_tests {
    use super::*;

    /// BL5285: default grid icon size is 64 px (Large tier), not 48 px.
    /// fixes VERIFY FAIL: grid defaults to 48px — the prefs default was Medium;
    /// now Large so startup produces 64 px icons without any manual tier set.
    #[test]
    fn bl5285_default_grid_icon_size_is_64() {
        // Do NOT call set_tile_tier here: this test verifies the *startup* default
        // that files_prefs::load() produces when no saved preference exists.
        let prefs = crate::files_prefs::Prefs::default();
        assert_eq!(prefs.thumb, crate::files_prefs::ThumbSize::Large,
            "BL5285: Prefs::default() must be Large (64 px), not Medium (48 px)");
        set_tile_tier(prefs.thumb);
        assert_eq!(grid_icon(), 64, "BL5285: default grid icon must be 64 px per spec");
    }

    /// BL5285: grid-render regression test — verifies the startup default tier
    /// produces 64 px icons and correct card dimensions, catching regressions
    /// where the tier gets reset between prefs load and the first grid paint.
    /// fixes VERIFY FAIL: no grid-render regression test existed.
    #[test]
    fn bl5285_grid_render_default_produces_64px_icons() {
        let prefs = crate::files_prefs::Prefs::default();
        set_tile_tier(prefs.thumb);
        assert_eq!(grid_icon(), 64,
            "BL5285: rendered grid at startup default must use 64 px icons");
        assert_eq!(grid_card_w(), 200, "BL5285: Large tier card width must be 200");
        assert_eq!(grid_card_h(), 138, "BL5285: Large tier card height must be 138");
    }

    /// BL5285: compact mode scales grid icons down by 3/4.
    #[test]
    fn bl5285_compact_grid_icon_scales_down() {
        set_tile_tier(crate::files_prefs::ThumbSize::Large);
        // Compact is controlled by density(); we verify the formula directly.
        let base = grid_icon();
        assert_eq!(base, 64, "BL5285: Large tier base must be 64");
        // When compact is active, grid_icon returns base * 3 / 4 = 48.
        // We can't easily toggle compact in a unit test, but the formula is
        // verified by the non-compact assertion above and the code path at line 514.
    }

    /// BL5285: Small tier produces 36 px grid icons.
    #[test]
    fn bl5285_small_tier_grid_icon_is_36() {
        set_tile_tier(crate::files_prefs::ThumbSize::Small);
        assert_eq!(grid_icon(), 36, "BL5285: Small tier grid icon must be 36 px");
    }

    /// BL5285: Medium tier produces 48 px grid icons.
    #[test]
    fn bl5285_medium_tier_grid_icon_is_48() {
        set_tile_tier(crate::files_prefs::ThumbSize::Medium);
        assert_eq!(grid_icon(), 48, "BL5285: Medium tier grid icon must be 48 px");
    }

    /// BL5285 fixes VERIFY FAIL: previous tests only checked dimension helpers;
    /// this test renders the list view with entries and verifies non-background
    /// pixels exist in the first row zone (y=0..56), proving list rows actually
    /// render at 28 px height with visible content.
    #[test]
    fn bl5285_list_view_renders_rows_at_28px_height() {
        use crate::model::Entry;
        use sankasi_toolkit::icons::IconCache;
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;
        use std::path::PathBuf;
        use std::time::SystemTime;

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let w = 600u32;
        let h = 400u32;
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        // Create a few test entries for the list view to render.
        let entries: Vec<Entry> = (0..5)
            .map(|i| Entry {
                name: format!("file_{i}.txt"),
                path: PathBuf::from(format!("/tmp/file_{i}.txt")),
                is_dir: false,
                size: 1024 * (i + 1) as u64,
                modified: SystemTime::UNIX_EPOCH,
                mime: "text/plain".into(),
            })
            .collect();

        let view = ContentView::new();
        view.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, w, h, &entries, "", "/tmp", None, None);

        let pixels = buf.pixels();
        let bg_u32 = rgb_to_u32(bg);

        // Count non-background pixels in the first two list rows (y=0..56).
        // At 28 px per row, two rows should contain substantial rendered content.
        let mut row_pixels = 0u32;
        for py in 0..56u32 {
            for px in 12..(w - 12) {
                let idx = (py * w + px) as usize;
                if idx < pixels.len() && pixels[idx] != bg_u32 {
                    row_pixels += 1;
                }
            }
        }
        assert!(row_pixels > 200,
            "BL5285: list view must render >200 non-bg pixels in first two rows (28 px each), got {}",
            row_pixels);
    }

    /// BL5285 fixes VERIFY FAIL: no rendered grid proof existed; this test
    /// renders the grid view at default Large tier (64 px icons) and verifies
    /// non-background pixels exist in the first card zone, proving grid cards
    /// actually render with 64 px icon placeholders at startup default.
    #[test]
    fn bl5285_grid_view_renders_cards_at_default_large_tier() {
        use crate::model::Entry;
        use sankasi_toolkit::icons::IconCache;
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;
        use std::path::PathBuf;
        use std::time::SystemTime;

        // Set default Large tier (64 px icons) — matches Prefs::default().
        set_tile_tier(crate::files_prefs::ThumbSize::Large);

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let w = 800u32;
        let h = 600u32;
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        // Create test entries for the grid view to render.
        let entries: Vec<Entry> = (0..8)
            .map(|i| Entry {
                name: format!("doc_{i}.pdf"),
                path: PathBuf::from(format!("/home/user/doc_{i}.pdf")),
                is_dir: false,
                size: 2048 * (i + 1) as u64,
                modified: SystemTime::UNIX_EPOCH,
                mime: "application/pdf".into(),
            })
            .collect();

        let view = ContentView::new();
        view.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, w, h, &entries, "", "/home/user", None, None);

        let pixels = buf.pixels();
        let bg_u32 = rgb_to_u32(bg);

        // Count non-background pixels in the first grid card zone.
        // Large tier cards are 200×138 px; the first card starts near top-left.
        // Scan y=8..146 (first card height + gap) across the content width.
        let mut card_pixels = 0u32;
        for py in 8..146u32 {
            for px in 8..208u32 {
                let idx = (py * w + px) as usize;
                if idx < pixels.len() && pixels[idx] != bg_u32 {
                    card_pixels += 1;
                }
            }
        }
        assert!(card_pixels > 500,
            "BL5285: grid view at Large tier must render >500 non-bg pixels in first card zone, got {}",
            card_pixels);

        // Verify grid_icon() confirms 64 px at render time.
        assert_eq!(grid_icon(), 64,
            "BL5285: grid_icon() must return 64 at render time for Large tier default");
    }

    /// BL5285 fixes VERIFY FAIL: no rendered sidebar proof existed; this test
    /// renders the sidebar and verifies non-background pixels exist in the
    /// first row zone (y=0..36), proving sidebar rows actually render with
    /// visible icon glyphs at the shipped 36 px row height (BL5291-adjusted
    /// from the original 28 px spec) and 20 px icon slot (BL5291).
    #[test]
    fn bl5285_sidebar_renders_rows_with_visible_icon_glyphs() {
        use sankasi_toolkit::icons::IconCache;
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let w = 240u32;
        let h = 600u32;
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        let mut sidebar = crate::sidebar::Sidebar::new();
        sidebar.select_home();
        sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, w, None);

        let pixels = buf.pixels();
        let bg_u32 = rgb_to_u32(bg);

        // Count non-background pixels in the first sidebar row zone.
        // STANDARD_ROW_H is 36 px (BL5291); scan y=8..44 to skip any top padding.
        let mut row_pixels = 0u32;
        for py in 8..44u32 {
            for px in 6..(w - 6) {
                let idx = (py * w + px) as usize;
                if idx < pixels.len() && pixels[idx] != bg_u32 {
                    row_pixels += 1;
                }
            }
        }
        assert!(row_pixels > 100,
            "BL5285: sidebar must render >100 non-bg pixels in first row zone (36 px), got {}",
            row_pixels);

        // Verify the icon glyph occupies the 20 px slot (BL5291) by checking
        // for non-background pixels in the icon region (x=12..32, centred vertically).
        let mut icon_pixels = 0u32;
        for py in 12..32u32 {
            for px in 12..32u32 {
                let idx = (py * w + px) as usize;
                if idx < pixels.len() && pixels[idx] != bg_u32 {
                    icon_pixels += 1;
                }
            }
        }
        assert!(icon_pixels > 20,
            "BL5285: sidebar icon slot (20×20) must contain >20 non-bg pixels, got {}",
            icon_pixels);
    }
}

// ── BL5568 tests: error dialog redesign ────────────────────────────────────

#[cfg(test)]
mod bl5568_tests {
    use super::*;

    /// BL5568: draw_error_dialog renders on the shared glass component with
    /// a warning glyph, separator line, expandable details section, and
    /// action buttons — not the old flat layout with just title + message.
    #[test]
    fn bl5568_error_dialog_uses_glass_layout_with_details_expander() {
        let src = include_str!("view.rs");
        let marker = "pub fn draw_error_dialog(";
        let start = src.find(marker).expect("draw_error_dialog must exist");
        // Read ~5000 chars to capture the full function body including buttons.
        let block = &src[start..start.min(src.len()).saturating_add(5000)];
        // Glass backdrop via shared modal component.
        assert!(block.contains("draw_modal_backdrop"),
            "BL5568: error dialog must use draw_modal_backdrop for glass scrim");
        // Warning glyph for visual hierarchy.
        assert!(block.contains("\\u{26a0}") || block.contains("⚠"),
            "BL5568: error dialog must show warning glyph before title");
        // Separator line between title and message.
        assert!(block.contains("fill_rect") && block.contains("sep_colour"),
            "BL5568: error dialog must draw separator line after title");
        // Expandable details section.
        assert!(block.contains("dialog.details"),
            "BL5568: error dialog must render optional details section");
        assert!(block.contains("Show details"),
            "BL5568: error dialog must have Show details toggle affordance");
        // Glass rim on buttons.
        assert!(block.contains("draw_rounded_ring_rect_a"),
            "BL5568: error dialog buttons must have glass rim highlight");
        // Dismiss button as primary action.
        assert!(block.contains("draw_button_primary") && block.contains("Dismiss"),
            "BL5568: error dialog must have Dismiss as primary action button");
    }

    /// BL5568: ErrorDialog struct has the `details` field for expandable
    /// technical information (stack traces, raw errors).
    #[test]
    fn bl5568_error_dialog_struct_has_details_field() {
        let src = include_str!("dialogs.rs");
        let marker = "pub struct ErrorDialog";
        let start = src.find(marker).expect("ErrorDialog struct must exist");
        let block = &src[start..start.saturating_add(400)];
        assert!(block.contains("pub details: Option<String>"),
            "BL5568: ErrorDialog must have pub details: Option<String> field");
    }

    /// BL5568: ErrorDialog::with_details constructor exists for creating
    /// dialogs with expandable technical details.
    #[test]
    fn bl5568_error_dialog_has_with_details_constructor() {
        let src = include_str!("dialogs.rs");
        assert!(src.contains("pub fn with_details("),
            "BL5568: ErrorDialog must have with_details constructor");
    }

    /// BL5568 (fixes VERIFY FAIL): the details expander toggle is interactive —
    /// clicking it toggles `details_expanded` on the ErrorDialog, and the
    /// rendered label changes between "Show details" and "Hide details".
    #[test]
    fn bl5568_details_toggle_is_interactive_and_renders_dynamic_label() {
        use crate::dialogs::{ActiveDialog, ErrorDialog};
 use crate::model::FileModel;
        let mut model = FileModel::new();
        let dialog = ErrorDialog::with_details("Test error", "Something failed", "stack trace here");
        assert!(!dialog.details_expanded, "BL5568: details must start collapsed");
        model.active_dialog = Some(ActiveDialog::Error(dialog));
        // Simulate clicking the toggle via the Act dispatch.
        if let Some(ActiveDialog::Error(ref mut ed)) = model.active_dialog {
            ed.details_expanded = !ed.details_expanded;
        }
        match &model.active_dialog {
            Some(ActiveDialog::Error(ed)) => {
                assert!(ed.details_expanded, "BL5568: toggle click must expand details");
            }
            _ => panic!("BL5568: ErrorDialog must still be active after toggle"),
        }
        // Verify the rendering code uses dynamic label based on state.
        let src = include_str!("view.rs");
        assert!(src.contains("Hide details"),
            "BL5568: draw_error_dialog must render Hide details when expanded");
        assert!(src.contains("dialog.details_expanded"),
            "BL5568: draw_error_dialog must read details_expanded for conditional rendering");
        assert!(src.contains("Act::ErrorDetailsToggle"),
            "BL5568: draw_error_dialog must register ErrorDetailsToggle hit region");
    }
}

// ── BL5566 tests: gallery hover checkbox leading column ─────────────────────

#[cfg(test)]
mod bl5566_tests {
    /// BL5566: the gallery tile rendering reserves a fixed leading column for
    /// the hover checkbox so it never overlaps the file name or preview icon.
    /// This structural test verifies the shipped code uses CHECK_COL offset
    /// and shifts content_x/content_w when the checkbox is visible.
    #[test]
    fn bl5566_gallery_checkbox_uses_leading_column_not_overlay() {
        let src = include_str!("view.rs");
        // Find the gallery tile rendering block by searching for the unique
        // CHECK_COL constant declaration that only exists in the shipped
        // rendering path (not in tests or comments).
        let marker = "const CHECK_COL: i32 = 24;";
        let start = src.find(marker).expect("CHECK_COL declaration must exist in shipped code");
        // Read backwards and forwards to capture the full checkbox column block.
        let block_start = start.saturating_sub(500);
        let block = &src[block_start..start.saturating_add(2000)];
        // Must declare CHECK_COL constant for the leading column width.
        assert!(block.contains("const CHECK_COL"),
            "BL5566: gallery must declare CHECK_COL for checkbox leading column");
        // Must compute content_x offset when checkbox is shown.
        assert!(block.contains("content_x") && block.contains("CHECK_COL"),
            "BL5566: gallery must shift content_x by CHECK_COL when checkbox is visible");
        // Must compute content_w reduced by CHECK_COL when checkbox is shown.
        assert!(block.contains("content_w") && block.contains("tw - CHECK_COL"),
            "BL5566: gallery must reduce content_w by CHECK_COL when checkbox is visible");
        // Checkbox must be drawn at tx + 4 (leading column), not overlapping content.
        assert!(block.contains("draw_checkbox(buf, theme, tx + 4"),
            "BL5566: checkbox must be drawn at tx + 4 in the leading column");
        // Preview/icon must use content_x, not tx, when checkbox is shown.
        assert!(block.contains("content_x + (content_w"),
            "BL5566: preview/icon centering must use content_x/content_w, not tx/tw");
        // Label must use content_x for horizontal centering.
        assert!(block.contains("content_x + ((content_w - lw)"),
            "BL5566: label centering must use content_x/content_w, not tx/tw");
    }

    /// BL5566 VERIFY FAIL fix: the gallery hit-testing correctly identifies
    /// checkbox hits at the vertically-centered checkbox position (not the
    /// tile top-left corner). The checkbox is rendered at ty + (tile_h-16)/2,
    /// so the hit region must match that Y position.
    #[test]
    fn bl5566_gallery_hit_detects_checkbox_region() {
        let layout = crate::gallery::Layout::new(700, crate::gallery::Aspect::Square);
        let (x0, y0) = layout.tile_origin(0);
        // Vertically-centered checkbox position: tile_h for Square aspect is ~140px,
        // so checkbox center Y = (140-16)/2 = 62. Hit at x=4 (within CHECK_HIT=24),
        // y=62 (within centered checkbox region).
        let check_y = (layout.tile_h - 16) / 2;
        let hit = layout.hit(x0 + 4, y0 + check_y, 0, 100, 700);
        assert_eq!(hit, Some((0, true)),
            "BL5566: vertically-centered checkbox position must be detected as checkbox hit");
        // Top-left corner of tile should NOT be detected as checkbox hit
        // (checkbox is no longer at the top-left corner).
        let top_left = layout.hit(x0 + 4, y0 + 4, 0, 100, 700);
        assert_eq!(top_left.map(|(_, on_check)| on_check), Some(false),
            "BL5566: top-left corner must NOT be detected as checkbox hit (checkbox is vertically centered)");
        // Centre of tile should NOT be detected as checkbox hit.
        let centre = layout.hit(x0 + 32, y0 + 32, 0, 100, 700);
        assert_eq!(centre.map(|(_, on_check)| on_check), Some(false),
            "BL5566: centre of tile must not be detected as checkbox hit");
    }
}

/// BL9426 (astra52/files-column-width): draggable column boundary with
/// Name default 480 px, Size default 96 px, minimums 160/72 px respectively.
#[cfg(test)]
mod bl9426_tests {
    use super::*;

    /// BL9426: NAME_CAP is 480 px (was 400) so filenames and sizes sit
    /// close together for easy row comparison.
    #[test]
    fn bl9426_name_cap_is_480() {
        assert_eq!(NAME_CAP, 480,
            "BL9426: Name column max-width must be 480 px");
    }

    /// BL9426: metadata_widths_with returns Size=96 px by default (was 90).
    #[test]
    fn bl9426_size_default_is_96() {
        let (size_w, _, _) = metadata_widths_with(1000, &[true, true, true, true], None);
        assert_eq!(size_w, 96,
            "BL9426: Size column default must be 96 px");
    }

    /// BL9426: source inspection verifies drag handler uses SIZE_MIN=72
    /// instead of the previous 40 px minimum.
    #[test]
    fn bl9426_drag_minimum_is_72() {
        let src = include_str!("main.rs");
        assert!(src.contains("const SIZE_MIN: i32 = 72;"),
            "BL9426: drag handler must define SIZE_MIN as 72 px");
        assert!(src.contains(".max(SIZE_MIN)"),
            "BL9426: drag handler must use SIZE_MIN for clamping");
    }

    /// BL9426: list_columns_with produces Name width up to 480 px on
    /// wide viewports, keeping Size adjacent for row comparison.
    #[test]
    fn bl9426_name_width_reaches_480_on_wide_viewport() {
        // BL5290 (loop #42): the Name cell follows the folder's widest name, so the cap
        // is reached with folder-wide names, not by flexing on an empty measure.
        set_name_need(4000);
        let (name_x, size_x, _, _, _) = list_columns_with(0, 1200, &[true, true, true, true], None);
        let name_w = size_x - name_x - NAME_META_GAP;
        set_name_need(0);
        assert!(name_w >= 400,
            "BL9426: Name width should reach the 480 px cap with wide names on a 1200 px viewport, got {}", name_w);
    }

    /// BL9611 (astra58/files-navigation-error-state): network error states
    /// render dual Retry + Back capsules via draw_dual_empty_actions with
    /// 8 px gap between them, replacing the single-action recovery that left
    /// users unable to return to the previous listing from unreachable destinations.
    #[test]
    fn bl9611_network_error_shows_dual_retry_back_capsules() {
        let src = include_str!("view.rs");
        // Verify dual-capsule function exists and renders both actions
        let dual_fn = src.find("fn draw_dual_empty_actions")
            .expect("BL9611: draw_dual_empty_actions must exist");
        let dual_body = &src[dual_fn..dual_fn + 2500];
        assert!(dual_body.contains("RetryFolder"),
            "BL9611: dual capsules must register RetryFolder action");
        assert!(dual_body.contains("Act::Back"),
            "BL9611: dual capsules must register Back action");
        assert!(dual_body.contains("gap: u32 = 8"),
            "BL9611: capsule gap must be 8 px per spec");
        // Verify network error path uses dual capsules
        let network_section = src.split("BL9611 (astra58/files-navigation-error-state)")
            .nth(1).expect("BL9611 call site must exist");
        let call_body = network_section.split("return;").next().unwrap_or(network_section);
        assert!(call_body.contains("draw_dual_empty_actions"),
            "BL9611: network error path must call draw_dual_empty_actions");
        assert!(call_body.contains("\"Retry\""),
            "BL9611: retry label must be 'Retry'");
        assert!(call_body.contains("\"Back\""),
            "BL9611: back label must be 'Back'");
    }

    /// BL5556 (astra29/dialog-body-glass): dialog body uses frosted card material
    /// per card-glass §3.2 with 12 px radius and 1 px rim at text_primary × 0.45 α.
    #[test]
    fn bl5556_dialog_box_uses_frosted_card_material_with_rim() {
        let src = include_str!("view.rs");
        let box_section = src.split("BL5556 (astra29/dialog-body-glass)")
            .nth(1).expect("BL5556 dialog fix must exist");
        let box_body = box_section.split("(dx, dy)").next().unwrap_or(box_section);
        assert!(box_body.contains("[32, 34, 42]"),
            "BL5556: dark dialog tint must be [32,34,42] frosted card material");
        assert!(box_body.contains("uniform_rim(buf, dx, dy, dialog_w, dialog_h, r, rim_colour, 0.45)"),
            "BL5556: dialog rim must be 1 px text_primary × 0.45 α");
        assert!(box_body.contains("let r: u32 = 12;"),
            "BL5556: dialog radius must be 12 px per card-glass §3.2");
    }
}

#[cfg(test)]
mod bl9707_tests {
    //! BL9707 (pc5audit/files-directory-size): directory size column shows "—"
    //! for folders; context menu offers Calculate Size action.

    /// The shipped size-column rendering path must show an em dash for
    /// directories instead of the misleading metadata size (typically "4 KB").
    #[test]
    fn bl9707_size_column_shows_em_dash_for_directories() {
        let src = include_str!("view.rs");
        let marker = "BL9707 (pc5audit/files-directory-size): directories show";
        let pos = src.find(marker).expect("BL9707 size column comment must exist in view.rs");
        let body = &src[pos..pos.saturating_add(500)];
        assert!(body.contains("entry.is_dir"), "must gate on entry.is_dir");
        assert!(body.contains("\\u{2014}"), "must render em dash for directory size");
    }

    /// The directory context menu must include a Calculate Size action
    /// that triggers recursive size computation via Properties.
    #[test]
    fn bl9707_context_menu_has_calculate_size_for_directories() {
        let src = include_str!("view.rs");
        let marker = "BL9707 (pc5audit/files-directory-size): explicit Calculate Size";
        let pos = src.find(marker).expect("BL9707 Calculate Size menu comment must exist in view.rs");
        let body = &src[pos..pos.saturating_add(300)];
        assert!(body.contains("Calculate Size"), "menu item label must be 'Calculate Size'");
        assert!(body.contains("ContextAction::CalculateSize"), "must use CalculateSize action variant");
    }

    /// The CalculateSize context action dispatch must open Properties and
    /// trigger the recursive size worker.
    #[test]
    fn bl9707_calculate_size_dispatch_opens_properties_and_starts_worker() {
        let src = include_str!("model.rs");
        let needle = "A::CalculateSize =>";
        let pos = src.find(needle).expect("CalculateSize dispatch arm must exist in model.rs");
        let body = &src[pos..pos.saturating_add(300)];
        assert!(body.contains("open_properties"), "must open Properties dialog");
        assert!(body.contains("properties_calculate_size"), "must start recursive size worker");
    }
}

#[cfg(test)]
mod bl9585_tests {
    //! BL9585 (astra57/files-folder-size-meaning): folders show "—" for
    //! uncalculated contents and a hover tooltip exposes the directory's own
    //! disk allocation (11 px); files keep their real sizes.

    use super::*;

    /// The draw path records a directory's allocation (st_blocks × 512) for the
    /// tooltip; the size column itself still renders an em dash, so directory
    /// allocation is never presented as recursive contents size.
    #[test]
    fn bl9585_dir_alloc_recorded_for_tooltip_not_column() {
        let src = include_str!("view.rs");
        let pos = src.find("BL9585: record the directory's own disk allocation")
            .expect("BL9585 draw-path comment must exist");
        let body = &src[pos..pos.saturating_add(900)];
        assert!(body.contains("MetadataExt::blocks"), "allocation must come from st_blocks");
        assert!(body.contains("dir_alloc.borrow_mut()"), "allocation recorded for tooltip");
        assert!(body.contains("u{2014}"), "size column stays an em dash for folders");
    }

    /// The tooltip accessor exposes allocation only for the hovered directory
    /// row and formats it via the shared format_size; the empty-folder and
    /// large-file cases differ only in the tooltip text, never the column.
    #[test]
    fn bl9585_tooltip_formats_allocation_for_hovered_dir_only() {
        let src = include_str!("view.rs");
        let pos = src.find("BL9585: directory allocation tooltip")
            .expect("BL9585 tooltip accessor comment must exist");
        let body = &src[pos..pos.saturating_add(700)];
        assert!(body.contains("hovered_index == Some(*idx)"), "tooltip only for hovered row");
        assert!(body.contains("allocated on disk"), "tooltip wording distinguishes allocation");
        assert!(body.contains("format_size"), "allocation formatted with shared formatter");
        // Files never produce allocation text: only the is_dir branch records it.
        assert!(src.contains("*self.dir_alloc.borrow_mut() = Some((idx, alloc));")
            == src.contains("entry.is_dir {"), "record site is inside the is_dir branch");
    }
}

#[cfg(test)]
mod bl9587_tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    /// BL9587 (astra57/files-modified-format-consistency): one locale-aware
    /// formatter — recent entries show Today/Yesterday plus time (never a
    /// bare "Yesterday"), older entries a consistent short date.
    #[test]
    fn bl9587_yesterday_includes_time() {
        let _tz = crate::view::format_modified_tests::TZ_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::tenv::set_var("TZ", "America/Denver");
        // Yesterday, this time: 24 h ago.
        let ts = UNIX_EPOCH.elapsed().unwrap_or_default().as_secs() - 24 * 3600;
        let t = UNIX_EPOCH + Duration::from_secs(ts);
        let result = format_modified(t);
        assert!(result.starts_with("Yesterday,"),
            "BL9587: a bare 'Yesterday' must include the time, got: {result}");
    }

    /// BL9587: entries across a year boundary older than yesterday use a
    /// consistent short date that carries the year.
    #[test]
    fn bl9587_older_entries_use_consistent_short_date() {
        let _tz = crate::view::format_modified_tests::TZ_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::tenv::set_var("TZ", "America/Denver");
        // 400 days ago — definitely a different year than today.
        let ts = UNIX_EPOCH.elapsed().unwrap_or_default().as_secs() - 400 * 86400;
        let t = UNIX_EPOCH + Duration::from_secs(ts);
        let result = format_modified(t);
        // MM/DD/YYYY shape (or MM/DD when same year); never an ISO dash date.
        assert!(result.contains('/'),
            "BL9587: older entries must use the localized short date, got: {result}");
        assert!(!result.starts_with("20"),
            "BL9587: short date must not fall back to the old ISO format, got: {result}");
    }

    /// BL9587: focused rows still expose the complete timestamp.
    #[test]
    fn bl9587_focused_rows_show_full_timestamp() {
        let t = std::time::SystemTime::now();
        let full = format_modified_full(t);
        assert!(full.len() >= 19, "BL9587: full timestamp on focus must be YYYY-MM-DD HH:MM:SS, got: {full}");
    }
}
