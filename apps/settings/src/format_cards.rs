//! BL2733: Date & Time Format preview cards for the Language & Region pane.
//!
//! Four-card grid (2×2) showing live previews of date format, time format,
//! number grouping, and currency symbol position. Selections write to
//! LC_TIME/LC_NUMERIC categories in locale config. Preview uses current
//! system time and sample values.
//!
//! Design decision: four-card grid layout (2×2) with 120 × 80 px cards
//! per settings-host.md §8.
//!
//! This module is in the lib crate and cannot depend on binary-only modules
//! (tenv, desktop_config, system_info). It embeds its own lightweight
//! region/sample types; the binary's `region.rs` has the full implementation.

/// Card width in logical pixels.
pub const CARD_W: u32 = 120;
/// Card height in logical pixels.
pub const CARD_H: u32 = 80;
/// Gap between cards in the grid (logical px).
pub const CARD_GAP: u32 = 8;
/// Number of columns in the grid.
pub const GRID_COLS: u32 = 2;
/// Number of rows in the grid.
pub const GRID_ROWS: u32 = 2;

/// Total grid width: 2 cards + 1 gap.
pub const GRID_W: u32 = CARD_W * GRID_COLS + CARD_GAP * (GRID_COLS - 1);
/// Total grid height: 2 cards + 1 gap.
pub const GRID_H: u32 = CARD_H * GRID_ROWS + CARD_GAP * (GRID_ROWS - 1);

/// A moment to preview: civil date, weekday (0 = Sunday) and time.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
}

impl Sample {
    /// Now (UTC is enough for a preview): days since 1970-01-01 turned into a civil date.
    pub fn now() -> Sample {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0) as i64;
        let days = secs.div_euclid(86400);
        let rem = secs.rem_euclid(86400);
        let z = days + 719468;
        let era = z.div_euclid(146097);
        let doe = z.rem_euclid(146097);
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        Sample {
            year,
            month,
            day,
            weekday: ((days + 4).rem_euclid(7)) as u32,
            hour: (rem / 3600) as u32,
            minute: ((rem % 3600) / 60) as u32,
        }
    }
}

/// Minimal region conventions needed for card previews.
#[derive(Debug, Clone)]
pub struct FormatRegion {
    pub id: &'static str,
    /// Date order: 0 = d/m/y, 1 = m/d/y, 2 = y-m-d.
    pub order: u8,
    pub sep: &'static str,
    pub decimal: &'static str,
    pub group: &'static str,
    pub currency: &'static str,
    pub currency_after: bool,
}

/// Built-in format regions matching the full region.rs REGIONS array.
pub const FORMAT_REGIONS: [FormatRegion; 6] = [
    FormatRegion { id: "en_US", order: 1, sep: "/", decimal: ".", group: ",", currency: "$", currency_after: false },
    FormatRegion { id: "en_GB", order: 0, sep: "/", decimal: ".", group: ",", currency: "\u{a3}", currency_after: false },
    FormatRegion { id: "en_AU", order: 0, sep: "/", decimal: ".", group: ",", currency: "$", currency_after: false },
    FormatRegion { id: "de_DE", order: 0, sep: ".", decimal: ",", group: ".", currency: "\u{20ac}", currency_after: true },
    FormatRegion { id: "fr_FR", order: 0, sep: "/", decimal: ",", group: "\u{202f}", currency: "\u{20ac}", currency_after: true },
    FormatRegion { id: "es_ES", order: 0, sep: "/", decimal: ",", group: ".", currency: "\u{20ac}", currency_after: true },
];

/// Look up a format region by id. Falls back to en_US.
pub fn format_region(id: &str) -> &'static FormatRegion {
    let id = id.split('.').next().unwrap_or(id);
    FORMAT_REGIONS.iter().find(|r| r.id == id).unwrap_or(&FORMAT_REGIONS[0])
}

/// The four format categories shown as preview cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatCard {
    /// Date format: DD/MM/YYYY vs MM/DD/YYYY vs YYYY-MM-DD.
    DateFormat,
    /// Time format: 12h vs 24h.
    TimeFormat,
    /// Number grouping: 1,234.56 vs 1 234,56 vs 1.234,56.
    NumberGrouping,
    /// Currency symbol position: $1,234.56 vs 1.234,56 €.
    CurrencyPosition,
}

/// All four cards in display order.
pub const CARDS: [FormatCard; 4] = [
    FormatCard::DateFormat,
    FormatCard::TimeFormat,
    FormatCard::NumberGrouping,
    FormatCard::CurrencyPosition,
];

impl FormatCard {
    /// Human-readable label for the card header.
    pub fn label(&self) -> &'static str {
        match self {
            FormatCard::DateFormat => "Date",
            FormatCard::TimeFormat => "Time",
            FormatCard::NumberGrouping => "Numbers",
            FormatCard::CurrencyPosition => "Currency",
        }
    }

    /// Live preview text for this card given a region and sample moment.
    pub fn preview(&self, r: &FormatRegion, s: Sample, hour24: bool) -> String {
        match self {
            FormatCard::DateFormat => short_date(r, s),
            FormatCard::TimeFormat => time_preview(s, hour24),
            FormatCard::NumberGrouping => number_preview(r),
            FormatCard::CurrencyPosition => currency_preview(r),
        }
    }

    /// Which locale category this card's selection writes to.
    pub fn locale_category(&self) -> LocaleCategory {
        match self {
            FormatCard::DateFormat | FormatCard::TimeFormat => LocaleCategory::LcTime,
            FormatCard::NumberGrouping => LocaleCategory::LcNumeric,
            FormatCard::CurrencyPosition => LocaleCategory::LcMonetary,
        }
    }
}

/// Short date only (no long form), for the compact card preview.
fn short_date(r: &FormatRegion, s: Sample) -> String {
    let (d, m, y) = (
        format!("{:02}", s.day),
        format!("{:02}", s.month),
        s.year.to_string(),
    );
    match r.order {
        1 => format!("{m}{0}{d}{0}{y}", r.sep),
        2 => format!("{y}-{m}-{d}"),
        _ => format!("{d}{0}{m}{0}{y}", r.sep),
    }
}

fn time_preview(s: Sample, hour24: bool) -> String {
    if hour24 {
        format!("{:02}:{:02}", s.hour, s.minute)
    } else {
        format!(
            "{}:{:02} {}",
            if s.hour.is_multiple_of(12) { 12 } else { s.hour % 12 },
            s.minute,
            if s.hour < 12 { "AM" } else { "PM" }
        )
    }
}

fn number_preview(r: &FormatRegion) -> String {
    format!("1{g}234{g}567{d}89", g = r.group, d = r.decimal)
}

fn currency_preview(r: &FormatRegion) -> String {
    let n = format!("1{g}234{d}56", g = r.group, d = r.decimal);
    if r.currency_after {
        format!("{n}\u{a0}{}", r.currency)
    } else {
        format!("{}{n}", r.currency)
    }
}

/// Locale category that a format card writes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocaleCategory {
    LcTime,
    LcNumeric,
    LcMonetary,
}

impl LocaleCategory {
    /// The environment variable / locale.conf key name.
    pub fn key(&self) -> &'static str {
        match self {
            LocaleCategory::LcTime => "LC_TIME",
            LocaleCategory::LcNumeric => "LC_NUMERIC",
            LocaleCategory::LcMonetary => "LC_MONETARY",
        }
    }
}

/// Compute the rect (x, y, w, h) for the i-th card in the 2×2 grid,
/// given a top-left origin (ox, oy).
pub fn card_rect(i: usize, ox: i32, oy: i32) -> (i32, i32, u32, u32) {
    let col = (i % GRID_COLS as usize) as u32;
    let row = (i / GRID_COLS as usize) as u32;
    let x = ox + (col * (CARD_W + CARD_GAP)) as i32;
    let y = oy + (row * (CARD_H + CARD_GAP)) as i32;
    (x, y, CARD_W, CARD_H)
}

/// Apply a card selection to a set of locale category values.
/// Returns updated (time, numeric, monetary) tuple.
pub fn apply_card_selection(
    time: &str,
    numeric: &str,
    monetary: &str,
    card: FormatCard,
    region_id: &str,
) -> (String, String, String) {
    let rid = region_id.to_string();
    match card.locale_category() {
        LocaleCategory::LcTime => (rid, numeric.to_string(), monetary.to_string()),
        LocaleCategory::LcNumeric => (time.to_string(), rid, monetary.to_string()),
        LocaleCategory::LcMonetary => (time.to_string(), numeric.to_string(), rid),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2733_tests {
    use super::*;

    const SAT: Sample = Sample {
        year: 2026,
        month: 11,
        day: 28,
        weekday: 6,
        hour: 15,
        minute: 4,
    };

    #[test]
    fn bl2733_card_dimensions_are_120x80() {
        assert_eq!(CARD_W, 120, "BL2733: card width must be 120 px");
        assert_eq!(CARD_H, 80, "BL2733: card height must be 80 px");
    }

    #[test]
    fn bl2733_grid_is_2x2_with_8px_gap() {
        assert_eq!(GRID_COLS, 2, "BL2733: grid must have 2 columns");
        assert_eq!(GRID_ROWS, 2, "BL2733: grid must have 2 rows");
        assert_eq!(CARD_GAP, 8, "BL2733: card gap must be 8 px");
        // Grid total: 2*120 + 8 = 248 wide, 2*80 + 8 = 168 tall.
        assert_eq!(GRID_W, 248, "BL2733: grid width must be 248 px");
        assert_eq!(GRID_H, 168, "BL2733: grid height must be 168 px");
    }

    #[test]
    fn bl2733_four_cards_defined_in_order() {
        assert_eq!(CARDS.len(), 4, "BL2733: must have exactly 4 cards");
        assert_eq!(CARDS[0], FormatCard::DateFormat);
        assert_eq!(CARDS[1], FormatCard::TimeFormat);
        assert_eq!(CARDS[2], FormatCard::NumberGrouping);
        assert_eq!(CARDS[3], FormatCard::CurrencyPosition);
    }

    #[test]
    fn bl2733_date_card_shows_short_date_for_region() {
        let en_gb = format_region("en_GB");
        let en_us = format_region("en_US");
        let de_de = format_region("de_DE");
        assert_eq!(
            FormatCard::DateFormat.preview(en_gb, SAT, true),
            "28/11/2026",
            "BL2733: en_GB date card"
        );
        assert_eq!(
            FormatCard::DateFormat.preview(en_us, SAT, true),
            "11/28/2026",
            "BL2733: en_US date card"
        );
        assert_eq!(
            FormatCard::DateFormat.preview(de_de, SAT, true),
            "28.11.2026",
            "BL2733: de_DE date card"
        );
    }

    #[test]
    fn bl2733_time_card_respects_12_24h() {
        let r = format_region("en_GB");
        assert_eq!(
            FormatCard::TimeFormat.preview(r, SAT, true),
            "15:04",
            "BL2733: 24h time card"
        );
        assert_eq!(
            FormatCard::TimeFormat.preview(r, SAT, false),
            "3:04 PM",
            "BL2733: 12h time card"
        );
    }

    #[test]
    fn bl2733_number_card_shows_grouping_for_region() {
        let en = format_region("en_GB");
        let de = format_region("de_DE");
        let fr = format_region("fr_FR");
        assert_eq!(
            FormatCard::NumberGrouping.preview(en, SAT, true),
            "1,234,567.89",
            "BL2733: en number card"
        );
        assert_eq!(
            FormatCard::NumberGrouping.preview(de, SAT, true),
            "1.234.567,89",
            "BL2733: de number card"
        );
        // French uses narrow no-break space as group separator.
        let fr_num = FormatCard::NumberGrouping.preview(fr, SAT, true);
        assert!(
            fr_num.contains("\u{202f}"),
            "BL2733: fr number card must use NNBSP grouping: {fr_num:?}"
        );
    }

    #[test]
    fn bl2733_currency_card_shows_symbol_position() {
        let en = format_region("en_GB");
        let de = format_region("de_DE");
        let en_preview = FormatCard::CurrencyPosition.preview(en, SAT, true);
        assert!(
            en_preview.starts_with('\u{a3}'),
            "BL2733: GBP currency card must start with £: {en_preview:?}"
        );
        let de_preview = FormatCard::CurrencyPosition.preview(de, SAT, true);
        assert!(
            de_preview.ends_with('\u{20ac}'),
            "BL2733: EUR currency card must end with €: {de_preview:?}"
        );
    }

    #[test]
    fn bl2733_card_rect_computes_2x2_positions() {
        let (x0, y0, w0, h0) = card_rect(0, 10, 20);
        assert_eq!((x0, y0, w0, h0), (10, 20, 120, 80), "BL2733: card 0 at origin");
        let (x1, y1, _, _) = card_rect(1, 10, 20);
        assert_eq!(x1, 10 + 120 + 8, "BL2733: card 1 offset by W+gap");
        assert_eq!(y1, 20, "BL2733: card 1 same row as card 0");
        let (x2, y2, _, _) = card_rect(2, 10, 20);
        assert_eq!(x2, 10, "BL2733: card 2 wraps to column 0");
        assert_eq!(y2, 20 + 80 + 8, "BL2733: card 2 offset by H+gap");
        let (x3, y3, _, _) = card_rect(3, 10, 20);
        assert_eq!(x3, 10 + 120 + 8, "BL2733: card 3 at col 1 row 1");
        assert_eq!(y3, 20 + 80 + 8, "BL2733: card 3 at col 1 row 1");
    }

    #[test]
    fn bl2733_locale_category_keys_match_conf_names() {
        assert_eq!(LocaleCategory::LcTime.key(), "LC_TIME");
        assert_eq!(LocaleCategory::LcNumeric.key(), "LC_NUMERIC");
        assert_eq!(LocaleCategory::LcMonetary.key(), "LC_MONETARY");
    }

    #[test]
    fn bl2733_apply_card_selection_writes_correct_category() {
        let (t, n, m) = apply_card_selection("en_US", "en_US", "en_US", FormatCard::DateFormat, "de_DE");
        assert_eq!(t, "de_DE", "BL2733: date card writes LC_TIME");
        assert_eq!(n, "en_US", "BL2733: numeric unchanged");
        assert_eq!(m, "en_US", "BL2733: monetary unchanged");

        let (t, n, _m) = apply_card_selection("en_US", "en_US", "en_US", FormatCard::NumberGrouping, "fr_FR");
        assert_eq!(n, "fr_FR", "BL2733: number card writes LC_NUMERIC");
        assert_eq!(t, "en_US", "BL2733: time unchanged");

        let (_t, _n, m) = apply_card_selection("en_US", "en_US", "en_US", FormatCard::CurrencyPosition, "es_ES");
        assert_eq!(m, "es_ES", "BL2733: currency card writes LC_MONETARY");
    }

    #[test]
    fn bl2733_card_labels_are_human_readable() {
        assert_eq!(FormatCard::DateFormat.label(), "Date");
        assert_eq!(FormatCard::TimeFormat.label(), "Time");
        assert_eq!(FormatCard::NumberGrouping.label(), "Numbers");
        assert_eq!(FormatCard::CurrencyPosition.label(), "Currency");
    }

    #[test]
    fn bl2733_preview_uses_live_sample_now() {
        // Verify that Sample::now() produces a valid moment and the date
        // card renders it without panic.
        let now = Sample::now();
        let r = format_region("en_GB");
        let preview = FormatCard::DateFormat.preview(r, now, true);
        assert!(
            !preview.is_empty(),
            "BL2733: date card preview from Sample::now() must not be empty"
        );
        // Should contain the current year.
        assert!(
            preview.contains(&now.year.to_string()),
            "BL2733: preview must contain current year {}: {preview}",
            now.year
        );
    }
}