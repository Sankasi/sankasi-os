//! Pictures for desktop items: the Files thumbnail cache first, the icon theme otherwise.
//!
//! * thumbnails: `~/.cache/thumbnails/normal/<md5 of the file URI>.png`, the freedesktop cache Files writes (apps/files
//!   `thumbnail_cache`: the URI is `file://<path>`). The desktop only reads it; Files generates thumbnails when a folder is
//!   browsed. The MD5 below is the same minimal RFC 1321 implementation Files uses (copied: Files is an app, not a crate).
//! * icons: the Sankasi icon theme through `sankasi_toolkit::icon_theme` (the same resolution the launcher uses), by file kind.
//! * a missing thumbnail keeps the kind glyph (no shimmer, no blank tile): desktop-sheaf.md 11.2.

use crate::shell::sheaf_tablet::Thumb;
use sankasi_desktop_actions::sheaf::thumbs::{Priority, RequestId, ThumbPixels, Thumbnailer};
use std::path::{Path, PathBuf};

/// Compute the MD5 hex digest of a byte slice using a minimal implementation.
/// We avoid pulling in an external md5 crate since this is the only use.
// array_chunks is not available on &[u8] in this edition; chunks_exact is the correct API here.
#[allow(clippy::chunks_exact_to_as_chunks)]
fn md5_hex(data: &[u8]) -> String {
    // Minimal MD5 implementation (RFC 1321).
    fn f(x: u32, y: u32, z: u32) -> u32 { (x & y) | (!x & z) }
    fn g(x: u32, y: u32, z: u32) -> u32 { (x & z) | (y & !z) }
    fn h(x: u32, y: u32, z: u32) -> u32 { x ^ y ^ z }
    fn i(x: u32, y: u32, z: u32) -> u32 { y ^ (x | !z) }

    const S: [u32; 64] = [
        7,12,17,22,7,12,17,22,7,12,17,22,7,12,17,22,
        5,9,14,20,5,9,14,20,5,9,14,20,5,9,14,20,
        4,11,16,23,4,11,16,23,4,11,16,23,4,11,16,23,
        6,10,15,21,6,10,15,21,6,10,15,21,6,10,15,21,
    ];
    const K: [u32; 64] = [
        0xd76aa478,0xe8c7b756,0x242070db,0xc1bdceee,0xf57c0faf,0x4787c62a,0xa8304613,0xfd469501,
        0x698098d8,0x8b44f7af,0xffff5bb1,0x895cd7be,0x6b901122,0xfd987193,0xa679438e,0x49b40821,
        0xf61e2562,0xc040b340,0x265e5a51,0xe9b6c7aa,0xd62f105d,0x02441453,0xd8a1e681,0xe7d3fbc8,
        0x21e1cde6,0xc33707d6,0xf4d50d87,0x455a14ed,0xa9e3e905,0xfcefa3f8,0x676f02d9,0x8d2a4c8a,
        0xfffa3942,0x8771f681,0x6d9d6122,0xfde5380c,0xa4beea44,0x4bdecfa9,0xf6bb4b60,0xbebfbc70,
        0x289b7ec6,0xeaa127fa,0xd4ef3085,0x04881d05,0xd9d4d039,0xe6db99e5,0x1fa27cf8,0xc4ac5665,
        0xf4292244,0x432aff97,0xab9423a7,0xfc93a039,0x655b59c3,0x8f0ccc92,0xffeff47d,0x85845dd1,
        0x6fa87e4f,0xfe2ce6e0,0xa3014314,0x4e0811a1,0xf7537e82,0xbd3af235,0x2ad7d2bb,0xeb86d391,
    ];

    let orig_len = data.len();
    let bit_len = (orig_len as u64) * 8;

    // Padding: append 0x80, then zeros until length ≡ 448 mod 512 bits (56 mod 64 bytes),
    // then 8-byte little-endian bit count.
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    // array_chunks is not available on &[u8] in this edition; chunks_exact is the correct API here.
    #[allow(clippy::chunks_exact_to_as_chunks)]
    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        #[allow(clippy::chunks_exact_to_as_chunks)]
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            m[i] = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
        }

        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);

        for j in 0..64 {
            let (func_val, idx) = match j {
                0..=15 => (f(b, c, d), j),
                16..=31 => (g(b, c, d), (5 * j + 1) % 16),
                32..=47 => (h(b, c, d), (3 * j + 5) % 16),
                _ => (i(b, c, d), (7 * j) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let x = a.wrapping_add(func_val).wrapping_add(K[j]).wrapping_add(m[idx]);
            b = b.wrapping_add(x.rotate_left(S[j]));
            a = temp;
        }

        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let digest: Vec<u8> = [a0, b0, c0, d0]
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}


/// Where Files would have cached the normal-size thumbnail of `path`.
pub fn cache_path(path: &Path) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let uri = format!("file://{}", path.to_string_lossy());
    Some(home.join(".cache").join("thumbnails").join("normal").join(format!("{}.png", md5_hex(uri.as_bytes()))))
}

/// An RGBA bitmap, row-major.
#[derive(Clone, Debug)]
pub struct Rgba {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

// array_chunks is not available on &[u8] in this edition; chunks_exact is the correct API here.
#[allow(clippy::chunks_exact_to_as_chunks)]
fn decode_png(file: &Path) -> Option<Rgba> {
    let dec = png::Decoder::new(std::fs::File::open(file).ok()?);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width, info.height);
    let px = match info.color_type {
        png::ColorType::Rgba => buf[..(w * h * 4) as usize].to_vec(),
        png::ColorType::Rgb => buf[..(w * h * 3) as usize].chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf[..(w * h * 2) as usize].chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => buf[..(w * h) as usize].iter().flat_map(|&g| [g, g, g, 255]).collect(),
        _ => return None,
    };
    Some(Rgba { w, h, px })
}

/// The cached thumbnail of `path`, if Files has made one.
pub fn cached_thumbnail(path: &Path) -> Option<Rgba> {
    decode_png(&cache_path(path)?)
}

/// BL4206: the §4 hue and glyph for a folder path, keyed by well-known directory name.
/// Returns (hue, glyph) for flat coloured tile rendering via `icon_tile_pixmap`.
pub fn folder_hue_glyph(path: &Path) -> (&'static str, &'static str) {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    match name {
        "Home" | "home" => ("emerald", "home"),
        "Desktop" | "desktop" => ("sky", "desktop"),
        "Documents" | "documents" => ("emerald", "document"),
        "Pictures" | "pictures" => ("rose", "image"),
        "Music" | "music" => ("tangerine", "music"),
        "Videos" | "videos" => ("rose", "video"),
        "Downloads" | "downloads" => ("sky", "download"),
        "Trash" | "trash" => ("slate", "trash"),
        _ => ("blue", "folder"),
    }
}

/// BL4206: render a flat coloured folder tile at `px` logical pixels using the §4 hue mapping.
/// Returns None only when the theme lacks the hue or the glyph cannot be rendered.
pub fn folder_tile(path: &Path, px: u32, scale: u32, theme: &sankasi_ui::theme::Theme) -> Option<Rgba> {
    let (hue, glyph) = folder_hue_glyph(path);
    let slot = px as i32;
    let k = scale.max(1) as f32;
    let (w, h, px) = sankasi_toolkit::icon_tile::icon_tile_rgba(theme, hue, glyph, slot, 8.0, k)?;
    Some(Rgba { w, h, px })
}

/// The icon-theme name for an item: folders and files by extension.
pub fn icon_name(path: &Path, is_dir: bool) -> &'static str {
    if is_dir {
        return "folder";
    }
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg") => "image-x-generic",
        Some("mp3" | "flac" | "ogg" | "wav" | "m4a" | "opus") => "audio-x-generic",
        Some("mp4" | "mkv" | "webm" | "avi" | "mov") => "video-x-generic",
        Some("txt" | "md" | "log" | "rs" | "toml" | "json" | "csv") => "text-x-generic",
        Some("pdf" | "doc" | "docx" | "odt" | "xls" | "xlsx" | "ods") => "x-office-document",
        Some("zip" | "tar" | "gz" | "xz" | "7z" | "bz2") => "package-x-generic",
        _ => "text-x-generic",
    }
}

/// The kind glyph at `px` logical pixels: the theme icon rendered by the toolkit, or None when no icon resolves.
pub fn kind_glyph(path: &Path, is_dir: bool, px: u32, scale: u32) -> Option<Rgba> {
    let name = icon_name(path, is_dir);
    let b = sankasi_toolkit::icon_theme::render_scaled(name, px, scale, [200, 200, 200])
        .or_else(|| sankasi_toolkit::icon_theme::render_app_or_generic(name, px))?;
    Some(Rgba { w: b.width * b.scale, h: b.height * b.scale, px: b.pixels })
}

/// Composite `src` over the opaque `plate` and scale it to `side` x `side` (nearest neighbour; thumbnails are at most 128 px).
pub fn to_thumb(src: &Rgba, side: u32, plate: [u8; 3]) -> Thumb {
    let mut rgb = Vec::with_capacity((side * side * 3) as usize);
    for y in 0..side {
        for x in 0..side {
            let (sx, sy) = ((x * src.w / side).min(src.w - 1), (y * src.h / side).min(src.h - 1));
            let o = ((sy * src.w + sx) * 4) as usize;
            let a = src.px[o + 3] as f32 / 255.0;
            for c in 0..3 {
                rgb.push((src.px[o + c] as f32 * a + plate[c] as f32 * (1.0 - a)).round() as u8);
            }
        }
    }
    Thumb { w: side, h: side, rgb }
}

/// The kind glyph on `plate`, never the cached thumbnail: what a card shows until its thumbnail has arrived (section 11.2).
pub fn glyph_thumb(path: &Path, is_dir: bool, side: u32, plate: [u8; 3]) -> Thumb {
    match kind_glyph(path, is_dir, 48, 1) {
        Some(g) => to_thumb(&g, side, plate),
        None => Thumb { w: 1, h: 1, rgb: plate.to_vec() },
    }
}

/// The thumbnail service of the desktop (BL1655): requests are recorded with their priority, and `service` answers them from
/// the Files thumbnail cache, interactive requests first. A request cancelled before it was answered produces nothing.
#[derive(Default)]
pub struct CacheThumbnailer {
    next: u64,
    queue: Vec<(u64, PathBuf, Priority)>,
    /// Every request made, in order (for the tests and the log).
    pub log: Vec<(PathBuf, Priority)>,
    /// Every request cancelled.
    pub cancelled: Vec<u64>,
}

impl Thumbnailer for CacheThumbnailer {
    fn request(&mut self, path: &Path, priority: Priority) -> RequestId {
        self.next += 1;
        self.queue.push((self.next, path.to_path_buf(), priority));
        self.log.push((path.to_path_buf(), priority));
        self.next
    }
    fn cancel(&mut self, id: RequestId) {
        self.queue.retain(|(i, _, _)| *i != id);
        self.cancelled.push(id);
    }
}

/// How many queued background requests one `service` call answers (interactive requests are always all attempted).
pub const BACKGROUND_PER_SERVICE: usize = 2;

impl CacheThumbnailer {
    /// Answer what the cache can answer now: every queued interactive request, then up to [`BACKGROUND_PER_SERVICE`]
    /// background ones. A request the cache has no thumbnail for stays queued (the card keeps its kind glyph).
    pub fn service(&mut self) -> Vec<(RequestId, ThumbPixels)> {
        let mut out = vec![];
        let mut background = 0;
        let mut i = 0;
        while i < self.queue.len() {
            let (id, path, p) = &self.queue[i];
            if *p == Priority::Background {
                if background >= BACKGROUND_PER_SERVICE {
                    i += 1;
                    continue;
                }
                background += 1;
            }
            if let Some(t) = cached_thumbnail(path) {
                let th = to_thumb(&t, 64, [232, 232, 232]);
                out.push((*id, ThumbPixels { w: th.w, h: th.h, rgb: th.rgb }));
                self.queue.remove(i);
            } else {
                i += 1;
            }
        }
        out
    }
}

/// What a card (or tablet face) shows for `path`: the cached thumbnail, else the kind glyph on `plate`, else the plate.
pub fn thumb_for(path: &Path, is_dir: bool, side: u32, plate: [u8; 3]) -> Thumb {
    if !is_dir {
        if let Some(t) = cached_thumbnail(path) {
            return to_thumb(&t, side, plate);
        }
    }
    match kind_glyph(path, is_dir, 48, 1) {
        Some(g) => to_thumb(&g, side, plate),
        None => Thumb { w: 1, h: 1, rgb: plate.to_vec() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_the_known_digests_the_cache_names_are_made_from() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
    }

    #[test]
    fn a_cached_thumbnail_is_found_by_the_files_cache_name_and_beats_the_glyph() {
        let home = tempfile::tempdir().unwrap();
        let img = home.path().join("pic.png");
        std::fs::write(&img, b"not decoded").unwrap();
        let cache = home.path().join(".cache/thumbnails/normal");
        std::fs::create_dir_all(&cache).unwrap();
        // the name Files gives it: md5("file://<path>")
        let name = format!("{}.png", md5_hex(format!("file://{}", img.display()).as_bytes()));
        let mut enc = png::Encoder::new(std::fs::File::create(cache.join(&name)).unwrap(), 2, 2);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255]).unwrap();
        w.finish().unwrap();
        std::env::set_var("HOME", home.path());
        let t = thumb_for(&img, false, 4, [10, 10, 10]);
        assert_eq!((t.w, t.h), (4, 4));
        assert_eq!(&t.rgb[0..3], &[255, 0, 0], "the top-left pixel is the cached thumbnail's red");
        // no cache entry: the kind glyph (or the plate), never blank and never an error
        let other = home.path().join("other.txt");
        std::fs::write(&other, "x").unwrap();
        let g = thumb_for(&other, false, 4, [10, 10, 10]);
        assert_eq!(g.rgb.len(), (g.w * g.h * 3) as usize);
    }

    #[test]
    fn kinds_map_to_theme_icon_names() {
        assert_eq!(icon_name(Path::new("/x/a.PNG"), false), "image-x-generic");
        assert_eq!(icon_name(Path::new("/x/dir"), true), "folder");
        assert_eq!(icon_name(Path::new("/x/noext"), false), "text-x-generic");
    }
}
