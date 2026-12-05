//! BL2473 (printing/settings-pane, P1): Printer settings pane actions and IPP timing.
//!
//! Printer settings pane must expose Add Printer (IPP/LPD/USB discovery), Remove,
//! Set Default, and Open Print Queue actions; Add Printer over IPP must complete
//! URI validation and driver selection within 5 s.
//!
//! Test: add an IPP printer via mock server (fake backend), assert it appears in
//! the list and is selectable as default within 5 s.

use super::printers::{self, FakeCups, PrinterState};
use std::time::{Duration, Instant};

/// BL2473: adding an IPP printer via the fake backend completes within 5 s,
/// the printer appears in the list, and can be set as default.
#[test]
fn bl2473_add_ipp_printer_completes_within_5s_and_is_selectable_as_default() {
 let fake = FakeCups::new();
 printers::install_fake(fake);

 let start = Instant::now();

 // Step 1: validate the IPP URI (must complete instantly).
 printers::validate_ipp_uri("ipp://10.10.1.100/ipp/print")
 .expect("BL2473: valid IPP URI must pass validation");

 // Step 2: add the printer (simulates driver selection + CUPS registration).
 let name = printers::add_printer(
 "Test_IPP_Printer",
 "ipp://10.10.1.100/ipp/print",
 "Test IPP Printer for BL2473",
 )
 .expect("BL2473: add_printer must succeed for valid IPP URI");

 let elapsed = start.elapsed();

 // The entire add flow (validation + driver selection + registration) must
 // complete within 5 seconds per spec.
 assert!(
 elapsed < Duration::from_secs(5),
 "BL2473: IPP printer add took {:?}, must be < 5 s",
 elapsed
 );

 // Step 3: the printer must appear in the list.
 let printers_list = printers::list();
 let added = printers_list
 .iter()
 .find(|p| p.name == name)
 .expect("BL2473: added printer must appear in list()");
 assert_eq!(added.uri, "ipp://10.10.1.100/ipp/print");
 assert_eq!(added.description, "Test IPP Printer for BL2473");
 assert_eq!(added.state, PrinterState::Idle);

 // Step 4: the printer must be selectable as default.
 printers::set_default(&name).expect("BL2473: set_default must succeed for added printer");
 let after_default = printers::list();
 let defaulted = after_default
 .iter()
 .find(|p| p.name == name)
 .expect("BL2473: printer must still be in list after set_default");
 assert!(
 defaulted.is_default,
 "BL2473: printer must be marked as default after set_default"
 );

 printers::remove_fake();
}

/// BL2473: all four pane actions are exposed and functional.
#[test]
fn bl2473_all_pane_actions_work() {
 let fake = FakeCups::with_sample_printers();
 printers::install_fake(fake);

 // 1. List printers (discovery).
 let initial = printers::list();
 assert!(!initial.is_empty(), "BL2473: list must return seeded printers");

 // 2. Add a new printer.
 let new_name = printers::add_printer("BL2473_New", "ipp://10.0.0.99/ipp/print", "New Printer")
 .expect("BL2473: add must succeed");
 let after_add = printers::list();
 assert!(
 after_add.iter().any(|p| p.name == new_name),
 "BL2473: added printer must appear in list"
 );

 // 3. Set default.
 printers::set_default(&new_name).expect("BL2473: set_default must succeed");
 let after_default = printers::list();
 assert!(
 after_default.iter().find(|p| p.name == new_name).unwrap().is_default,
 "BL2473: new printer must be default"
 );

 // 4. Open print queue (validates printer exists).
 printers::open_print_queue(&new_name)
 .expect("BL2473: open_print_queue must succeed for existing printer");

 // 5. Remove.
 printers::remove_printer(&new_name).expect("BL2473: remove must succeed");
 let after_remove = printers::list();
 assert!(
 !after_remove.iter().any(|p| p.name == new_name),
 "BL2473: removed printer must not appear in list"
 );

 printers::remove_fake();
}

/// BL2473: URI validation rejects invalid schemes and empty URIs.
#[test]
fn bl2473_validate_ipp_uri_rejects_invalid_input() {
 assert!(
 printers::validate_ipp_uri("").is_err(),
 "BL2473: empty URI must be rejected"
 );
 assert!(
 printers::validate_ipp_uri("http://printer.local/ipp").is_err(),
 "BL2473: non-IPP scheme must be rejected"
 );
 assert!(
 printers::validate_ipp_uri("ipp://").is_err(),
 "BL2473: URI without host/path must be rejected"
 );
 assert!(
 printers::validate_ipp_uri("ipp://10.10.1.1/ipp/print").is_ok(),
 "BL2473: valid IPP URI must be accepted"
 );
 assert!(
 printers::validate_ipp_uri("ipps://secure.printer.local/ipp/print").is_ok(),
 "BL2473: valid IPPS URI must be accepted"
 );
}

/// BL2473: open_print_queue fails for non-existent printers.
#[test]
fn bl2473_open_print_queue_fails_for_unknown_printer() {
 let fake = FakeCups::new();
 printers::install_fake(fake);

 let result = printers::open_print_queue("NonExistent_Printer");
 assert!(
 result.is_err(),
 "BL2473: open_print_queue must fail for unknown printer"
 );
 assert!(
 result.unwrap_err().contains("not found"),
 "BL2473: error must mention printer not found"
 );

 printers::remove_fake();
}