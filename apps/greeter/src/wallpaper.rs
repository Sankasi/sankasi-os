//! BL686: the picture behind the lock/login card. The same choice the desktop makes (compositor
//! `config::platform_files::wallpaper_choice`): the person's `wallpaper` id in their `~/.config/sankasi/desktop.json`,
//! else this computer's `/etc/sankasi/wallpaper` path, else the platform default (`aurora`), else `fjord`, else nothing
//! (the plain background). Before a user is chosen (or when their file is unreadable) the system default is used.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};

/// The platform's default wallpaper id.
pub const DEFAULT_WALLPAPER: &str = "sankasi-ribbon-dark";
/// Where the shipped pictures are.
pub const WALLPAPER_DIR: &str = "/usr/share/sankasi/wallpapers";
/// What the session itself draws on an installed system (`SANKASI_WALLPAPER` in start-session.sh): used when the
/// catalogue has nothing, so the lock screen matches the desktop.
pub const SESSION_DEFAULT: &str = "/usr/share/sankasi/wallpapers/default.png";
/// This computer's own choice: a file holding a picture path.
pub const SYSTEM_FILE: &str = "/etc/sankasi/wallpaper";

/// The directory to search: `SANKASI_WALLPAPER_DIR` (tests, custom images) else [`WALLPAPER_DIR`].
pub fn wallpaper_dir() -> PathBuf {
    std::env::var_os("SANKASI_WALLPAPER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(WALLPAPER_DIR))
}

/// The file for a catalogue id: `<id>.jpg`, `<id>.png`, `<id>-dark.jpg`, `<id>-light.jpg`, the first that exists.
/// An id is lower-case letters, digits, `_` or `-`, so it can never name a path.
pub fn wallpaper_file(dir: &Path, id: &str) -> Option<PathBuf> {
    let ok = !id.is_empty()
        && id.len() <= 48
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if !ok {
        return None;
    }
    [format!("{id}.jpg"), format!("{id}.png"), format!("{id}-dark.jpg"), format!("{id}-light.jpg")]
        .into_iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

/// The picture to draw, in the desktop's order: chosen id, system file, default, `fjord`.
pub fn wallpaper_choice(dir: &Path, chosen: Option<&str>, system_file: Option<&str>) -> Option<PathBuf> {
    chosen
        .and_then(|id| wallpaper_file(dir, id))
        .or_else(|| {
            system_file
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(PathBuf::from)
                .filter(|p| p.is_file())
        })
        .or_else(|| wallpaper_file(dir, DEFAULT_WALLPAPER))
        .or_else(|| wallpaper_file(dir, "fjord"))
}

/// The `wallpaper` id from desktop.json text.
pub fn chosen_from_desktop_json(text: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()?
        .get("wallpaper")?
        .as_str()
        .map(str::to_string)
}

/// A user's home directory from `/etc/passwd` text.
pub fn home_from_passwd(passwd: &str, user: &str) -> Option<PathBuf> {
    passwd.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.len() >= 6 && f[0] == user).then(|| PathBuf::from(f[5]))
    })
}

/// The wallpaper path for `user` ("" = nobody chosen yet: the system default).
pub fn wallpaper_for_user(user: &str) -> Option<PathBuf> {
    // BL10055: greetd cannot read a user's private home. The session mirrors
    // the selected 2560-wide JPEG here; keep accepting the older id mirror so
    // upgrades do not make an existing account lose its wallpaper.
    if !user.is_empty() {
        let mirror_dir = PathBuf::from("/var/lib/sankasi/greeter");
        let image_mirror = mirror_dir.join(format!("{user}.jpg"));
        if image_mirror.is_file() {
            return Some(image_mirror);
        }
        let id_mirror = mirror_dir.join(format!("{user}.wallpaper"));
        if let Ok(id) = std::fs::read_to_string(id_mirror) {
            if let Some(path) = wallpaper_choice(&wallpaper_dir(), Some(id.trim()), None) { return Some(path); }
        }
    }
    let chosen = (!user.is_empty())
        .then(|| {
            let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
            let home = home_from_passwd(&passwd, user)?;
            let text = std::fs::read_to_string(home.join(".config/sankasi/desktop.json")).ok()?;
            chosen_from_desktop_json(&text)
        })
        .flatten();
    let sys = std::fs::read_to_string(SYSTEM_FILE).ok();
    wallpaper_choice(&wallpaper_dir(), chosen.as_deref(), sys.as_deref()).or_else(|| session_default(Path::new(SESSION_DEFAULT)))
}

/// Mirror the current desktop wallpaper for the greeter. The copy is kept
/// outside the user's home because greetd runs as an unprivileged greeter.
pub fn mirror_for_greeter(user: &str, source: &Path) -> std::io::Result<PathBuf> {
    if user.is_empty() { return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "empty user")); }
    let dir = PathBuf::from("/var/lib/sankasi/greeter");
    std::fs::create_dir_all(&dir)?;
    let img = image::open(source).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let width = 2560;
    let height = ((img.height() as u64 * width as u64) / img.width().max(1) as u64) as u32;
    let out = dir.join(format!("{user}.jpg"));
    img.resize(width, height.max(1), image::imageops::FilterType::Lanczos3)
        .save_with_format(&out, image::ImageFormat::Jpeg)
        .map_err(|e| std::io::Error::other(e))?;
    Ok(out)
}

/// The session's default picture if it is there.
pub fn session_default(p: &Path) -> Option<PathBuf> {
    p.is_file().then(|| p.to_path_buf())
}

/// Scale RGBA/RGB source pixels to cover `w` x `h` (centre crop), as `0x00RRGGBB`.
pub fn cover_scale(src: &[u32], sw: u32, sh: u32, w: u32, h: u32) -> Vec<u32> {
    if sw == 0 || sh == 0 || w == 0 || h == 0 || src.len() < (sw * sh) as usize {
        return vec![0; (w * h) as usize];
    }
    let scale = (w as f32 / sw as f32).max(h as f32 / sh as f32);
    let (cw, ch) = (sw as f32 * scale, sh as f32 * scale);
    let (ox, oy) = ((cw - w as f32) / 2.0, (ch - h as f32) / 2.0);
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let sy = (((y as f32 + oy) / scale) as u32).min(sh - 1);
        for x in 0..w {
            let sx = (((x as f32 + ox) / scale) as u32).min(sw - 1);
            out.push(src[(sy * sw + sx) as usize]);
        }
    }
    out
}

/// BL5142: CPU-side box blur for premium greeter backdrop. Applies a separable
/// box blur with the given radius (in pixels) to produce a soft bokeh effect
/// on the wallpaper before compositing UI elements on top.
pub fn box_blur(src: &[u32], w: u32, h: u32, radius: u32) -> Vec<u32> {
    if radius == 0 || w == 0 || h == 0 || src.len() < (w * h) as usize {
        return src.to_vec();
    }
    let len = (w * h) as usize;
    // Horizontal pass into temp buffer.
    let mut temp = vec![0u32; len];
    let r = radius as i32;
    let diam = (2 * r + 1) as f32;
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let mut sr = 0f32;
            let mut sg = 0f32;
            let mut sb = 0f32;
            for dx in -r..=r {
                let sx = (x + dx).clamp(0, w as i32 - 1);
                let px = src[(y * w as i32 + sx) as usize];
                sr += ((px >> 16) & 0xFF) as f32;
                sg += ((px >> 8) & 0xFF) as f32;
                sb += (px & 0xFF) as f32;
            }
            let out_r = (sr / diam).round() as u32;
            let out_g = (sg / diam).round() as u32;
            let out_b = (sb / diam).round() as u32;
            temp[(y * w as i32 + x) as usize] = (out_r << 16) | (out_g << 8) | out_b;
        }
    }
    // Vertical pass into output buffer.
    let mut out = vec![0u32; len];
    for x in 0..w as i32 {
        for y in 0..h as i32 {
            let mut sr = 0f32;
            let mut sg = 0f32;
            let mut sb = 0f32;
            for dy in -r..=r {
                let sy = (y + dy).clamp(0, h as i32 - 1);
                let px = temp[(sy * w as i32 + x) as usize];
                sr += ((px >> 16) & 0xFF) as f32;
                sg += ((px >> 8) & 0xFF) as f32;
                sb += (px & 0xFF) as f32;
            }
            let out_r = (sr / diam).round() as u32;
            let out_g = (sg / diam).round() as u32;
            let out_b = (sb / diam).round() as u32;
            out[(y * w as i32 + x) as usize] = (out_r << 16) | (out_g << 8) | out_b;
        }
    }
    out
}

/// Decode `path` and scale it to cover `w` x `h`, then apply a light CPU-side
/// box blur for the premium greeter backdrop effect (BL5142).
pub fn load_scaled(path: &Path, w: u32, h: u32) -> Option<Vec<u32>> {
    let img = image::open(path).ok()?.to_rgb8();
    let (sw, sh) = img.dimensions();
    let src: Vec<u32> = img.pixels().map(|p| ((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32).collect();
    let scaled = cover_scale(&src, sw, sh, w, h);
    // BL5142: 4 px box blur for soft bokeh backdrop behind the login card.
    Some(box_blur(&scaled, w, h, 4))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir_with(files: &[&str]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for f in files {
            std::fs::write(d.path().join(f), b"x").unwrap();
        }
        d
    }

    #[test]
    fn bl686_chosen_wallpaper_wins_then_system_then_default_then_fjord() {
        let d = dir_with(&["satin.jpg", "sankasi-ribbon-dark.jpg", "fjord.jpg"]);
        let sys = d.path().join("sys.png");
        std::fs::write(&sys, b"x").unwrap();
        let sys_s = sys.to_str().unwrap();
        assert_eq!(wallpaper_choice(d.path(), Some("satin"), Some(sys_s)), Some(d.path().join("satin.jpg")));
        // unknown id: the system file
        assert_eq!(wallpaper_choice(d.path(), Some("nope"), Some(sys_s)), Some(sys));
        // no system file: the default
        assert_eq!(wallpaper_choice(d.path(), None, None), Some(d.path().join("sankasi-ribbon-dark.jpg")));
        // a system file that is not there is skipped
        assert_eq!(wallpaper_choice(d.path(), None, Some("/nonexistent/x.png")), Some(d.path().join("sankasi-ribbon-dark.jpg")));
        // no default: fjord
        let d2 = dir_with(&["fjord.jpg"]);
        assert_eq!(wallpaper_choice(d2.path(), None, None), Some(d2.path().join("fjord.jpg")));
        // nothing at all: the plain background
        assert_eq!(wallpaper_choice(dir_with(&[]).path(), None, None), None);
    }

    #[test]
    fn bl686_ids_cannot_name_a_path() {
        let d = dir_with(&["aurora.jpg"]);
        for bad in ["../aurora", "a/b", "", "AURORA", "a.b"] {
            assert_eq!(wallpaper_file(d.path(), bad), None, "{bad}");
        }
    }

    #[test]
    fn bl686_reads_the_users_desktop_json_and_home() {
        assert_eq!(chosen_from_desktop_json(r#"{"wallpaper":"waves","x":1}"#).as_deref(), Some("waves"));
        assert_eq!(chosen_from_desktop_json(r#"{"x":1}"#), None);
        assert_eq!(chosen_from_desktop_json("not json"), None);
        let passwd = "root:x:0:0:root:/root:/bin/bash\nrobin:x:1000:1000:S:/home/robin:/bin/bash\n";
        assert_eq!(home_from_passwd(passwd, "robin"), Some(PathBuf::from("/home/robin")));
        assert_eq!(home_from_passwd(passwd, "nobody"), None);
    }

    /// BL5142 (fixes VERIFY FAIL): box_blur must modify non-uniform pixels,
    /// proving the greeter backdrop uses real blur rather than passthrough.
    /// A checkerboard pattern has distinct adjacent pixels; after blur the
    /// boundary pixels must differ from both original colours.
    #[test]
    fn bl5142_box_blur_modifies_nonuniform_pixels() {
        let (w, h) = (8u32, 8u32);
        // Checkerboard: alternating black and white pixels.
        let mut src = vec![0u32; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                if (x + y) % 2 == 0 {
                    src[(y * w + x) as usize] = 0xFFFFFF; // white
                }
            }
        }
        let blurred = box_blur(&src, w, h, 2);
        // Interior pixels (away from edges) should be blended toward grey,
        // not pure white or pure black.
        let mid = blurred[(4 * w + 4) as usize] & 0xFFFFFF;
        assert!(mid != 0xFFFFFF && mid != 0x000000,
            "BL5142: box_blur must blend non-uniform pixels (got {:#08x}, expected grey)", mid);
        // At least some pixels must differ from the source.
        let changed = src.iter().zip(blurred.iter()).filter(|(a, b)| a != b).count();
        assert!(changed > 0,
            "BL5142: box_blur must modify at least some pixels in a non-uniform image");
    }

    #[test]
    fn bl686_cover_scale_fills_the_target_and_crops_the_centre() {
        // 4x2 source: left half red, right half blue; target 2x2 shows the centre crop (one of each)
        let (r, b) = (0xFF0000u32, 0x0000FFu32);
        let src = vec![r, r, b, b, r, r, b, b];
        let out = cover_scale(&src, 4, 2, 2, 2);
        assert_eq!(out.len(), 4);
        assert_eq!(out[0], r);
        assert_eq!(out[1], b);
        // wider target keeps all of it
        let out = cover_scale(&src, 4, 2, 8, 4);
        assert_eq!((out[0], out[7]), (r, b));
        // empty input is safe
        assert_eq!(cover_scale(&[], 0, 0, 3, 3), vec![0; 9]);
    }

    #[test]
    fn bl686_load_scaled_decodes_a_picture_and_missing_file_is_none() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("w.png");
        image::RgbImage::from_pixel(8, 4, image::Rgb([10, 20, 30])).save(&p).unwrap();
        let out = load_scaled(&p, 16, 9).unwrap();
        assert_eq!(out.len(), 16 * 9);
        assert!(out.iter().all(|&v| v == 0x0A141E));
        assert!(load_scaled(&d.path().join("none.png"), 4, 4).is_none());
    }

    #[test]
    fn bl694_session_default_is_the_last_resort() {
        let d = dir_with(&["default.png"]);
        assert_eq!(session_default(&d.path().join("default.png")), Some(d.path().join("default.png")));
        assert_eq!(session_default(&d.path().join("missing.png")), None);
        assert_eq!(SESSION_DEFAULT, "/usr/share/sankasi/wallpapers/default.png");
    }
}

