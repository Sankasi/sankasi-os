//! BL483: freedesktop.org thumbnail cache.
//!
//! Writes PNG thumbnails to `~/.cache/thumbnails/{normal,large}/` with the required
//! `Thumb::URI` and `Thumb::MTime` tEXt metadata so other applications (GTK file
//! choosers, image viewers) can share the cache. The filename is the MD5 hex digest
//! of the file URI, per the spec. Thumbnails are only regenerated when the source
//! file's mtime changes.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Normal size: 128×128 max (freedesktop spec).
pub const NORMAL_SIZE: u32 = 128;
/// Large size: 256×256 max (freedesktop spec).
pub const LARGE_SIZE: u32 = 256;

/// Which thumbnail size tier to generate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Normal,
    Large,
}

impl Size {
    fn dir_name(self) -> &'static str {
        match self {
            Size::Normal => "normal",
            Size::Large => "large",
        }
    }

    fn max_px(self) -> u32 {
        match self {
            Size::Normal => NORMAL_SIZE,
            Size::Large => LARGE_SIZE,
        }
    }
}

/// Compute the MD5 hex digest of a byte slice using a minimal implementation.
/// We avoid pulling in an external md5 crate since this is the only use.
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

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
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

/// Return the cache directory for the given size tier.
fn cache_dir(size: Size) -> Option<PathBuf> {
    let home = crate::tenv::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"));
    Some(home.join(".cache").join("thumbnails").join(size.dir_name()))
}

/// The expected cache path for a given file URI and size tier.
pub fn cache_path(uri: &str, size: Size) -> Option<PathBuf> {
    cache_dir(size).map(|d| d.join(format!("{}.png", md5_hex(uri.as_bytes()))))
}

/// Convert a filesystem path to a `file://` URI.
pub fn path_to_uri(path: &Path) -> String {
    format!("file://{}", path.to_string_lossy())
}

/// Check whether a cached thumbnail is still valid (exists and matches the source mtime).
pub fn is_valid(uri: &str, mtime: SystemTime, size: Size) -> bool {
    let Some(path) = cache_path(uri, size) else { return false };
    if !path.exists() {
        return false;
    }
    // Read Thumb::MTime from the cached PNG's tEXt chunks.
    let Ok(file) = std::fs::File::open(&path) else { return false };
    let decoder = png::Decoder::new(file);
    let Ok(reader) = decoder.read_info() else { return false };
    let cached_mtime = reader.info().uncompressed_latin1_text.iter()
        .find(|c| c.keyword == "Thumb::MTime")
        .map(|c| c.text.clone())
        .and_then(|t| t.parse::<u64>().ok());
    let source_mtime = mtime.duration_since(SystemTime::UNIX_EPOCH).ok().map(|d| d.as_secs());
    cached_mtime == source_mtime
}

/// Generate a thumbnail and write it to the freedesktop cache.
///
/// Returns the cache path on success. Skips silently if the cache directory cannot
/// be created or the image cannot be decoded.
pub fn generate(path: &Path, mime: &str, mtime: SystemTime, size: Size) -> Option<PathBuf> {
    if !matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/bmp" | "image/webp") {
        return None;
    }
    let uri = path_to_uri(path);
    if is_valid(&uri, mtime, size) {
        return cache_path(&uri, size);
    }
    let img = crate::sandbox::open_image(path).ok()?;
    let max = size.max_px();
    let thumb = img.thumbnail(max, max);
    let out_path = cache_path(&uri, size)?;
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    let mtime_secs = mtime.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs().to_string();

    // Write PNG with tEXt metadata using the png crate directly.
    let file = std::fs::File::create(&out_path).ok()?;
    let ref mut w = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, thumb.width(), thumb.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.add_text_chunk("Thumb::URI".into(), uri.clone()).ok()?;
    encoder.add_text_chunk("Thumb::MTime".into(), mtime_secs).ok()?;
    encoder.add_text_chunk("Software".into(), "sankasi-files".into()).ok()?;
    let mut writer = encoder.write_header().ok()?;
    let rgba = thumb.to_rgba8();
    writer.write_image_data(rgba.as_raw()).ok()?;
    writer.finish().ok()?;

    // Set permissions to 0600 per the spec (thumbnails may reveal private content).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&out_path, std::fs::Permissions::from_mode(0o600));
    }

    Some(out_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn make_test_image(dir: &Path, name: &str, w: u32, h: u32) -> PathBuf {
        let p = dir.join(name);
        image::RgbImage::from_pixel(w, h, image::Rgb([42, 100, 200]))
            .save(&p)
            .unwrap();
        p
    }

    #[test]
    fn md5_hex_matches_known_digest() {
        // MD5("") = d41d8cd98f00b204e9800998ecf8427e
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        // MD5("file:///tmp/test.png") — just verify determinism
        let a = md5_hex(b"file:///tmp/test.png");
        let b = md5_hex(b"file:///tmp/test.png");
        assert_eq!(a, b);
        assert_eq!(a.len(), 32);
    }

    #[test]
    fn cache_path_uses_md5_of_uri() {
        let uri = "file:///home/user/photo.jpg";
        let path = cache_path(uri, Size::Normal).unwrap();
        let expected_name = format!("{}.png", md5_hex(uri.as_bytes()));
        assert!(path.ends_with(expected_name), "got {:?}", path);
        assert!(path.to_string_lossy().contains("/thumbnails/normal/"));
    }

    #[test]
    fn large_tier_uses_large_directory() {
        let uri = "file:///tmp/x.png";
        let path = cache_path(uri, Size::Large).unwrap();
        assert!(path.to_string_lossy().contains("/thumbnails/large/"));
    }

    #[test]
    fn generate_writes_png_with_correct_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let img_path = make_test_image(dir.path(), "test.png", 800, 600);
        let meta = fs::metadata(&img_path).unwrap();
        let mtime = meta.modified().unwrap();

        // Override cache dir to our temp dir via HOME manipulation isn't easy,
        // so we test the internal logic by calling generate and checking the result.
        // Since generate uses dirs::cache_dir(), we verify the output indirectly:
        // we call generate and check that it returns Some path with valid PNG.
        let result = generate(&img_path, "image/png", mtime, Size::Normal);
        assert!(result.is_some(), "generate should succeed for a valid PNG");
        let cache_file = result.unwrap();
        assert!(cache_file.exists(), "cache file should exist at {:?}", cache_file);

        // Verify PNG metadata
        let file = fs::File::open(&cache_file).unwrap();
        let decoder = png::Decoder::new(file);
        let reader = decoder.read_info().unwrap();
        let info = reader.info();

        let uri_text = info.uncompressed_latin1_text.iter()
            .find(|c| c.keyword == "Thumb::URI")
            .expect("Thumb::URI must be present");
        assert_eq!(uri_text.text, path_to_uri(&img_path));

        let mtime_text = info.uncompressed_latin1_text.iter()
            .find(|c| c.keyword == "Thumb::MTime")
            .expect("Thumb::MTime must be present");
        let expected_mtime = mtime.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs().to_string();
        assert_eq!(mtime_text.text, expected_mtime);

        // Verify dimensions fit within NORMAL_SIZE
        assert!(info.width <= NORMAL_SIZE && info.height <= NORMAL_SIZE,
            "thumbnail {}x{} exceeds normal size {}", info.width, info.height, NORMAL_SIZE);

        // Verify permissions are 0600
        let perms = fs::metadata(&cache_file).unwrap().permissions();
        assert_eq!(perms.mode() & 0o777, 0o600,
            "thumbnail permissions should be 0600, got {:o}", perms.mode() & 0o777);
    }

    #[test]
    fn generate_skips_non_image_mimes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("doc.txt");
        fs::write(&p, "hello").unwrap();
        let meta = fs::metadata(&p).unwrap();
        assert!(generate(&p, "text/plain", meta.modified().unwrap(), Size::Normal).is_none());
    }

    #[test]
    fn is_valid_returns_false_when_cache_missing() {
        let uri = "file:///nonexistent/path/img.png";
        assert!(!is_valid(uri, SystemTime::now(), Size::Normal));
    }

    #[test]
    fn is_valid_detects_stale_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        let img_path = make_test_image(dir.path(), "stale.png", 200, 200);
        let meta = fs::metadata(&img_path).unwrap();
        let mtime = meta.modified().unwrap();

        let result = generate(&img_path, "image/png", mtime, Size::Normal);
        assert!(result.is_some());

        // Now modify the source file to change its mtime
        std::thread::sleep(std::time::Duration::from_secs(1));
        fs::write(&img_path, &[0u8; 100]).ok(); // corrupt it but update mtime
        let new_meta = fs::metadata(&img_path).unwrap();
        let new_mtime = new_meta.modified().unwrap();

        if new_mtime != mtime {
            let uri = path_to_uri(&img_path);
            assert!(!is_valid(&uri, new_mtime, Size::Normal),
                "cached thumbnail should be invalid after source mtime change");
        }
    }

    #[test]
    fn path_to_uri_prefixes_file_scheme() {
        let p = Path::new("/home/user/photo.jpg");
        assert_eq!(path_to_uri(p), "file:///home/user/photo.jpg");
    }
}