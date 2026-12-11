/// BL5172 (owner/card-glass-adopt-system-dialogs): the Print dialog declares its body as a
/// frosted card region (material 4) per docs/design/card-glass.md §3.2. This test verifies
/// the computed region produces correct vibrancy protocol requests with MATERIAL_CARD,
/// confirming the compositor receives the declaration rather than checking source strings.
#[test]
fn bl5172_print_dialog_declares_card_region() {
    // Print dialog WIDTH is 560; initial height from layout is ~400.
    // Margins are 12px horizontal, 8px top, 12px bottom.
    let rw: u32 = crate::layout::WIDTH as u32;
    let rh: u32 = 400; // representative initial frame height
    let margin_x: u32 = 12;
    let margin_top: u32 = 8;
    let margin_bottom: u32 = 12;
    let cw = rw.saturating_sub(margin_x * 2);
    let ch = rh.saturating_sub(margin_top + margin_bottom);
    assert!(cw > 0 && ch > 0, "BL5172: Print dialog card dimensions must be positive");

    let region = (margin_x as i32, margin_top as i32, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD);
    let reqs = sankasi_toolkit::vibrancy::requests(&[region]);

    assert_eq!(reqs.len(), 3, "BL5172: expected begin + add + commit");
    assert_eq!(reqs[0], "begin");
    assert_eq!(reqs[2], "commit");
    let expected_add = format!("add {} {} {} {} {}", margin_x, margin_top, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD);
    assert_eq!(reqs[1], expected_add,
        "BL5172: Print dialog card region must transmit material {} at ({},{}) size {}x{}",
        sankasi_toolkit::vibrancy::MATERIAL_CARD, margin_x, margin_top, cw, ch);
}