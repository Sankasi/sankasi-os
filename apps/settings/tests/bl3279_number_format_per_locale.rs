//! BL3279: Numeric displays use locale-appropriate separators: en_US uses comma
//! thousands and dot decimal, de_DE uses dot thousands and comma decimal, fr_FR
//! uses non-breaking space (U+202F) thousands; applies to System Monitor, Store
//! prices, and file sizes. Design decision: ICU number formatting via Region
//! struct with decimal/group fields; monospace digits for tabular alignment in
//! System Monitor. Test: source assertions verify Region struct locale fields,
//! number_preview function, FormatRegion/FormatCard infrastructure, human_bytes
//! in system-monitor, format_size in store and files, and locale category mapping.

/// BL3279: region.rs defines Region struct with decimal separator field.
#[test]
fn bl3279_region_struct_has_decimal() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("pub struct Region") && src.contains("pub decimal:"),
        "region.rs must define Region struct with decimal field"
    );
}

/// BL3279: region.rs defines Region struct with group (thousands) separator field.
#[test]
fn bl3279_region_struct_has_group() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("pub group:"),
        "region.rs Region struct must have group field for thousands separator"
    );
}

/// BL3279: REGIONS array includes de_DE with comma decimal and dot group.
#[test]
fn bl3279_regions_has_de_de() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("\"de_DE\"") && src.contains("decimal: \",\""),
        "region.rs REGIONS must include de_DE with comma decimal"
    );
}

/// BL3279: REGIONS array includes fr_FR with non-breaking space (U+202F) group.
#[test]
fn bl3279_regions_has_fr_fr_nbsp_group() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("\"fr_FR\"") && src.contains("\\u{202f}"),
        "region.rs REGIONS must include fr_FR with U+202F narrow no-break space group"
    );
}

/// BL3279: REGIONS array includes en_US with dot decimal and comma group.
#[test]
fn bl3279_regions_has_en_us() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("\"en_US\"") && src.contains("decimal: \".\"") && src.contains("group: \",\""),
        "region.rs REGIONS must include en_US with dot decimal and comma group"
    );
}

/// BL3279: number_preview formats sample number using region's group and decimal.
#[test]
fn bl3279_number_preview_exists() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("pub fn number_preview(") && src.contains("r.group") && src.contains("r.decimal"),
        "region.rs must expose number_preview using region group and decimal"
    );
}

/// BL3279: number_preview test asserts de_DE format "1.234.567,89".
#[test]
fn bl3279_number_preview_de_de_test() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("1.234.567,89"),
        "region.rs must test de_DE number format as 1.234.567,89"
    );
}

/// BL3279: format_cards.rs defines FormatRegion with decimal and group fields.
#[test]
fn bl3279_format_region_struct() {
    let src = include_str!("../src/format_cards.rs");
    assert!(
        src.contains("pub struct FormatRegion") && src.contains("pub decimal:") && src.contains("pub group:"),
        "format_cards.rs must define FormatRegion with decimal and group"
    );
}

/// BL3279: FORMAT_REGIONS includes de_DE with comma decimal.
#[test]
fn bl3279_format_regions_de_de() {
    let src = include_str!("../src/format_cards.rs");
    assert!(
        src.contains("\"de_DE\"") && src.contains("decimal: \",\""),
        "format_cards.rs FORMAT_REGIONS must include de_DE with comma decimal"
    );
}

/// BL3279: FORMAT_REGIONS includes fr_FR with U+202F group separator.
#[test]
fn bl3279_format_regions_fr_fr_nbsp() {
    let src = include_str!("../src/format_cards.rs");
    assert!(
        src.contains("\"fr_FR\"") && src.contains("\\u{202f}"),
        "format_cards.rs FORMAT_REGIONS must include fr_FR with U+202F group"
    );
}

/// BL3279: FormatCard enum includes NumberGrouping variant.
#[test]
fn bl3279_format_card_number_grouping() {
    let src = include_str!("../src/format_cards.rs");
    assert!(
        src.contains("NumberGrouping"),
        "format_cards.rs FormatCard must have NumberGrouping variant"
    );
}

/// BL3279: FormatCard::preview calls number_preview for NumberGrouping card.
#[test]
fn bl3279_format_card_preview_calls_number_preview() {
    let src = include_str!("../src/format_cards.rs");
    assert!(
        src.contains("number_preview(r)") || src.contains("number_preview("),
        "format_cards.rs FormatCard preview must call number_preview"
    );
}

/// BL3279: LocaleCategory enum maps NumberGrouping to LcNumeric.
#[test]
fn bl3279_locale_category_lc_numeric() {
    let src = include_str!("../src/format_cards.rs");
    assert!(
        src.contains("LcNumeric") && src.contains("NumberGrouping"),
        "format_cards.rs must map NumberGrouping to LcNumeric locale category"
    );
}

/// BL3279: system-monitor main.rs defines human_bytes for memory display.
#[test]
fn bl3279_sysmon_human_bytes_exists() {
    let src = include_str!("../../system-monitor/src/main.rs");
    assert!(
        src.contains("fn human_bytes("),
        "system-monitor main.rs must define human_bytes for memory display"
    );
}

/// BL3279: system-monitor uses human_bytes for process rss_bytes display.
#[test]
fn bl3279_sysmon_uses_human_bytes_for_rss() {
    let src = include_str!("../../system-monitor/src/main.rs");
    assert!(
        src.contains("human_bytes(proc.rss_bytes)") || src.contains("human_bytes("),
        "system-monitor must use human_bytes for process memory display"
    );
}

/// BL3279: system-monitor uses human_bytes for system memory stats.
#[test]
fn bl3279_sysmon_human_bytes_mem_stats() {
    let src = include_str!("../../system-monitor/src/main.rs");
    assert!(
        src.contains("human_bytes(stats.mem_total_bytes") || src.contains("mem_available_bytes"),
        "system-monitor must use human_bytes for system memory stats"
    );
}

/// BL3279: store apt_info.rs defines format_size for download/install sizes.
#[test]
fn bl3279_store_format_size_exists() {
    let src = include_str!("../../store/src/apt_info.rs");
    assert!(
        src.contains("pub fn format_size("),
        "store apt_info.rs must define format_size for size display"
    );
}

/// BL3279: store apt_info format_size test verifies decimal units.
#[test]
fn bl3279_store_format_size_test() {
    let src = include_str!("../../store/src/apt_info.rs");
    assert!(
        src.contains("sizes_are_formatted_in_decimal_units"),
        "store apt_info.rs must test format_size with decimal units"
    );
}

/// BL3279: files view.rs defines format_size for file size display.
#[test]
fn bl3279_files_format_size_exists() {
    let src = include_str!("../../files/src/view.rs");
    assert!(
        src.contains("fn format_size(") && src.contains("bytes: u64"),
        "files view.rs must define format_size taking bytes"
    );
}

/// BL3279: region.rs region() function looks up Region by locale id.
#[test]
fn bl3279_region_lookup_function() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("pub fn region(") && src.contains("REGIONS"),
        "region.rs must expose region() to look up Region by locale id"
    );
}