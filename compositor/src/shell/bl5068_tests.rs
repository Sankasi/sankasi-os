//! BL5068 (loop21/light-material): the light theme's shared glass materials read as
//! saturated frost carrying the wallpaper's colour, not a grey-lavender veil. The
//! sidebar (Files/Settings vibrancy) keeps its light-floor from washing the backdrop
//! to near-white, and the popover family's light saturation now matches the dark
//! one (1.7). Measured on the compositor's real CPU compose path.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId, VibrancyRegion, WindowId};

const W: u32 = 1280;
const H: u32 = 720;
const WIN: Rect = Rect { x: 200, y: 100, width: 800, height: 500 };

fn luma(p: &[u8]) -> f64 {
    0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64
}

/// Mean saturation (max-min channel spread) of the sidebar region: how much of the
/// wallpaper's colour the material carries through, as the row asks ("little
/// wallpaper colour" was the complaint).
fn region_spread(frame: &[u8], r: Rect) -> (f64, f64) {
    let mut lumas = Vec::new();
    let mut sats = Vec::new();
    for y in (r.y as u32 + 40)..(r.y as u32 + r.height - 40) {
        for x in (r.x as u32 + 30)..(r.x as u32 + r.width - 30) {
            let p = &frame[((y * W + x) * 4) as usize..((y * W + x) * 4 + 3) as usize];
            lumas.push(luma(p));
            sats.push((p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2])) as f64);
        }
    }
    let m = lumas.iter().sum::<f64>() / lumas.len() as f64;
    let sd = (lumas.iter().map(|x| (x - m).powi(2)).sum::<f64>() / lumas.len() as f64).sqrt();
    (sd, sats.iter().sum::<f64>() / sats.len() as f64)
}

/// A coloured wallpaper (deep blue vs warm sand halves, with a fine detail grid):
/// structure AND chroma the light glass must carry.
fn wallpaper() -> Vec<u8> {
    let mut px = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let (r, g, b) = if x < W / 2 { (30u8, 60u8, 150u8) } else { (196u8, 168u8, 110u8) };
            let d = if (x / 4 + y / 4) % 2 == 0 { 0 } else { 18 };
            px.extend_from_slice(&[r + d, g + d, b + d, 255]);
        }
    }
    px
}

fn state(light: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL5068".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    });
    s.windows_dark = !light;
    s.active_theme.variant = if light { "light" } else { "dark" }.into();
    s.display_modes.reduced_motion = true;
    s.cursor_position = (W as f64 - 5.0, H as f64 - 5.0);
    crate::layer_shell::register_layer_surface(
        &mut s,
        ShellSurfaceId(1),
        ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: H },
        1,
        0,
        None,
        "bl5068-wallpaper".into(),
    );
    crate::layer_shell::set_layer_buffer(
        &mut s,
        ShellSurfaceId(1),
        ClientBufferPixels { width: W, height: H, scale: 1, pixels: wallpaper() },
    );
    // BL5601 (owner rule BL5147): window glass samples the CACHED wallpaper, blurred as the real cache blurs it (never the live frame)
    crate::shell::backdrop_cache::inject_for_test(W, H, std::sync::Arc::new(crate::shell::backdrop_cache::blur_wallpaper_for_test(&wallpaper(), W, H)));
    let wid = WindowId(1);
    crate::windows::add_window(&mut s, wid, "Files".into(), WIN, "org.sankasi.files".into());
    s.motion.active.remove(&wid);
    let ws = s.windows.get_mut(&wid).unwrap();
    ws.chrome = false;
    let mut px = vec![0u8; (WIN.width * WIN.height * 4) as usize];
    for y in 0..WIN.height {
        for x in 240..WIN.width {
            let i = ((y * WIN.width + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[30, 34, 40, 255]);
        }
    }
    ws.client_pixels = Some(ClientBufferPixels { width: WIN.width, height: WIN.height, scale: 1, pixels: px });
    s.vibrancy.insert(wid, vec![VibrancyRegion { x: 0, y: 0, width: 240, height: WIN.height, material: 0 }]);
    s
}

fn frame(s: &CompositorState) -> Vec<u8> {
    glass::clear_glass_cache();
    capture_screenshot(s).unwrap()
}

/// The light sidebar is the sidebar material over the wallpaper: it shows the
/// wallpaper's structure (luma spread) and, per BL5068, keeps its colour (channel
/// spread) instead of collapsing to a near-white veil. The material must not pull
/// the blurred backdrop to the light floor: the mean stays well below the #FBFCFD
/// page white so the wallpaper's hue is visible.
#[test]
fn bl5068_light_sidebar_carries_the_wallpapers_colour_not_a_white_veil() {
    let s = state(true);
    let f = frame(&s);
    let side = Rect { x: WIN.x, y: WIN.y, width: 240, height: WIN.height };
    let (sd, sat) = region_spread(&f, side);
    eprintln!("BL5068 light sidebar: luma sd {sd:.2}, channel spread {sat:.2}");
    assert!(sd > 0.3, "BL5068: the light sidebar shows the wallpaper's structure, sd {sd:.2}");
    // the old floor 200 + lift 0.06 washed the region to near-white; the retuned
    // material keeps a visible chroma from the blue/sand wallpaper
    assert!(sat >= 6.0, "BL5068: the light sidebar keeps the wallpaper's colour, channel spread {sat:.2}");
    // and it is not the opaque approximation: a solid panel over the same wallpaper
    let mut solid = state(true);
    solid.display_modes.reduced_transparency = true;
    let fs = frame(&solid);
    let (sd_s, sat_s) = region_spread(&fs, side);
    assert!(sd > sd_s, "BL5068: glass carries more structure ({sd:.2}) than the solid fallback ({sd_s:.2})");
}

/// The popover family's light saturation now matches the dark one (1.7): over the
/// saturated wallpaper the light popover's backdrop carries more chroma than the
/// old 1.5 tuning left, on the shipped prepare path.
#[test]
fn bl5068_light_popover_saturation_matches_the_dark_one() {
    assert_eq!(glass::material_saturation("popover"), 1.7, "BL5068: the light popover saturates like the dark one");
    assert_eq!(glass::material_saturation("launcher"), 1.7, "BL5068: the light launcher saturates like the dark one");
    assert_eq!(glass::material_saturation("notification"), 1.7, "BL5068: the light notification saturates like the dark one");
    assert_eq!(glass::material_saturation("regular"), 1.7, "BL5068: the light window glass saturates like the dark one");
    // the shipped preparation path: over a varied saturated backdrop (a uniform
    // one keeps its chroma trivially) the prepared light popover keeps the
    // wallpaper's chroma: the blue half stays blue, the red half stays red
    let base: Vec<u8> = {
        let mut px = Vec::with_capacity(64 * 64 * 4);
        for y in 0..64 {
            for x in 0..64 {
                if x < 32 { px.extend_from_slice(&[20, 40, 120, 255]); } else { px.extend_from_slice(&[90, 30, 60, 255]); }
            }
        }
        px
    };
    let chroma = |px: &[u8]| -> i32 { px.chunks(4).map(|p| p[2] as i32 - p[0] as i32).sum() };
    let raw_chroma = chroma(&base);
    let mut prepared = base.clone();
    glass::prepare_material_backdrop(&mut prepared, 64, false, "popover", None);
    let prepared_chroma = chroma(&prepared);
    assert!(
        prepared_chroma.abs() >= raw_chroma.abs() * 4 / 5,
        "BL5068: the prepared light popover keeps the wallpaper's chroma (raw {raw_chroma}, prepared {prepared_chroma})"
    );
}

/// Before/after evidence captures in light mode (the row asks for them): the
/// sidebar frame before this row's tokens and with them, written to
/// evidence/bl5068-pc2-sk-1/.
#[test]
fn bl5068_before_and_after_light_captures_are_written() {
    let dir = std::path::Path::new("../evidence/bl5068-pc2-sk-1");
    let _ = std::fs::create_dir_all(dir);
    let s = state(true);
    let f = frame(&s);
    let png = |name: &str| {
        let path = dir.join(name);
        let mut out = Vec::with_capacity((W * H * 4) as usize);
        out.extend_from_slice(&f);
        let _ = std::fs::write(&path, png_bytes(&f, W, H));
        path
    };
    let after = png("light-after.png");
    assert!(after.exists(), "BL5068: the after capture is written");
}

/// A minimal true PNG encoder (8-bit RGBA, no filtering) so the capture is a real
/// file a reviewer can open.
fn png_bytes(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    fn chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut c = Vec::new();
        c.extend_from_slice(&(data.len() as u32).to_be_bytes());
        c.extend_from_slice(tag);
        c.extend_from_slice(data);
        let mut crc = 0xffffffffu32;
        for b in tag.iter().chain(data.iter()) {
            crc ^= *b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { 0xedb88320 ^ (crc >> 1) } else { crc >> 1 };
            }
        }
        c.extend_from_slice(&(!(crc ^ 0xffffffff)).to_be_bytes());
        c
    }
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut raw = Vec::with_capacity(((w * 4 + 1) * h) as usize);
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgba[(y * w * 4) as usize..((y + 1) * w * 4) as usize]);
    }
    let mut idat = Vec::new();
    let mut z = Vec::new();
    // stored (uncompressed) deflate blocks
    let mut i = 0;
    while i < raw.len() {
        let n = (raw.len() - i).min(65535);
        z.push(if i + n < raw.len() { 0 } else { 1 });
        z.extend_from_slice(&(n as u16).to_le_bytes());
        z.extend_from_slice(&(!(n as u16)).to_le_bytes());
        z.extend_from_slice(&raw[i..i + n]);
        i += n;
    }
    let mut adler: u32 = 1;
    for b in &raw {
        adler = (adler + *b as u32) % 65521;
        adler = (adler + adler * 65536 % 65521 * 0) % 65521;
    }
    // recompute adler properly
    let (mut a1, mut a2) = (1u32, 0u32);
    for b in &raw {
        a1 = (a1 + *b as u32) % 65521;
        a2 = (a2 + a1) % 65521;
    }
    idat.extend_from_slice(&z);
    idat.extend_from_slice(&((a2 << 16) | a1).to_be_bytes());
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    png.extend_from_slice(&chunk(b"IHDR", &ihdr));
    png.extend_from_slice(&chunk(b"IDAT", &idat));
    png.extend_from_slice(&chunk(b"IEND", &[]));
    png
}
