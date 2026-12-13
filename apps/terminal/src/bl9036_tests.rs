//! BL9036 (regression/terminal-readability, alpha.9 blocker): loop 66's 11-terminal.png (design-review/2026-12-12-0545) showed BL9018's frosted card too clear
//! on the real compositor: the blurred checker showed through (card luminance 0.10 to 0.26) and the prompt "ciyora@sankasi-test:~$" was faint (its green
//! (107,203,154) measured 3.2:1 against the card's (116,90,82) beside it). BL9018 modelled 4.5:1 and the screen did not hold it, because its model
//! mixed a wallpaper through the compositor's material but the real material leaves more light than that. Calibration from the capture, measured
//! pixel by pixel: the card's lightest pixel is (138,138,138) under the wash 0.50 of the tint (28,32,40), so the material alone leaves
//! (248,244,236) of a light checker square; the model below is that, then the wash, then the card's top highlight, then the text shadow under the
//! glyph edge (the shell's BL9003 model). The wash is read from the production painter, the ink from the drawn glyphs.
use super::*;
use sankasi_toolkit::render::u32_to_rgb;
use crate::colors::resolve_palette;
use crate::term::TerminalState;
use std::time::Instant;

/// From the capture: the lightest card pixel and the wash it was under.
const CAPTURED_LIGHTEST: [f32; 3] = [138.0, 138.0, 138.0];
const CAPTURED_WASH: f32 = 0.50;
const CAPTURED_TINT: [f32; 3] = [28.0, 32.0, 40.0];
/// The prompt's green and the bright ANSI inks the shell prints (colors.rs), the capture's measured prompt pixel first.
const PROMPT_GREEN: [u8; 3] = [107, 203, 154];

fn material_from_capture() -> [f32; 3] {
    [0, 1, 2].map(|k| (CAPTURED_LIGHTEST[k] - CAPTURE_WASH_PART(k)) / (1.0 - CAPTURED_WASH))
}
#[allow(non_snake_case)]
fn CAPTURE_WASH_PART(k: usize) -> f32 {
    CAPTURED_WASH * CAPTURED_TINT[k]
}

/// The wash colour and alpha as the production painter lays it (a frame in a glass pass over a white key and over a black one).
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
    let (w, b) = (grab([255, 255, 255]), grab([0, 0, 0]));
    let a = 1.0 - (w[0] as f32 - b[0] as f32) / 255.0;
    ([b[0] as f32 / a, b[1] as f32 / a, b[2] as f32 / a], a)
}

/// The card behind the text on the real composite: material (worst), then the wash at the painter's alpha, then the top highlight.
fn card_behind(wash: [f32; 3], a: f32, material: [f32; 3], highlight: f32) -> [u8; 3] {
    std::array::from_fn(|k| {
        let f = a * wash[k] + (1.0 - a) * material[k];
        (f + highlight * (255.0 - f)).round().clamp(0.0, 255.0) as u8
    })
}

/// The model reproduces the capture: at the old wash 0.50 the lightest card pixel is (138,138,138), and the prompt's green is below 4.5:1 there even with the
/// shell's text shadow credited, which is what the screen showed.
#[test]
fn bl9036_the_model_reproduces_the_capture_and_the_old_wash_fails_the_prompt() {
    let material = material_from_capture();
    let at_old = card_behind(CAPTURED_TINT, CAPTURED_WASH, material, 0.0);
    for k in 0..3 {
        assert!((at_old[k] as f32 - CAPTURED_LIGHTEST[k]).abs() <= 1.0, "the model gives the capture's lightest pixel: {at_old:?}");
    }
    // the prompt's own pixel pair from the capture: green on the card beside it, 3.2:1 plain
    let plain = sankasi_ui::theme::contrast(PROMPT_GREEN, [116, 90, 82]);
    assert!((plain - 3.2).abs() < 0.15, "the captured prompt is 3.2:1: {plain:.2}");
    let worst_old = card_behind(CAPTURED_TINT, CAPTURED_WASH, material, 0.07);
    let c = TerminalState::contrast_under_shadow(PROMPT_GREEN, worst_old);
    assert!(c < 4.5, "the old 0.50 wash leaves the green prompt short even with the shadow: {c:.2}");
}

/// The production painter's wash is the new density, and the ink the cells are drawn in holds 4.5:1 over the worst card behind it with the text shadow
/// under the glyph: the default text, the prompt's green and every ANSI colour of the palette, both looks.
#[test]
fn bl9036_terminal_ink_holds_4_5_on_the_real_composited_card() {
    let material_dark = material_from_capture();
    for theme in [Theme::dark(), Theme::light()] {
        let (wash, a) = card_wash(&theme);
        assert!((0.62..=0.70).contains(&a), "dark={}: the card wash is the readable density (0.62 to 0.70): {a:.2}", theme.dark);
        let material = if theme.dark { material_dark } else { [0.0, 0.0, 0.0] };
        let behind = card_behind(wash, a, material, 0.07);
        let pal = resolve_palette("system", &theme);
        let mut inks: Vec<[u8; 3]> = pal.colors.to_vec();
        inks.push(theme.token("fg").unwrap_or(theme.fg));
        inks.push(PROMPT_GREEN);
        for ink in inks {
            let shown = TerminalState::glass_ink(&theme, ink);
            let c = TerminalState::contrast_under_shadow(shown, behind);
            assert!(c >= 4.5, "dark={}: ink {ink:?} drawn as {shown:?} on the card {behind:?} is {c:.2}:1", theme.dark);
        }
        // the default text needs no lifting (it is the primary ink)
        let fg = theme.token("fg").unwrap_or(theme.fg);
        if theme.dark {
            assert_eq!(TerminalState::glass_ink(&theme, fg), fg, "the default text keeps its own ink");
        }
        // the painter's own model agrees with this one (the lift is computed on the same numbers)
        let worst = TerminalState::glass_card_worst(&theme, a, 0.07);
        for k in 0..3 {
            assert!((worst[k] as i32 - behind[k] as i32).abs() <= if theme.dark { 2 } else { 3 }, "dark={}: glass_card_worst {worst:?} vs {behind:?}", theme.dark);
        }
    }
}

/// The glass pass really draws the lifted ink and the shadow: the prompt rendered on the card carries pixels in the lifted green, and pixels around the
/// glyphs that differ from the bare wash (the shadow), where the opaque path draws neither.
#[test]
fn bl9036_the_prompt_is_drawn_in_the_lifted_ink_with_a_shadow_on_glass_only() {
    let theme = Theme::dark();
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, 900, 508);
    tabs.new_tab(&config);
    tabs.active_tab_mut().state.feed_bytes(b"\x1b[34mciyora@sankasi-test\x1b[0m:~$ ");
    let draw = |key: Option<[u8; 3]>| {
        sankasi_toolkit::window_focus::set_glass_key(key);
        let mut buf = Renderer::new(900, 508);
        draw_frame_hover(&mut buf, &theme, &mut FontCache::new(13.0), &tabs, None, Instant::now());
        sankasi_toolkit::window_focus::set_glass_key(None);
        buf
    };
    let glass = draw(Some([0, 0, 0]));
    let opaque = draw(None);
    let (cx, cy, cw, _) = terminal_card_rect(900, 508);
    // ANSI blue is the dim ink: it needs lifting on the glass card (the prompt's green already holds 4.5:1 with the shadow)
    let blue = resolve_palette("system", &theme).colors[4];
    let lifted = TerminalState::glass_ink(&theme, blue);
    assert_ne!(lifted, blue, "the dim blue needed lifting on the glass card");
    let (w, _) = glass.size_px();
    let (mut lifted_px, mut plain_px_on_glass, mut plain_px_opaque) = (0, 0, 0);
    let wash = u32_to_rgb(glass.pixels()[((cy + 200) as u32 * w + (cx + cw as i32 / 2) as u32) as usize]);
    let mut shadow_px = 0;
    for y in cy..cy + 40 {
        for x in cx..cx + 260 {
            let g = u32_to_rgb(glass.pixels()[(y as u32 * w + x as u32) as usize]);
            let o = u32_to_rgb(opaque.pixels()[(y as u32 * w + x as u32) as usize]);
            if g == lifted { lifted_px += 1; }
            if g == blue { plain_px_on_glass += 1; }
            if o == blue { plain_px_opaque += 1; }
            // darker than the wash near the glyphs: the shadow (a black tone at low opacity)
            if g[0] < wash[0].saturating_sub(6) && g[1] < wash[1].saturating_sub(6) && g != lifted { shadow_px += 1; }
        }
    }
    assert!(lifted_px > 10, "the glass pass draws the prompt in the lifted ink ({lifted_px} px)");
    assert_eq!(plain_px_on_glass, 0, "and not in the plain blue");
    assert!(plain_px_opaque > 10, "the opaque path keeps the palette's blue ({plain_px_opaque} px)");
    assert!(shadow_px > 30, "the text shadow darkens the card around the glyphs ({shadow_px} px)");
}

/// The clear gutters (BL5164/BL5166, design §2.1 12 px) are unchanged by the denser wash: equal on the sides and the bottom.
#[test]
fn bl9036_the_clear_gutters_are_unchanged() {
    let (x, y, w, h) = terminal_card_rect(900, 508);
    let (left, right, bottom) = (x, 900 - (x + w as i32), 508 - (y + h as i32));
    assert!(left == 12 && left == right && right == bottom, "clear gutters on the sides and the bottom are the design §2.1 12 px (BL9041): {left}/{right}/{bottom}");
}
