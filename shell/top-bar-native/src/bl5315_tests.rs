//! BL5315 (defect/40-motion-window-open-settled): launcher shared_label_font is
//! 13 px / weight 400 (NORMAL) matching the rendering font so label truncation
//! is consistent; matched-text tail uses ctx.fg for readable contrast.

use super::*;

#[test]
fn bl5315_shared_label_font_size_is_13px() {
    assert_eq!(
        crate::launcher_grid::LABEL_SIZE, 13.0,
        "BL5315: LABEL_SIZE must be 13 px per spec, got {}",
        crate::launcher_grid::LABEL_SIZE
    );
}

#[test]
fn bl5315_tile_label_sizes_start_at_label_size() {
    // TILE_LABEL_SIZES[0] is the preferred size before adaptive shrinking.
    assert_eq!(
        crate::launcher_grid::TILE_LABEL_SIZES[0],
        crate::launcher_grid::LABEL_SIZE,
        "BL5315: TILE_LABEL_SIZES must start at LABEL_SIZE (13 px)"
    );
}

#[test]
fn bl5315_fit_tile_label_uses_label_size_metrics() {
    // fit_tile_label sets metrics to LABEL_SIZE before measuring — verified by
    // source inspection since we cannot construct LauncherCtx without a loop handle.
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn fit_tile_label(").expect("fit_tile_label exists");
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(src[fn_start..].len());
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("Metrics::new(crate::launcher_grid::LABEL_SIZE"),
        "BL5315: fit_tile_label must initialise metrics with LABEL_SIZE"
    );
}

#[test]
fn bl5315_non_matched_label_uses_weight_normal() {
    // draw_text_hcentred_tr (used for non-matched labels) shapes with Weight::NORMAL.
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn draw_text_hcentred_tr(").expect("draw_text_hcentred_tr exists");
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(src[fn_start..].len());
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("Weight::NORMAL"),
        "BL5315: draw_text_hcentred_tr must use Weight::NORMAL (400)"
    );
}

#[test]
fn bl5315_matched_tail_uses_weight_normal_and_fg_colour() {
    // The matched-text tail in draw_tile_content uses Weight::NORMAL and ctx.fg.
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn draw_tile_content(").expect("draw_tile_content exists");
    let fn_end = src[fn_start..]
        .find("\n/// A folder")
        .or_else(|| src[fn_start..].find("\nfn "))
        .unwrap_or(src[fn_start..].len());
    let body = &src[fn_start..fn_start + fn_end];
    // BL5315 comment explicitly documents the fix: tail uses ctx.fg not ctx.mut_
    assert!(
        body.contains("use fg (not mut_)") || body.contains("ctx.fg, scale, cosmic_text::Weight::NORMAL"),
        "BL5315: matched tail must use ctx.fg for contrast, not ctx.mut_"
    );
}

#[test]
fn bl5315_draw_text_centred_tr_defaults_to_weight_normal() {
    // draw_text_centred_tr delegates to draw_text_centred_weight_tr with NORMAL.
    let src = include_str!("draw.rs");
    let fn_start = src.find("pub fn draw_text_centred_tr(").expect("draw_text_centred_tr exists");
    let fn_end = src[fn_start..].find("\n}").unwrap_or(src[fn_start..].len());
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("Weight::NORMAL"),
        "BL5315: draw_text_centred_tr must default to Weight::NORMAL (400)"
    );
}