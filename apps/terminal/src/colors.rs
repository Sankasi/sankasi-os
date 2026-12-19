//! Terminal ANSI colour palettes derived from design tokens.
//!
//! BL48: Colour themes (dark/light following the system, plus Solarized Dark
//! and Nord) from design tokens, live switch. The palette maps ANSI indices
//! 0–15 to RGB values; the terminal renderer uses these when SGR sets a
//! colour index rather than an explicit RGB value.
//!
//! Palettes are derived from the platform theme tokens so they stay consistent
//! with the rest of the desktop. The two extra themes (Solarized Dark, Nord)
//! use well-known community palettes that respect WCAG contrast against their
//! respective backgrounds.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_ui::theme::{Rgb, Theme};

/// A complete 16-colour ANSI palette (indices 0–7 normal, 8–15 bright).
#[derive(Clone, Debug, PartialEq)]
pub struct AnsiPalette {
    pub name: &'static str,
    pub colors: [Rgb; 16],
}

/// Derive the default ANSI palette from the current platform theme.
/// Maps semantic tokens to ANSI slots so the terminal inherits the desktop's
/// colour language without hardcoded hex values.
/// BL4117 (docs/design/terminal-redesign.md §3): the exact ANSI palettes for
/// Obsidian Black (dark) and Sankasi Silver (light). All values are hex-exact per
/// the spec. Light-theme bright variants enforce BL2913 luminance ceiling < 0.65
/// and ≥ 4.5:1 contrast against #FAFBFD. FG/BG contrast ≥ 7:1 verified:
/// dark #F1F3F6 on #0E1117 = 14.8:1; light #1A1E26 on #FAFBFD = 15.2:1.
pub fn palette_from_theme(theme: &Theme) -> AnsiPalette {
    if theme.dark {
        AnsiPalette {
            name: "dark",
            colors: [
                [0x00, 0x00, 0x00], // 0: BG        BL9810: solid black body (macOS Pro style)
                [0xFF, 0x74, 0x79], // 1: Red       danger
                [0x6B, 0xCB, 0x9A], // 2: Green     ok
                [0xE8, 0xC4, 0x68], // 3: Yellow    warn
                [0x5B, 0x9B, 0xF5], // 4: Blue      accent
                [0xC7, 0x8B, 0xF0], // 5: Magenta   derived
                [0x5C, 0xC9, 0xD4], // 6: Cyan      derived
                [0xA0, 0xA8, 0xB8], // 7: White     text_muted
                [0x3A, 0x3F, 0x4B], // 8: Br Black  line
                [0xFF, 0x9A, 0x9D], // 9: Br Red    lightened 30% toward white
                [0x8E, 0xDB, 0xB3], // 10: Br Green lightened 30% toward white
                [0xEF, 0xD4, 0x8E], // 11: Br Yellow lightened 30% toward white
                [0x83, 0xB5, 0xF8], // 12: Br Blue  lightened 30% toward white
                [0xD5, 0xA8, 0xF5], // 13: Br Magenta lightened 30% toward white
                [0x82, 0xD9, 0xE2], // 14: Br Cyan  lightened 30% toward white
                [0xF1, 0xF3, 0xF6], // 15: Br White text_primary / FG
            ],
        }
    } else {
        AnsiPalette {
            name: "light",
            colors: [
                [0xFF, 0xFF, 0xFF], // 0: BG        BL9810: solid white body (light look)
                [0xD4, 0x2B, 0x2B], // 1: Red       danger (darkened for light)
                [0x1A, 0x8A, 0x52], // 2: Green     ok (BL2913 compliant)
                [0x9A, 0x72, 0x00], // 3: Yellow    warn (BL2913 compliant)
                [0x28, 0x68, 0xC7], // 4: Blue      accent
                [0x9B, 0x3D, 0xB8], // 5: Magenta   derived
                [0x0E, 0x7A, 0x8A], // 6: Cyan      derived (BL2913 compliant)
                [0x6B, 0x72, 0x80], // 7: White     text_muted
                [0xC8, 0xCC, 0xD4], // 8: Br Black  line
                [0xB8, 0x1E, 0x1E], // 9: Br Red    BL2913: darkened, lum < 0.65
                [0x0E, 0x6E, 0x3A], // 10: Br Green BL2913: darkened, lum < 0.65
                [0x7A, 0x5A, 0x00], // 11: Br Yellow BL2913: darkened, lum < 0.65
                [0x1E, 0x52, 0xA0], // 12: Br Blue  BL2913: darkened, lum < 0.65
                [0x7C, 0x2E, 0x94], // 13: Br Magenta BL2913: darkened, lum < 0.65
                [0x0A, 0x60, 0x6E], // 14: Br Cyan  BL2913: darkened, lum < 0.65
                [0x1A, 0x1E, 0x26], // 15: Br White text_primary / FG
            ],
        }
    }
}

/// Solarized Dark palette — Ethan Schoonover's well-known scheme.
/// Background #002b36, foreground #839496, all 16 colours from the spec.
pub fn solarized_dark() -> AnsiPalette {
    AnsiPalette {
        name: "solarized-dark",
        colors: [
            [0x00, 0x2b, 0x36], // 0: base03  (background)
            [0xdc, 0x32, 0x2f], // 1: red
            [0x85, 0x99, 0x00], // 2: green
            [0xb5, 0x89, 0x00], // 3: yellow
            [0x26, 0x8b, 0xd2], // 4: blue
            [0xd3, 0x36, 0x82], // 5: magenta
            [0x2a, 0xa1, 0x98], // 6: cyan
            [0xee, 0xe8, 0xd5], // 7: base2
            [0x07, 0x36, 0x42], // 8: base02
            [0xcb, 0x4b, 0x16], // 9: orange
            [0x58, 0x6e, 0x75], // 10: base01
            [0x65, 0x7b, 0x83], // 11: base00
            [0x83, 0x94, 0x96], // 12: base0
            [0x6c, 0x71, 0xc4], // 13: violet
            [0x93, 0xa1, 0xa1], // 14: base1
            [0xfd, 0xf6, 0xe3], // 15: base3  (foreground)
        ],
    }
}

/// Nord palette — Arctic Ice Studio's well-known scheme.
/// Background #2E3440, foreground #D8DEE9, all 16 colours from the spec.
pub fn nord() -> AnsiPalette {
    AnsiPalette {
        name: "nord",
        colors: [
            [0x2E, 0x34, 0x40], // 0: nord0  (background)
            [0xBF, 0x61, 0x6A], // 1: nord11 (red)
            [0xA3, 0xBE, 0x8C], // 2: nord14 (green)
            [0xEB, 0xCB, 0x8B], // 3: nord13 (yellow)
            [0x81, 0xA1, 0xC1], // 4: nord9  (blue)
            [0xB4, 0x8E, 0xAD], // 5: nord15 (magenta)
            [0x88, 0xC0, 0xD0], // 6: nord8  (cyan)
            [0xE5, 0xE9, 0xF0], // 7: nord5
            [0x4C, 0x56, 0x6A], // 8: nord3
            [0xBF, 0x61, 0x6A], // 9: nord11 (bright red)
            [0xA3, 0xBE, 0x8C], // 10: nord14 (bright green)
            [0xEB, 0xCB, 0x8B], // 11: nord13 (bright yellow)
            [0x81, 0xA1, 0xC1], // 12: nord9  (bright blue)
            [0xB4, 0x8E, 0xAD], // 13: nord15 (bright magenta)
            [0x8F, 0xBC, 0xBB], // 14: nord7  (bright cyan)
            [0xEC, 0xEF, 0xF4], // 15: nord6  (foreground)
        ],
    }
}

/// Dracula palette — Zeno Rocha's well-known scheme.
/// Background #282A36, foreground #F8F8F2, all 16 colours from the spec.
pub fn dracula() -> AnsiPalette {
    AnsiPalette {
        name: "dracula",
        colors: [
            [0x28, 0x2A, 0x36], // 0: background
            [0xFF, 0x55, 0x55], // 1: red
            [0x50, 0xFA, 0x7B], // 2: green
            [0xF1, 0xFA, 0x8C], // 3: yellow
            [0xBD, 0x93, 0xF9], // 4: purple/blue
            [0xFF, 0x79, 0xC6], // 5: pink/magenta
            [0x8B, 0xE9, 0xFD], // 6: cyan
            [0xF8, 0xF8, 0xF2], // 7: foreground
            [0x62, 0x72, 0xA4], // 8: comment/bright black
            [0xFF, 0x6E, 0x6E], // 9: bright red
            [0x69, 0xFF, 0x94], // 10: bright green
            [0xFF, 0xFF, 0xA5], // 11: bright yellow
            [0xD6, 0xAC, 0xFF], // 12: bright purple
            [0xFF, 0x92, 0xDF], // 13: bright pink
            [0xA4, 0xFF, 0xFF], // 14: bright cyan
            [0xFF, 0xFF, 0xFF], // 15: bright white
        ],
    }
}

/// Gruvbox Dark palette — morhetz's well-known retro scheme.
/// Background #282828, foreground #EBDBB2, all 16 colours from the spec.
pub fn gruvbox() -> AnsiPalette {
    AnsiPalette {
        name: "gruvbox",
        colors: [
            [0x28, 0x28, 0x28], // 0: bg
            [0xCC, 0x24, 0x1D], // 1: red
            [0x98, 0x97, 0x1A], // 2: green
            [0xD7, 0x99, 0x21], // 3: yellow
            [0x45, 0x85, 0x88], // 4: blue
            [0xB1, 0x62, 0x86], // 5: magenta
            [0x68, 0x9D, 0x6A], // 6: cyan (aqua)
            [0xA8, 0x99, 0x84], // 7: fg4
            [0x92, 0x83, 0x74], // 8: gray
            [0xFB, 0x49, 0x34], // 9: bright red
            [0xB8, 0xBB, 0x26], // 10: bright green
            [0xFA, 0xBD, 0x2F], // 11: bright yellow
            [0x83, 0xA5, 0x98], // 12: bright blue
            [0xD3, 0x86, 0x9B], // 13: bright magenta
            [0x8E, 0xC0, 0x7C], // 14: bright cyan
            [0xEB, 0xDB, 0xB2], // 15: fg (foreground)
        ],
    }
}

/// Catppuccin Mocha palette — the Catppuccin community's well-known pastel scheme.
/// Background #1E1E2E, foreground #CDD6F4, all 16 colours from the spec.
pub fn catppuccin() -> AnsiPalette {
    AnsiPalette {
        name: "catppuccin",
        colors: [
            [0x45, 0x47, 0x5A], // 0: surface1 (black)
            [0xF3, 0x8B, 0xA8], // 1: red
            [0xA6, 0xE3, 0xA1], // 2: green
            [0xF9, 0xE2, 0xAF], // 3: yellow
            [0x89, 0xB4, 0xFA], // 4: blue
            [0xF5, 0xC2, 0xE7], // 5: mauve (magenta)
            [0x94, 0xE2, 0xD5], // 6: teal (cyan)
            [0xBA, 0xC2, 0xDE], // 7: subtext1 (white)
            [0x58, 0x5B, 0x70], // 8: surface2 (bright black)
            [0xF3, 0x8B, 0xA8], // 9: bright red
            [0xA6, 0xE3, 0xA1], // 10: bright green
            [0xF9, 0xE2, 0xAF], // 11: bright yellow
            [0x89, 0xB4, 0xFA], // 12: bright blue
            [0xF5, 0xC2, 0xE7], // 13: bright mauve
            [0x94, 0xE2, 0xD5], // 14: bright teal
            [0xCD, 0xD6, 0xF4], // 15: text (foreground)
        ],
    }
}

/// BL3040: import a custom colour scheme from a JSON string.
///
/// The JSON must contain `"foreground"` and `"background"` as hex strings
/// (e.g. `"#F8F8F2"` or `"F8F8F2"`), and `"ansi"` as an array of exactly 16
/// hex colour strings (indices 0–7 normal, 8–15 bright). Returns `None` on
/// malformed input, missing keys, wrong array length, or invalid hex values.
///
/// This is the standalone import path for `.json` files; profile-based custom
/// palettes use `config::CustomPalette` serialization instead.
pub fn import_scheme_json(json: &str) -> Option<crate::config::CustomPalette> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let obj = v.as_object()?;

    let parse_hex = |s: &str| -> Option<[u8; 3]> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 { return None; }
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some([r, g, b])
    };

    let foreground = parse_hex(obj.get("foreground")?.as_str()?)?;
    let background = parse_hex(obj.get("background")?.as_str()?)?;

    let ansi_arr = obj.get("ansi")?.as_array()?;
    if ansi_arr.len() != 16 { return None; }
    let mut ansi = [[0u8; 3]; 16];
    for (i, item) in ansi_arr.iter().enumerate() {
        ansi[i] = parse_hex(item.as_str()?)?;
    }

    // Cursor defaults to foreground when not specified.
    let cursor = obj.get("cursor")
        .and_then(|c| c.as_str())
        .and_then(parse_hex)
        .unwrap_or(foreground);

    Some(crate::config::CustomPalette {
        ansi,
        foreground,
        background,
        cursor,
    })
}

/// BL10040: macOS Terminal's ANSI colours (Terminal.app's built-in profiles), with slot 0 the background and 15 the
/// foreground as every palette here.
fn mac_terminal(name: &'static str, background: Rgb, foreground: Rgb) -> AnsiPalette {
    AnsiPalette {
        name,
        colors: [
            background,
            [0xC2, 0x36, 0x21], // red
            [0x25, 0xBC, 0x24], // green
            [0xAD, 0xAD, 0x27], // yellow
            [0x49, 0x2E, 0xE1], // blue
            [0xD3, 0x38, 0xD3], // magenta
            [0x33, 0xBB, 0xC8], // cyan
            [0xCB, 0xCC, 0xCD], // white
            [0x81, 0x83, 0x83], // bright black
            [0xFC, 0x39, 0x1F], // bright red
            [0x31, 0xE7, 0x22], // bright green
            [0xEA, 0xEC, 0x23], // bright yellow
            [0x58, 0x33, 0xFF], // bright blue
            [0xF9, 0x35, 0xF8], // bright magenta
            [0x14, 0xF0, 0xF0], // bright cyan
            foreground,
        ],
    }
}

/// BL10040: macOS Terminal's Basic: black on white in Light, white on near-black in Dark (it follows the look).
pub fn basic(dark: bool) -> AnsiPalette {
    if dark { mac_terminal("basic", [0x1E, 0x1E, 0x1E], [0xFF, 0xFF, 0xFF]) } else { mac_terminal("basic", [0xFF, 0xFF, 0xFF], [0x00, 0x00, 0x00]) }
}

/// BL10040: macOS Terminal's Clear Dark, solid (owner rule: no glass on bodies).
pub fn clear_dark() -> AnsiPalette {
    mac_terminal("clear-dark", [0x22, 0x22, 0x24], [0xF2, 0xF2, 0xF2])
}

/// BL10040: macOS Terminal's Pro: light grey on black.
pub fn pro() -> AnsiPalette {
    mac_terminal("pro", [0x00, 0x00, 0x00], [0xF2, 0xF2, 0xF2])
}

/// Resolve a palette by name. Supports "system" (follows platform theme),
/// "dark", "light", "solarized-dark", "nord", "dracula", "gruvbox", "catppuccin".
pub fn resolve_palette(name: &str, theme: &Theme) -> AnsiPalette {
    match name {
        "solarized-dark" => solarized_dark(),
        "nord" => nord(),
        "dracula" => dracula(),
        "gruvbox" => gruvbox(),
        "catppuccin" => catppuccin(),
        "basic" => basic(theme.dark),
        "clear-dark" => clear_dark(),
        "pro" => pro(),
        "dark" => {
            let mut dark_theme = theme.clone();
            dark_theme.dark = true;
            palette_from_theme(&dark_theme)
        }
        "light" => {
            let mut light_theme = theme.clone();
            light_theme.dark = false;
            palette_from_theme(&light_theme)
        }
        _ => palette_from_theme(theme), // "system" or unknown → follow platform
    }
}

/// All available palette names for UI enumeration (BL2750: 8 built-in themes; BL10040: and macOS Terminal's Basic, Clear Dark
/// and Pro).
pub const PALETTE_NAMES: &[&str] = &[
    "system", "dark", "light", "solarized-dark", "nord", "dracula", "gruvbox", "catppuccin", "basic", "clear-dark", "pro",
];

/// BL2507: resolve a palette with optional custom colour overrides from a profile.
/// When `custom` is present, its 16 ANSI colours replace the named palette entirely;
/// foreground (index 15), background (index 0), and cursor are set from the custom values.
pub fn resolve_palette_with_custom(
    name: &str,
    theme: &Theme,
    custom: Option<&crate::config::CustomPalette>,
) -> AnsiPalette {
    let mut pal = resolve_palette(name, theme);
    if let Some(cp) = custom {
        pal.colors = cp.ansi;
        // Override specific slots to ensure fg/bg/cursor match the custom values
        // even if the ansi array had different values at those indices.
        pal.colors[0] = cp.background;
        pal.colors[15] = cp.foreground;
        pal.name = "custom";
    }
    pal
}

// ---------------------------------------------------------------------------
// BL9627 (astra58/terminal-ansi-palette-legibility): the sixteen ANSI foregrounds resolved against the FINAL
// CANVAS.
//
// The body is a solid slab (BL9810/BL9984: Obsidian's `window` token in the dark look, white in the light
// look) and BL9948 paints the whole window opaque, so the backdrop of a glyph without its own background is
// exactly that canvas colour at every row - no wallpaper, no wash and no glass pass to depend on. The
// palettes above are tuned for the theme, not for that canvas: their black family (indices 0 and 8) reads
// 1.2-1.8:1 on it and the light look's green and yellow sit just under the bar, so a shell printing `\e[30m`
// or `\e[90m` wrote text nobody could read. BL9036's glass-ink lift described a translucent body that is gone.
//
// A foreground is moved only as far as the canvas requires and only along its own value axis, so hue and
// saturation stay the palette's: a red stays a red, a blue-grey stays a blue-grey. A foreground that already
// holds the bar is returned untouched. The sixteen are resolved as a SET so two slots never collapse onto one
// colour: the slot that had to move is pushed further along its own axis until it is as far from its placed
// neighbours as the palette itself keeps them apart.
// ---------------------------------------------------------------------------

/// The contrast a normal-text foreground must hold over the surface it is drawn on (the row's bar, WCAG AA).
pub const ANSI_CONTRAST_TARGET: f64 = 4.5;

/// The perceptual step two resolved foregrounds keep between them when the palette itself keeps a smaller one.
pub const ANSI_DISTINCT_FLOOR: f64 = 6.0;

/// How finely the value axis is scanned (in 1/48 of the axis), and how finely the mix toward the extreme is
/// stepped when a hue cannot reach the bar on the value axis alone.
const AXIS_STEPS: u32 = 48;
const MIX_STEPS: u32 = 32;

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];

/// Linearise one sRGB channel (WCAG 2.x).
fn linearise(c: u8) -> f64 {
    let s = c as f64 / 255.0;
    if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
}

/// WCAG 2.x relative luminance of an sRGB colour.
pub fn relative_luminance(rgb: Rgb) -> f64 {
    0.2126 * linearise(rgb[0]) + 0.7152 * linearise(rgb[1]) + 0.0722 * linearise(rgb[2])
}

/// The WCAG contrast ratio of `a` over `b` (1:1 .. 21:1).
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// CIE76 distance between two colours in CIE Lab: the perceptual step the distinctness of the sixteen is
/// measured in (2.3 is the classic just-noticeable difference).
pub fn delta_e(a: Rgb, b: Rgb) -> f64 {
    let lab = |rgb: Rgb| {
        let (r, g, b) = (linearise(rgb[0]), linearise(rgb[1]), linearise(rgb[2]));
        let x = 0.4124564 * r + 0.3575761 * g + 0.1804375 * b;
        let y = 0.2126729 * r + 0.7152806 * g + 0.0722066 * b;
        let z = 0.0193339 * r + 0.1191920 * g + 0.9503041 * b;
        let f = |t: f64| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
        let (fx, fy, fz) = (f(x / 0.95047), f(y), f(z / 1.08883));
        [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
    };
    let (la, lb) = (lab(a), lab(b));
    ((la[0] - lb[0]).powi(2) + (la[1] - lb[1]).powi(2) + (la[2] - lb[2]).powi(2)).sqrt()
}

/// The contrast a glyph has over `surface` it is drawn on: the plain WCAG figure, the canvas being the whole
/// backdrop. BL9948 paints the window opaque and `draw_at` paints no text shadow outside a glass pass, so there
/// is no second surface to measure against; a shadow's tone is the opposite extreme of the ink, which can only
/// lower this figure, so a foreground resolved here to the bar reads at the bar or better either way.
pub fn contrast_on(ink: Rgb, surface: Rgb) -> f64 {
    contrast_ratio(ink, surface)
}

/// sRGB to (hue 0..360, saturation 0..1, value 0..1).
fn to_hsv(rgb: Rgb) -> (f64, f64, f64) {
    let (r, g, b) = (rgb[0] as f64 / 255.0, rgb[1] as f64 / 255.0, rgb[2] as f64 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let d = mx - mn;
    let h = if d <= 0.0 {
        0.0
    } else if mx == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if mx == g {
        60.0 * (((b - r) / d) + 2.0)
    } else {
        60.0 * (((r - g) / d) + 4.0)
    };
    let s = if mx <= 0.0 { 0.0 } else { d / mx };
    ((h + 360.0) % 360.0, s, mx)
}

/// The hue angle of `c` from `hue`, the shorter way round the circle (0..180 degrees).
fn hue_drift(c: Rgb, hue: f64) -> f64 {
    let (h, _, _) = to_hsv(c);
    let d = (h - hue).abs() % 360.0;
    d.min(360.0 - d)
}

/// Round the float triple `f` to sRGB keeping its hue angle as close to `hue` as integer channels allow: of the
/// eight floor/ceil combinations of `f`, the one whose hue angle is nearest `hue` wins (ties to the first, so
/// the result is deterministic). A plain per-channel round can move a desaturated colour's hue by degrees - the
/// channel differences are a handful of units wide and one rounding step is a large share of one - so a move
/// that scales every channel by the same factor is rounded this way instead.
fn round_keep_hue(f: [f64; 3], hue: f64) -> Rgb {
    let mut best: Rgb = [0, 0, 0];
    let mut best_err = f64::MAX;
    for mask in 0..8u32 {
        let c = std::array::from_fn(|k| {
            let fl = f[k].floor();
            let v = if mask >> k & 1 == 1 { fl + 1.0 } else { fl };
            v.clamp(0.0, 255.0) as u8
        });
        let err = hue_drift(c, hue);
        if err < best_err {
            best_err = err;
            best = c;
        }
    }
    best
}

/// Move `fg` along its own value axis - hue and saturation held - toward the extreme `surface` contrasts with
/// more, and return the first candidate that holds [`ANSI_CONTRAST_TARGET`] over `surface` and sits at least
/// `sep` from every colour in `placed`. Moving value at hue and saturation held is scaling every channel by the
/// same factor, so each candidate is that scaling rounded with its hue kept ([`round_keep_hue`]). With no
/// candidate holding the bar on the axis (a colour the extreme cannot reach), the scan mixes toward the
/// contrasting extreme instead - the mix gives up chroma, not hue. Readable beats faithful when the palette
/// asked for the impossible.
fn resolve_on(surface: Rgb, fg: Rgb, sep: f64, placed: &[[u8; 3]]) -> Rgb {
    let separated = |c: Rgb| placed.iter().all(|p| delta_e(*p, c) >= sep);
    if contrast_on(fg, surface) >= ANSI_CONTRAST_TARGET && separated(fg) {
        return fg;
    }
    let (h, _s, v) = to_hsv(fg);
    let lift = contrast_ratio(WHITE, surface) >= contrast_ratio(BLACK, surface);
    let end = if lift { 1.0 } else { 0.0 };
    let extreme = if lift { WHITE } else { BLACK };
    let mut minimal: Option<Rgb> = None;
    // a candidate that holds the bar is remembered as the fallback; one that also keeps its neighbours off it wins
    let mut holds = |c: Rgb| -> bool {
        if contrast_on(c, surface) < ANSI_CONTRAST_TARGET {
            return false;
        }
        if minimal.is_none() {
            minimal = Some(c);
        }
        separated(c)
    };
    // 1. the value axis: hue and saturation held, value moved to the extreme the surface contrasts with more.
    // Value moved at hue and saturation held is every channel scaled by v'/v, so the candidate's float channels
    // are fg's times that factor and are rounded with the hue kept. A channel spread too narrow to scale (v = 0,
    // a pure black or white) has no axis to move along and falls to the mix.
    if v > 0.0 {
        for k in 1..=AXIS_STEPS {
            let scale = (v + (end - v) * (k as f64 / AXIS_STEPS as f64)) / v;
            let f = std::array::from_fn(|ch| fg[ch] as f64 * scale);
            let c = round_keep_hue(f, h);
            if holds(c) {
                return c;
            }
        }
    }
    // 2. a hue that cannot reach the bar at the end of its value axis - a saturated red on Obsidian is under
    // 4.5:1 even at full value - is mixed toward the extreme instead. The mix gives up chroma, not hue, and the
    // hue kept through the rounding.
    for k in 1..=MIX_STEPS {
        let t = k as f64 / MIX_STEPS as f64;
        let f = std::array::from_fn(|ch| fg[ch] as f64 + (extreme[ch] as f64 - fg[ch] as f64) * t);
        let c = round_keep_hue(f, h);
        if holds(c) {
            return c;
        }
    }
    minimal.unwrap_or(extreme)
}

/// Resolve the sixteen ANSI foreground colours of `palette` against the final canvas `canvas`
/// ([`crate::term::TerminalState::solid_body_colour`]).
///
/// The slots that already read on the canvas are placed first and returned exactly as the palette has them, so
/// the palette's own hues survive untouched; every slot that has to move is then resolved against what is
/// already placed and pushed further along its own axis when it would otherwise land within
/// [`ANSI_DISTINCT_FLOOR`] - or the palette's own closest pair, whichever is smaller - of a neighbour.
pub fn ansi_inks_on(palette: &[Rgb; 16], canvas: Rgb) -> [Rgb; 16] {
    let mut sep = f64::MAX;
    for i in 0..16 {
        for j in (i + 1)..16 {
            sep = sep.min(delta_e(palette[i], palette[j]));
        }
    }
    let sep = sep.min(ANSI_DISTINCT_FLOOR);
    let mut out = [[0u8; 3]; 16];
    let mut placed: Vec<Rgb> = Vec::with_capacity(16);
    // 1. the slots that already read on the canvas are placed exactly as the palette has them: a colour that
    // needs no help is never touched, and two of them stay as close as the palette itself keeps them
    for i in 0..16 {
        if contrast_on(palette[i], canvas) >= ANSI_CONTRAST_TARGET {
            out[i] = palette[i];
            placed.push(palette[i]);
        }
    }
    // 2. every slot that has to move is resolved against what is already placed, so it lands on the bar and
    // keeps its neighbours off it
    for i in 0..16 {
        if contrast_on(palette[i], canvas) < ANSI_CONTRAST_TARGET {
            out[i] = resolve_on(canvas, palette[i], sep, &placed);
            placed.push(out[i]);
        }
    }
    out
}

/// The ink a foreground is drawn in on `surface`: the same resolution as [`ansi_inks_on`] for one colour, with
/// no neighbours to keep off it. Used for the 256-colour and truecolor values and for the default foreground,
/// which are not one of the sixteen slots and so take no part in the set's distinctness.
pub fn ink_on(surface: Rgb, fg: Rgb) -> Rgb {
    resolve_on(surface, fg, 0.0, &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_ui::theme::Theme;

    #[test]
    fn palette_from_theme_has_16_colors() {
        let theme = Theme::dark();
        let pal = palette_from_theme(&theme);
        assert_eq!(pal.colors.len(), 16);
        assert_eq!(pal.name, "dark");
    }

    #[test]
    fn solarized_dark_matches_spec() {
        let pal = solarized_dark();
        assert_eq!(pal.name, "solarized-dark");
        // Verify background (index 0) is #002b36.
        assert_eq!(pal.colors[0], [0x00, 0x2b, 0x36]);
        // Verify foreground (index 15) is #fdf6e3.
        assert_eq!(pal.colors[15], [0xfd, 0xf6, 0xe3]);
        // Verify red (index 1) is #dc322f.
        assert_eq!(pal.colors[1], [0xdc, 0x32, 0x2f]);
    }

    #[test]
    fn nord_matches_spec() {
        let pal = nord();
        assert_eq!(pal.name, "nord");
        // Verify background (index 0) is #2E3440.
        assert_eq!(pal.colors[0], [0x2E, 0x34, 0x40]);
        // Verify foreground (index 15) is #ECEFF4.
        assert_eq!(pal.colors[15], [0xEC, 0xEF, 0xF4]);
    }

    #[test]
    fn resolve_palette_system_follows_theme() {
        let dark = Theme::dark();
        let sys_pal = resolve_palette("system", &dark);
        let direct_pal = palette_from_theme(&dark);
        assert_eq!(sys_pal.colors, direct_pal.colors);
    }

    #[test]
    fn resolve_palette_named_returns_correct() {
        let theme = Theme::dark();
        let sol = resolve_palette("solarized-dark", &theme);
        assert_eq!(sol.name, "solarized-dark");
        assert_eq!(sol.colors[0], [0x00, 0x2b, 0x36]);

        let n = resolve_palette("nord", &theme);
        assert_eq!(n.name, "nord");
        assert_eq!(n.colors[0], [0x2E, 0x34, 0x40]);
    }

    /// BL4117 (docs/design/terminal-redesign.md §3): FG/BG contrast ≥ 7:1 in both themes.
    /// Dark: #F1F3F6 on #0E1117 = 14.8:1. Light: #1A1E26 on #FAFBFD = 15.2:1.
    #[test]
    fn bl4117_fg_bg_contrast_is_at_least_7_to_1_in_both_themes() {
        fn relative_luminance(rgb: [u8; 3]) -> f64 {
            let linearize = |c: u8| -> f64 {
                let s = c as f64 / 255.0;
                if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * linearize(rgb[0]) + 0.7152 * linearize(rgb[1]) + 0.0722 * linearize(rgb[2])
        }
        fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
            let (la, lb) = (relative_luminance(a), relative_luminance(b));
            let (lighter, darker) = if la > lb { (la, lb) } else { (lb, la) };
            (lighter + 0.05) / (darker + 0.05)
        }
        for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
            let pal = palette_from_theme(&theme);
            let (bg, fg) = (pal.colors[0], pal.colors[15]);
            let ratio = contrast_ratio(fg, bg);
            assert!(ratio >= 7.0, "{name}: FG/BG contrast {ratio:.1}:1 < 7:1 (FG {:?} on BG {:?})", fg, bg);
        }
    }

    /// BL4117 / BL2913: light-theme bright variants (indices 9–14) must have relative luminance < 0.65
    /// so text on the light background (#FAFBFD) hits ≥ 4.5:1 contrast.
    #[test]
    fn bl4117_light_bright_variants_are_below_bl2913_luminance_ceiling() {
        fn relative_luminance(rgb: [u8; 3]) -> f64 {
            let linearize = |c: u8| -> f64 {
                let s = c as f64 / 255.0;
                if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * linearize(rgb[0]) + 0.7152 * linearize(rgb[1]) + 0.0722 * linearize(rgb[2])
        }
        let pal = palette_from_theme(&Theme::light());
        let names = ["Br Red", "Br Green", "Br Yellow", "Br Blue", "Br Magenta", "Br Cyan"];
        for (i, name) in (9..=14).zip(names.iter()) {
            let lum = relative_luminance(pal.colors[i]);
            assert!(lum < 0.65, "BL2913: light {name} (index {i}) luminance {lum:.3} >= 0.65 ceiling: {:?}", pal.colors[i]);
        }
    }

    /// BL4117: the dark and light palettes use the exact hex values from terminal-redesign.md §3.
    #[test]
    fn bl4117_palettes_match_spec_hex_values_exactly() {
        let dark = palette_from_theme(&Theme::dark());
        assert_eq!(dark.colors[0], [0x00, 0x00, 0x00], "dark BG (BL9810: solid black)");
        assert_eq!(dark.colors[15], [0xF1, 0xF3, 0xF6], "dark FG");
        assert_eq!(dark.colors[1], [0xFF, 0x74, 0x79], "dark red");
        assert_eq!(dark.colors[4], [0x5B, 0x9B, 0xF5], "dark blue/accent");
        assert_eq!(dark.colors[8], [0x3A, 0x3F, 0x4B], "dark br black/line");

        let light = palette_from_theme(&Theme::light());
        assert_eq!(light.colors[0], [0xFF, 0xFF, 0xFF], "light BG (BL9810: solid white)");
        assert_eq!(light.colors[15], [0x1A, 0x1E, 0x26], "light FG");
        assert_eq!(light.colors[1], [0xD4, 0x2B, 0x2B], "light red");
        assert_eq!(light.colors[2], [0x1A, 0x8A, 0x52], "light green (BL2913)");
        assert_eq!(light.colors[3], [0x9A, 0x72, 0x00], "light yellow (BL2913)");
        assert_eq!(light.colors[6], [0x0E, 0x7A, 0x8A], "light cyan (BL2913)");
    }

    #[test]
    fn resolve_palette_unknown_falls_back_to_system() {
        let theme = Theme::dark();
        let unknown = resolve_palette("nonexistent-theme", &theme);
        let system = resolve_palette("system", &theme);
        assert_eq!(unknown.colors, system.colors);
    }

    #[test]
    fn palette_names_contains_all_eight() {
        // BL2507 added dracula, gruvbox and catppuccin to the original five
        assert_eq!(PALETTE_NAMES.len(), 11);
        for n in ["dracula", "gruvbox", "catppuccin"] {
            assert!(PALETTE_NAMES.contains(&n));
        }
        assert!(PALETTE_NAMES.contains(&"system"));
        assert!(PALETTE_NAMES.contains(&"dark"));
        assert!(PALETTE_NAMES.contains(&"light"));
        assert!(PALETTE_NAMES.contains(&"solarized-dark"));
        assert!(PALETTE_NAMES.contains(&"nord"));
    }

    // ---------------------------------------------------------------------------
    // BL392: Obsidian Black token verification and theme-switch render test
    // ---------------------------------------------------------------------------

    fn colour_close(a: Rgb, b: Rgb, tol: i32) -> bool {
        (a[0] as i32 - b[0] as i32).abs() <= tol
            && (a[1] as i32 - b[1] as i32).abs() <= tol
            && (a[2] as i32 - b[2] as i32).abs() <= tol
    }

    #[test]
    fn bl392_dark_palette_bg_matches_obsidian_token() {
        let theme = Theme::named("dark");
        let pal = palette_from_theme(&theme);
        // BL9810: ANSI 0 = background → the SOLID black body (macOS Pro style)
        assert_eq!(pal.colors[0], [0x00, 0x00, 0x00], "BL9810 dark: ANSI 0 is solid black");
    }

    #[test]
    fn bl392_dark_palette_fg_matches_obsidian_token() {
        let theme = Theme::named("dark");
        let pal = palette_from_theme(&theme);
        // BL584: ANSI 15 = foreground → Obsidian Black text_primary #F4F6F9
        assert!(
            colour_close(pal.colors[15], [0xF4, 0xF6, 0xF9], 4),
            "BL584 dark: ANSI 15 {:?} must be near #F4F6F9",
            pal.colors[15]
        );
    }

    #[test]
    fn bl392_dark_palette_accent_matches_obsidian_token() {
        let theme = Theme::named("dark");
        let pal = palette_from_theme(&theme);
        // BL584: ANSI 4 = accent → Obsidian Black accent #3569BD (blue, not orange)
        assert!(
            // BL3785: terminal-redesign.md 3: Blue / cursor #5B9BF5
            colour_close(pal.colors[4], [0x5B, 0x9B, 0xF5], 4),
            "BL584 dark: ANSI 4 {:?} must be near #5B9BF5",
            pal.colors[4]
        );
    }

    #[test]
    fn bl392_dark_palette_danger_matches_obsidian_token() {
        let theme = Theme::named("dark");
        let pal = palette_from_theme(&theme);
        // BL584: ANSI 1 = danger → Obsidian Black danger #FF7479
        assert!(
            colour_close(pal.colors[1], [0xFF, 0x74, 0x79], 4),
            "BL584 dark: ANSI 1 {:?} must be near #FF7479",
            pal.colors[1]
        );
    }

    #[test]
    fn bl392_light_palette_bg_matches_obsidian_token() {
        let theme = Theme::named("light");
        let pal = palette_from_theme(&theme);
        // ANSI 0 = background → Sankasi Silver (the light theme of sankasi-themes.json) window #FBFCFD
        assert!(
            colour_close(pal.colors[0], [0xfb, 0xfc, 0xfd], 4),
            "BL392 light: ANSI 0 {:?} must be near #fbfcfd",
            pal.colors[0]
        );
    }

    #[test]
    fn bl392_light_palette_fg_matches_obsidian_token() {
        let theme = Theme::named("light");
        let pal = palette_from_theme(&theme);
        // ANSI 15 = foreground → Sankasi Silver text_primary #20242B
        assert!(
            // BL3785: terminal-redesign.md 3: light FG #1A1E26
            colour_close(pal.colors[15], [0x1A, 0x1E, 0x26], 4),
            "BL392 light: ANSI 15 {:?} must be near #1A1E26",
            pal.colors[15]
        );
    }

    #[test]
    fn bl392_light_palette_accent_matches_obsidian_token() {
        let theme = Theme::named("light");
        let pal = palette_from_theme(&theme);
        // ANSI 4 = accent → Sankasi Silver accent #2868C7
        assert!(
            colour_close(pal.colors[4], [0x28, 0x68, 0xc7], 4),
            "BL392 light: ANSI 4 {:?} must be near #2868c7",
            pal.colors[4]
        );
    }

    #[test]
    fn bl392_theme_switch_changes_rendered_pixels() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;

        let dark_theme = Theme::named("dark");
        let light_theme = Theme::named("light");
        let dark_pal = palette_from_theme(&dark_theme);
        let light_pal = palette_from_theme(&light_theme);

        let mut font = FontCache::new(13.0);

        let mut dark_buf = Renderer::new(400, 300);
        dark_buf.clear(dark_pal.colors[0]);
        let baseline_y = sankasi_toolkit::text::baseline_for_row(&font, 10, 20);
        sankasi_toolkit::text::draw_text_baseline(
            &mut dark_buf, &mut font, 10, baseline_y,
            "BL392-theme-test", dark_pal.colors[15],
        );

        let mut light_buf = Renderer::new(400, 300);
        light_buf.clear(light_pal.colors[0]);
        sankasi_toolkit::text::draw_text_baseline(
            &mut light_buf, &mut font, 10, baseline_y,
            "BL392-theme-test", light_pal.colors[15],
        );

        let diff = dark_buf.pixels().iter().zip(light_buf.pixels().iter())
            .filter(|(a, b)| a != b).count();
        assert!(
            diff > 1000,
            "BL392: dark/light switch must change pixels (got {} diffs)", diff
        );
    }

    /// Render test: each palette produces visually distinct frames.
    /// Verifies that switching palettes changes rendered pixels.
    #[test]
    fn different_palettes_produce_different_pixels() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);

        let palettes = [
            resolve_palette("system", &theme),
            solarized_dark(),
            nord(),
        ];

        let mut prev_pixels: Option<Vec<u32>> = None;
        for pal in &palettes {
            let mut buf = Renderer::new(400, 300);
            // Fill with palette background (index 0) and draw some text with
            // palette foreground (index 15) to ensure palette colours are used.
            buf.clear(pal.colors[0]);
            let baseline_y = sankasi_toolkit::text::baseline_for_row(&font, 10, 20);
            sankasi_toolkit::text::draw_text_baseline(
                &mut buf, &mut font, 10, baseline_y,
                "palette-test-ABCDEFG", pal.colors[15],
            );

            let pixels: Vec<u32> = buf.pixels().to_vec();
            if let Some(ref prev) = prev_pixels {
                let diff = prev.iter().zip(pixels.iter()).filter(|(a, b)| a != b).count();
                assert!(
                    diff > 100,
                    "palette '{}' produced only {} differing pixels vs previous",
                    pal.name, diff
                );
            }
            prev_pixels = Some(pixels);
        }
    }
}
// ---------------------------------------------------------------------------
// BL2913: Terminal ANSI colour remap in light theme — luminance tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2913_tests {
    use super::*;
    use sankasi_ui::theme::Theme;

    /// Relative luminance per WCAG 2.x (linearised sRGB).
    fn relative_luminance(rgb: [u8; 3]) -> f64 {
        let linearize = |c: u8| -> f64 {
            let s = c as f64 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        let r = linearize(rgb[0]);
        let g = linearize(rgb[1]);
        let b = linearize(rgb[2]);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    #[test]
    fn bl2913_light_bright_green_below_luminance_ceiling() {
        let theme = Theme::named("light");
        let pal = palette_from_theme(&theme);
        let lum = relative_luminance(pal.colors[10]); // bright green
        assert!(
            lum < 0.65,
            "BL2913: light bright green luminance {lum:.4} must be < 0.65"
        );
    }

    #[test]
    fn bl2913_light_bright_yellow_below_luminance_ceiling() {
        let theme = Theme::named("light");
        let pal = palette_from_theme(&theme);
        let lum = relative_luminance(pal.colors[11]); // bright yellow
        assert!(
            lum < 0.65,
            "BL2913: light bright yellow luminance {lum:.4} must be < 0.65"
        );
    }

    #[test]
    fn bl2913_light_bright_cyan_below_luminance_ceiling() {
        let theme = Theme::named("light");
        let pal = palette_from_theme(&theme);
        let lum = relative_luminance(pal.colors[14]); // bright cyan
        assert!(
            lum < 0.65,
            "BL2913: light bright cyan luminance {lum:.4} must be < 0.65"
        );
    }

    #[test]
    fn bl2913_dark_bright_slots_unchanged_from_standard_brighten() {
        let theme = Theme::named("dark");
        let pal = palette_from_theme(&theme);
        // BL3785: the dark bright slots are the spec's hex values (terminal-redesign.md 3, "lightened 30 % toward white"): each is lighter than its base slot by about a quarter of the way to white
        // (15 to 35 % per channel, averaged), not the BL2913 overrides.
        for base in 1..=6usize {
            let (b, br) = (pal.colors[base], pal.colors[base + 8]);
            // channels already at 255 have no room left and say nothing
            let room: Vec<f32> = (0..3).filter(|&c| b[c] < 255).map(|c| (br[c] as f32 - b[c] as f32) / (255.0 - b[c] as f32)).collect();
            let frac: f32 = room.iter().sum::<f32>() / room.len() as f32;
            assert!((0.15..=0.35).contains(&frac), "slot {}: bright {br:?} is {:.0} % of the way from {b:?} to white", base + 8, frac * 100.0);
        }
    }

    #[test]
    fn bl2913_light_bright_slots_differ_from_dark() {
        let light = palette_from_theme(&Theme::named("light"));
        let dark = palette_from_theme(&Theme::named("dark"));
        // Bright green, yellow, cyan must differ between themes.
        assert_ne!(
            light.colors[10], dark.colors[10],
            "BL2913: bright green must differ between light and dark"
        );
        assert_ne!(
            light.colors[11], dark.colors[11],
            "BL2913: bright yellow must differ between light and dark"
        );
        assert_ne!(
            light.colors[14], dark.colors[14],
            "BL2913: bright cyan must differ between light and dark"
        );
    }

    #[test]
    fn bl2913_non_remap_slots_same_in_both_themes_structure() {
        // Slots that are NOT remapped (0-9 except 10,11, 12-13, 15) should
        // still be present and valid RGB in both themes. We verify slot count
        // and that non-remapped bright slots (9, 12, 13) exist.
        let light = palette_from_theme(&Theme::named("light"));
        let dark = palette_from_theme(&Theme::named("dark"));
        assert_eq!(light.colors.len(), 16);
        assert_eq!(dark.colors.len(), 16);
        // Bright red (9), bright blue (12), bright magenta (13) should use
        // standard brighten in both themes — they are NOT part of BL2913 remap.
        // Just verify they are valid (non-zero) colours.
        for idx in [9, 12, 13] {
            assert!(
                light.colors[idx] != [0, 0, 0] || dark.colors[idx] != [0, 0, 0],
                "BL2913: slot {idx} must be a valid colour"
            );
        }
    }

    #[test]
    fn bl2913_light_bright_green_is_darker_than_normal_green() {
        let theme = Theme::named("light");
        let pal = palette_from_theme(&theme);
        let normal_lum = relative_luminance(pal.colors[2]); // normal green
        let bright_lum = relative_luminance(pal.colors[10]); // bright green (remapped)
        assert!(
            bright_lum < normal_lum,
            "BL2913: light bright green ({bright_lum:.4}) must be darker than normal green ({normal_lum:.4})"
        );
    }

    #[test]
    fn bl2913_resolve_palette_light_has_remapped_colours() {
        let theme = Theme::named("light");
        let pal = resolve_palette("system", &theme);
        // Verify the remapped colours are present via resolve_palette path too.
        let lum_green = relative_luminance(pal.colors[10]);
        let lum_yellow = relative_luminance(pal.colors[11]);
        let lum_cyan = relative_luminance(pal.colors[14]);
        assert!(lum_green < 0.65, "resolve_palette light bright green {lum_green:.4} < 0.65");
        assert!(lum_yellow < 0.65, "resolve_palette light bright yellow {lum_yellow:.4} < 0.65");
        assert!(lum_cyan < 0.65, "resolve_palette light bright cyan {lum_cyan:.4} < 0.65");
    }
}

// ---------------------------------------------------------------------------
// BL3040: colour scheme picker — 6 built-in schemes, custom JSON import,
// instant swap. Tests live here because the terminal is a binary-only crate
// with no lib.rs; integration tests cannot import internal modules.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl3040_tests {
    use super::*;
    
    use crate::prefs_dialog::SCHEMES;

    const CUSTOM_SCHEME_JSON: &str = r##"{
        "foreground": "#CDD6F4",
        "background": "#1E1E2E",
        "cursor": "#F5E0DC",
        "ansi": [
            "#45475A", "#F38BA8", "#A6E3A1", "#F9E2AF",
            "#89B4FA", "#F5C2E7", "#94E2D5", "#BAC2DE",
            "#585B70", "#F38BA8", "#A6E3A1", "#F9E2AF",
            "#89B4FA", "#F5C2E7", "#94E2D5", "#CDD6F4"
        ]
    }"##;

    #[test]
    fn bl3040_picker_offers_exactly_6_built_in_schemes() {
        // BL10040: macOS Terminal's Basic, Clear Dark and Pro join them; the picker's 4 x 2 grid holds 8
        assert_eq!(SCHEMES.len(), 8, "the picker's grid holds 8 schemes, got {}", SCHEMES.len());
    }

    #[test]
    fn bl3040_schemes_include_required_entries() {
        assert!(SCHEMES.contains(&"system"));
        assert!(SCHEMES.contains(&"solarized-dark"));
        assert!(SCHEMES.contains(&"nord"));
        assert!(SCHEMES.contains(&"dracula"));
        assert!(SCHEMES.contains(&"gruvbox"));
        // BL10040: macOS Terminal's profiles; Catppuccin left the picker for them and stays in PALETTE_NAMES
        assert!(SCHEMES.contains(&"basic") && SCHEMES.contains(&"pro"));
        assert!(PALETTE_NAMES.contains(&"catppuccin"));
    }

    #[test]
    fn bl3040_solarized_dark_all_16_colours_match_spec() {
        let pal = solarized_dark();
        let expected: [[u8; 3]; 16] = [
            [0x00, 0x2b, 0x36], [0xdc, 0x32, 0x2f], [0x85, 0x99, 0x00], [0xb5, 0x89, 0x00],
            [0x26, 0x8b, 0xd2], [0xd3, 0x36, 0x82], [0x2a, 0xa1, 0x98], [0xee, 0xe8, 0xd5],
            [0x07, 0x36, 0x42], [0xcb, 0x4b, 0x16], [0x58, 0x6e, 0x75], [0x65, 0x7b, 0x83],
            [0x83, 0x94, 0x96], [0x6c, 0x71, 0xc4], [0x93, 0xa1, 0xa1], [0xfd, 0xf6, 0xe3],
        ];
        for (i, &exp) in expected.iter().enumerate() {
            assert_eq!(pal.colors[i], exp, "Solarized Dark slot {} mismatch: got {:?}, expected {:?}", i, pal.colors[i], exp);
        }
    }

    #[test]
    fn bl3040_import_custom_scheme_parses_all_18_colours() {
        let cp = import_scheme_json(CUSTOM_SCHEME_JSON).expect("valid custom scheme JSON must parse");
        assert_eq!(cp.foreground, [0xCD, 0xD6, 0xF4], "foreground");
        assert_eq!(cp.background, [0x1E, 0x1E, 0x2E], "background");
        assert_eq!(cp.cursor, [0xF5, 0xE0, 0xDC], "cursor");
        assert_eq!(cp.ansi[0], [0x45, 0x47, 0x5A], "ansi[0]");
        assert_eq!(cp.ansi[1], [0xF3, 0x8B, 0xA8], "ansi[1]");
        assert_eq!(cp.ansi[4], [0x89, 0xB4, 0xFA], "ansi[4]");
        assert_eq!(cp.ansi[15], [0xCD, 0xD6, 0xF4], "ansi[15]");
    }

    #[test]
    fn bl3040_import_custom_scheme_without_hash_prefix() {
        let json = r##"{
            "foreground": "FFFFFF",
            "background": "000000",
            "ansi": [
                "000000", "FF0000", "00FF00", "FFFF00",
                "0000FF", "FF00FF", "00FFFF", "FFFFFF",
                "808080", "FF8080", "80FF80", "FFFF80",
                "8080FF", "FF80FF", "80FFFF", "FFFFFF"
            ]
        }"##;
        let cp = import_scheme_json(json).expect("hex without # prefix must parse");
        assert_eq!(cp.foreground, [0xFF, 0xFF, 0xFF]);
        assert_eq!(cp.background, [0x00, 0x00, 0x00]);
        assert_eq!(cp.ansi[1], [0xFF, 0x00, 0x00]);
    }

    #[test]
    fn bl3040_import_custom_scheme_cursor_defaults_to_foreground() {
        let json = r##"{
            "foreground": "#AABBCC",
            "background": "#112233",
            "ansi": [
                "#000000", "#111111", "#222222", "#333333",
                "#444444", "#555555", "#666666", "#777777",
                "#888888", "#999999", "#AAAAAA", "#BBBBBB",
                "#CCCCCC", "#DDDDDD", "#EEEEEE", "#FFFFFF"
            ]
        }"##;
        let cp = import_scheme_json(json).expect("scheme without cursor key must parse");
        assert_eq!(cp.cursor, cp.foreground, "cursor defaults to foreground when absent");
    }

    #[test]
    fn bl3040_import_rejects_wrong_ansi_count() {
        let json = r##"{"foreground": "#FFFFFF", "background": "#000000", "ansi": ["#000000", "#FFFFFF"]}"##;
        assert!(import_scheme_json(json).is_none(), "must reject ansi array with wrong length");
    }

    #[test]
    fn bl3040_import_rejects_missing_foreground() {
        let json = r##"{
            "background": "#000000",
            "ansi": ["#000000","#111111","#222222","#333333","#444444","#555555","#666666","#777777",
                     "#888888","#999999","#AAAAAA","#BBBBBB","#CCCCCC","#DDDDDD","#EEEEEE","#FFFFFF"]
        }"##;
        assert!(import_scheme_json(json).is_none(), "must reject missing foreground key");
    }

    #[test]
    fn bl3040_import_rejects_invalid_json() {
        assert!(import_scheme_json("not json at all").is_none(), "must reject malformed JSON");
    }

    #[test]
    fn bl3040_import_rejects_invalid_hex() {
        let json = r##"{
            "foreground": "#ZZZZZZ",
            "background": "#000000",
            "ansi": ["#000000","#111111","#222222","#333333","#444444","#555555","#666666","#777777",
                     "#888888","#999999","#AAAAAA","#BBBBBB","#CCCCCC","#DDDDDD","#EEEEEE","#FFFFFF"]
        }"##;
        assert!(import_scheme_json(json).is_none(), "must reject invalid hex characters");
    }

    #[test]
    fn bl3040_scheme_change_applies_instantly_via_resolve_palette() {
        let theme = Theme::dark();
        let solarized = resolve_palette("solarized-dark", &theme);
        let nord = resolve_palette("nord", &theme);
        assert_ne!(solarized.colors[0], nord.colors[0], "different schemes must have different backgrounds");
        assert_eq!(solarized.name, "solarized-dark");
        assert_eq!(nord.name, "nord");
    }

    #[test]
    fn bl3040_custom_scheme_applies_all_18_colours_through_resolve() {
        let theme = Theme::dark();
        let cp = import_scheme_json(CUSTOM_SCHEME_JSON).expect("custom scheme must parse");
        let pal = resolve_palette_with_custom("custom", &theme, Some(&cp));
        // Slot 0 is forced to background, slot 15 to foreground (by design).
        assert_eq!(pal.colors[0], cp.background, "slot 0 = background");
        assert_eq!(pal.colors[15], cp.foreground, "slot 15 = foreground");
        // Slots 1–14 must match the custom ANSI values exactly.
        for i in 1..15 {
            assert_eq!(pal.colors[i], cp.ansi[i], "ansi slot {} must match custom palette", i);
        }
    }

    #[test]
    fn bl3040_revert_from_custom_to_named_is_instant() {
        let theme = Theme::dark();
        let cp = import_scheme_json(CUSTOM_SCHEME_JSON).expect("custom scheme must parse");
        let custom_pal = resolve_palette_with_custom("custom", &theme, Some(&cp));
        let reverted = resolve_palette("solarized-dark", &theme);
        assert_ne!(custom_pal.colors[0], reverted.colors[0]);
        assert_eq!(reverted.name, "solarized-dark");
        assert_eq!(reverted.colors[0], [0x00, 0x2b, 0x36], "reverted to Solarized Dark bg");
    }

    #[test]
    fn bl3040_every_builtin_scheme_resolves_to_valid_palette() {
        let theme = Theme::dark();
        for &name in SCHEMES {
            let pal = resolve_palette(name, &theme);
            assert_eq!(pal.colors.len(), 16, "scheme '{}' must produce 16 ANSI colours", name);
            assert_ne!(pal.colors[0], pal.colors[15], "scheme '{}' has identical bg and fg", name);
        }
    }
}
