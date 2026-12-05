//! BL2998: Save as PDF virtual printer — headless tests for the model layer.

use sankasi_print::dialog::PrintDialog;
use sankasi_print::fake::{printer, serve, FakeCups, Shared};
use sankasi_print_dialog::view::*;
use std::sync::{Arc, Mutex};

fn cups(printers: Vec<sankasi_print::fake::FakePrinter>) -> Shared {
    Arc::new(Mutex::new(FakeCups {
        printers,
        ..Default::default()
    }))
}

fn normal_view() -> DialogView {
    let c = cups(vec![
        printer("Office_Laser", "Second floor", 3, "na_letter_8.5x11in", 3),
    ]);
    DialogView::new(PrintDialog::open(serve(c)))
}

// -- Constants ---------------------------------------------------------------

#[test]
fn bl2998_save_as_pdf_printer_name() {
    assert_eq!(SAVE_AS_PDF_PRINTER, "Save as PDF");
}

#[test]
fn bl2998_default_pdf_filename() {
    assert_eq!(DEFAULT_PDF_FILENAME, "document.pdf");
}

#[test]
fn bl2998_toast_display_ms_is_3000() {
    assert_eq!(TOAST_DISPLAY_MS, 3000, "BL2998: toast must display for 3 seconds");
}

#[test]
fn bl2998_a3_in_paper_sizes() {
    assert!(PAPER_SIZES.contains(&"A3"), "BL2998: A3 must be available for page setup");
}

// -- Paper dimensions ---------------------------------------------------------

#[test]
fn bl2998_a3_dimensions_mm() {
    let (w, h) = paper_dimensions_mm("A3");
    assert!((w - 297.0).abs() < 0.1, "BL2998: A3 width must be 297 mm, got {w}");
    assert!((h - 420.0).abs() < 0.1, "BL2998: A3 height must be 420 mm, got {h}");
}

#[test]
fn bl2998_a4_dimensions_mm() {
    let (w, h) = paper_dimensions_mm("A4");
    assert!((w - 210.0).abs() < 0.1);
    assert!((h - 297.0).abs() < 0.1);
}

#[test]
fn bl2998_unknown_paper_defaults_to_a4() {
    let (w, h) = paper_dimensions_mm("Custom");
    assert!((w - 210.0).abs() < 0.1, "unknown paper must default to A4 width");
    assert!((h - 297.0).abs() < 0.1);
}

// -- Virtual printer selection -------------------------------------------------

#[test]
fn bl2998_select_save_as_pdf_sets_flag() {
    let mut v = normal_view();
    assert!(!v.save_as_pdf);
    v.select_save_as_pdf();
    assert!(v.save_as_pdf, "BL2998: select_save_as_pdf must set save_as_pdf flag");
}

#[test]
fn bl2998_deselect_save_as_pdf_clears_flag() {
    let mut v = normal_view();
    v.select_save_as_pdf();
    v.deselect_save_as_pdf();
    assert!(!v.save_as_pdf, "BL2998: deselect must clear save_as_pdf flag");
}

#[test]
fn bl2998_is_virtual_printer_reflects_state() {
    let mut v = normal_view();
    assert!(!v.is_virtual_printer());
    v.select_save_as_pdf();
    assert!(v.is_virtual_printer(), "BL2998: is_virtual_printer must reflect save_as_pdf");
}

// -- PDF output path -----------------------------------------------------------

#[test]
fn bl2998_pdf_output_path_combines_folder_and_filename() {
    let mut v = normal_view();
    v.destination_folder = "/home/user/Documents".to_string();
    v.pdf_filename = "report.pdf".to_string();
    let path = v.pdf_output_path();
    assert_eq!(path.to_str().unwrap(), "/home/user/Documents/report.pdf");
}

#[test]
fn bl2998_default_pdf_filename_is_set() {
    let v = normal_view();
    assert_eq!(v.pdf_filename, DEFAULT_PDF_FILENAME);
}

// -- PDF generation ------------------------------------------------------------

#[test]
fn bl2998_generate_pdf_bytes_starts_with_pdf_header() {
    let pdf = generate_pdf_bytes("A3", false, [10, 10, 10, 10]);
    assert!(pdf.starts_with(b"%PDF"), "BL2998: output must be valid PDF");
}

#[test]
fn bl2998_generate_pdf_a3_portrait_dimensions() {
    let pdf = generate_pdf_bytes("A3", false, [10, 10, 10, 10]);
    let s = String::from_utf8_lossy(&pdf);
    // A3 portrait: 297×420 mm → 841.89×1190.55 pt
    assert!(s.contains("841.89"), "BL2998: A3 portrait MediaBox width must be ~841.89 pt");
    assert!(s.contains("1190.55"), "BL2998: A3 portrait MediaBox height must be ~1190.55 pt");
}

#[test]
fn bl2998_generate_pdf_a3_landscape_swaps_dimensions() {
    let pdf = generate_pdf_bytes("A3", true, [10, 10, 10, 10]);
    let s = String::from_utf8_lossy(&pdf);
    // A3 landscape: 420×297 mm → 1190.55×841.89 pt
    assert!(s.contains("1190.55"), "BL2998: A3 landscape MediaBox width must be ~1190.55 pt");
    assert!(s.contains("841.89"), "BL2998: A3 landscape MediaBox height must be ~841.89 pt");
}

#[test]
fn bl2998_generate_pdf_ends_with_eof() {
    let pdf = generate_pdf_bytes("A4", false, [10, 10, 10, 10]);
    let s = String::from_utf8_lossy(&pdf);
    assert!(s.ends_with("%%EOF"), "BL2998: PDF must end with %%EOF marker");
}

// -- Atomic write --------------------------------------------------------------

#[test]
fn bl2998_atomic_write_creates_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.pdf");
    let data = b"%PDF-1.4 test";
    let written = atomic_write_pdf(&path, data).unwrap();
    assert_eq!(written, data.len());
    assert!(path.exists(), "BL2998: atomic write must create target file");
    let contents = std::fs::read(&path).unwrap();
    assert_eq!(contents, data);
}

#[test]
fn bl2998_atomic_write_overwrites_existing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overwrite.pdf");
    std::fs::write(&path, b"old").unwrap();
    atomic_write_pdf(&path, b"new").unwrap();
    let contents = std::fs::read(&path).unwrap();
    assert_eq!(contents, b"new", "BL2998: atomic write must overwrite existing file");
}

// -- Toast state ---------------------------------------------------------------

#[test]
fn bl2998_toast_is_visible_initially() {
    let toast = SaveToast::new("/tmp/test.pdf".to_string());
    assert!(toast.is_visible(), "BL2998: toast must be visible immediately after creation");
}

#[test]
fn bl2998_toast_containing_folder() {
    let toast = SaveToast::new("/home/user/Documents/report.pdf".to_string());
    assert_eq!(toast.containing_folder(), Some("/home/user/Documents"));
}

#[test]
fn bl2998_toast_containing_folder_root() {
    let toast = SaveToast::new("/report.pdf".to_string());
    assert_eq!(toast.containing_folder(), Some("/"));
}

// -- Answer serialization ------------------------------------------------------

#[test]
fn bl2998_answer_save_as_pdf_outcome() {
    let v = normal_view();
    let outcome = Outcome::SaveAsPdf {
        path: "/home/user/doc.pdf".to_string(),
        media: "A3".to_string(),
        orientation_landscape: true,
        margins_mm: [10, 10, 10, 10],
    };
    let answer = v.answer(&outcome);
    assert_eq!(answer.outcome, "save_as_pdf");
    assert_eq!(answer.printer, "/home/user/doc.pdf");
    assert_eq!(answer.media, "A3");
    assert_eq!(answer.copies, 1);
}

#[test]
fn bl2998_answer_save_as_pdf_portrait_orientation() {
    let v = normal_view();
    let outcome = Outcome::SaveAsPdf {
        path: "/tmp/out.pdf".to_string(),
        media: "A4".to_string(),
        orientation_landscape: false,
        margins_mm: [10, 10, 10, 10],
    };
    let answer = v.answer(&outcome);
    assert_eq!(
        answer.orientation_requested,
        sankasi_print::ppd::PORTRAIT,
        "BL2998: portrait must map to PORTRAIT constant"
    );
}

#[test]
fn bl2998_answer_save_as_pdf_landscape_orientation() {
    let v = normal_view();
    let outcome = Outcome::SaveAsPdf {
        path: "/tmp/out.pdf".to_string(),
        media: "A3".to_string(),
        orientation_landscape: true,
        margins_mm: [10, 10, 10, 10],
    };
    let answer = v.answer(&outcome);
    assert_eq!(
        answer.orientation_requested,
        sankasi_print::ppd::LANDSCAPE,
        "BL2998: landscape must map to LANDSCAPE constant"
    );
}

// -- Full lifecycle: select → configure → save ---------------------------------

#[test]
fn bl2998_full_save_as_pdf_lifecycle() {
    let mut v = normal_view();
    v.select_save_as_pdf();
    v.paper = "A3".to_string();
    v.orientation = sankasi_print::ppd::LANDSCAPE;
    v.pdf_filename = "test_output.pdf".to_string();
    let dir = tempfile::tempdir().unwrap();
    v.destination_folder = dir.path().to_str().unwrap().to_string();

    let outcome = v.save_as_pdf_action();
    match &outcome {
        Outcome::SaveAsPdf { path, media, orientation_landscape, .. } => {
            assert!(path.ends_with("test_output.pdf"));
            assert_eq!(media, "A3");
            assert!(*orientation_landscape);
            // Verify file was actually written.
            assert!(std::path::Path::new(path).exists(), "BL2998: PDF file must exist on disk");
            let contents = std::fs::read(path).unwrap();
            assert!(contents.starts_with(b"%PDF"), "BL2998: saved file must be valid PDF");
        }
        _ => panic!("BL2998: save_as_pdf_action must return SaveAsPdf outcome"),
    }
    // Toast must be set.
    assert!(v.save_toast.is_some(), "BL2998: toast must be shown after successful save");
    assert!(v.save_toast.as_ref().unwrap().is_visible());
}

#[test]
fn bl2998_print_returns_none_when_virtual_printer_selected() {
    let mut v = normal_view();
    v.select_save_as_pdf();
    let outcome = v.print();
    assert_eq!(outcome, Outcome::None, "BL2998: print() must return None for virtual printer");
}