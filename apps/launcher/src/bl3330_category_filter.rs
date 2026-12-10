//! BL3330: Launcher category filter pills.
//!
//! Horizontal row below search when query empty; categories include All,
//! Development, Graphics, Office, System, Utilities; selected pill uses
//! accent fill; filtering instant (80 ms) per look-and-feel.md §9.
//! Categories derived from .desktop Categories field.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Filter change animation: instant 80 ms per look-and-feel.md §9.
pub const FILTER_ANIMATION_MS: u64 = 80;

// ---------------------------------------------------------------------------
// Constants — typography / colour
// ---------------------------------------------------------------------------

/// Pill label font role: caption-regular 12/16 per look-and-feel.md §5.
pub const PILL_FONT_SIZE: f32 = 12.0;

/// Pill label line-height.
pub const PILL_LINE_HEIGHT: f32 = 16.0;

/// Selected pill fill colour token.
pub const SELECTED_PILL_COLOUR_TOKEN: &str = "accent";

/// Unselected pill text colour token.
pub const UNSELECTED_PILL_COLOUR_TOKEN: &str = "text_secondary";

/// Pill horizontal padding in logical pixels.
pub const PILL_PADDING_X: i32 = 12;

/// Pill vertical padding in logical pixels.
pub const PILL_PADDING_Y: i32 = 6;

/// Gap between pills in logical pixels.
pub const PILL_GAP: i32 = 8;

// ---------------------------------------------------------------------------
// Category enum
// ---------------------------------------------------------------------------

/// The six launcher categories derived from .desktop Categories field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    All,
    Development,
    Graphics,
    Office,
    System,
    Utilities,
}

impl Category {
    /// All categories in display order.
    pub const ALL: [Category; 6] = [
        Category::All,
        Category::Development,
        Category::Graphics,
        Category::Office,
        Category::System,
        Category::Utilities,
    ];

    /// Human-readable label for the pill.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Development => "Development",
            Self::Graphics => "Graphics",
            Self::Office => "Office",
            Self::System => "System",
            Self::Utilities => "Utilities",
        }
    }

    /// Navigate to the next category (wraps).
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Development,
            Self::Development => Self::Graphics,
            Self::Graphics => Self::Office,
            Self::Office => Self::System,
            Self::System => Self::Utilities,
            Self::Utilities => Self::All,
        }
    }

    /// Navigate to the previous category (wraps).
    pub fn prev(self) -> Self {
        match self {
            Self::All => Self::Utilities,
            Self::Development => Self::All,
            Self::Graphics => Self::Development,
            Self::Office => Self::Graphics,
            Self::System => Self::Office,
            Self::Utilities => Self::System,
        }
    }

    /// Index into ALL array.
    pub fn index(self) -> usize {
        match self {
            Self::All => 0,
            Self::Development => 1,
            Self::Graphics => 2,
            Self::Office => 3,
            Self::System => 4,
            Self::Utilities => 5,
        }
    }

    /// Whether an app's .desktop Categories field matches this filter.
    /// `All` matches everything. Otherwise checks if the categories string
    /// contains the category name as a semicolon-delimited entry.
    pub fn matches_app(self, desktop_categories: &str) -> bool {
        if self == Self::All {
            return true;
        }
        let needle = match self {
            Self::All => return true,
            Self::Development => "Development",
            Self::Graphics => "Graphics",
            Self::Office => "Office",
            Self::System => "System",
            Self::Utilities => "Utility", // .desktop uses "Utility" singular
        };
        // .desktop Categories is semicolon-separated: "Development;IDE;"
        desktop_categories
            .split(';')
            .any(|c| c.trim().eq_ignore_ascii_case(needle))
    }
}

impl Default for Category {
    fn default() -> Self {
        Self::All
    }
}

// ---------------------------------------------------------------------------
// Category filter controller
// ---------------------------------------------------------------------------

/// Manages category filter state and animation timing.
#[derive(Clone, Debug)]
pub struct CategoryFilterController {
    /// Currently selected category.
    pub selected: Category,
    /// When the filter last changed (for animation).
    pub filter_changed_at: Option<Instant>,
}

impl CategoryFilterController {
    pub fn new() -> Self {
        Self {
            selected: Category::default(),
            filter_changed_at: None,
        }
    }

    /// Select a category. Returns true if the selection actually changed.
    pub fn select(&mut self, cat: Category, now: Instant) -> bool {
        if self.selected == cat {
            return false;
        }
        self.selected = cat;
        self.filter_changed_at = Some(now);
        true
    }

    /// Move to the next category (right arrow).
    pub fn next(&mut self, now: Instant) -> bool {
        self.select(self.selected.next(), now)
    }

    /// Move to the previous category (left arrow).
    pub fn prev(&mut self, now: Instant) -> bool {
        self.select(self.selected.prev(), now)
    }

    /// Whether the filter animation is active.
    pub fn filter_animation_active(&self, now: Instant) -> bool {
        self.filter_changed_at
            .map(|t| now.duration_since(t).as_millis() as u64 <= FILTER_ANIMATION_MS)
            .unwrap_or(false)
    }

    /// Filter a list of apps by the current category. Each app is represented
    /// as `(name, desktop_categories)` where desktop_categories is the raw
    /// Categories= value from the .desktop file.
    pub fn filter_apps<'a>(&self, apps: &'a [(&'a str, &'a str)]) -> Vec<&'a (&'a str, &'a str)> {
        apps.iter()
            .filter(|(_, cats)| self.selected.matches_app(cats))
            .collect()
    }
}

impl Default for CategoryFilterController {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3330_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3330_filter_animation_is_instant_80ms() {
        assert_eq!(
            FILTER_ANIMATION_MS, 80,
            "BL3330: filter must use instant (80 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3330_pill_font_is_caption_12_16() {
        assert_eq!(PILL_FONT_SIZE, 12.0);
        assert_eq!(PILL_LINE_HEIGHT, 16.0);
    }

    #[test]
    fn bl3330_selected_pill_colour_is_accent() {
        assert_eq!(SELECTED_PILL_COLOUR_TOKEN, "accent");
    }

    #[test]
    fn bl3330_unselected_pill_colour_is_text_secondary() {
        assert_eq!(UNSELECTED_PILL_COLOUR_TOKEN, "text_secondary");
    }

    // -- Category labels --------------------------------------------------

    #[test]
    fn bl3330_six_categories_exist() {
        assert_eq!(Category::ALL.len(), 6, "BL3330: must have exactly 6 category pills");
    }

    #[test]
    fn bl3330_category_labels() {
        assert_eq!(Category::All.label(), "All");
        assert_eq!(Category::Development.label(), "Development");
        assert_eq!(Category::Graphics.label(), "Graphics");
        assert_eq!(Category::Office.label(), "Office");
        assert_eq!(Category::System.label(), "System");
        assert_eq!(Category::Utilities.label(), "Utilities");
    }

    // -- Category navigation ----------------------------------------------

    #[test]
    fn bl3330_next_wraps() {
        let mut c = Category::All;
        c = c.next();
        assert_eq!(c, Category::Development);
        c = c.next();
        assert_eq!(c, Category::Graphics);
        c = c.next();
        assert_eq!(c, Category::Office);
        c = c.next();
        assert_eq!(c, Category::System);
        c = c.next();
        assert_eq!(c, Category::Utilities);
        c = c.next();
        assert_eq!(c, Category::All, "BL3330: next must wrap back to All");
    }

    #[test]
    fn bl3330_prev_wraps() {
        let mut c = Category::All;
        c = c.prev();
        assert_eq!(c, Category::Utilities);
        c = c.prev();
        assert_eq!(c, Category::System);
        c = c.prev();
        assert_eq!(c, Category::Office);
        c = c.prev();
        assert_eq!(c, Category::Graphics);
        c = c.prev();
        assert_eq!(c, Category::Development);
        c = c.prev();
        assert_eq!(c, Category::All, "BL3330: prev must wrap back to All");
    }

    #[test]
    fn bl3330_index_matches_all_order() {
        for (i, cat) in Category::ALL.iter().enumerate() {
            assert_eq!(cat.index(), i);
        }
    }

    // -- Category matching ------------------------------------------------

    #[test]
    fn bl3330_all_matches_everything() {
        assert!(Category::All.matches_app(""));
        assert!(Category::All.matches_app("Development;IDE;"));
        assert!(Category::All.matches_app("Graphics;RasterGraphics;"));
    }

    #[test]
    fn bl3330_development_matches_desktop_categories() {
        assert!(Category::Development.matches_app("Development;IDE;"));
        assert!(Category::Development.matches_app("Development"));
        assert!(!Category::Development.matches_app("Graphics;RasterGraphics;"));
        assert!(!Category::Development.matches_app(""));
    }

    #[test]
    fn bl3330_graphics_matches_desktop_categories() {
        assert!(Category::Graphics.matches_app("Graphics;RasterGraphics;"));
        assert!(Category::Graphics.matches_app("Graphics"));
        assert!(!Category::Graphics.matches_app("Development;IDE;"));
    }

    #[test]
    fn bl3330_office_matches_desktop_categories() {
        assert!(Category::Office.matches_app("Office;Spreadsheet;"));
        assert!(Category::Office.matches_app("Office"));
        assert!(!Category::Office.matches_app("System;Monitor;"));
    }

    #[test]
    fn bl3330_system_matches_desktop_categories() {
        assert!(Category::System.matches_app("System;Monitor;"));
        assert!(Category::System.matches_app("System"));
        assert!(!Category::System.matches_app("Office;WordProcessor;"));
    }

    #[test]
    fn bl3330_utilities_matches_utility_singular() {
        // .desktop spec uses "Utility" singular
        assert!(Category::Utilities.matches_app("Utility;TerminalEmulator;"));
        assert!(Category::Utilities.matches_app("Utility"));
        assert!(!Category::Utilities.matches_app("System;Monitor;"));
    }

    #[test]
    fn bl3330_matching_is_case_insensitive() {
        assert!(Category::Development.matches_app("development;ide;"));
        assert!(Category::Graphics.matches_app("GRAPHICS;"));
    }

    // -- Controller -------------------------------------------------------

    #[test]
    fn bl3330_controller_default_is_all() {
        let ctrl = CategoryFilterController::new();
        assert_eq!(ctrl.selected, Category::All);
        assert!(ctrl.filter_changed_at.is_none());
    }

    #[test]
    fn bl3330_controller_select_changes_category() {
        let mut ctrl = CategoryFilterController::new();
        let t0 = Instant::now();
        assert!(ctrl.select(Category::Graphics, t0));
        assert_eq!(ctrl.selected, Category::Graphics);
        assert_eq!(ctrl.filter_changed_at, Some(t0));
    }

    #[test]
    fn bl3330_controller_select_same_returns_false() {
        let mut ctrl = CategoryFilterController::new();
        assert!(!ctrl.select(Category::All, Instant::now()));
    }

    #[test]
    fn bl3330_controller_next_prev() {
        let mut ctrl = CategoryFilterController::new();
        let t0 = Instant::now();
        ctrl.next(t0);
        assert_eq!(ctrl.selected, Category::Development);
        ctrl.next(t0 + Duration::from_millis(10));
        assert_eq!(ctrl.selected, Category::Graphics);
        ctrl.prev(t0 + Duration::from_millis(20));
        assert_eq!(ctrl.selected, Category::Development);
    }

    // -- Animation timing -------------------------------------------------

    #[test]
    fn bl3330_filter_animation_active_within_duration() {
        let mut ctrl = CategoryFilterController::new();
        let t0 = Instant::now();
        ctrl.select(Category::Graphics, t0);

        assert!(ctrl.filter_animation_active(t0));
        assert!(ctrl.filter_animation_active(t0 + Duration::from_millis(79)));
        assert!(!ctrl.filter_animation_active(t0 + Duration::from_millis(81)));
    }

    #[test]
    fn bl3330_no_animation_before_filter_change() {
        let ctrl = CategoryFilterController::new();
        assert!(!ctrl.filter_animation_active(Instant::now()));
    }

    // -- Filtering apps ---------------------------------------------------

    #[test]
    fn bl3330_filter_apps_by_graphics() {
        let apps = vec![
            ("GIMP", "Graphics;RasterGraphics;"),
            ("VS Code", "Development;IDE;"),
            ("LibreOffice", "Office;WordProcessor;"),
            ("Inkscape", "Graphics;VectorGraphics;"),
            ("htop", "System;Monitor;"),
        ];
        let mut ctrl = CategoryFilterController::new();
        ctrl.select(Category::Graphics, Instant::now());

        let filtered = ctrl.filter_apps(&apps);
        assert_eq!(filtered.len(), 2, "BL3330: Graphics filter must show only graphics apps");
        assert_eq!(filtered[0].0, "GIMP");
        assert_eq!(filtered[1].0, "Inkscape");
    }

    #[test]
    fn bl3330_filter_apps_all_shows_everything() {
        let apps = vec![
            ("GIMP", "Graphics;RasterGraphics;"),
            ("VS Code", "Development;IDE;"),
            ("LibreOffice", "Office;WordProcessor;"),
            ("htop", "System;Monitor;"),
            ("Terminal", "Utility;TerminalEmulator;"),
        ];
        let ctrl = CategoryFilterController::new(); // default = All

        let filtered = ctrl.filter_apps(&apps);
        assert_eq!(filtered.len(), 5, "BL3330: All filter must show every app");
    }

    #[test]
    fn bl3330_filter_apps_empty_category() {
        let apps = vec![
            ("GIMP", "Graphics;RasterGraphics;"),
            ("VS Code", "Development;IDE;"),
        ];
        let mut ctrl = CategoryFilterController::new();
        ctrl.select(Category::Office, Instant::now());

        let filtered = ctrl.filter_apps(&apps);
        assert!(filtered.is_empty(), "BL3330: Office filter with no office apps must return empty");
    }

    // -- Full workflow: open launcher, verify 6 pills ---------------------

    #[test]
    fn bl3330_full_workflow_six_pills_shown() {
        let ctrl = CategoryFilterController::new();
        assert_eq!(
            Category::ALL.len(),
            6,
            "BL3330: launcher must show exactly 6 category pills"
        );
        assert_eq!(ctrl.selected, Category::All, "default selection must be All");
    }

    // -- Full workflow: click Graphics, verify only graphics apps ---------

    #[test]
    fn bl3330_full_workflow_click_graphics_filters_correctly() {
        let apps = vec![
            ("GIMP", "Graphics;RasterGraphics;"),
            ("VS Code", "Development;IDE;"),
            ("LibreOffice Writer", "Office;WordProcessor;"),
            ("Inkscape", "Graphics;VectorGraphics;"),
            ("System Monitor", "System;Monitor;"),
            ("Terminal", "Utility;TerminalEmulator;"),
            ("Blender", "Graphics;3DGraphics;"),
        ];
        let mut ctrl = CategoryFilterController::new();
        let t0 = Instant::now();

        // Click Graphics pill.
        ctrl.select(Category::Graphics, t0);
        assert_eq!(ctrl.selected, Category::Graphics);

        // Verify only graphics apps displayed.
        let filtered = ctrl.filter_apps(&apps);
        assert_eq!(filtered.len(), 3);
        for (_, cats) in &filtered {
            assert!(
                Category::Graphics.matches_app(cats),
                "BL3330: filtered app must match Graphics category"
            );
        }

        // Verify filter animation is active.
        assert!(ctrl.filter_animation_active(t0));
        assert!(!ctrl.filter_animation_active(t0 + Duration::from_millis(81)));
    }

    // -- Full workflow: click All, verify full list restored --------------

    #[test]
    fn bl3330_full_workflow_click_all_restores_full_list() {
        let apps = vec![
            ("GIMP", "Graphics;RasterGraphics;"),
            ("VS Code", "Development;IDE;"),
            ("LibreOffice", "Office;WordProcessor;"),
            ("htop", "System;Monitor;"),
            ("Terminal", "Utility;TerminalEmulator;"),
        ];
        let mut ctrl = CategoryFilterController::new();
        let t0 = Instant::now();

        // First filter to Graphics.
        ctrl.select(Category::Graphics, t0);
        assert_eq!(ctrl.filter_apps(&apps).len(), 1);

        // Click All → full list restored.
        ctrl.select(Category::All, t0 + Duration::from_millis(100));
        let all_filtered = ctrl.filter_apps(&apps);
        assert_eq!(
            all_filtered.len(),
            apps.len(),
            "BL3330: clicking All must restore full app list"
        );
    }

    // -- Full workflow: keyboard navigation through pills -----------------

    #[test]
    fn bl3330_full_workflow_keyboard_navigation() {
        let mut ctrl = CategoryFilterController::new();
        let t0 = Instant::now();

        // Right arrow through all categories.
        ctrl.next(t0);
        assert_eq!(ctrl.selected, Category::Development);
        ctrl.next(t0 + Duration::from_millis(50));
        assert_eq!(ctrl.selected, Category::Graphics);
        ctrl.next(t0 + Duration::from_millis(100));
        assert_eq!(ctrl.selected, Category::Office);
        ctrl.next(t0 + Duration::from_millis(150));
        assert_eq!(ctrl.selected, Category::System);
        ctrl.next(t0 + Duration::from_millis(200));
        assert_eq!(ctrl.selected, Category::Utilities);

        // Wrap back to All.
        ctrl.next(t0 + Duration::from_millis(250));
        assert_eq!(ctrl.selected, Category::All);
    }
}