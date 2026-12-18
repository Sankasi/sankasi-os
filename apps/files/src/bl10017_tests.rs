//! BL10017: hovered list affordances stay out of the filename column.

#[test]
fn hover_checkbox_is_in_the_leading_slot() {
    let checkbox = crate::view::hover_checkbox(8, 100, 28);
    assert!(checkbox.0 < 48, "checkbox must precede the icon/name column: {checkbox:?}");
}
