//! BL5501 (astra29/desktop-wallpaper-quiet, P2): two additional default wallpapers
//! (sk-slate cool-neutral, sk-sandstone warm-neutral) ship with peak luminance ≤ 0.55
//! and chroma ≤ 0.30 so text_primary contrast meets ≥ 4.5:1 without runtime tint clamp.

/// WCAG 2.x relative luminance from linearised sRGB channels.
fn wcag_luminance(rgb: [u8; 3]) -> f64 {
    let lin = |c: u8| -> f64 {
        let s = c as f64 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
}

/// WCAG contrast ratio between two luminances (lighter / darker).
fn contrast_ratio(a: f64, b: f64) -> f64 {
    let (hi, lo) = if a > b { (a, b) } else { (b, a) };
    (hi + 0.05) / (lo + 0.05)
}

/// The brightest pixel of a shipped wallpaper, read from the PNG itself (BL9047: the test used to assert a hard-coded colour and never opened the file).
fn peak_luminance(name: &str) -> f64 {
    let path = format!("{}/../../design/wallpapers/{name}.png", env!("CARGO_MANIFEST_DIR"));
    assert!(std::path::Path::new(&path).exists(), "BL5501: {name}.png must exist at {path}");
    let img = image::open(&path).unwrap().to_rgb8();
    img.pixels().map(|p| wcag_luminance(p.0)).fold(0.0, f64::max)
}

/// BL5501 / BL9047: the default wallpapers sk-slate (cool-neutral) and sk-sandstone (warm-neutral) are dark-look wallpapers: their brightest pixel
/// (measured on the shipped PNG) keeps text_primary of the dark look [244,246,249] at >= 4.5:1 with no runtime tint. (Light-look text [30,34,40]
/// needs a wallpaper of luminance >= 0.245, which no single wallpaper can share with the dark text's <= 0.165: the light look reads on its
/// own light wallpapers, e.g. sk-bloom-light, so only the dark pair is asserted here.) BL9047 darkened sk-slate from (100,115,130) to (96,110,125)
/// (4.49:1 to 4.8:1) and sk-sandstone from (140,128,110) to (118,108,92) (3.57:1 to 5.0:1), hue unchanged.
#[test]
fn bl5501_slate_wallpaper_exists_and_meets_contrast() {
    let peak = peak_luminance("sk-slate");
    assert!(peak <= 0.55, "BL5501: sk-slate peak luminance {peak:.4} must be <= 0.55");
    let dark_cr = contrast_ratio(wcag_luminance([244, 246, 249]), peak);
    assert!(dark_cr >= 4.5, "BL5501: sk-slate dark-theme contrast {dark_cr:.2}:1 must be >= 4.5:1");
}

#[test]
fn bl5501_sandstone_wallpaper_exists_and_meets_contrast() {
    let peak = peak_luminance("sk-sandstone");
    assert!(peak <= 0.55, "BL5501: sk-sandstone peak luminance {peak:.4} must be <= 0.55");
    let dark_cr = contrast_ratio(wcag_luminance([244, 246, 249]), peak);
    assert!(dark_cr >= 4.5, "BL5501: sk-sandstone dark-theme contrast {dark_cr:.2}:1 must be >= 4.5:1");
}
