//! BL4420 (design review 17:39, `10-files-sidebar.png` 2/5): Files flooded bright blue over its sidebar and list. The whole window is glass
//! (BL4411) and Files lays nothing under its reading surface, so it shows the window acrylic at full strength; the clear-glass tokens
//! carried 88 % of the wallpaper saturated 1.3x (white ink 3.0:1 at the Azure cap). BL4418's thick frost fixes it at the material, with no
//! per-app veil: the wallpaper is 18 % of the colour (no saturation boost) under an 82 % neutral tint. Checked here on the real Files glass
//! frame composited over the materials the BL4418 tokens give for the worst wallpapers (white, black, the bluest blues, saturated hues).
//! B1's held veil test (BL4420) is the model; the materials are computed from the compositor's tokens (`window_acrylic::tokens`), copied
//! here because Files does not link the compositor: tokens_match_the_spec there pins the same numbers.
use super::*;

fn lin(c: f32) -> f32 {
    let c = c / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn lum(c: [f32; 3]) -> f32 {
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}
fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
fn chroma(c: [f32; 3]) -> f32 {
    c.iter().cloned().fold(f32::MIN, f32::max) - c.iter().cloned().fold(f32::MAX, f32::min)
}
/// The non-premultiplied colour of a premultiplied ARGB pixel (BL5290 loop #92: the solid body's own colour).
fn rgb_of(p: u32) -> [u8; 3] {
    [((p >> 16) & 0xff) as u8, ((p >> 8) & 0xff) as u8, (p & 0xff) as u8]
}

/// The premultiplied pixel `p` over the material colour `m` (what the compositor shows).
fn over(p: u32, m: [f32; 3]) -> [f32; 3] {
    let a = (p >> 24) as f32 / 255.0;
    let ch = |s: u32| ((p >> s) & 0xff) as f32;
    [ch(16) + m[0] * (1.0 - a), ch(8) + m[1] * (1.0 - a), ch(0) + m[2] * (1.0 - a)]
}

/// BL4418's window material over a (blurred, so flat) wallpaper colour: saturation 1.0, 18 % wallpaper, 82 % tint, 2 % white lift, then
/// the worst cloud and grain (+-1.3 and +-1.5 levels, taken as +-3 toward the ink). Dark tint RGB (28, 32, 40) with the luminance cap .18,
/// light tint RGB (244, 246, 250) with the floor .47; the cap and floor never act for these tokens (asserted), so the mix is the material.
fn material(wallpaper: [f32; 3], dark: bool) -> [f32; 3] {
    let tint = if dark { [28.0, 32.0, 40.0] } else { [244.0, 246.0, 250.0] };
    let mut m = [0f32; 3];
    for i in 0..3 {
        let v = wallpaper[i] * 0.18 + tint[i] * 0.82;
        m[i] = v * 0.98 + 255.0 * 0.02 + if dark { 3.0 } else { -3.0 };
    }
    let l = lum(m);
    if dark {
        assert!(l <= 0.18, "the dark cap would act at {m:?}");
    } else {
        assert!(l >= 0.47, "the light floor would act at {m:?}");
    }
    m
}

/// The worst wallpapers: white and black, the bluest blues (the "blue flood"), cyan, violet, a saturated red and green, a fjord sky.
const WALLPAPERS: [[f32; 3]; 9] = [
    [255.0, 255.0, 255.0],
    [0.0, 0.0, 0.0],
    [0.0, 0.0, 255.0],
    [30.0, 110.0, 255.0],
    [0.0, 200.0, 255.0],
    [150.0, 60.0, 255.0],
    [255.0, 0.0, 0.0],
    [0.0, 255.0, 0.0],
    [96.0, 160.0, 230.0],
];

fn glass(theme: &Theme) -> (Vec<u32>, u32) {
    let (mut black, mut white) = (Renderer::new(1280, 800), Renderer::new(1, 1));
    let frame = glass_frame(
        &mut black,
        &mut white,
        theme,
        &mut FontCache::new(13.0),
        &mut sankasi_toolkit::icons::IconCache::new(),
        &FileModel::new(),
        &Sidebar::new(),
        &crate::toolbar::Toolbar::new(),
        &crate::view::ContentView::new(),
        &crate::focusnav::FilesFocus::new(),
    );
    (frame, 1280)
}

#[test]
fn bl4420_files_on_the_thick_frost_keeps_4_5_to_1_and_does_not_flood_with_the_wallpaper_colour() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let ink = sankasi_toolkit::vibrancy::glass_theme(&theme).fg;
        let ink = [ink[0] as f32, ink[1] as f32, ink[2] as f32];
        let (frame, w) = glass(&theme);
        // BL5290 (loop #92, review 2026-12-16-1915 item 9: "Toolbar, list body and footer transmit ... wallpaper. Only sidebar
        // glass is permitted"): the list body is now the SOLID window material, so its pixel is opaque and its colour cannot
        // depend on the wallpaper at all. Only the sidebar rail is still glass, and there the old bounds hold.
        // BL10000 (files/body-not-solid-light-unreadable, P0): the body is the owner's solid Appearance token
        // (#1e1e1e dark, #ffffff light) in every path, not the material API's #f5f5f5 light window body.
        let body = crate::view::body_fill(&theme);
        let (lx, ly) = (1270u32, 790u32);
        let lp = frame[(ly as usize) * (w as usize) + lx as usize];
        assert_eq!(lp >> 24, 255, "BL5290 loop #92: the list body must be opaque, got alpha {}", lp >> 24);
        let seen_rgb = rgb_of(lp);
        for k in 0..3 {
            assert!(
                (seen_rgb[k] as i32 - body[k] as i32).abs() <= 2,
                "BL5290 loop #92: the list body pixel {seen_rgb:?} is not the solid window material {body:?}"
            );
        }
        for wp in WALLPAPERS {
            let seen = over(lp, material(wp, dark));
            let c = contrast(ink, seen);
            assert!(c >= 4.5, "list over wallpaper {wp:?}: the ink is {c:.2}:1 on {seen:?}");
            assert!(chroma(seen) <= 2.0, "list over {wp:?}: {seen:?} floods with the wallpaper's colour");
        }
        for (name, x, y) in [("sidebar", 200u32, 600u32)] {
            let p = frame[(y * w + x) as usize];
            // BL5028: BL4948 (glass hierarchy) layers the faint BACKING_CARD backing
            // (0.08 neutral tint = alpha 56/255 at most) over the acrylic on the
            // content canvas on purpose, so the file list stays readable; the
            // "bare acrylic, no veil" oracle is stale. Nothing denser may sit here.
            // BL5290 (loop #77): the sidebar wears the window's one glass veil (view::window_glass_veil, 0.58 over
            // the faint backing): alpha up to 56 + 0.58 * (255 - 56) ~ 171; the point is still glass, not a slab.
            assert!(
                (p >> 24) as u32 <= 180,
                "{name}: only the sidebar's own frost and its reading veil (alpha <= 180) may sit here (alpha {})",
                p >> 24,
            );
            for wp in WALLPAPERS {
                let seen = over(p, material(wp, dark));
                let c = contrast(ink, seen);
                assert!(c >= 4.5, "{} {name} over wallpaper {wp:?}: the ink is {c:.2}:1 on {seen:?}", if dark { "dark" } else { "light" });
                // no flood: at most a quarter of the wallpaper's colour, plus the neutral tint's own slight cast
                assert!(chroma(seen) <= 0.25 * chroma(wp) + 14.0, "{} {name} over {wp:?}: {seen:?} floods with the wallpaper's colour", if dark { "dark" } else { "light" });
            }
        }
    }
}
