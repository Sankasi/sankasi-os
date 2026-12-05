//! BL3277: Hebrew locale (he_IL) — RTL shell mirroring, DD/MM/YYYY date format,
//! calendar week starting on Sunday.
//!
//! Hebrew shares the RTL infrastructure with Arabic (`layout_direction.rs`);
//! this module adds locale-specific overrides: date order, first-day-of-week,
//! month/day names in Hebrew, and launcher dock placement. Motion uses `base`
//! 220 ms per look-and-feel.md §9, identical to Arabic.

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Hebrew locale identifier.
pub const HEBREW_LOCALE: &str = "he_IL";

/// Date order for Hebrew: day-month-year (DD/MM/YYYY).
/// Matches `Region::order = 0` convention.
pub const DATE_ORDER_DMY: u8 = 0;

/// Date separator used in Hebrew numeric dates.
pub const DATE_SEPARATOR: &str = "/";

/// First day of the week for Hebrew locale: Sunday (0).
pub const FIRST_DAY_OF_WEEK: u8 = 0;

/// Motion duration for Hebrew locale transitions: base 220 ms per look-and-feel.md §9.
pub const MOTION_BASE_MS: u64 = 220;

/// Launcher dock position in RTL: right side of the screen.
pub const DOCK_POSITION_RTL: &str = "right";

/// Hebrew month names (Tishrei through Elul, civil calendar order for display).
pub const HEBREW_MONTHS: [&str; 12] = [
    "ינואר", "פברואר", "מרץ", "אפריל", "מאי", "יוני",
    "יולי", "אוגוסט", "ספטמבר", "אוקטובר", "נובמבר", "דצמבר",
];

/// Hebrew day names starting from Sunday.
pub const HEBREW_DAYS: [&str; 7] = [
    "ראשון", "שני", "שלישי", "רביעי", "חמישי", "שישי", "שבת",
];

/// Calendar week header abbreviations starting from Sunday.
pub const HEBREW_WEEK_HEADERS: [&str; 7] = [
    "א׳", "ב׳", "ג׳", "ד׳", "ה׳", "ו׳", "ש׳",
];

// ---------------------------------------------------------------------------
// Locale configuration
// ---------------------------------------------------------------------------

/// Hebrew locale configuration with all locale-specific overrides.
#[derive(Clone, Debug, PartialEq)]
pub struct HebrewLocaleConfig {
    /// Locale identifier (always "he_IL").
    pub locale: String,
    /// Whether RTL layout is active (always true for Hebrew).
    pub rtl: bool,
    /// Date order: 0 = D/M/Y.
    pub date_order: u8,
    /// Date separator.
    pub date_separator: String,
    /// First day of week: 0 = Sunday.
    pub first_day: u8,
    /// Launcher dock position.
    pub dock_position: String,
}

impl HebrewLocaleConfig {
    /// Create the standard Hebrew locale configuration.
    pub fn new() -> Self {
        Self {
            locale: HEBREW_LOCALE.to_string(),
            rtl: true,
            date_order: DATE_ORDER_DMY,
            date_separator: DATE_SEPARATOR.to_string(),
            first_day: FIRST_DAY_OF_WEEK,
            dock_position: DOCK_POSITION_RTL.to_string(),
        }
    }

    /// Format a date as DD/MM/YYYY.
    pub fn format_date(&self, day: u32, month: u32, year: i32) -> String {
        format!("{:02}{}{:02}{}{}", day, self.date_separator, month, self.date_separator, year)
    }

    /// Get the week header starting from the configured first day.
    pub fn week_headers(&self) -> [&'static str; 7] {
        HEBREW_WEEK_HEADERS
    }

    /// Get the day name for a weekday index (0 = Sunday).
    pub fn day_name(&self, weekday: usize) -> &'static str {
        HEBREW_DAYS[weekday % 7]
    }

    /// Get the month name for a month index (1-based).
    pub fn month_name(&self, month: usize) -> &'static str {
        if month >= 1 && month <= 12 {
            HEBREW_MONTHS[month - 1]
        } else {
            HEBREW_MONTHS[0]
        }
    }
}

impl Default for HebrewLocaleConfig {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Integration with existing RTL infrastructure
// ---------------------------------------------------------------------------

/// Check whether a locale string is Hebrew.
pub fn is_hebrew_locale(locale: &str) -> bool {
    let lang = locale
        .split(&['_', '-', '.'][..])
        .next()
        .unwrap_or("")
        .to_lowercase();
    lang == "he"
}

/// Verify that Hebrew locale produces RTL direction via the shared infrastructure.
pub fn hebrew_is_rtl() -> bool {
    super::layout_direction::direction_for_locale(HEBREW_LOCALE).is_rtl()
}

/// Verify that the dock should be on the right for Hebrew locale.
pub fn dock_on_right_for_hebrew() -> bool {
    is_hebrew_locale(HEBREW_LOCALE) && hebrew_is_rtl()
}

// ---------------------------------------------------------------------------
// BL3277 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3277_tests {
    use super::*;

    // -- Constants ----------------------------------------------------------

    #[test]
    fn bl3277_hebrew_locale_identifier() {
        assert_eq!(HEBREW_LOCALE, "he_IL");
    }

    #[test]
    fn bl3277_date_order_is_dmy() {
        assert_eq!(DATE_ORDER_DMY, 0, "BL3277: Hebrew must use DD/MM/YYYY order");
    }

    #[test]
    fn bl3277_first_day_is_sunday() {
        assert_eq!(FIRST_DAY_OF_WEEK, 0, "BL3277: Hebrew week must start on Sunday");
    }

    #[test]
    fn bl3277_motion_is_base_220ms() {
        assert_eq!(
            MOTION_BASE_MS, 220,
            "BL3277: Hebrew motion must use base (220 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3277_dock_position_is_right() {
        assert_eq!(DOCK_POSITION_RTL, "right");
    }

    #[test]
    fn bl3277_date_separator_is_slash() {
        assert_eq!(DATE_SEPARATOR, "/");
    }

    // -- RTL detection via shared infrastructure ----------------------------

    #[test]
    fn bl3277_hebrew_detected_as_rtl() {
        assert!(
            hebrew_is_rtl(),
            "BL3277: he_IL must be detected as RTL by shared layout_direction"
        );
    }

    #[test]
    fn bl3277_is_hebrew_locale_true_for_he_il() {
        assert!(is_hebrew_locale("he_IL"));
        assert!(is_hebrew_locale("he"));
        assert!(is_hebrew_locale("he-IL.UTF-8"));
    }

    #[test]
    fn bl3277_is_hebrew_locale_false_for_others() {
        assert!(!is_hebrew_locale("ar_SA"));
        assert!(!is_hebrew_locale("en_US"));
        assert!(!is_hebrew_locale(""));
    }

    #[test]
    fn bl3277_dock_on_right_for_hebrew() {
        assert!(
            dock_on_right_for_hebrew(),
            "BL3277: launcher dock must be on right for Hebrew locale"
        );
    }

    // -- Date formatting ----------------------------------------------------

    #[test]
    fn bl3277_date_format_dd_mm_yyyy() {
        let cfg = HebrewLocaleConfig::new();
        assert_eq!(cfg.format_date(28, 11, 2026), "28/11/2026");
    }

    #[test]
    fn bl3277_date_format_pads_single_digits() {
        let cfg = HebrewLocaleConfig::new();
        assert_eq!(cfg.format_date(1, 1, 2026), "01/01/2026");
        assert_eq!(cfg.format_date(5, 3, 2000), "05/03/2000");
    }

    #[test]
    fn bl3277_date_format_end_of_year() {
        let cfg = HebrewLocaleConfig::new();
        assert_eq!(cfg.format_date(31, 12, 2026), "31/12/2026");
    }

    // -- Week headers start on Sunday ---------------------------------------

    #[test]
    fn bl3277_week_header_starts_sunday() {
        let cfg = HebrewLocaleConfig::new();
        let headers = cfg.week_headers();
        assert_eq!(headers[0], "א׳", "BL3277: first column must be Sunday (א׳)");
    }

    #[test]
    fn bl3277_week_header_has_seven_days() {
        let cfg = HebrewLocaleConfig::new();
        assert_eq!(cfg.week_headers().len(), 7);
    }

    #[test]
    fn bl3277_week_header_ends_shabbat() {
        let cfg = HebrewLocaleConfig::new();
        let headers = cfg.week_headers();
        assert_eq!(headers[6], "ש׳", "BL3277: last column must be Shabbat (ש׳)");
    }

    // -- Day and month names ------------------------------------------------

    #[test]
    fn bl3277_day_name_sunday() {
        let cfg = HebrewLocaleConfig::new();
        assert_eq!(cfg.day_name(0), "ראשון");
    }

    #[test]
    fn bl3277_day_name_shabbat() {
        let cfg = HebrewLocaleConfig::new();
        assert_eq!(cfg.day_name(6), "שבת");
    }

    #[test]
    fn bl3277_month_name_january() {
        let cfg = HebrewLocaleConfig::new();
        assert_eq!(cfg.month_name(1), "ינואר");
    }

    #[test]
    fn bl3277_month_name_december() {
        let cfg = HebrewLocaleConfig::new();
        assert_eq!(cfg.month_name(12), "דצמבר");
    }

    #[test]
    fn bl3277_all_months_present() {
        assert_eq!(HEBREW_MONTHS.len(), 12);
    }

    #[test]
    fn bl3277_all_days_present() {
        assert_eq!(HEBREW_DAYS.len(), 7);
    }

    // -- Config defaults ----------------------------------------------------

    #[test]
    fn bl3277_config_defaults_to_hebrew() {
        let cfg = HebrewLocaleConfig::default();
        assert_eq!(cfg.locale, "he_IL");
        assert!(cfg.rtl);
        assert_eq!(cfg.date_order, 0);
        assert_eq!(cfg.first_day, 0);
        assert_eq!(cfg.dock_position, "right");
    }

    // -- Shared RTL mirroring behaviour -------------------------------------

    #[test]
    fn bl3277_mirror_x_works_for_hebrew() {
        use super::super::layout_direction::{set_layout_direction, mirror_x, LayoutDirection};
        set_layout_direction(LayoutDirection::Rtl);
        assert_eq!(mirror_x(0, 1920), 1920, "BL3277: x=0 must mirror to right edge in RTL");
        assert_eq!(mirror_x(100, 1920), 1820);
        set_layout_direction(LayoutDirection::Ltr);
    }

    #[test]
    fn bl3277_hebrew_shares_arabic_rtl_infrastructure() {
        use super::super::layout_direction::direction_for_locale;
        let arabic = direction_for_locale("ar_SA");
        let hebrew = direction_for_locale("he_IL");
        assert_eq!(
            arabic, hebrew,
            "BL3277: Hebrew must share identical RTL direction with Arabic"
        );
    }

    // -- Full workflow: switch to he_IL, verify all properties ---------------

    #[test]
    fn bl3277_full_hebrew_locale_verification() {
        let cfg = HebrewLocaleConfig::new();

        // 1. RTL active
        assert!(cfg.rtl, "BL3277: RTL must be active for he_IL");

        // 2. Week starts Sunday
        assert_eq!(cfg.first_day, 0, "BL3277: week must start on Sunday");
        assert_eq!(cfg.week_headers()[0], "א׳");

        // 3. Date format DD/MM/YYYY
        assert_eq!(cfg.format_date(15, 6, 2026), "15/06/2026");

        // 4. Dock on right
        assert_eq!(cfg.dock_position, "right");

        // 5. Motion at base 220 ms
        assert_eq!(MOTION_BASE_MS, 220);
    }
}