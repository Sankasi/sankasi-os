//! BL9275 (astra46/alt-tab-active-circle): icon theme glyph rendering for the
//! alt-tab switcher. This module provides a stub `render` function that returns
//! `None` when no icon theme backend is available; the caller falls back to
//! drawing without a glyph. A full implementation would load glyphs from the
//! system icon theme (e.g. via librsvg or a font atlas) and rasterise them at
//! the requested pixel size in the given colour.

/// A rasterised glyph bitmap returned by [`render`].
pub struct Bitmap {
    /// Width in logical pixels (before scale).
    pub width: u32,
    /// Height in logical pixels (before scale).
    pub height: u32,
    /// Scale factor applied to width/height for physical pixel dimensions.
    pub scale: u32,
    /// RGBA pixel data, row-major, `width * scale * height * scale * 4` bytes.
    pub pixels: Vec<u8>,
}

/// Render the named `glyph` at `size_px` logical pixels in the given RGB
/// `colour`. Returns `None` when the glyph cannot be rendered (no icon theme
/// backend, missing glyph, etc.). The caller should fall back gracefully.
pub fn render(_glyph: &str, _size_px: u32, _colour: [u8; 3]) -> Option<Bitmap> {
    // Stub: no icon theme backend compiled into the compositor yet.
    // BL9275's switcher code handles None by skipping the glyph overlay.
    None
}