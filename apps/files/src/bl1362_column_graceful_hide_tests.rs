//! BL1362: tiled/half-width Files must keep filenames readable and metadata
//! visible or gracefully hidden in priority order (Modified first, then Type).
//! At 960 px window width the content area is ~500 px after sidebar/inspector;
//! Name must stay readable and Size must remain visible. Columns never overlap.

use crate::view::{assert_bl4248_shares, list_columns, NAME_META_GAP};

/// Minimum readable Name column width in pixels.
const MIN_NAME_W: i32 = 80;
/// BL4287: the minimum Size column width when visible (BL4248, design low-screens-5of5.md section 1: minimums 90 / 140 / 170, the remainder shared in proportion).
const SIZE_W: i32 = 90;
/// The minimum Type column width when visible.
const TYPE_W: i32 = 140;
/// The minimum Modified column width when visible.
const MOD_W: i32 = 170;

#[test]
fn bl1362_at_960_window_content_width_hides_modified_keeps_size_and_type() {
    // 960 px window - 200 sidebar - 260 inspector = 500 px content area; BL3908 keeps a 16 px gap between Name and the metadata, so the same
    // columns (Size and Type, no Modified) now need 516 px (BL3716).
    let (name_x, size_x, type_x, mod_x, end) = list_columns(0, 500 + NAME_META_GAP);

    let name_w = size_x - name_x;
    let size_w = type_x - size_x;
    let type_w = mod_x - type_x;
    let mod_w = end - mod_x;

    assert!(
        name_w >= MIN_NAME_W,
        "BL1362: Name must be >= {} px at 500 px content, got {}",
        MIN_NAME_W,
        name_w
    );
    assert!(
        size_w >= SIZE_W,
        "BL1362: Size must be at least {} px when visible at 500 px, got {}",
        SIZE_W, size_w
    );
    assert_bl4248_shares(size_x, type_x, mod_x, end, "500 px");
    // BL3728: the packed columns: the last visible cell takes the room that is left
    assert!(
        type_w >= TYPE_W,
        "BL1362: Type must be at least {} px when visible at 500 px, got {}",
        TYPE_W, type_w
    );
    assert_eq!(
        mod_w, 0,
        "BL1362: Modified must be hidden (0 px) at 500 px content, got {}",
        mod_w
    );
    assert_eq!(
        mod_x, end,
        "BL1362: hidden Modified start must equal end, got mod_x={} end={}",
        mod_x, end
    );
}

#[test]
fn bl1362_at_1280_window_content_width_shows_all_four_columns() {
    // 1280 px window - 232 sidebar - 300 inspector = 748 px content area.
    let (name_x, size_x, type_x, mod_x, end) = list_columns(0, 748);

    let name_w = size_x - name_x;
    let size_w = type_x - size_x;
    let type_w = mod_x - type_x;
    let mod_w = end - mod_x;

    assert!(
        name_w >= MIN_NAME_W,
        "BL1362: Name must be >= {} px at 748 px content, got {}",
        MIN_NAME_W,
        name_w
    );
    // BL3728: at 748 px the room after the Name cell (299 px) and the gap is 377: Size and Type fit (230), Modified (400) does not yet; it appears from 786 px
    assert!(size_w >= SIZE_W, "BL1362: Size must be at least {} px at 748 px, got {size_w}", SIZE_W);
    assert_bl4248_shares(size_x, type_x, mod_x, end, "748 px");
    assert!(type_w >= TYPE_W, "BL1362: Type must be at least {} px at 748 px, got {type_w}", TYPE_W);
    assert_eq!(mod_w, 0, "BL1362: Modified is hidden at 748 px (it needs 786), got {mod_w}");
}

#[test]
fn bl1362_at_1920_window_content_width_shows_all_four_columns() {
    // 1920 px window - 232 sidebar - 300 inspector = 1388 px content area.
    let (name_x, size_x, type_x, mod_x, end) = list_columns(0, 1388);

    let name_w = size_x - name_x;
    let size_w = type_x - size_x;
    let type_w = mod_x - type_x;
    let mod_w = end - mod_x;

    assert!(
        name_w >= MIN_NAME_W,
        "BL1362: Name must be >= {} px at 1388 px content, got {}",
        MIN_NAME_W,
        name_w
    );
    assert!(size_w >= SIZE_W, "BL1362: Size must be at least {} px at 1388 px, got {size_w}", SIZE_W);
    assert!(type_w >= TYPE_W, "BL1362: Type must be at least {} px at 1388 px, got {type_w}", TYPE_W);
    assert_bl4248_shares(size_x, type_x, mod_x, end, "1388 px");
    assert!(mod_w >= MOD_W, "BL1362: Modified must be at least {} px at 1388 px, got {mod_w}", MOD_W);
}

#[test]
fn bl1362_columns_never_overlap_at_any_tested_width() {
    for content_w in [300, 400, 500, 600, 748, 1000, 1388, 1920] {
        let (name_x, size_x, type_x, mod_x, end) = list_columns(0, content_w);
        assert!(
            name_x <= size_x && size_x <= type_x && type_x <= mod_x && mod_x <= end,
            "BL1362: columns must be non-decreasing at {} px: name={} size={} type={} mod={} end={}",
            content_w,
            name_x,
            size_x,
            type_x,
            mod_x,
            end
        );
    }
}

#[test]
fn bl1362_very_narrow_content_hides_type_before_size() {
    // When available < 80 + 90 + 140 but >= 80 + 90, Type hides before Size.
    // Available = end - name_x. At width=350: name_x=48, end=350-16=334, available=286.
    // 286 < 80+90+140=310 but >= 80+90=170, so Type should hide.
    let (name_x, size_x, type_x, mod_x, end) = list_columns(0, 350);

    let name_w = size_x - name_x;
    let size_w = type_x - size_x;
    let type_w = mod_x - type_x;

    assert!(
        name_w >= MIN_NAME_W,
        "BL1362: Name must be >= {} px at 350 px, got {}",
        MIN_NAME_W,
        name_w
    );
    assert!(
        size_w >= SIZE_W,
        "BL1362: Size must stay at least {} px when Type hides (it takes the room left), got {}",
        SIZE_W, size_w
    );
    assert_eq!(
        type_w, 0,
        "BL1362: Type must be hidden (0 px) at 350 px, got {}",
        type_w
    );
    assert_eq!(
        type_x, mod_x,
        "BL1362: hidden Type start must equal hidden Modified start"
    );
    assert_eq!(mod_x, end, "BL1362: hidden Modified start must equal end");
}

#[test]
fn bl1362_extremely_narrow_content_shows_only_name() {
    // At very small widths, all metadata hides and only Name remains.
    let (name_x, size_x, type_x, mod_x, end) = list_columns(0, 120);

    assert_eq!(
        size_x, end,
        "BL1362: Size must be hidden at 120 px content"
    );
    assert_eq!(
        type_x, end,
        "BL1362: Type must be hidden at 120 px content"
    );
    assert_eq!(
        mod_x, end,
        "BL1362: Modified must be hidden at 120 px content"
    );
    let name_w = end - name_x;
    assert!(
        name_w > 0,
        "BL1362: Name must have positive width even at 120 px, got {}",
        name_w
    );
}
/// BL3716 / BL3728 / BL4016: the Modified column appears when the room after the Name cell (40 % of the list, at most 400 px) and its 8 px gap holds Size, Type and Modified (400 px): the first
/// list width that shows it is 773 px (BL4248) (it was 664, then 680 with the 16 px gap, while the columns were anchored to the right edge).
#[test]
fn bl3716_the_packed_columns_show_modified_from_786_px() {
    assert_eq!(NAME_META_GAP, 8);
    let first = (0..3000).find(|w| { let c = list_columns(0, *w); c.3 < c.4 }).expect("Modified appears at some width");
    assert_eq!(first, 773, "the first width with a Modified column (BL4248: 773, it was 786 while Size and Type had fixed widths)");
    let shown = list_columns(0, 773);
    assert!(shown.4 - shown.3 >= 170, "773 px: Modified is at least 170 px");
    let hidden = list_columns(0, 772);
    assert_eq!(hidden.3, hidden.4, "772 px: no Modified column");
}
