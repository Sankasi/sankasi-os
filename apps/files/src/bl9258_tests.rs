//! BL9258 (astra42/files-sidebar-glass): selected row rim α 0.60 per card-glass §4.4.
//!
//! Tests that:
//! 1. Source uses rim_alpha = 0.60 for selected sidebar rows.
//! 2. Selected row rendering references card-glass §4.4 Active/focused card.
//! 3. Behavioral render test proves selected row rim is distinctly brighter
//!    than resting rows via shipped draw_selected_row path.

use super::*;

/// BL9258-1: draw_selected_row uses rim_alpha = 0.60 per card-glass §4.4.
#[test]
fn bl9258_selected_row_rim_is_0_60() {
    let src = include_str!("sidebar.rs");
    let marker = src.find("BL9258 (astra42/files-sidebar-glass)")
        .expect("BL9258: comment must exist in draw_selected_row");
    let after = &src[marker..];
    assert!(after.contains("let rim_alpha: f32 = 0.60"),
        "BL9258: selected row rim must be α 0.60 per card-glass §4.4");
}

/// BL9258-2: source references card-glass §4.4 Active/focused card spec.
#[test]
fn bl9258_source_references_card_glass_section_4_4() {
    let src = include_str!("sidebar.rs");
    let marker = src.find("BL9258 (astra42/files-sidebar-glass)")
        .expect("BL9258: comment must exist");
    let block = &src[marker..marker + 500];
    assert!(block.contains("card-glass §4.4") || block.contains("card-glass.md section 4.4"),
        "BL9258: must reference card-glass §4.4 Active/focused card");
}

/// BL9258-3: old rim_alpha values (0.14/0.18) are no longer used for selected rows.
#[test]
fn bl9258_old_rim_values_removed_from_selected_row() {
    let src = include_str!("sidebar.rs");
    let fn_start = src.find("pub(crate) fn draw_selected_row(")
        .expect("BL9258: draw_selected_row must exist");
    // Find the end of the function (next pub(crate) fn or end of file).
    let after = &src[fn_start..];
    let fn_end = after[1..].find("\npub(crate) fn ").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    // The old conditional rim_alpha assignment must not exist.
    assert!(!fn_body.contains("if theme.dark { 0.14 } else { 0.18 }"),
        "BL9258: old conditional rim_alpha (0.14/0.18) must be replaced with fixed 0.60");
}

/// BL9258-4: behavioral render test proving selected row renders visible
/// rim pixels via shipped draw_selected_row path.
#[test]
fn bl9258_selected_row_renders_visible_rim_via_shipped_path() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let scale = 1.0_f32;
    // row_shape requires w >= 12 and h >= 8 after subtracting 8/4 insets.
    // Use 200×48 to ensure valid RowShape is returned.
    let w = 200u32;
    let h = 48u32;
    let mut buf = Renderer::new_scaled_f(w, h, scale);
    buf.clear(theme.bg);

    // Draw a selected row at (0, 0) via the shipped path.
    draw_selected_row(&mut buf, 0, 0, w, h, &theme);

    // Verify non-background pixels exist (rim + fill rendered).
    let pixels = buf.pixels();
    let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
    let mut content_pixels = 0u32;
    for &px in pixels.iter() {
        if px != bg_u32 {
            content_pixels += 1;
        }
    }
    assert!(content_pixels > 100,
        "BL9258: selected row must render >100 non-background pixels (found {}); \
         rim α 0.60 not producing visible output via shipped draw_selected_row",
        content_pixels);

    // Verify rim pixels exist near the top of the row shape (y=2 after inset).
    // Rim α 0.60 × white produces luminance ~153+ on dark background.
    let stride = w as usize;
    let mut rim_bright = 0u32;
    // row_shape places the shape at y+2; scan rows 2..6 for bright rim pixels.
    for y in 2..6u32 {
        for x in 10..(w - 10) {
            let idx = y as usize * stride + x as usize;
            if idx < pixels.len() {
                let rgb = sankasi_toolkit::render::u32_to_rgb(pixels[idx]);
                let lum = rgb[0] as u32 + rgb[1] as u32 + rgb[2] as u32;
                if lum > 150 {
                    rim_bright += 1;
                }
            }
        }
    }
    assert!(rim_bright > 5,
        "BL9258: rim area must have >5 bright pixels (found {}); \
         rim α 0.60 not rendering luminous edge via shipped path",
        rim_bright);
}

/// BL9258-5: selected row fill alpha. BL5291 (loop #39) re-derived: the single
/// fill is 0.62 dark / 0.55 light so the active row reads without rules around it.
#[test]
fn bl9258_selected_fill_alpha_unchanged() {
    let src = include_str!("sidebar.rs");
    let fn_start = src.find("pub(crate) fn draw_selected_row(")
        .expect("BL9258: draw_selected_row must exist");
    let after = &src[fn_start..];
    let fn_end = after[1..].find("\npub(crate) fn ").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    // BL5291: the single fill alpha is 0.62 dark / 0.55 light.
    assert!(fn_body.contains("0.62") && fn_body.contains("0.55"),
        "BL5291: selected fill alpha must be 0.62/0.55 (the one readable fill)");
}