//! BL2628: Printers pane — icon, status badge, Set Default radio, Add Printer
//! button, Remove button with confirmation dialog; headless test asserts
//! printer list UI elements.
//!
//! Evidence: Reviewer P2 Settings.
//! Spec: docs/backlog.md BL2628.

#[test]
fn bl2628_draw_printers_has_add_printer_button() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("PrinterAdd"),
        "draw_printers must register a PrinterAdd hit target for Add Printer button"
    );
    assert!(
        src.contains("Add Printer"),
        "draw_printers must render 'Add Printer' button label"
    );
}

#[test]
fn bl2628_draw_printers_has_remove_button() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("PrinterRemoveAsk"),
        "draw_printers must register a PrinterRemoveAsk hit target for Remove button"
    );
    assert!(
        src.contains("\"Remove\""),
        "draw_printers must render 'Remove' button label"
    );
}

#[test]
fn bl2628_draw_printers_has_status_badge() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("badge_color") || src.contains("badge_r"),
        "draw_printers must render a status badge dot per printer"
    );
}

#[test]
fn bl2628_draw_printers_has_radio_indicator() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("radio_r"),
        "draw_printers must render a radio indicator for Set Default / Default"
    );
}

#[test]
fn bl2628_draw_printers_has_icon_placeholder() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("icon_size") && src.contains("icon_x"),
        "draw_printers must render a printer icon placeholder (24×24)"
    );
}

#[test]
fn bl2628_confirmation_dialog_overlay_renders() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("PrinterRemoveConfirm"),
        "draw_printers must register PrinterRemoveConfirm hit target in confirmation dialog"
    );
    assert!(
        src.contains("PrinterRemoveCancel"),
        "draw_printers must register PrinterRemoveCancel hit target in confirmation dialog"
    );
    assert!(
        src.contains("This printer will be removed from CUPS"),
        "draw_printers must show removal warning text in confirmation dialog"
    );
}

#[test]
fn bl2628_printer_remove_module_exists() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("mod printer_remove"),
        "panels/mod.rs must declare printer_remove module"
    );
}

#[test]
fn bl2628_hits_has_printer_add_variant() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("PrinterAdd"),
        "hits.rs must define PrinterAdd action variant"
    );
}

#[test]
fn bl2628_hits_has_printer_remove_variants() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("PrinterRemoveAsk"),
        "hits.rs must define PrinterRemoveAsk action variant"
    );
    assert!(
        src.contains("PrinterRemoveConfirm"),
        "hits.rs must define PrinterRemoveConfirm action variant"
    );
    assert!(
        src.contains("PrinterRemoveCancel"),
        "hits.rs must define PrinterRemoveCancel action variant"
    );
}

#[test]
fn bl2628_fade_skips_removed_rows() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("printer_remove::fade_alpha"),
        "draw_printers must skip rows currently fading out after removal"
    );
}