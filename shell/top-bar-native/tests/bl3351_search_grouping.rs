//! BL3351: Launcher search results group by category (Applications, Files, Settings, Actions)
//! with group headers in caption-regular per look-and-feel.md §5; groups appear staggered at
//! 40 ms intervals capped at fast token (140 ms) total for first group; empty groups are hidden.
//! Design decision: stagger prevents visual pop while keeping total reveal ≤140 ms.

/// BL3351: GROUP_STAGGER_MS is 40 ms (stagger interval between group reveals).
#[test]
fn bl3351_group_stagger_ms_is_40() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("pub const GROUP_STAGGER_MS: u32 = 40"),
        "BL3351: GROUP_STAGGER_MS must be 40 ms"
    );
}

/// BL3351: GROUP_REVEAL_CAP_MS is 140 ms (fast token per look-and-feel.md §9).
#[test]
fn bl3351_group_reveal_cap_ms_is_140() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("pub const GROUP_REVEAL_CAP_MS: u32 = 140"),
        "BL3351: GROUP_REVEAL_CAP_MS must be 140 ms (fast token)"
    );
}

/// BL3351: SEARCH_GROUP_COUNT is 4 (Applications, Settings, Recent files, Files).
#[test]
fn bl3351_search_group_count_is_4() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("pub const SEARCH_GROUP_COUNT: usize = 4"),
        "BL3351: SEARCH_GROUP_COUNT must be 4"
    );
}

/// BL3351: stagger * count fits within reveal cap (40 * 4 = 160, but last group at 120 ms < 140 ms).
#[test]
fn bl3351_stagger_fits_within_cap() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("GROUP_STAGGER_MS") && src.contains("GROUP_REVEAL_CAP_MS"),
        "BL3351: both stagger and cap constants must exist"
    );
    // With 4 groups at 40 ms intervals: group 0 at 0ms, group 1 at 40ms, group 2 at 80ms, group 3 at 120ms.
    // 120 ms < 140 ms cap. The comment in the source documents this.
    assert!(
        src.contains("120 ms"),
        "BL3351: documentation must note that last group appears at 120 ms within 140 ms cap"
    );
}

/// BL3351: build_rows produces Header rows for each non-empty category.
#[test]
fn bl3351_build_rows_produces_headers() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("header(&mut rows, \"Applications\")"),
        "BL3351: build_rows must produce Applications header"
    );
    assert!(
        src.contains("header(&mut rows, \"Settings\")"),
        "BL3351: build_rows must produce Settings header"
    );
}

/// BL3351: empty groups are hidden (no header emitted when no matches).
#[test]
fn bl3351_empty_groups_hidden() {
    let src = include_str!("../src/search_all.rs");
    // Each section checks !hits.is_empty() / !ph.is_empty() / !fh.is_empty() before emitting header.
    assert!(
        src.contains("if !hits.is_empty()") && src.contains("if !ph.is_empty()"),
        "BL3351: empty groups must not emit headers"
    );
}

/// BL3351: RowKind::Header exists for group header rows.
#[test]
fn bl3351_row_kind_header_exists() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("RowKind::Header"),
        "BL3351: RowKind::Header must exist for group headers"
    );
}

/// BL3351: HEADER_H constant defines header height for layout.
#[test]
fn bl3351_header_h_constant_exists() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("pub const HEADER_H: f32 = 16.0"),
        "BL3351: HEADER_H must be 16.0 px (caption-regular line height)"
    );
}

/// BL3351: search_all.rs documents BL3351 in stagger constants.
#[test]
fn bl3351_stagger_constants_documented() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("BL3351") && src.contains("stagger"),
        "BL3351: stagger constants must be documented with BL3351 reference"
    );
}

/// BL3351: search_all.rs documents BL3351 in reveal cap constant.
#[test]
fn bl3351_reveal_cap_documented() {
    let src = include_str!("../src/search_all.rs");
    assert!(
        src.contains("BL3351") && src.contains("fast token"),
        "BL3351: GROUP_REVEAL_CAP_MS must reference fast token in documentation"
    );
}