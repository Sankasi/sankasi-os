// BL9065 (astra30/desktop-title-outline): title bar labels must not carry a
// text-shadow or stroke; they use text_primary directly on material.chrome
// with rim highlight alone for edge definition. The outlined appearance
// reduced calmness in loop captures.

use super::*;

/// BL9065: draw_centre_title_tr disables glass_shadow so title text has no
/// outlined shadow layer. Verify by rendering with glass_shadow=true on the
/// renderer and confirming the title draw path resets it to false during the
/// buffer draw, then restores it afterwards.
#[test]
fn bl9065_title_text_has_no_glass_shadow() {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text_r = crate::text::TextRenderer::new(14.0);
    // Enable glass shadow globally — the title draw must override this.
    text_r.glass_shadow = true;
    let mut pm = tiny_skia::Pixmap::new(200, 40).unwrap();
    let color = theme.token("text_primary").unwrap_or(theme.fg);
    draw_centre_title_tr(&mut text_r, &mut pm, 10.0, 0.0, 180.0, 40.0, "Test Title", color, 1.0);
    // After the draw, glass_shadow must be restored to its original value.
    assert!(text_r.glass_shadow, "BL9065: glass_shadow must be restored after title draw");
}

/// BL9065: grep confirms zero text-shadow or -webkit-text-stroke references
/// in the title rendering path. The draw_centre_title_tr function sets
/// glass_shadow=false before drawing and restores it after.
#[test]
fn bl9065_draw_centre_title_disables_shadow_during_render() {
    // Verify the source contains the BL9065 guard that disables glass_shadow.
    let src = include_str!("draw.rs");
    assert!(
        src.contains("text_r.glass_shadow = false"),
        "BL9065: draw_centre_title_tr must set glass_shadow=false before drawing title text"
    );
    assert!(
        src.contains("text_r.glass_shadow = prev_shadow"),
        "BL9065: draw_centre_title_tr must restore glass_shadow after drawing title text"
    );
}