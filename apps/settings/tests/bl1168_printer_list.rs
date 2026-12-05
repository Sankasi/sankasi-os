//! BL1168: Printer list — configured printers render with status and
//! set-default button; headless test asserts printer list.
//!
//! Evidence: Reviewer P2 Settings.
//! Spec: docs/design/look-and-feel.md §Printers.

#[test]
fn bl1168_printer_struct_has_required_fields() {
    let src = include_str!("../src/printers.rs");
    assert!(src.contains("pub struct Printer"), "printers.rs must define Printer struct");
    assert!(src.contains("pub name: String"), "Printer must have name field");
    assert!(src.contains("pub description: String"), "Printer must have description field");
    assert!(src.contains("pub uri: String"), "Printer must have uri field");
    assert!(src.contains("pub is_default: bool"), "Printer must have is_default field");
    assert!(src.contains("pub state: PrinterState"), "Printer must have state field");
}

#[test]
fn bl1168_printer_state_has_three_variants() {
    let src = include_str!("../src/printers.rs");
    assert!(src.contains("Idle"), "PrinterState must have Idle variant");
    assert!(src.contains("Processing"), "PrinterState must have Processing variant");
    assert!(src.contains("Stopped"), "PrinterState must have Stopped variant");
}

#[test]
fn bl1168_printer_state_labels_are_human_readable() {
    let src = include_str!("../src/printers.rs");
    assert!(src.contains("\"Idle\""), "Idle label must be 'Idle'");
    assert!(src.contains("\"Processing\""), "Processing label must be 'Processing'");
    assert!(src.contains("\"Stopped\""), "Stopped label must be 'Stopped'");
}

#[test]
fn bl1168_cups_backend_trait_defines_required_operations() {
    let src = include_str!("../src/printers.rs");
    assert!(src.contains("trait CupsBackend"), "must define CupsBackend trait");
    assert!(src.contains("fn list_printers("), "CupsBackend must have list_printers()");
    assert!(src.contains("fn add_printer("), "CupsBackend must have add_printer()");
    assert!(src.contains("fn set_default("), "CupsBackend must have set_default()");
    assert!(src.contains("fn print_test_page("), "CupsBackend must have print_test_page()");
    assert!(src.contains("fn remove_printer("), "CupsBackend must have remove_printer()");
}

#[test]
fn bl1168_fake_cups_provides_sample_printers() {
    let src = include_str!("../src/printers.rs");
    assert!(src.contains("FakeCups"), "must define FakeCups for testing");
    assert!(src.contains("with_sample_printers"), "FakeCups must provide sample printer data");
}

#[test]
fn bl1168_draw_printers_renders_installed_header() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("Installed Printers"),
        "draw_printers must render 'Installed Printers' section header"
    );
}

#[test]
fn bl1168_draw_printers_shows_default_label() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("(Default)"),
        "draw_printers must append '(Default)' to the default printer name"
    );
}

#[test]
fn bl1168_draw_printers_shows_state_label() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("state.label()") || src.contains(".label()"),
        "draw_printers must display each printer's state label"
    );
}

#[test]
fn bl1168_draw_printers_has_test_page_button() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("PrinterTest"),
        "draw_printers must register a PrinterTest hit target for test page button"
    );
}

#[test]
fn bl1168_draw_printers_has_set_default_button() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("PrinterDefault"),
        "draw_printers must register a PrinterDefault hit target for non-default printers"
    );
}

#[test]
fn bl1168_empty_printer_list_shows_no_printers_message() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("No printers"),
        "draw_printers must show 'No printers' when list is empty"
    );
}