//! BL4213 (design review 2 Dec 16:05): Date/time popover gap between date line and events
//! changed from 4 px to space.2 (8 px), verified at 900×508 scale 2.

/// BL4213: search results date line uses y + 8 (space.2) instead of y + 4.
#[test]
fn bl4213_date_line_gap_is_space_2() {
    let src = include_str!("ui.rs");
    // Find the search results rendering block where date_str is drawn.
    let search_block_start = src.find("BL4213: gap between date line").expect("BL4213 comment must exist in ui.rs");
    let search_block = &src[search_block_start..(search_block_start + 300).min(src.len())];
    assert!(
        search_block.contains("y + 8"),
        "BL4213: date line must use y + 8 (space.2) offset"
    );
    assert!(
        !search_block.contains("y + 4, &date_str"),
        "BL4213: date line must NOT use old y + 4 offset"
    );
}

/// BL4213: source assertion — the time line stays at y + 20, giving 12 px between date and time.
#[test]
fn bl4213_time_line_unchanged() {
    let src = include_str!("ui.rs");
    let search_block_start = src.find("BL4213: gap between date line").expect("BL4213 comment must exist");
    let search_block = &src[search_block_start..(search_block_start + 500).min(src.len())];
    assert!(
        search_block.contains("y + 20, &time_str"),
        "BL4213: time line must remain at y + 20"
    );
}