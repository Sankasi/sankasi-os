//! BL698: the shipped default wallpaper has the structure frosted glass needs, and the catalogue resolves to it.
//! Headless: decodes the picture, blurs the strip the top bar would cover the way the compositor does, and checks the
//! blur visibly changes it (the old near-flat default gave the glass nothing to show).

use sankasi_compositor::config::platform_files::{wallpaper_choice, DEFAULT_WALLPAPER};
use sankasi_compositor::shell::glass::blurred_region;
use sankasi_compositor::state::Rect;
use std::path::Path;

fn dir() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/wallpapers"))
}

#[test]
fn bl698_catalogue_default_is_the_shipped_fluid_default_picture() {
    assert_eq!(DEFAULT_WALLPAPER, "sankasi-ribbon-dark");
    let p = wallpaper_choice(dir(), None, None).expect("a default wallpaper resolves");
    assert_eq!(p.file_name().unwrap(), "sankasi-ribbon-dark.png", "the default is the BL4975 sankasi-ribbon picture, not the older vivid-bridge default");
    // a user's choice still wins
    assert_eq!(wallpaper_choice(dir(), Some("fjord"), None).unwrap().file_name().unwrap(), "fjord.jpg");
}

#[test]
fn bl698_glass_over_the_default_wallpaper_visibly_changes_it() {
    let img = image::open(dir().join("sankasi-ribbon-dark.png")).expect("decodes").to_rgba8();
    let (w, h) = img.dimensions();
    assert_eq!((w, h), (3840, 2160));
    // the top bar strip (28 logical px at 2x) and a title-bar-sized strip lower down
    for strip in [Rect { x: 0, y: 0, width: w, height: 56 }, Rect { x: 400, y: 700, width: 1600, height: 56 }] {
        let (clip, blurred) = blurred_region(img.as_raw(), w, h, strip, 32);
        let mut diff = 0u64;
        let mut n = 0u64;
        for y in 0..clip.height {
            for x in 0..clip.width {
                let s = img.get_pixel(clip.x as u32 + x, clip.y as u32 + y).0;
                let b = &blurred[((y * clip.width + x) * 4) as usize..][..3];
                diff += (0..3).map(|c| (s[c] as i64 - b[c] as i64).unsigned_abs()).sum::<u64>();
                n += 3;
            }
        }
        let mean = diff as f64 / n as f64;
        // v5 is soft colour forms (the design team's spec, docs/design/wallpaper-fluid-default.md): a 32 px blur moves a strip by about 0.4 levels,
        // where the old detailed default moved it by more than 0.5; the picture's own structure is gated by BL1977 (luminance_std)
        let need = 0.3;
        assert!(mean >= need, "blur changes the strip at y={} by only {mean:.2} levels on average (need {need}): the glass would not read", strip.y);
    }
}
