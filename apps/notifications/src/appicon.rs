//! The real app icon on a toast: the sending app's icon from the icon theme (found through the installed `.desktop` entries, or
//! the icon name the notification gave), decoded (PNG or SVG) at the tile's physical size and kept. The letter tile is only the
//! fallback when no icon can be found.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

/// An app name or id as a comparable key: lowercase, no `.desktop`, spaces as `-`.
fn key(s: &str) -> String {
    let k = s.trim().to_lowercase();
    let k = k.strip_suffix(".desktop").unwrap_or(&k);
    k.split_whitespace().collect::<Vec<_>>().join("-")
}

/// Whether a notification from `app_name` belongs to the desktop entry `app_id` (same key, the id's last dotted part, or the id
/// without its `sankasi-` prefix).
pub fn app_matches(app_name: &str, app_id: &str) -> bool {
    let (n, id) = (key(app_name), key(app_id));
    if n.is_empty() || id.is_empty() {
        return false;
    }
    n == id || id.rsplit('.').next() == Some(n.as_str()) || id.strip_prefix("sankasi-") == Some(n.as_str()) || n.strip_prefix("sankasi-") == Some(id.as_str())
}

fn fit(src: Pixmap, px: u32) -> Option<Pixmap> {
    let (w, h) = (src.width(), src.height());
    if (w, h) == (px, px) {
        return Some(src);
    }
    let s = (px as f32 / w as f32).min(px as f32 / h as f32);
    let mut out = Pixmap::new(px, px)?;
    let t = Transform::from_scale(s, s).post_translate((px as f32 - w as f32 * s) / 2.0, (px as f32 - h as f32 * s) / 2.0);
    out.draw_pixmap(0, 0, src.as_ref(), &PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() }, t, None);
    Some(out)
}

fn load_png(path: &Path, px: u32) -> Option<Pixmap> {
    let file = std::fs::File::open(path).ok()?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let mut src = Pixmap::new(info.width, info.height)?;
    let data = src.data_mut();
    for i in 0..(info.width * info.height) as usize {
        let (r, g, b, a) = match info.color_type {
            png::ColorType::Rgba => (buf[i * 4], buf[i * 4 + 1], buf[i * 4 + 2], buf[i * 4 + 3]),
            png::ColorType::Rgb => (buf[i * 3], buf[i * 3 + 1], buf[i * 3 + 2], 255),
            png::ColorType::GrayscaleAlpha => (buf[i * 2], buf[i * 2], buf[i * 2], buf[i * 2 + 1]),
            png::ColorType::Grayscale => (buf[i], buf[i], buf[i], 255),
            png::ColorType::Indexed => return None,
        };
        let m = |c: u8| ((c as u32 * a as u32 + 127) / 255) as u8;
        data[i * 4..i * 4 + 4].copy_from_slice(&[m(r), m(g), m(b), a]);
    }
    fit(src, px)
}

fn load_svg(path: &Path, px: u32) -> Option<Pixmap> {
    let data = std::fs::read(path).ok()?;
    let tree = usvg::Tree::from_data(&data, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let s = (px as f32 / size.width()).min(px as f32 / size.height());
    let mut out = Pixmap::new(px, px)?;
    let t = Transform::from_scale(s, s).post_translate((px as f32 - size.width() * s) / 2.0, (px as f32 - size.height() * s) / 2.0);
    resvg::render(&tree, t, &mut out.as_mut());
    Some(out)
}

/// Decode the image at `path` into a `px` x `px` pixmap (PNG or SVG); None when unreadable or (almost) empty.
pub fn load(path: &Path, px: u32) -> Option<Pixmap> {
    if px == 0 {
        return None;
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let icon = if ext == "svg" || ext == "svgz" { load_svg(path, px) } else { load_png(path, px) }?;
    let ink = icon.data().chunks_exact(4).filter(|p| p[3] > 24).count();
    (ink * 50 >= (px as usize) * (px as usize)).then_some(icon)
}

static CACHE: Mutex<Option<HashMap<(String, String, u32), Option<Pixmap>>>> = Mutex::new(None);
static APPS: Mutex<Option<Vec<(String, String)>>> = Mutex::new(None);

/// The icon of the app that sent a notification (`app_name`, with the `icon` name it gave) at `px` physical px, cached.
pub fn icon_for(app_name: &str, icon_name: &str, px: u32) -> Option<Pixmap> {
    let ck = (app_name.to_string(), icon_name.to_string(), px);
    // BL4913: a file-path icon is the sender's own image — the compositor's capture
    // notice passes the screenshot's path so the toast shows the real thumbnail.
    if icon_name.starts_with('/') {
        let direct = load(std::path::Path::new(icon_name), px);
        CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(ck, direct.clone());
        return direct;
    }
    if let Some(hit) = CACHE.lock().unwrap().as_ref().and_then(|m| m.get(&ck)) {
        return hit.clone();
    }
    let mut candidates: Vec<String> = Vec::new();
    {
        let mut apps = APPS.lock().unwrap();
        let list = apps.get_or_insert_with(|| sankasi_app_discovery::all_apps().into_iter().map(|a| (a.app_id, a.icon)).collect());
        if let Some((id, icon)) = list.iter().find(|(id, _)| app_matches(app_name, id)) {
            if !icon.is_empty() {
                candidates.push(icon.clone());
            }
            candidates.push(id.clone());
        }
    }
    if !icon_name.is_empty() {
        candidates.push(icon_name.to_string());
    }
    candidates.push(key(app_name));
    let found = candidates.iter().find_map(|n| sankasi_app_discovery::resolve_icon(n).and_then(|p| load(&p, px)));
    CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(ck, found.clone());
    found
}

/// Blend `icon` (premultiplied RGBA) onto the 0x00RRGGBB buffer `buf` (`w` wide) with its top-left at (`x`, `y`).
pub fn blit(buf: &mut [u32], w: u32, h: u32, icon: &Pixmap, x: i32, y: i32) {
    for iy in 0..icon.height() as i32 {
        for ix in 0..icon.width() as i32 {
            let (bx, by) = (x + ix, y + iy);
            if bx < 0 || by < 0 || bx >= w as i32 || by >= h as i32 {
                continue;
            }
            let p = icon.pixel(ix as u32, iy as u32).unwrap();
            let a = p.alpha() as u32;
            if a == 0 {
                continue;
            }
            let dst = &mut buf[(by as u32 * w + bx as u32) as usize];
            let ch = |sh: u32, src: u8| (src as u32 + ((*dst >> sh) & 0xFF) * (255 - a) / 255).min(255);
            *dst = (ch(16, p.red()) << 16) | (ch(8, p.green()) << 8) | ch(0, p.blue());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_match_the_desktop_entry_they_name() {
        assert!(app_matches("Firefox", "org.mozilla.firefox"));
        assert!(app_matches("Files", "sankasi-files"));
        assert!(app_matches("firefox", "firefox.desktop"));
        assert!(!app_matches("Firefox", "chromium"));
        assert!(!app_matches("", "x"));
    }

    #[test]
    fn an_svg_and_a_png_icon_decode_at_the_asked_size_and_an_empty_one_is_no_icon() {
        let dir = tempfile::tempdir().unwrap();
        let svg = dir.path().join("a.svg");
        std::fs::write(&svg, r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><rect width="48" height="48" fill="#ff7828"/></svg>"##).unwrap();
        let ic = load(&svg, 28).expect("svg decodes");
        assert_eq!((ic.width(), ic.height()), (28, 28));
        let p = ic.pixel(14, 14).unwrap();
        assert!(p.red() > 200 && p.blue() < 100);
        // a png written with the png crate
        let png_path = dir.path().join("b.png");
        {
            let f = std::fs::File::create(&png_path).unwrap();
            let mut enc = png::Encoder::new(f, 8, 8);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[0x20, 0x80, 0xff, 0xff].repeat(64)).unwrap();
        }
        let ic = load(&png_path, 28).expect("png decodes");
        assert!(ic.pixel(10, 10).unwrap().blue() > 200);
        let empty = dir.path().join("c.svg");
        std::fs::write(&empty, r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"></svg>"#).unwrap();
        assert!(load(&empty, 28).is_none(), "nothing drawn: no icon");
        assert!(load(&dir.path().join("missing.png"), 28).is_none());
    }

    #[test]
    fn blit_blends_by_alpha_and_clips_at_the_edges() {
        let mut ic = Pixmap::new(4, 4).unwrap();
        ic.fill(tiny_skia::Color::from_rgba8(200, 100, 50, 255));
        let mut buf = vec![0x00101010u32; 10 * 10];
        blit(&mut buf, 10, 10, &ic, 8, 8); // half off the buffer: must not panic
        assert_eq!(buf[8 * 10 + 8], 0x00C86432);
        assert_eq!(buf[0], 0x00101010);
        let mut half = Pixmap::new(1, 1).unwrap();
        half.fill(tiny_skia::Color::from_rgba8(255, 255, 255, 128));
        let mut one = vec![0x00000000u32];
        blit(&mut one, 1, 1, &half, 0, 0);
        let v = one[0] & 0xFF;
        assert!(v > 110 && v < 140, "about half white over black: {v}");
    }
}
