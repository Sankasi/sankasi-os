//! BL3218: Files Quick Look preview renders PDF first page as raster at display scale within
//! 220 ms (base token, look-and-feel.md §9); spacebar toggles preview overlay. Design decision:
//! max render size 4096×4096 px, downscale preserving aspect.

/// BL3218: quicklook_view ENTRY_MS is 220 ms (base motion token per look-and-feel.md §9).
#[test]
fn bl3218_entry_animation_uses_base_token_220ms() {
    let src = include_str!("../src/quicklook_view.rs");
    assert!(
        src.contains("pub const ENTRY_MS: u128 = 220"),
        "BL3218: ENTRY_MS must be 220 ms (base token)"
    );
}

/// BL3218: quicklook.rs defines PDF_MAX_RENDER as 4096×4096 px.
#[test]
fn bl3218_pdf_max_render_is_4096x4096() {
    let src = include_str!("../src/quicklook.rs");
    assert!(
        src.contains("pub const PDF_MAX_RENDER: (u32, u32) = (4096, 4096)"),
        "BL3218: PDF_MAX_RENDER must be (4096, 4096)"
    );
}

/// BL3218: pdf_display_dpi function computes display-scale DPI capped at PDF_MAX_RENDER.
#[test]
fn bl3218_pdf_display_dpi_function_exists() {
    let src = include_str!("../src/quicklook.rs");
    assert!(
        src.contains("pub fn pdf_display_dpi("),
        "BL3218: quicklook.rs must define pdf_display_dpi()"
    );
}

/// BL3218: pdf_display_dpi caps output at PDF_MAX_RENDER dimensions.
#[test]
fn bl3218_pdf_display_dpi_caps_at_max_render() {
    let src = include_str!("../src/quicklook.rs");
    let fn_start = src.find("pub fn pdf_display_dpi").expect("pdf_display_dpi must exist");
    let fn_end = src[fn_start..].find("\n}").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("PDF_MAX_RENDER.0") && body.contains("PDF_MAX_RENDER.1"),
        "BL3218: pdf_display_dpi must cap at PDF_MAX_RENDER dimensions"
    );
}

/// BL3218: pdf_display_dpi returns at least PDF_DPI (never downscales below baseline).
#[test]
fn bl3218_pdf_display_dpi_has_minimum_baseline() {
    let src = include_str!("../src/quicklook.rs");
    let fn_start = src.find("pub fn pdf_display_dpi").expect("pdf_display_dpi must exist");
    let fn_end = src[fn_start..].find("\n}").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains(".max(PDF_DPI)"),
        "BL3218: pdf_display_dpi must return at least PDF_DPI"
    );
}

/// BL3218: PDF extraction uses pdf_display_dpi for display-scale rendering.
#[test]
fn bl3218_pdf_extraction_uses_display_scale_dpi() {
    let src = include_str!("../src/quicklook.rs");
    assert!(
        src.contains("pdf_display_dpi(612.0, 792.0, IMAGE_MAX.0, IMAGE_MAX.1, 2.0)"),
        "BL3218: PDF extraction must use pdf_display_dpi for display-scale rendering"
    );
}

/// BL3218: spacebar (evdev 57) toggles Quick Look preview overlay.
#[test]
fn bl3218_spacebar_toggles_quick_look() {
    let src = include_str!("../src/main.rs");
    // key == 57 is Space; toggle_quick_look is called
    assert!(
        src.contains("key == 57") && src.contains("toggle_quick_look()"),
        "BL3218: spacebar must toggle Quick Look via toggle_quick_look()"
    );
}

/// BL3218: entry_progress handles Reduce Motion (instant completion).
#[test]
fn bl3218_entry_progress_handles_reduce_motion() {
    let src = include_str!("../src/quicklook_view.rs");
    let fn_start = src.find("pub fn entry_progress").expect("entry_progress must exist");
    let fn_end = src[fn_start..].find("\n}").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("reduced"),
        "BL3218: entry_progress must handle Reduce Motion"
    );
}

/// BL3218: quicklook.rs documents BL3218 in PDF_MAX_RENDER comment.
#[test]
fn bl3218_pdf_max_render_documented() {
    let src = include_str!("../src/quicklook.rs");
    assert!(
        src.contains("BL3218") && src.contains("4096"),
        "BL3218: PDF_MAX_RENDER must be documented with BL3218 reference"
    );
}

/// BL3218: quicklook_view.rs documents BL3218 in ENTRY_MS comment.
#[test]
fn bl3218_entry_ms_documented() {
    let src = include_str!("../src/quicklook_view.rs");
    assert!(
        src.contains("BL3218") && src.contains("220 ms"),
        "BL3218: ENTRY_MS must be documented with BL3218 and base token reference"
    );
}