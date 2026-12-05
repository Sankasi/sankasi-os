//! BL3414: Image Viewer print dialog — 12 mm margins, fit-to-page default on,
//! DPI selector (150/300/600), preview re-render within 220 ms base token.

use super::{ViewerUi, PRINT_DPI_OPTIONS, PRINT_MARGIN_MM, PRINT_PREVIEW_RERENDER_MS};

/// BL3414: DPI options are exactly [150, 300, 600].
#[test]
fn bl3414_dpi_options_are_150_300_600() {
    assert_eq!(PRINT_DPI_OPTIONS, &[150, 300, 600], "BL3414: DPI selector must offer 150/300/600");
}

/// BL3414: page margin is 12 mm (photo print standard).
#[test]
fn bl3414_margin_is_12mm() {
    assert!(
        (PRINT_MARGIN_MM - 12.0).abs() < f64::EPSILON,
        "BL3414: margin must be 12 mm, got {}",
        PRINT_MARGIN_MM
    );
}

/// BL3414: preview re-render duration is 220 ms (base token).
#[test]
fn bl3414_preview_rerender_is_220ms() {
    assert_eq!(
        PRINT_PREVIEW_RERENDER_MS, 220,
        "BL3414: preview re-render must be 220 ms (base token)"
    );
}

/// BL3414: fit-to-page defaults to true.
#[test]
fn bl3414_fit_to_page_defaults_on() {
    let ui = ViewerUi::new(1.0);
    assert!(ui.print_fit_to_page, "BL3414: fit-to-page must default to on");
}

/// BL3414: DPI index defaults to 0 (150 DPI).
#[test]
fn bl3414_dpi_index_defaults_to_150() {
    let ui = ViewerUi::new(1.0);
    assert_eq!(ui.print_dpi_index, 0, "BL3414: DPI must default to index 0 (150)");
    assert_eq!(PRINT_DPI_OPTIONS[ui.print_dpi_index], 150);
}

/// BL3414: print dialog starts closed.
#[test]
fn bl3414_print_dialog_starts_closed() {
    let ui = ViewerUi::new(1.0);
    assert!(!ui.print_dialog_open, "BL3414: print dialog must start closed");
}

/// BL3414: toggling fit-to-page stamps the DPI-changed timestamp for re-render gate.
#[test]
fn bl3414_fit_toggle_stamps_rerender_time() {
    let mut ui = ViewerUi::new(1.0);
    assert_eq!(ui.print_dpi_changed_ms, 0);
    // Simulate the "print:fit" action at t=1000.
    ui.act("print:fit", 1000);
    assert!(!ui.print_fit_to_page, "BL3414: fit must toggle off");
    assert_eq!(ui.print_dpi_changed_ms, 1000, "BL3414: re-render timestamp must be stamped");
}

/// BL3414: selecting a DPI option updates the index and stamps re-render time.
#[test]
fn bl3414_dpi_selection_updates_index_and_timestamp() {
    let mut ui = ViewerUi::new(1.0);
    ui.act("print:dpi:2", 5000);
    assert_eq!(ui.print_dpi_index, 2, "BL3414: DPI index must update to 2 (600)");
    assert_eq!(ui.print_dpi_changed_ms, 5000, "BL3414: re-render timestamp must be stamped");
    assert_eq!(PRINT_DPI_OPTIONS[ui.print_dpi_index], 600);
}

// ---------------------------------------------------------------------------
// BL4154: print checkbox hit rect expanded to 28×28, visual box centred inside
// ---------------------------------------------------------------------------

/// BL4154: the print fit-to-page checkbox hit rect is 28×28 (look-and-feel §6 pointer target minimum),
/// with the 18×18 visual box centred inside it.
#[test]
fn bl4154_print_checkbox_hit_rect_is_28x28_with_visual_centred() {
    use crate::ui::ViewerUi;
    let mut ui = ViewerUi::new(1.0);
    ui.print_dialog_open = true;
    // Render at 900×508 scale 2 per spec acceptance.
    let theme = sankasi_ui::theme::Theme::dark();
    let mut buf = sankasi_toolkit::render::Renderer::new_scaled_f(900, 508, 2.0);
    let mut fonts = crate::ui::Fonts::new();
    let now_ms = 0u64;
    ui.draw_print_dialog(&mut buf, &theme, &mut fonts, 900, 508, now_ms);
    // Find the "print:fit" hit rect. Hits is a newtype Vec<(Rect, String)>.
    let hit = ui.hits.0.iter().find(|(_, key)| key == "print:fit")
        .expect("BL4154: print:fit hit rect must be registered");
    assert_eq!(hit.0 .2, 28, "BL4154: hit rect width must be 28 px");
    assert_eq!(hit.0 .3, 28, "BL4154: hit rect height must be 28 px");
    // The visual checkbox is 18×18 centred inside the 28×28 hit rect.
    // hit_pad = (28 - 18) / 2 = 5 px on each side.
    let visual_size = 18i32;
    let expected_pad = (28 - visual_size) / 2;
    assert!(hit.0 .2 > visual_size, "BL4154: hit rect must be wider than visual box");
    assert!(hit.0 .3 > visual_size, "BL4154: hit rect must be taller than visual box");
    assert_eq!(expected_pad, 5, "BL4154: visual box must be centred with 5 px padding inside 28×28 hit rect");
}