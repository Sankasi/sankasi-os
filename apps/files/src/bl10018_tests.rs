//! BL10018: empty unified-toolbar space moves the Files window for pointer and touch.

#[test]
fn empty_toolbar_is_draggable_but_controls_are_not() {
    let items = [(120, 72), (220, 220)];
    assert_eq!(crate::title_row_press(450, 14, Some(&items)), crate::RowHit::Move);
    assert_eq!(crate::title_row_press(20, 14, Some(&items)), crate::RowHit::Buttons);
}

#[test]
fn toolbar_button_press_never_starts_a_window_move() {
    let items = [(120, 72), (220, 220)];
    assert_eq!(crate::title_row_press(20, 14, Some(&items)), crate::RowHit::Buttons);
}
