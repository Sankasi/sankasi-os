//! BL1626: the colour Settings tiles (docs/design/settings-icons.md): `settings-<icon_name>.svg`, a 20 px logical rounded
//! gradient tile with a white glyph, theme-invariant. Loaded from the installed `/usr/share/sankasi/icons/settings`
//! (the deb ships design/icons/settings there), `SANKASI_SETTINGS_ICON_DIR`, or the source tree when run from it.

use sankasi_toolkit::icons::IconBitmap;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// The tile's logical size.
pub(crate) const TILE_PX: u32 = 22;

fn dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(d) = std::env::var("SANKASI_SETTINGS_ICON_DIR") { v.push(PathBuf::from(d)); }
    v.push(PathBuf::from("/usr/share/sankasi/icons/settings"));
    v.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/icons/settings")));
    v
}

/// The tile SVG for icon `name`, None when no directory has the file.
pub(crate) fn path_of(name: &str) -> Option<PathBuf> {
    dirs().into_iter().map(|d| d.join(format!("settings-{name}.svg"))).find(|p| p.is_file())
}

/// The tile for `name` rasterised for a buffer at `scale` (physical px = 20 * scale); None when the file is missing.
pub(crate) fn render(name: &str, scale: u32) -> Option<IconBitmap> {
    static C: OnceLock<Mutex<HashMap<(String, u32), Option<IconBitmap>>>> = OnceLock::new();
    let scale = scale.max(1);
    let cache = C.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (name.to_string(), scale);
    if let Some(hit) = cache.lock().ok()?.get(&key) { return hit.clone(); }
    let bmp = path_of(name).and_then(|p| sankasi_toolkit::icon_theme::render_file_scaled(&p, TILE_PX, scale, [0, 0, 0]));
    cache.lock().ok()?.insert(key, bmp.clone());
    bmp
}

/// Draw the tile at logical `(x, y)`; false when the file is missing (the caller draws the placeholder square).
pub(crate) fn draw(buf: &mut sankasi_toolkit::render::Renderer, name: &str, x: i32, y: i32) -> bool {
    let scale = buf.scale_f().ceil().max(1.0) as u32;
    match render(name, scale) {
        Some(bmp) => { sankasi_toolkit::icons::blit_icon(buf, &bmp, x, y); true }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL4250: every sidebar panel icon renders non-placeholder pixels.
    /// A tile that fails to load produces a solid-colour placeholder square;
    /// this test verifies each declared icon name resolves to an SVG with
    /// actual glyph content (at least 20 % non-background pixels).
    #[test]
    fn bl4250_sidebar_icons_render_non_placeholder_pixels() {
        // BL4268: icon names must match Panel::icon_name() in panels/mod.rs.
        // font→palette, scanner→printer, share→wifi, lock→shield, drive-harddisk→storage.
        let icons: &[&str] = &[
            "desktop", "ethernet", "bluetooth", "volume-high", "battery-full",
            "user", "image", "keyboard", "palette", "palette", "mouse", "clock",
            "bell", "shield", "settings", "shopping-bag", "play", "printer",
            "printer", "globe", "accessibility", "info", "refresh", "wifi",
            "shield", "moon", "storage", "biometrics", "security",
            // BL10006: the Lock Screen and Sharing rows ask for "lock" and
            // "share"; the tiles must exist and carry glyph pixels.
            "lock", "share",
            // BL9991: the Assistant, Autofill & Passwords and Backups tiles.
            "assistant", "autofill", "backup", "transfer", "fingerprint", "hard-drive",
        ];
        let mut missing = Vec::new();
        let mut placeholder = Vec::new();
        for name in icons {
            let bmp = match render(name, 1) {
                Some(b) => b,
                None => { missing.push(*name); continue; }
            };
            // IconBitmap.pixels is RGBA (4 bytes per pixel). Count pixels
            // whose alpha channel is non-zero (visible glyph content).
            let total = (bmp.width * bmp.height) as usize;
            if total == 0 { placeholder.push(*name); continue; }
            let visible = bmp.pixels.chunks(4)
                .filter(|px| px.len() == 4 && px[3] > 0)
                .count();
            // Require at least 20 % of pixels to have non-zero alpha.
            if visible * 5 < total {
                placeholder.push(*name);
            }
        }
        assert!(missing.is_empty(),
            "BL4250: sidebar icons missing SVG files: {:?}", missing);
        assert!(placeholder.is_empty(),
            "BL4250: sidebar icons render as placeholder (< 20% glyph pixels): {:?}", placeholder);
    }

    /// BL10006 (settings/sidebar-icons-lock-sharing-blank): the Lock Screen and
    /// Sharing sidebar rows (and the AirDrop Handoff row, which shares the
    /// "share" tile) render real tiles, not the plain placeholder square the
    /// PC5 capture caught. Exercises the shipped loader — the same
    /// `tile_icons::draw` call the sidebar makes in main.rs — at both scales:
    /// the tile file must exist, rasterise, carry glyph pixels and draw.
    #[test]
    fn bl10006_lock_and_share_tiles_render_glyphs() {
        for (row, icon) in [("Lock Screen", "lock"), ("Sharing", "share"), ("AirDrop Handoff", "share")] {
            for &scale in &[1u32, 2] {
                let path = path_of(icon);
                assert!(path.is_some(), "BL10006: the {icon} tile SVG is missing ({row} row, scale {scale})");
                let bmp = render(icon, scale).unwrap_or_else(|| panic!("BL10006: the {icon} tile does not rasterise ({row} row, scale {scale})"));
                let total = (bmp.width * bmp.height) as usize;
                assert!(total > 0, "BL10006: the {icon} tile rasterised empty ({row} row, scale {scale})");
                let visible = bmp.pixels.chunks(4).filter(|px| px.len() == 4 && px[3] > 0).count();
                assert!(visible * 5 >= total,
                    "BL10006: the {icon} tile for the {row} row renders as a placeholder at scale {scale} ({visible} of {total} px glyph)");
                // and the shipped draw path reports success (no placeholder square)
                let mut buf = sankasi_toolkit::render::Renderer::new(24, 24);
                assert!(draw(&mut buf, icon, 0, 0),
                    "BL10006: draw() fell back to the placeholder square for {icon} ({row} row, scale {scale})");
            }
        }
    }
}
