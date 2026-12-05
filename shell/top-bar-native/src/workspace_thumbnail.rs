use tiny_skia::Pixmap;

/// Paint a capture image into the chooser's premultiplied pixmap. Fit its aspect
/// ratio inside the tile and clip the selection's nested rounded corners.
pub fn draw(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, rgba: &[u8], scale: f32) -> bool {
    let size = (pm.width(), pm.height());
    crate::workspace_thumbnails::blit(pm.data_mut(), size, (x, y, w, h), rgba, scale)
}
