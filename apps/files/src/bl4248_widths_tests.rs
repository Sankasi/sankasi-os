//! BL4248 / BL4425 (docs/design/low-screens-5of5.md section 1): the Files list metadata columns are fixed at Size 90, Type 140 and Modified 170 beside
//! the capped Name, and what is left over is blank after Modified. BL4248 shared that remainder in proportion to the widths; the design team's BL4425 rule
//! (/srv/sankasi/design-review/bl4425-name-2050/spec.md, from the 4 Dec 17:39 review: "Name occupies substantially more than the amended 400-logical-pixel cap") replaces it,
//! because the stretched Size cell put the sizes far from the names. Run through `list_columns`, the function the painter and the sort hits use.
use crate::view;

/// Name cell, Size, Type, Modified widths and the blank left after Modified, at `pane_w`.
fn widths(pane_w: i32) -> (i32, i32, i32, i32, i32) {
    let (name_x, size_x, type_x, mod_x, end) = view::list_columns(0, pane_w);
    let (_, _, m) = view::metadata_widths(end - size_x);
    (size_x - name_x - view::NAME_META_GAP, type_x - size_x, mod_x - type_x, m, end - (mod_x + m))
}

#[test]
fn bl4425_the_metadata_columns_are_fixed_and_the_remainder_is_blank_after_modified() {
    for pane_w in [1200, 1400, 1920] {
        let (_, s, t, m, blank) = widths(pane_w);
        assert_eq!((s, t, m), (90, 140, 170), "{pane_w}: the metadata columns keep their fixed widths");
        assert!(blank >= 0, "{pane_w}: the leftover space is after Modified ({blank} px)");
    }
}

#[test]
fn bl4425_at_1920_name_is_400_and_the_surplus_is_after_modified() {
    // the design team's acceptance: at 1920 px (scale 1) Name measures 400 px, the metadata exactly 90 / 140 / 170, all surplus after Modified
    let pane_w = 1920 - crate::layout::sidebar_w() as i32;
    let (name, s, t, m, blank) = widths(pane_w);
    assert_eq!(name, 400, "the Name cell is its 400 px cap");
    assert_eq!((s, t, m), (90, 140, 170));
    assert!(blank > 200, "the surplus is blank after Modified: {blank} px");
}

#[test]
fn bl4248_columns_hide_right_to_left_below_their_widths() {
    assert_eq!(view::metadata_widths(89), (0, 0, 0));
    assert_eq!(view::metadata_widths(90), (90, 0, 0));
    assert_eq!(view::metadata_widths(229), (90, 0, 0), "a lone Size keeps its 90 px (BL4425)");
    assert_eq!(view::metadata_widths(230), (90, 140, 0));
    assert_eq!(view::metadata_widths(400), (90, 140, 170), "exactly the three widths");
    assert_eq!(view::metadata_widths(800), (90, 140, 170), "the rest stays blank after Modified (BL4425)");
}
