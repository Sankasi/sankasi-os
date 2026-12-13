//! BL9018 (defect/terminal-card-frost): the Terminal text card is FROSTED glass, not matte charcoal. The production painter is rendered in a glass pass (the
//! card's wash is read from the frame), then combined with the compositor's material for the card's declared region (the chrome material: saturate,
//! tint) over the worst test wallpapers: the text keeps 4.5:1 and the card shows at least 40 % of the wallpaper's chroma. Both themes.
use super::*;
use sankasi_toolkit::render::u32_to_rgb;
use sankasi_ui::theme::contrast;
use std::time::Instant;

const KEY: [u8; 3] = [255, 255, 255];

/// (name, the wallpaper colour under the card): white (the text-image worst case), the checker's three tiles and Ember.
const WALLPAPERS: [(&str, [f32; 3]); 6] = [
    ("white", [255.0, 255.0, 255.0]),
    ("black", [0.0, 0.0, 0.0]),
    ("checker cream", [248.0, 244.0, 236.0]),
    ("checker coral", [235.0, 110.0, 90.0]),
    ("checker teal", [90.0, 160.0, 140.0]),
    ("ember", [235.0, 90.0, 40.0]),
];

fn chroma(c: [f32; 3]) -> f32 {
    c.iter().cloned().fold(f32::MIN, f32::max) - c.iter().cloned().fold(f32::MAX, f32::min)
}

/// The compositor's frost for the chrome material (design/tokens.json material.chrome): saturate the blurred backdrop, then mix the tint over it.
fn frost(theme: &Theme, backdrop: [f32; 3]) -> [f32; 3] {
    let tokens: serde_json::Value = serde_json::from_str(include_str!("../../../design/tokens.json")).expect("tokens.json");
    let chrome = &tokens["material"]["chrome"];
    let mode = if theme.dark { "dark" } else { "light" };
    let sat = chrome["saturate"][mode].as_f64().expect("chrome saturate") as f32;
    let tint_a = chrome["tint_alpha"][mode].as_f64().expect("chrome tint_alpha") as f32;
    let tint: [f32; 3] = match chrome["tint_rgb"][mode].as_array() {
        Some(a) => [a[0].as_f64().unwrap() as f32, a[1].as_f64().unwrap() as f32, a[2].as_f64().unwrap() as f32],
        None => { let t = sankasi_toolkit::window_focus::BACKING_LIGHT; [t[0] as f32, t[1] as f32, t[2] as f32] }
    };
    let lum = 0.2126 * backdrop[0] + 0.7152 * backdrop[1] + 0.0722 * backdrop[2];
    let mut out = [0.0; 3];
    for k in 0..3 {
        let s = (lum + (backdrop[k] - lum) * sat).clamp(0.0, 255.0);
        out[k] = s * (1.0 - tint_a) + tint[k] * tint_a;
    }
    out
}

/// The card's wash colour and alpha as the production painter lays it: a frame drawn in a glass pass over a white key and over a black one gives the
/// wash's colour (at full alpha) and its opacity.
fn card_wash(theme: &Theme) -> ([f32; 3], f32) {
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, 900, 508);
    tabs.new_tab(&config);
    let grab = |key: [u8; 3]| -> [u8; 3] {
        sankasi_toolkit::window_focus::set_glass_key(Some(key));
        let mut buf = Renderer::new(900, 508);
        draw_frame_hover(&mut buf, theme, &mut FontCache::new(13.0), &tabs, None, Instant::now());
        sankasi_toolkit::window_focus::set_glass_key(None);
        let (cx, cy, _, ch) = terminal_card_rect(900, 508);
        u32_to_rgb(buf.pixels()[((cy + ch as i32 / 2) as u32 * 900 + (cx + 450) as u32) as usize])
    };
    // over key k the pixel is k*(1-a) + wash*a: two keys give a and the wash
    let (on_white, on_black) = (grab([255, 255, 255]), grab([0, 0, 0]));
    let a = 1.0 - (on_white[0] as f32 - on_black[0] as f32) / 255.0;
    let wash = [on_black[0] as f32 / a, on_black[1] as f32 / a, on_black[2] as f32 / a];
    (wash, a)
}

#[test]
// BL9036: the wash rose to 0.66 (loop 66: the card was too clear to read the prompt on the real compositor), so the frosted-card band is 0.40..0.70 and the
// wallpaper's chroma share floor 25 % (the readable density; the text-contrast model of bl9036_tests.rs is calibrated from the capture).
fn bl9018_the_terminal_card_is_frosted_text_keeps_4_5_and_wallpaper_chroma_shows() {
    for theme in [Theme::dark(), Theme::light()] {
        let (wash, a) = card_wash(&theme);
        assert!((0.40..=0.70).contains(&a), "dark={}: the canvas wash is frosted-card level, not matte: {a:.2}", theme.dark);
        let fg = theme.token("fg").unwrap_or(theme.fg);
        for (name, wall) in WALLPAPERS {
            let f = frost(&theme, wall);
            let seen: [f32; 3] = [0, 1, 2].map(|k| f[k] * (1.0 - a) + wash[k] * a);
            let seen8 = [seen[0].round() as u8, seen[1].round() as u8, seen[2].round() as u8];
            let c = contrast(fg, seen8);
            assert!(c >= 4.5, "dark={} over {name}: text {fg:?} on the card {seen8:?} is {c:.2}:1", theme.dark);
            // chroma: only saturated wallpapers have colour to show
            if chroma(wall) >= 60.0 {
                let share = chroma(seen) / chroma(wall);
                assert!(share >= 0.25, "dark={} over {name}: the card shows {:.0} % of the wallpaper's chroma ({:.0} of {:.0})", theme.dark, share * 100.0, chroma(seen), chroma(wall));
            }
        }
    }
}

/// The 12 px clear gutters are unchanged (BL5166): the card rect still leaves 12 px at the sides and bottom.
#[test]
fn bl9018_the_clear_gutters_are_unchanged() {
    let (x, y, w, h) = terminal_card_rect(900, 508);
    assert_eq!((x, 900 - (x + w as i32), 508 - (y + h as i32)), (12, 12, 12));
}
