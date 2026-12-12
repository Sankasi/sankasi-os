//! BL2769: Desktop right-click context menu.
//!
//! Right-clicking the desktop background opens a vertical popover menu with:
//! New Folder, New Text File, Paste (disabled when clipboard empty),
//! Change Wallpaper…, Display Settings, Sort By ▸ (submenu).
//!
//! Design decision: min-width 200 px, rows 36 px tall with 18 px leading
//! icon slot, material.popover glass per look-and-feel.md §2.4.

use crate::state::{CompositorState, Rect};

/// Minimum menu width in logical pixels.
pub const MENU_MIN_WIDTH: u32 = 200;
/// Row height in logical pixels.
pub const ROW_HEIGHT: u32 = 36;
/// Leading icon slot width in logical pixels.
pub const ICON_SLOT: u32 = 18;
/// Padding inside the menu (top/bottom).
pub const MENU_PADDING: u32 = 4;

/// Sort criteria for desktop icons/files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Size,
    DateModified,
    Type,
}

impl SortBy {
    /// All sort options in display order.
    pub const ALL: [SortBy; 4] = [SortBy::Name, SortBy::Size, SortBy::DateModified, SortBy::Type];

    /// Human-readable label.
    pub fn label(&self) -> &'static str {
        match self {
            SortBy::Name => "Name",
            SortBy::Size => "Size",
            SortBy::DateModified => "Date Modified",
            SortBy::Type => "Type",
        }
    }
}

/// A row in the desktop context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopMenuItem {
    NewFolder,
    NewTextFile,
    Paste,
    ChangeWallpaper,
    DisplaySettings,
    /// BL5593: opens a terminal from the desktop.
    OpenTerminalHere,
    /// Opens the Sort By submenu.
    SortBy,
}

impl DesktopMenuItem {
    /// All top-level items in display order.
    pub const ALL: [DesktopMenuItem; 7] = [
        DesktopMenuItem::NewFolder,
        DesktopMenuItem::NewTextFile,
        DesktopMenuItem::Paste,
        DesktopMenuItem::ChangeWallpaper,
        DesktopMenuItem::DisplaySettings,
        DesktopMenuItem::SortBy,
        DesktopMenuItem::OpenTerminalHere,
    ];

    /// Human-readable label for the menu row.
    pub fn label(&self) -> &'static str {
        match self {
            DesktopMenuItem::NewFolder => "New Folder",
            DesktopMenuItem::NewTextFile => "New Text File",
            DesktopMenuItem::Paste => "Paste",
            DesktopMenuItem::ChangeWallpaper => "Change Wallpaper…",
            DesktopMenuItem::DisplaySettings => "Display Settings",
            DesktopMenuItem::OpenTerminalHere => "Open Terminal Here",
            DesktopMenuItem::SortBy => "Sort By ▸",
        }
    }

    /// Whether this item is enabled given current state.
    pub fn enabled(&self, clipboard_empty: bool) -> bool {
        match self {
            DesktopMenuItem::Paste => !clipboard_empty,
            _ => true,
        }
    }
}

/// The current state of the desktop context menu.
#[derive(Debug, Clone, PartialEq)]
pub struct DesktopMenu {
    /// Position where the menu was opened (pointer location).
    pub anchor_x: i32,
    pub anchor_y: i32,
    /// Currently highlighted row index (0-based).
    pub selected: usize,
    /// Whether the Sort By submenu is open.
    pub sort_submenu_open: bool,
    /// Selected sort submenu index (only meaningful when sort_submenu_open).
    pub sort_selected: usize,
    /// Current sort criterion.
    pub sort_by: SortBy,
    /// When the menu was opened (for animation).
    pub opened: std::time::Instant,
}

impl DesktopMenu {
    /// Open a new desktop menu at the given pointer position.
    pub fn open(x: i32, y: i32, current_sort: SortBy) -> Self {
        Self {
            anchor_x: x,
            anchor_y: y,
            selected: 0,
            sort_submenu_open: false,
            sort_selected: 0,
            sort_by: current_sort,
            opened: std::time::Instant::now(),
        }
    }

    /// Total number of top-level rows.
    pub fn row_count(&self) -> usize {
        DesktopMenuItem::ALL.len()
    }

    /// Menu height based on row count.
    pub fn menu_height(&self) -> u32 {
        MENU_PADDING * 2 + self.row_count() as u32 * ROW_HEIGHT
    }

    /// Compute the menu rect, clamped to fit within the output bounds.
    pub fn menu_rect(&self, output_w: u32, output_h: u32) -> Rect {
        let w = MENU_MIN_WIDTH;
        let h = self.menu_height();
        let mut x = self.anchor_x;
        let mut y = self.anchor_y;
        // Clamp to stay within output bounds.
        if x + w as i32 > output_w as i32 {
            x = (output_w as i32 - w as i32).max(0);
        }
        if y + h as i32 > output_h as i32 {
            y = (output_h as i32 - h as i32).max(0);
        }
        Rect { x, y, width: w, height: h }
    }

    /// BL5595: the Sort By submenu rect beside its row (logical px), when it is open: right of the menu, or left of it when it would leave the output.
    pub fn submenu_rect(&self, output_w: u32, output_h: u32) -> Option<Rect> {
        if !self.sort_submenu_open {
            return None;
        }
        let rect = self.menu_rect(output_w, output_h);
        let idx = DesktopMenuItem::ALL.iter().position(|i| *i == DesktopMenuItem::SortBy).unwrap_or(0) as u32;
        let h = MENU_PADDING * 2 + SortBy::ALL.len() as u32 * ROW_HEIGHT;
        let mut x = rect.x + rect.width as i32 + 2;
        if x + rect.width as i32 > output_w as i32 {
            x = (rect.x - rect.width as i32 - 2).max(0);
        }
        let y = (rect.y + (MENU_PADDING + idx * ROW_HEIGHT) as i32 - MENU_PADDING as i32).min(output_h as i32 - h as i32).max(0);
        Some(Rect { x, y, width: rect.width, height: h })
    }

    /// BL5595: what a click at (x, y) lands on: a top-level row, a Sort By submenu row, or nothing.
    pub fn hit(&self, output_w: u32, output_h: u32, x: i32, y: i32) -> Option<MenuHit> {
        let inside = |r: &Rect| x >= r.x && x < r.x + r.width as i32 && y >= r.y && y < r.y + r.height as i32;
        if let Some(sr) = self.submenu_rect(output_w, output_h) {
            if inside(&sr) {
                let row = ((y - sr.y - MENU_PADDING as i32).max(0) / ROW_HEIGHT as i32) as usize;
                return (row < SortBy::ALL.len()).then_some(MenuHit::Sort(row));
            }
        }
        let r = self.menu_rect(output_w, output_h);
        if inside(&r) {
            let row = ((y - r.y - MENU_PADDING as i32).max(0) / ROW_HEIGHT as i32) as usize;
            return (row < self.row_count()).then_some(MenuHit::Row(row));
        }
        None
    }

    /// Move selection up by one (wrapping).
    pub fn select_up(&mut self) {
        if self.sort_submenu_open {
            if self.sort_selected == 0 {
                self.sort_selected = SortBy::ALL.len() - 1;
            } else {
                self.sort_selected -= 1;
            }
        } else if self.selected == 0 {
            self.selected = self.row_count() - 1;
        } else {
            self.selected -= 1;
        }
    }

    /// Move selection down by one (wrapping).
    pub fn select_down(&mut self) {
        if self.sort_submenu_open {
            if self.sort_selected >= SortBy::ALL.len() - 1 {
                self.sort_selected = 0;
            } else {
                self.sort_selected += 1;
            }
        } else if self.selected >= self.row_count() - 1 {
            self.selected = 0;
        } else {
            self.selected += 1;
        }
    }

    /// Activate the currently selected item. Returns the action to perform,
    /// or None if the item is disabled.
    pub fn activate(&mut self, clipboard_empty: bool) -> Option<DesktopAction> {
        if self.sort_submenu_open {
            self.sort_by = SortBy::ALL[self.sort_selected];
            self.sort_submenu_open = false;
            Some(DesktopAction::SetSortBy(self.sort_by))
        } else {
            let item = DesktopMenuItem::ALL[self.selected];
            if !item.enabled(clipboard_empty) {
                return None;
            }
            match item {
                DesktopMenuItem::NewFolder => Some(DesktopAction::NewFolder),
                DesktopMenuItem::NewTextFile => Some(DesktopAction::NewTextFile),
                DesktopMenuItem::Paste => Some(DesktopAction::Paste),
                DesktopMenuItem::ChangeWallpaper => Some(DesktopAction::ChangeWallpaper),
                DesktopMenuItem::DisplaySettings => Some(DesktopAction::DisplaySettings),
                DesktopMenuItem::OpenTerminalHere => Some(DesktopAction::OpenTerminalHere),
                DesktopMenuItem::SortBy => {
                    self.sort_submenu_open = true;
                    // Pre-select current sort in submenu.
                    self.sort_selected = SortBy::ALL.iter().position(|s| *s == self.sort_by).unwrap_or(0);
                    None
                }
            }
        }
    }

    /// Close the submenu if open, otherwise signal that the menu should close.
    /// Returns true if the submenu was closed (menu stays open), false if
    /// the entire menu should close.
    pub fn escape(&mut self) -> bool {
        if self.sort_submenu_open {
            self.sort_submenu_open = false;
            true // submenu closed, menu stays
        } else {
            false // menu should close
        }
    }
}

/// BL5595: where a click on the desktop menu landed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuHit {
    /// a top-level row
    Row(usize),
    /// a Sort By submenu row
    Sort(usize),
}

/// Actions dispatched from the desktop context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopAction {
    NewFolder,
    NewTextFile,
    Paste,
    ChangeWallpaper,
    DisplaySettings,
    OpenTerminalHere,
    SetSortBy(SortBy),
}

impl DesktopAction {
    /// BL2770: The `SANKASI_SETTINGS_PANEL` env var value to pass when launching
    /// Settings for this action, or None if the action doesn't open Settings.
    /// Per BL820 search-all convention, this enables direct pane navigation.
    pub fn settings_panel_env(&self) -> Option<&'static str> {
        match self {
            DesktopAction::ChangeWallpaper => Some("wallpaper"),
            DesktopAction::DisplaySettings => Some("displays"),
            _ => None,
        }
    }

    /// BL3583: dispatch this action through the shipped compositor binary path.
    /// For ChangeWallpaper and DisplaySettings, launches sankasi-settings with
    /// SANKASI_SETTINGS_PANEL set via package_launcher::open_settings_panel.
    /// Returns true when the action was dispatched successfully.
    pub fn dispatch(&self) -> bool {
        if let Some(panel) = self.settings_panel_env() {
            crate::shell::package_launcher::open_settings_panel(panel)
        } else if *self == DesktopAction::OpenTerminalHere {
            // BL5593/BL5595: a terminal from the desktop menu, starting in ~/Desktop
            crate::shell::package_launcher::open_app_in("sankasi-terminal", crate::shell::package_launcher::desktop_dir().as_deref())
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2769_tests {
    use super::*;

    #[test]
    fn bl2769_menu_min_width_is_200px() {
        assert_eq!(MENU_MIN_WIDTH, 200, "BL2769: menu min-width must be 200 px");
    }

    #[test]
    fn bl2769_row_height_is_36px_with_18px_icon_slot() {
        assert_eq!(ROW_HEIGHT, 36, "BL2769: row height must be 36 px");
        assert_eq!(ICON_SLOT, 18, "BL2769: icon slot must be 18 px");
    }

    #[test]
    fn bl2769_six_top_level_items_in_order() {
        let items = &DesktopMenuItem::ALL;
        // BL5593 (newer): "Open Terminal Here" joins the menu as the seventh and last row
        assert_eq!(items.len(), 7, "BL2769/BL5593: must have 7 top-level items");
        assert_eq!(items[0], DesktopMenuItem::NewFolder);
        assert_eq!(items[1], DesktopMenuItem::NewTextFile);
        assert_eq!(items[2], DesktopMenuItem::Paste);
        assert_eq!(items[3], DesktopMenuItem::ChangeWallpaper);
        assert_eq!(items[4], DesktopMenuItem::DisplaySettings);
        assert_eq!(items[5], DesktopMenuItem::SortBy);
        assert_eq!(items[6], DesktopMenuItem::OpenTerminalHere);
    }

    #[test]
    fn bl2769_paste_disabled_when_clipboard_empty() {
        assert!(!DesktopMenuItem::Paste.enabled(true), "BL2769: Paste must be disabled when clipboard empty");
        assert!(DesktopMenuItem::Paste.enabled(false), "BL2769: Paste must be enabled when clipboard has content");
        // Other items always enabled.
        assert!(DesktopMenuItem::NewFolder.enabled(true));
        assert!(DesktopMenuItem::SortBy.enabled(true));
    }

    #[test]
    fn bl2769_labels_match_spec() {
        assert_eq!(DesktopMenuItem::NewFolder.label(), "New Folder");
        assert_eq!(DesktopMenuItem::NewTextFile.label(), "New Text File");
        assert_eq!(DesktopMenuItem::Paste.label(), "Paste");
        assert_eq!(DesktopMenuItem::ChangeWallpaper.label(), "Change Wallpaper…");
        assert_eq!(DesktopMenuItem::DisplaySettings.label(), "Display Settings");
        assert_eq!(DesktopMenuItem::SortBy.label(), "Sort By ▸");
    }

    #[test]
    fn bl2769_sort_by_has_four_options() {
        assert_eq!(SortBy::ALL.len(), 4, "BL2769: Sort By must have 4 options");
        assert_eq!(SortBy::ALL[0], SortBy::Name);
        assert_eq!(SortBy::ALL[1], SortBy::Size);
        assert_eq!(SortBy::ALL[2], SortBy::DateModified);
        assert_eq!(SortBy::ALL[3], SortBy::Type);
    }

    #[test]
    fn bl2769_sort_labels_are_human_readable() {
        assert_eq!(SortBy::Name.label(), "Name");
        assert_eq!(SortBy::Size.label(), "Size");
        assert_eq!(SortBy::DateModified.label(), "Date Modified");
        assert_eq!(SortBy::Type.label(), "Type");
    }

    #[test]
    fn bl2769_menu_height_accounts_for_rows_and_padding() {
        let menu = DesktopMenu::open(0, 0, SortBy::Name);
        let expected = MENU_PADDING * 2 + 7 * ROW_HEIGHT;
        assert_eq!(menu.menu_height(), expected, "BL2769/BL5593: menu height = 2*padding + 7*row_height");
    }

    #[test]
    fn bl2769_menu_rect_clamps_to_output_bounds() {
        let menu = DesktopMenu::open(1800, 900, SortBy::Name);
        let rect = menu.menu_rect(1920, 1080);
        assert!(rect.x + rect.width as i32 <= 1920, "BL2769: menu must not exceed output width");
        assert!(rect.y + rect.height as i32 <= 1080, "BL2769: menu must not exceed output height");
    }

    #[test]
    fn bl2769_select_down_wraps_around() {
        let mut menu = DesktopMenu::open(0, 0, SortBy::Name);
        assert_eq!(menu.selected, 0);
        // BL5593 (newer): seven rows, the last is Open Terminal Here
        for _ in 0..6 { menu.select_down(); }
        assert_eq!(menu.selected, 6, "BL2769/BL5593: after 6 downs, at last item");
        menu.select_down();
        assert_eq!(menu.selected, 0, "BL2769: down from last wraps to first");
    }

    #[test]
    fn bl2769_select_up_wraps_around() {
        let mut menu = DesktopMenu::open(0, 0, SortBy::Name);
        menu.select_up();
        assert_eq!(menu.selected, 6, "BL2769/BL5593: up from first wraps to last (seven rows)");
    }

    #[test]
    fn bl2769_activate_sort_opens_submenu() {
        let mut menu = DesktopMenu::open(0, 0, SortBy::Name);
        menu.selected = 5; // Sort By row
        let action = menu.activate(true);
        assert!(action.is_none(), "BL2769: activating Sort By opens submenu, returns None");
        assert!(menu.sort_submenu_open, "BL2769: sort submenu must be open");
    }

    #[test]
    fn bl2769_activate_sort_submenu_sets_sort_and_closes() {
        let mut menu = DesktopMenu::open(0, 0, SortBy::Name);
        menu.selected = 5;
        menu.activate(true); // open submenu
        assert!(menu.sort_submenu_open);
        menu.sort_selected = 2; // Date Modified
        let action = menu.activate(true);
        assert_eq!(action, Some(DesktopAction::SetSortBy(SortBy::DateModified)));
        assert!(!menu.sort_submenu_open, "BL2769: submenu must close after selection");
        assert_eq!(menu.sort_by, SortBy::DateModified);
    }

    #[test]
    fn bl2769_escape_closes_submenu_first_then_menu() {
        let mut menu = DesktopMenu::open(0, 0, SortBy::Name);
        menu.selected = 5;
        menu.activate(true); // open submenu
        assert!(menu.sort_submenu_open);
        assert!(menu.escape(), "BL2769: first Escape closes submenu, returns true");
        assert!(!menu.sort_submenu_open);
        assert!(!menu.escape(), "BL2769: second Escape signals menu close, returns false");
    }

    #[test]
    fn bl2769_activate_paste_returns_none_when_clipboard_empty() {
        let mut menu = DesktopMenu::open(0, 0, SortBy::Name);
        menu.selected = 2; // Paste row
        let action = menu.activate(true);
        assert!(action.is_none(), "BL2769: Paste must not activate when clipboard empty");
    }

    #[test]
    fn bl2769_activate_paste_works_when_clipboard_has_content() {
        let mut menu = DesktopMenu::open(0, 0, SortBy::Name);
        menu.selected = 2; // Paste row
        let action = menu.activate(false);
        assert_eq!(action, Some(DesktopAction::Paste), "BL2769: Paste must activate when clipboard has content");
    }

    #[test]
    fn bl2769_sort_submenu_navigation_is_independent() {
        let mut menu = DesktopMenu::open(0, 0, SortBy::Name);
        menu.selected = 5;
        menu.activate(true); // open submenu
        // Navigate submenu independently.
        menu.select_down();
        assert_eq!(menu.sort_selected, 1, "BL2769: submenu down moves sort selection");
        assert_eq!(menu.selected, 5, "BL2769: main menu selection unchanged while submenu open");
        menu.select_up();
        assert_eq!(menu.sort_selected, 0, "BL2769: submenu up moves sort selection back");
    }
}
// ---------------------------------------------------------------------------
// BL2770: Change Wallpaper context menu → Settings panel navigation test
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2770_tests {
    use super::*;

    #[test]
    fn bl2770_change_wallpaper_action_produces_wallpaper_panel_env() {
        let action = DesktopAction::ChangeWallpaper;
        assert_eq!(
            action.settings_panel_env(),
            Some("wallpaper"),
            "BL2770: ChangeWallpaper must produce SANKASI_SETTINGS_PANEL=wallpaper"
        );
    }

    #[test]
    fn bl2770_display_settings_action_produces_displays_panel_env() {
        let action = DesktopAction::DisplaySettings;
        assert_eq!(
            action.settings_panel_env(),
            Some("displays"),
            "BL2770: DisplaySettings must produce SANKASI_SETTINGS_PANEL=displays"
        );
    }

    #[test]
    fn bl2770_non_settings_actions_return_none() {
        assert_eq!(DesktopAction::NewFolder.settings_panel_env(), None);
        assert_eq!(DesktopAction::NewTextFile.settings_panel_env(), None);
        assert_eq!(DesktopAction::Paste.settings_panel_env(), None);
        assert_eq!(DesktopAction::SetSortBy(SortBy::Name).settings_panel_env(), None);
    }

    #[test]
    fn bl2770_activate_change_wallpaper_returns_correct_action() {
        let mut menu = DesktopMenu::open(100, 200, SortBy::Name);
        // Select the ChangeWallpaper row (index 3)
        menu.selected = 3;
        let action = menu.activate(true);
        assert_eq!(
            action,
            Some(DesktopAction::ChangeWallpaper),
            "BL2770: activating row 3 must return ChangeWallpaper action"
        );
        // Verify the action produces the correct env var
        assert_eq!(
            action.unwrap().settings_panel_env(),
            Some("wallpaper"),
            "BL2770: activated ChangeWallpaper must navigate to wallpaper pane"
        );
    }

    #[test]
    fn bl2770_context_menu_change_wallpaper_label_matches_spec() {
        assert_eq!(
            DesktopMenuItem::ChangeWallpaper.label(),
            "Change Wallpaper…",
            "BL2770: label must include ellipsis per spec"
        );
    }

    #[test]
    fn bl2770_change_wallpaper_always_enabled() {
        assert!(
            DesktopMenuItem::ChangeWallpaper.enabled(true),
            "BL2770: ChangeWallpaper must be enabled regardless of clipboard state"
        );
        assert!(
            DesktopMenuItem::ChangeWallpaper.enabled(false),
            "BL2770: ChangeWallpaper must be enabled regardless of clipboard state"
        );
    }
}
