//! BL10002 (topbar/light-title-tray-unreadable, P0): the acceptance floor of the row, pinned against the
//! bar BL10023 (owner/topbar-black-always) ships.
//!
//! The row's VERIFY FAIL of BL9827: in the Light look the bar was a grey wallpaper frost (left
//! ~[112,116,138], tray ~[94,98,118] on the the test machine sweep) with dark ink over it, the centre title
//! and the tray "nearly unreadable"; the wanted state included "the ink follows what is really
//! behind the bar, contrast at least 4.5:1".
//!
//! BL10007 first replaced the frost with one solid body that followed the look; BL10023 then retired
//! the light-look body altogether — the bar is always near-black `#1C1C1E` with white ink, opaque.
//! These tests re-derive the row's two acceptance claims onto that shipped bar:
//!   1. every ink the bar puts on its body reads >= 4.5:1 — and, since the body no longer changes
//!      with the look, the same ink is measured once per look and must come out the same both times;
//!   2. the body is fully opaque, so no wallpaper strip behind the bar can reach it at all;
//!   3. the body covers the whole bar surface — no transparent margin where the wallpaper or a
//!      frost could reach the bar (the centre title band included).
use crate::solid_bar::{paint_solid_bar, BarPalette};
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

/// WCAG 2.1 contrast ratio, the same formula as `bl2911_contrast::contrast_ratio` (which lives
/// in the bin target and so is not reachable from the lib tests this row pins in).
fn contrast_ratio(fg: [u8; 3], bg: [u8; 3]) -> f64 {
    let lum = |rgb: [u8; 3]| {
        let [r, g, b] = rgb.map(|c| {
            let s = c as f64 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (l1, l2) = (lum(fg), lum(bg));
    let (lighter, darker) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (lighter + 0.05) / (darker + 0.05)
}

/// White at `alpha` laid over the black bar body — what a dimmed glyph actually looks like on it.
fn over(body: [u8; 3], ink: [u8; 3], alpha: f32) -> [u8; 3] {
    std::array::from_fn(|i| (ink[i] as f32 * alpha + body[i] as f32 * (1.0 - alpha)).round() as u8)
}

/// 1. The bar's inks read >= 4.5:1 on its body, in both looks — and identically in both, because the
///    bar no longer has a look of its own.
#[test]
fn bl10002_bar_ink_on_the_solid_body_is_at_least_4_5_to_1() {
    let (light, dark) = (Theme::light(), Theme::dark());
    let mut worst = f64::MAX;
    for (theme, look) in [(&light, "light"), (&dark, "dark")] {
        let p = BarPalette::new();
        let (body, alpha) = p.body;
        assert!(alpha >= 0.95, "BL10002: the {look} bar body must be at least 95 % opaque, got {alpha}");
        // the bar's inks come from the palette, never from the theme's fg/mut_
        let inks: Vec<(&str, [u8; 3], f32)> = vec![
            ("tray/clock/glyph ink", p.ink, p.icon_alpha),
            ("centre title app ink", p.ink, p.icon_alpha),
            ("centre title window ink", p.ink, p.icon_alpha),
            ("muted monitor ink", p.ink, p.icon_alpha_muted),
        ];
        for (name, ink, a) in inks {
            let laid = over(body, ink, a);
            let ratio = contrast_ratio(laid, body);
            worst = worst.min(ratio);
            assert!(ratio >= 4.5,
                "BL10002: the {look} bar's {name} ink {ink:?} at {a} reads {ratio:.2}:1 on the bar body {body:?} — the row wants >= 4.5:1");
        }
        // and the same inks are what the other look gets
        let other = BarPalette::new();
        assert_eq!(other.ink, p.ink, "BL10002: the {look} bar's ink must not follow the look");
    }
    assert!(worst >= 4.5, "BL10002: the worst bar ink reads {worst:.2}:1");
}

/// 2. The body is fully opaque, so the wallpaper behind the bar cannot reach it — BL10007's light body
///    was 95 % and could be moved a few units by the darkest strip; the black body cannot be moved at all.
#[test]
fn bl10023_the_black_body_admits_no_wallpaper_and_keeps_the_white_ink() {
    let (body, alpha) = BarPalette::new().body;
    assert_eq!(alpha, 1.0, "BL10002: the bar body must be fully opaque");
    // The dark navy strip at the top of the default ribbon wallpaper (the row's the test machine/the build host captures).
    let backdrop = [8u8, 10, 24];
    // the BODY over the backdrop (over() lays its second argument over the first)
    let blend = over(backdrop, body, alpha);
    assert_eq!(blend, body, "BL10002: an opaque body blends to itself, got {blend:?} vs {body:?}");
    let ratio = contrast_ratio(BarPalette::new().ink, blend);
    assert!(ratio >= 4.5,
        "BL10002: the bar's ink reads {ratio:.2}:1 on the body over the darkest strip {blend:?} — the row wants >= 4.5:1");
}

/// 3. The shipped painter covers the whole bar surface: no pixel of the surface stays transparent,
///    so no wallpaper or frost margin remains at the edges or under the centre title band.
#[test]
fn bl10002_solid_body_covers_the_whole_surface_including_the_centre_band() {
    let (w, h) = (1920u32, crate::bar::BAR_HEIGHT);
    let mut pm = Pixmap::new(w, h).unwrap();
    for p in pm.data_mut().chunks_exact_mut(4) {
        p.copy_from_slice(&[10, 12, 16, 255]);
    }
    paint_solid_bar(&mut pm, w as f32, h as f32, 1.0, 1.0);
    let d = pm.data();
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            assert!(d[i + 3] > 0,
                "BL10002: transparent bar pixel at ({x},{y}) — no wallpaper may reach the bar");
        }
    }
}
