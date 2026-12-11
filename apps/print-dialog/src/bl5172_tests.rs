/// BL5172 (owner/card-glass-adopt-system-dialogs): the Print dialog declares its body as a
/// frosted card region (material 4) per docs/design/card-glass.md §3.2. This test verifies
/// the source contains the set_vibrancy call with MATERIAL_CARD so the compositor applies
/// card glass tokens to the dialog body.
#[test]
fn bl5172_print_dialog_declares_card_region() {
    let src = include_str!("window.rs");
    assert!(
        src.contains("set_vibrancy") && src.contains("MATERIAL_CARD"),
        "BL5172: Print dialog window.rs must declare a MATERIAL_CARD vibrancy region for the dialog body"
    );
}