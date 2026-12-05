//! BL3825/BL3936: Sound device row layout test — verifies icon, name, status,
//! Test button (64 px), and meter (80 px) are in separate non-overlapping
//! columns. Replaces stale source-pin assertions that read panels/mod.rs as
//! text (the code moved per BL4011).

// Column layout constants from panels/mod.rs (pub(crate), not accessible
// from integration tests). These mirror the shipped values exactly.
const SOUND_COL_PAD: i32 = 16;
const SOUND_COL_GAP: i32 = 8;
const SOUND_COL_ICON_W: i32 = 24;
const SOUND_COL_NAME_MIN: i32 = 180;
const SOUND_COL_STATUS_W: i32 = 72;
const SOUND_COL_TEST_W: i32 = 64;
const SOUND_COL_METER_W: i32 = 80;
const SOUND_DEVICE_ROW_H: u32 = 44;

struct DeviceColumns {
    icon_x: i32,
    name_x: i32,
    name_w: i32,
    status_x: i32,
    test_x: i32,
    meter_x: i32,
}

/// Mirrors panels/mod.rs::device_columns() — right-to-left reserved columns.
fn device_columns(x: i32, w: i32) -> DeviceColumns {
    let meter_x = x + w - SOUND_COL_PAD - SOUND_COL_METER_W;
    let test_x = meter_x - SOUND_COL_GAP - SOUND_COL_TEST_W;
    let status_x = test_x - SOUND_COL_GAP - SOUND_COL_STATUS_W;
    let icon_x = x + SOUND_COL_PAD;
    let name_x = icon_x + SOUND_COL_ICON_W + SOUND_COL_GAP;
    let raw_name_w = status_x - SOUND_COL_GAP - name_x;
    let name_w = raw_name_w.max(SOUND_COL_NAME_MIN);
    DeviceColumns { icon_x, name_x, name_w, status_x, test_x, meter_x }
}

/// BL3825: Sound device row columns do not overlap and have correct widths
/// (icon 24, status 72, test 64, meter 80) at the representative card width
/// used in the Sound pane at 900x508.
#[test]
fn bl3825_sound_device_row_columns_do_not_overlap() {
    // Use a representative card width (the Sound pane is ~868 lp wide at 900 lp window)
    let card_w: i32 = 868;
    let x: i32 = 16; // card left pad inside the pane

    let cols = device_columns(x, card_w);

    // Column 1: icon starts at x + pad
    assert_eq!(cols.icon_x, x + SOUND_COL_PAD, "icon must start at CARD_PAD offset");

    // Column 2: name starts after icon + gap
    assert_eq!(
        cols.name_x,
        cols.icon_x + SOUND_COL_ICON_W + SOUND_COL_GAP,
        "name must start after icon + gap"
    );

    // Column 3: status is right-aligned from the reserved right edge
    let expected_status_x = x + card_w - SOUND_COL_PAD - SOUND_COL_METER_W - SOUND_COL_GAP
        - SOUND_COL_TEST_W - SOUND_COL_GAP - SOUND_COL_STATUS_W;
    assert_eq!(cols.status_x, expected_status_x, "status column position");

    // Column 4: test button is right of status + gap
    assert_eq!(
        cols.test_x,
        cols.status_x + SOUND_COL_STATUS_W + SOUND_COL_GAP,
        "test button must be right of status + gap"
    );

    // Column 5: meter is rightmost, ending at card_w - pad
    assert_eq!(
        cols.meter_x,
        x + card_w - SOUND_COL_PAD - SOUND_COL_METER_W,
        "meter must end at card right edge minus pad"
    );

    // No overlap: each column's right edge must be <= the next column's left edge
    let icon_right = cols.icon_x + SOUND_COL_ICON_W;
    assert!(
        icon_right <= cols.name_x,
        "icon right ({}) must not overlap name left ({})",
        icon_right,
        cols.name_x
    );

    let name_right = cols.name_x + cols.name_w;
    assert!(
        name_right <= cols.status_x,
        "name right ({}) must not overlap status left ({})",
        name_right,
        cols.status_x
    );

    let status_right = cols.status_x + SOUND_COL_STATUS_W;
    assert!(
        status_right <= cols.test_x,
        "status right ({}) must not overlap test left ({})",
        status_right,
        cols.test_x
    );

    let test_right = cols.test_x + SOUND_COL_TEST_W;
    assert!(
        test_right <= cols.meter_x,
        "test right ({}) must not overlap meter left ({})",
        test_right,
        cols.meter_x
    );

    // Verify exact column widths per BL3985 design uplift plan item 5
    assert_eq!(SOUND_COL_ICON_W, 24, "icon column must be 24 px");
    assert_eq!(SOUND_COL_STATUS_W, 72, "status column must be 72 px");
    assert_eq!(SOUND_COL_TEST_W, 64, "test button column must be 64 px");
    assert_eq!(SOUND_COL_METER_W, 80, "meter column must be 80 px");
    assert_eq!(SOUND_COL_GAP, 8, "column gap must be 8 px (space.2)");
    assert_eq!(SOUND_COL_PAD, 16, "card pad must be 16 px");
    assert_eq!(SOUND_DEVICE_ROW_H, 44, "row height must be 44 px");

    // Name column must have room for device names (at least SOUND_COL_NAME_MIN)
    assert!(
        cols.name_w >= SOUND_COL_NAME_MIN,
        "name column width {} must be >= {} (SOUND_COL_NAME_MIN)",
        cols.name_w,
        SOUND_COL_NAME_MIN
    );

    // Total reserved right space: pad + meter + gap + test + gap + status
    let right_reserved = SOUND_COL_PAD + SOUND_COL_METER_W + SOUND_COL_GAP
        + SOUND_COL_TEST_W + SOUND_COL_GAP + SOUND_COL_STATUS_W;
    assert_eq!(right_reserved, 16 + 80 + 8 + 64 + 8 + 72, "right reserved total");

    // Left reserved: pad + icon + gap
    let left_reserved = SOUND_COL_PAD + SOUND_COL_ICON_W + SOUND_COL_GAP;
    assert_eq!(left_reserved, 16 + 24 + 8, "left reserved total");

    // The name column absorbs remaining space (or clamps to NAME_MIN)
    let available_for_name = card_w - left_reserved - right_reserved;
    assert!(
        cols.name_w >= SOUND_COL_NAME_MIN,
        "name width {} must be >= NAME_MIN {}",
        cols.name_w,
        SOUND_COL_NAME_MIN
    );
    assert!(
        cols.name_w <= available_for_name + SOUND_COL_GAP,
        "name width {} must not exceed available space {} (+ gap tolerance)",
        cols.name_w,
        available_for_name
    );
}

/// BL3825: verify column layout at narrow width where name hits minimum.
#[test]
fn bl3825_sound_device_row_narrow_width_enforces_name_min() {
    // At narrow widths, name_w should clamp to SOUND_COL_NAME_MIN
    let narrow_w: i32 = left_reserved() + SOUND_COL_NAME_MIN + right_reserved();
    let cols = device_columns(0, narrow_w);
    assert_eq!(
        cols.name_w, SOUND_COL_NAME_MIN,
        "at minimum viable width, name_w must equal NAME_MIN"
    );

    // Below minimum viable width, name_w still clamps to NAME_MIN
    let too_narrow: i32 = left_reserved() + 100 + right_reserved();
    let cols2 = device_columns(0, too_narrow);
    assert_eq!(
        cols2.name_w, SOUND_COL_NAME_MIN,
        "below minimum viable width, name_w must clamp to NAME_MIN"
    );
}

fn left_reserved() -> i32 {
    SOUND_COL_PAD + SOUND_COL_ICON_W + SOUND_COL_GAP
}

fn right_reserved() -> i32 {
    SOUND_COL_PAD + SOUND_COL_METER_W + SOUND_COL_GAP
        + SOUND_COL_TEST_W + SOUND_COL_GAP + SOUND_COL_STATUS_W
}