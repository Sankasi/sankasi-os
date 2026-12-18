//! BL3470 to BL3474: the glyphs of docs/design/settings-search-links-reset.md (the design team's 24 px line set: `link.svg` and `check.svg` are her
//! files; the alert, undo and slashed magnifier follow the same 2 px round stroke), rasterised for the buffer's scale and tinted.
use sankasi_toolkit::icons::{blit_icon, svg_icon, IconBitmap};
use sankasi_toolkit::render::Renderer;
use std::cell::RefCell;
use std::collections::HashMap;


#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Glyph {
    Link,
    /// BL3900: the 16 px mark after the "Learn more" label (the 24 px line set's external-link).
    ExternalLink,
    Check,
    Alert,
    Undo,
    SearchSlash,
    /// BL3526: the fingerprint of the Biometrics pane (docs/design/icons/fingerprint.svg).
    Fingerprint,
    /// BL4063: crisp vector Wi-Fi offline glyph replacing the soft raster illustration.
    WifiOffline,
    /// BL9883: the Wi-Fi pane's master-card glyph (the same 2 px stroke line set as wifi-offline).
    Wifi,
    /// BL9958: the title row's Back / Forward chevrons (the 2 px round stroke of the line set above).
    ChevronLeft,
    ChevronRight,
}

pub const LINK_SVG: &str = include_str!("../../../design/icons/settings-ui/link.svg");
const EXTERNAL_LINK_SVG: &str = include_str!("../../../design/icons/settings-ui/external-link.svg");
pub const CHECK_SVG: &str = include_str!("../../../design/icons/settings-ui/check.svg");
const ALERT_SVG: &str = include_str!("../../../design/icons/settings-ui/alert.svg");
const UNDO_SVG: &str = include_str!("../../../design/icons/settings-ui/undo.svg");
const SEARCH_SLASH_SVG: &str = include_str!("../../../design/icons/settings-ui/search-slash.svg");
const FINGERPRINT_SVG: &str = include_str!("../../../design/icons/settings-ui/fingerprint.svg");
/// BL9883: the Wi-Fi glyph of the pane's master card (wifi-offline without its slash).
pub const WIFI_SVG: &str = include_str!("../../../design/icons/settings-ui/wifi.svg");
pub const WIFI_OFFLINE_SVG: &str = include_str!("../../../design/icons/settings-ui/wifi-offline.svg");
/// BL9958: the title row's Back / Forward chevrons.
pub const CHEVRON_LEFT_SVG: &str = include_str!("../../../design/icons/settings-ui/chevron-left.svg");
pub const CHEVRON_RIGHT_SVG: &str = include_str!("../../../design/icons/settings-ui/chevron-right.svg");

fn svg_of(g: Glyph) -> &'static str {
    match g {
        Glyph::Link => LINK_SVG,
        Glyph::ExternalLink => EXTERNAL_LINK_SVG,
        Glyph::Check => CHECK_SVG,
        Glyph::Alert => ALERT_SVG,
        Glyph::Undo => UNDO_SVG,
        Glyph::SearchSlash => SEARCH_SLASH_SVG,
        Glyph::Fingerprint => FINGERPRINT_SVG,
        Glyph::WifiOffline => WIFI_OFFLINE_SVG,
        Glyph::Wifi => WIFI_SVG,
        Glyph::ChevronLeft => CHEVRON_LEFT_SVG,
        Glyph::ChevronRight => CHEVRON_RIGHT_SVG,
    }
}

thread_local! {
    static GLYPHS: RefCell<HashMap<(Glyph, u32, u32, [u8; 3]), Option<IconBitmap>>> = RefCell::new(HashMap::new());
}

/// Draw `g` as a `size` px square at (x, y), tinted `c` at `alpha` over what is there.
pub fn draw_glyph(buf: &mut Renderer, g: Glyph, size: u32, x: i32, y: i32, c: [u8; 3], alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let scale = buf.scale_f().ceil().max(1.0) as u32;
    let bmp = GLYPHS.with(|m| m.borrow_mut().entry((g, size, scale, c)).or_insert_with(|| svg_icon(svg_of(g), size, scale, c)).clone());
    let Some(mut bmp) = bmp else { return };
    if alpha < 1.0 {
        // BL5276: chunks_exact_mut with constant chunk size 4 for RGBA pixels
        for px in bmp.pixels.as_chunks_mut::<4>().0 {
            px[3] = (px[3] as f32 * alpha).round() as u8;
        }
    }
    blit_icon(buf, &bmp, x, y);
}

