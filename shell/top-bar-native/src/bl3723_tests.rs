//! BL3723 (BL3903): the notification group header's disclosure chevron is 12 px, and the one-line summary under the header has its own 16 px in
//! the layout, so it never lands on the first item card or the next header.
use crate::popover_data::{notif_layout, NotifRow, NOTIF_GROUP_BLOCK_H, NOTIF_GROUP_H, NOTIF_GROUP_SUMMARY_H};

fn apps() -> Vec<String> {
    ["Mail", "Mail", "Files", "Files", "Files", "Chat", "Chat"].iter().map(|s| s.to_string()).collect()
}

#[test]
fn bl3723_a_group_block_is_the_header_plus_its_summary_line() {
    assert_eq!(NOTIF_GROUP_BLOCK_H, NOTIF_GROUP_H + NOTIF_GROUP_SUMMARY_H);
    // BL4384: two 16 px preview lines (was one)
    assert_eq!(NOTIF_GROUP_SUMMARY_H, 32.0);
    let lay = notif_layout(&apps());
    let mut groups = 0;
    for pair in lay.rows.windows(2) {
        if let NotifRow::Group { top, .. } = &pair[0] {
            groups += 1;
            let next_top = match &pair[1] {
                NotifRow::Item { top, .. } | NotifRow::Group { top, .. } => *top,
                NotifRow::ClearAll { top } => *top,
            };
            // the summary is drawn at top + header height, 16 px tall: the next row (item card or the section gap before the next header) starts after it
            assert!(next_top >= *top + NOTIF_GROUP_H + NOTIF_GROUP_SUMMARY_H, "the row after the group at {top} starts at {next_top}, inside its summary line");
        }
    }
    assert!(groups >= 2, "the layout has groups to check: {groups}");
}

#[test]
fn bl3723_the_whole_group_block_toggles_the_group() {
    let lay = notif_layout(&apps());
    let w = 360.0;
    for row in &lay.rows {
        if let NotifRow::Group { top, app, .. } = row {
            // a click on the summary line (not on the overflow button at the right) toggles the group like the header
            let hit = crate::popover_data::notif_click(&lay.rows, w, 60.0, *top + NOTIF_GROUP_H + 8.0);
            assert!(matches!(hit, Some(crate::popover_data::NotifClick::ToggleGroup(ref a)) if a == app), "summary click of {app}: {hit:?}");
        }
    }
}

/// The chevron is the 12 px glyph: its ink fits a 14 px box (12 px plus the stroke), where draw_glyph fitted 16 px.
#[test]
fn bl3723_the_chevron_glyph_is_12_px() {
    let ink_box = |size: Option<f32>| {
        let mut pm = tiny_skia::Pixmap::new(48, 48).unwrap();
        match size {
            Some(s) => { crate::glyphs::draw_glyph_sized(&mut pm, "chevron-right", 24.0, 24.0, s, [255, 255, 255], 1.0, 1.0); }
            None => { crate::glyphs::draw_glyph(&mut pm, "chevron-right", 24.0, 24.0, [255, 255, 255], 1.0, 1.0); }
        }
        let (mut x0, mut y0, mut x1, mut y1) = (48i32, 48i32, -1i32, -1i32);
        for y in 0..48 { for x in 0..48 {
            if pm.pixel(x, y).unwrap().alpha() > 40 { x0 = x0.min(x as i32); y0 = y0.min(y as i32); x1 = x1.max(x as i32); y1 = y1.max(y as i32); }
        } }
        (x1 - x0 + 1).max(y1 - y0 + 1)
    };
    let (small, shipped_before) = (ink_box(Some(12.0)), ink_box(None));
    assert!(small <= 12, "the 12 px chevron's ink is {small} px");
    assert!(shipped_before > small, "and it is smaller than the 16 px-fitted draw_glyph ({shipped_before})");
    let src = include_str!("draw.rs");
    assert!(src.contains("draw_glyph_sized(pixmap, chevron_glyph,"), "the notification group header draws its chevron with draw_glyph_sized");
}
