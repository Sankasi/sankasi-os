//! Vector icon rendering for Sankasi toolkit.
//!
//! Loads SVG path data from `design/icons.json` (shipped in the repo under a
//! permissive licence), rasterizes at 16 or 20 px via resvg/tiny-skia, and
//! tints with the current theme foreground token. Icons are cached per size
//! and colour to avoid re-rasterization on every frame.

use std::collections::HashMap;
use tiny_skia::{Pixmap, Transform};
use usvg::{Options, Tree};

/// A rendered icon bitmap (RGBA8888, row-major).
#[derive(Clone)]
pub struct IconBitmap {
    /// Logical size (what the caller asked for).
    pub width: u32,
    pub height: u32,
    /// Physical pixels per logical pixel the bitmap was rasterised at; `pixels` is `width * scale` x `height * scale`.
    pub scale: u32,
    pub pixels: Vec<u8>,
}

/// Cache of rasterized icons keyed by (name, size_px, fg_colour).
pub struct IconCache {
    /// Raw SVG path data from icons.json, keyed by icon name.
    paths: HashMap<String, String>,
    /// Rasterized bitmaps keyed by (name, size_bits, r, g, b).
    cache: HashMap<(String, u32, u8, u8, u8), IconBitmap>,
    /// Buffer scale icons are rasterised at (1 = logical size).
    scale: u32,
}

impl Default for IconCache {
    fn default() -> Self {
        Self::new()
    }
}

impl IconCache {
    /// Load icon path data from the embedded icons.json manifest.
    pub fn new() -> Self {
        let json_data = include_str!("../../../design/icons.json");
        let paths = parse_icon_paths(json_data);
        Self {
            paths,
            cache: HashMap::new(),
            scale: 1,
        }
    }

    /// Rasterise icons at `scale` physical pixels per logical pixel from now on (the app's buffer scale), so they stay
    /// sharp on a scaled output. Cached bitmaps of another scale are dropped.
    pub fn set_scale(&mut self, scale: u32) {
        let scale = scale.max(1);
        if scale != self.scale {
            self.scale = scale;
            self.cache.clear();
        }
    }

    /// Get or render an icon at the given size with the given foreground colour.
    /// Returns None if the icon name is not found in the manifest.
    pub fn get(&mut self, name: &str, size_px: u32, fg: [u8; 3]) -> Option<IconBitmap> {
        let key_bits = size_px;
        let key = (name.to_string(), key_bits, fg[0], fg[1], fg[2]);
        if let Some(bmp) = self.cache.get(&key) {
            return Some(bmp.clone());
        }

        // The Sankasi icon theme is the source of truth; the legacy path manifest only fills what it lacks.
        if let Some(bmp) = crate::icon_theme::render_scaled(name, size_px, self.scale, fg) {
            self.cache.insert(key, bmp.clone());
            return Some(bmp);
        }

        // Resolve aliases first.
        let resolved_name = resolve_alias(name);
        let path_data = self.paths.get(resolved_name)?;

        let bmp = rasterize_icon(path_data, size_px, self.scale, fg)?;
        self.cache.insert(key, bmp.clone());
        Some(bmp)
    }

    /// Check if an icon name exists in the manifest (after alias resolution).
    pub fn has(&self, name: &str) -> bool {
        if crate::icon_theme::has(name) {
            return true;
        }
        let resolved = resolve_alias(name);
        self.paths.contains_key(resolved)
    }
}

/// Parse icon path data from icons.json format.
/// The JSON has an "icons" object mapping name -> SVG path d attribute,
/// and an "aliases" object mapping alias -> canonical name.
fn parse_icon_paths(json: &str) -> HashMap<String, String> {
    let mut paths = HashMap::new();
    // Simple parser: extract "icons":{...} block.
    // We look for the "icons" key and parse its contents.
    if let Some(icons_start) = json.find("\"icons\"") {
        if let Some(brace_start) = json[icons_start..].find('{') {
            let start = icons_start + brace_start;
            let mut depth = 0;
            let mut end = start;
            for (i, ch) in json[start..].char_indices() {
                match ch {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = start + i + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let icons_block = &json[start..end];
            // Parse each "name":"path" pair.
            let mut chars = icons_block.chars().peekable();
            while let Some(&ch) = chars.peek() {
                if ch == '"' {
                    chars.next(); // skip opening quote
                    let name: String = chars.by_ref().take_while(|&c| c != '"').collect();
                    chars.next(); // skip closing quote
                    // Skip colon and whitespace
                    while let Some(&c) = chars.peek() {
                        if c == ':' || c == ' ' || c == '\n' || c == '\r' || c == '\t' {
                            chars.next();
                        } else {
                            break;
                        }
                    }
                    if let Some(&'"') = chars.peek() {
                        chars.next(); // skip opening quote
                        let path: String = chars.by_ref().take_while(|&c| c != '"').collect();
                        chars.next(); // skip closing quote
                        if !name.is_empty() && !path.is_empty() {
                            paths.insert(name, path);
                        }
                    }
                } else {
                    chars.next();
                }
            }
        }
    }
    paths
}

/// Resolve an icon name through the alias table.
/// Hardcoded common aliases matching design/icons.json.
/// BL278: added Settings sidebar panel names and Files sidebar place names.
fn resolve_alias(name: &str) -> &str {
    match name {
        // Settings panel icon_name() values (BL278).
        "display" | "monitor" => "monitor",
        "network-wireless" | "network" | "wifi" => "wifi",
        "bluetooth" => "bluetooth",
        // BL2515: Bluetooth device class icons for pairing flow.
        "audio-headphones" | "audio-headset" | "headphones" | "headset" => "headphones",
        "phone" | "smartphone" | "mobile" => "phone",
        "audio-speakers" | "sound" | "volume" | "speaker" => "speaker",
        "power" | "battery" => "battery-full",
        "system-users" | "users" | "user" | "account" => "users",
        "preferences-desktop-wallpaper" | "wallpaper" => "wallpaper",
        "input-keyboard" | "keyboard" => "keyboard",
        "preferences-desktop-theme" | "appearance" | "theme" => "palette",
        "input-mouse" => "mouse",
        "preferences-system-time" => "clock",
        "notification" | "bell" => "bell",
        "security-medium" => "shield",
        // BL3526: the Biometrics pane (its tile is design/icons/settings/settings-biometrics.svg; the sidebar glyph is the fingerprint).
        "biometrics" => "fingerprint",
        "preferences-desktop-default-applications" => "apps",
        "system-software-install" => "package",
        "printer" => "printer",
        "help-about" | "about" | "info" => "help-circle",
        // Files sidebar place names (BL278).
        "home" => "home",
        "desktop" => "desktop",
        "documents" => "document",
        "downloads" => "download",
        "music" => "music",
        "pictures" => "image",
        "videos" => "video",
        "trash" => "trash",
        "recent" => "history",
        "starred" => "star",
        // Common toolkit aliases.
        "settings" | "cog" => "settings",
        "search" => "search",
        "folder" => "folder",
        "file" => "file-text",
        "image" => "image",
        "copy" => "copy",
        "paste" => "clipboard",
        "cut" => "scissors",
        "download" => "download",
        "upload" => "upload",
        "refresh" => "refresh",
        "close" | "x" => "close",
        "check" => "check",
        "chevron-right" | "arrow-right" => "chevron-right",
        "chevron-down" | "arrow-down" => "chevron-down",
        "star" => "star",
        "clock" => "clock",
        "calendar" => "calendar",
        "lock" => "lock",
        "unlock" => "unlock",
        "terminal" | "console" => "terminal",
        "store" | "shop" => "shopping-bag",
        "update" => "refresh",
        "install" => "download",
        "uninstall" | "remove" => "trash",
        other => other,
    }
}

/// Concatenate string slices into a single owned String (avoids format! macro issues with #).
fn concat_parts(parts: &[&str]) -> String {
    let mut s = String::with_capacity(parts.iter().map(|p| p.len()).sum());
    for p in parts {
        s.push_str(p);
    }
    s
}

/// Rasterize an SVG path string at the given size with the given foreground colour.
fn rasterize_icon(path_d: &str, size_px: u32, scale: u32, fg: [u8; 3]) -> Option<IconBitmap> {
    let logical = size_px;
    let size_px = size_px * scale.max(1);
    // Build a full SVG document wrapping the path data.
    // The icons.json paths use a 24x24 viewBox (grid: 24 in the manifest).
    let size_str = size_px.to_string();
    let svg = concat_parts(&[
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" width=\"",
        &size_str,
        "\" height=\"",
        &size_str,
        "\"><path d=\"",
        path_d,
        "\" fill=\"none\" stroke=\"#000000\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>",
    ]);

    let opt = Options::default();
    let tree = Tree::from_str(&svg, &opt).ok()?;

    let mut pixmap = Pixmap::new(size_px, size_px)?;
    resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());

    // Tint: replace black strokes with the foreground colour, preserving alpha.
    let pixels = pixmap.data_mut();
    for chunk in pixels.as_chunks_mut::<4>().0 {
        let a = chunk[3];
        if a > 0 {
            chunk[0] = fg[0]; // R
            chunk[1] = fg[1]; // G
            chunk[2] = fg[2]; // B
            // Keep original alpha for anti-aliased edges.
        }
    }

    Some(IconBitmap {
        width: logical,
        height: logical,
        scale: scale.max(1),
        pixels: pixmap.take(),
    })
}

/// Rasterise a standalone symbolic SVG document (one colour, `currentColor` strokes or fills) into a `size` logical px square at
/// `scale`, tinted `fg`. Used for the design-drawn glyphs that ship as their own files under design/icons.
pub fn svg_icon(svg: &str, size: u32, scale: u32, fg: [u8; 3]) -> Option<IconBitmap> {
    let side = size * scale.max(1);
    let tree = Tree::from_str(&svg.replace("currentColor", "#000000"), &Options::default()).ok()?;
    let ts = tree.size();
    let k = (side as f32 / ts.width()).min(side as f32 / ts.height());
    let mut pixmap = Pixmap::new(side, side)?;
    resvg::render(
        &tree,
        Transform::from_scale(k, k).post_translate((side as f32 - ts.width() * k) / 2.0, (side as f32 - ts.height() * k) / 2.0),
        &mut pixmap.as_mut(),
    );
    for c in pixmap.data_mut().as_chunks_mut::<4>().0 {
        if c[3] > 0 {
            // tiny-skia is premultiplied black here: only alpha carries information, colour is the tint
            c[0] = fg[0];
            c[1] = fg[1];
            c[2] = fg[2];
        }
    }
    Some(IconBitmap { width: size, height: size, scale: scale.max(1), pixels: pixmap.take() })
}

/// Blit an RGBA icon bitmap onto a renderer buffer at the given position.
pub fn blit_icon(
    buf: &mut crate::render::Renderer,
    icon: &IconBitmap,
    x: i32,
    y: i32,
) {
    // physical pixels: the icon covers width*k x height*k of them (k exact, 1.25 ...); a bitmap rasterised at a higher scale is
    // averaged down (every source pixel of the box counts, alpha-weighted), one at the same scale is copied
    let kf = buf.scale_f();
    let (mut ox0, mut oy0) = (buf.px(x), buf.px(y));
    let (buf_w, buf_h) = buf.size_px();
    // BL9500: optional rectangular clip in physical pixels; pixels outside are skipped
    // so each flat icon gets an independent viewport with internal clearance.
    let clip = buf.clip_rect();
    let buf_pixels = buf.pixels_mut();
    let (mut dw, mut dh) = ((icon.width as f32 * kf).round() as u32, (icon.height as f32 * kf).round() as u32);
    // BL3272: at a fractional scale an icon is an even number of physical pixels each way (a 20 px icon at 1.25x is 24, not 25), centred
    // where the odd size would have been, so its strokes stay symmetric on the grid
    if kf.fract() > 1e-4 {
        let even = |v: f32| ((v / 2.0).round() as u32 * 2).max(2);
        let (ew, eh) = (even(icon.width as f32 * kf), even(icon.height as f32 * kf));
        ox0 += ((icon.width as f32 * kf - ew as f32) / 2.0).round() as i32;
        oy0 += ((icon.height as f32 * kf - eh as f32) / 2.0).round() as i32;
        dw = ew;
        dh = eh;
    }
    let src_w = icon.width * icon.scale;
    let src_h = icon.height * icon.scale;
    let ratio = icon.scale as f32 / kf; // source pixels per destination pixel
    for gy in 0..dh {
        for gx in 0..dw {
            let px_x = ox0 + gx as i32;
            let px_y = oy0 + gy as i32;
            if px_x < 0 || px_y < 0 || px_x >= buf_w as i32 || px_y >= buf_h as i32 {
                continue;
            }
            // BL9500: skip pixels outside the rectangular clip viewport so each
            // flat icon paints only within its independent 48×48 area with clearance.
            if let Some((cx, cy, cw, ch)) = clip {
                if (px_x as u32) < cx || (px_x as u32) >= cx + cw
                    || (px_y as u32) < cy || (px_y as u32) >= cy + ch
                {
                    continue;
                }
            }
            let (x0, y0) = ((gx as f32 * ratio) as u32, (gy as f32 * ratio) as u32);
            let (x1, y1) = (
                (((gx + 1) as f32 * ratio).ceil() as u32).clamp(x0 + 1, src_w.max(x0 + 1)),
                (((gy + 1) as f32 * ratio).ceil() as u32).clamp(y0 + 1, src_h.max(y0 + 1)),
            );
            let (mut sa, mut sr, mut sg, mut sb, mut n) = (0f32, 0f32, 0f32, 0f32, 0f32);
            for sy in y0..y1.min(src_h) {
                for sx in x0..x1.min(src_w) {
                    let i = ((sy * src_w + sx) * 4) as usize;
                    if i + 3 >= icon.pixels.len() {
                        continue;
                    }
                    let a = icon.pixels[i + 3] as f32;
                    sa += a;
                    sr += icon.pixels[i] as f32 * a;
                    sg += icon.pixels[i + 1] as f32 * a;
                    sb += icon.pixels[i + 2] as f32 * a;
                    n += 1.0;
                }
            }
            if n == 0.0 || sa == 0.0 {
                continue;
            }
            let a = (sa / n).round().clamp(0.0, 255.0) as u8;
            let rgb = [(sr / sa).round() as u8, (sg / sa).round() as u8, (sb / sa).round() as u8];
            let dst_idx = (px_y as u32 * buf_w + px_x as u32) as usize;
            if a == 255 {
                buf_pixels[dst_idx] = crate::render::rgb_to_u32(rgb);
            } else {
                let dst = crate::render::u32_to_rgb(buf_pixels[dst_idx]);
                let af = a as f32 / 255.0;
                let blended = [
                    ((rgb[0] as f32 * af) + (dst[0] as f32 * (1.0 - af))).round() as u8,
                    ((rgb[1] as f32 * af) + (dst[1] as f32 * (1.0 - af))).round() as u8,
                    ((rgb[2] as f32 * af) + (dst[2] as f32 * (1.0 - af))).round() as u8,
                ];
                buf_pixels[dst_idx] = crate::render::rgb_to_u32(blended);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_cache_loads_and_renders_known_icon() {
        let mut cache = IconCache::new();
        assert!(cache.has("settings"), "settings icon must exist");
        let bmp = cache.get("settings", 20, [240, 237, 234]);
        assert!(bmp.is_some(), "settings icon must render at 20px");
        let bmp = bmp.unwrap();
        assert_eq!(bmp.width, 20);
        assert_eq!(bmp.height, 20);
        assert!(!bmp.pixels.is_empty());
    }

    #[test]
    fn icon_alias_resolution_works() {
        let mut cache = IconCache::new();
        // "display" should resolve to "desktop"
        let bmp = cache.get("display", 16, [240, 237, 234]);
        assert!(bmp.is_some(), "display alias must resolve to desktop icon");
    }

    #[test]
    fn unknown_icon_returns_none() {
        let mut cache = IconCache::new();
        let bmp = cache.get("nonexistent-icon-xyz", 16, [255, 255, 255]);
        assert!(bmp.is_none(), "unknown icon must return None");
    }

    /// BL278: every Settings panel icon_name() and Files sidebar place name
    /// must resolve through the alias table to a real icon in the manifest.
    #[test]
    fn bl278_settings_and_files_sidebar_icons_resolve() {
        let mut cache = IconCache::new();
        let fg = [240, 237, 234];

        // Settings panel icon_name() values (panels/mod.rs).
        let settings_icons = [
            "display", "network-wireless", "bluetooth", "audio-speakers", "battery",
            "system-users", "preferences-desktop-wallpaper", "input-keyboard",
            "preferences-desktop-theme", "input-mouse", "preferences-system-time",
            "notification", "security-medium", "preferences-desktop-default-applications",
            "system-software-install", "printer", "help-about",
        ];
        for name in &settings_icons {
            assert!(
                cache.get(name, 16, fg).is_some(),
                "BL278: Settings icon '{}' must resolve to a valid icon", name
            );
        }

        // Files sidebar place names (sidebar.rs icon_name_for_place).
        let files_places = [
            "home", "desktop", "documents", "downloads", "music",
            "pictures", "videos", "trash", "recent", "starred",
        ];
        for name in &files_places {
            assert!(
                cache.get(name, 16, fg).is_some(),
                "BL278: Files sidebar icon '{}' must resolve to a valid icon", name
            );
        }
    }

    /// BL309: verify v2 app icon set — every app has SVG + PNG at all
    /// required sizes (16-512) in both light and dark variants.
    #[test]
    fn bl309_app_icon_set_v2_completeness() {
        let apps = [
            "store", "files", "settings", "terminal",
            "text", "system-monitor", "installer", "welcome",
        ];
        let sizes: &[u32] = &[16, 24, 32, 48, 64, 128, 256, 512];
        let themes = ["light", "dark"];
        let icon_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../design/icons/apps");

        for app in &apps {
            // Base SVG must exist.
            let base_svg = icon_dir.join(format!("sankasi-{}.svg", app));
            assert!(
                base_svg.exists(),
                "BL309: missing base SVG for app '{}': {:?}", app, base_svg
            );

            for theme in &themes {
                // Themed SVG variant must exist.
                let themed_svg = icon_dir.join(format!("sankasi-{}-{}.svg", app, theme));
                assert!(
                    themed_svg.exists(),
                    "BL309: missing {} SVG for app '{}': {:?}", theme, app, themed_svg
                );

                // Every PNG size must exist for this theme.
                for size in sizes {
                    let png = icon_dir.join(format!(
                        "sankasi-{}-{}-{}.png", app, theme, size
                    ));
                    assert!(
                        png.exists(),
                        "BL309: missing {}x{} {} PNG for app '{}': {:?}",
                        size, size, theme, app, png
                    );
                    // Verify the PNG is non-empty (at least 100 bytes).
                    let meta = std::fs::metadata(&png).unwrap();
                    assert!(
                        meta.len() >= 100,
                        "BL309: {}x{} {} PNG for '{}' is suspiciously small ({} bytes)",
                        size, size, theme, app, meta.len()
                    );
                }
            }
        }
    }
}