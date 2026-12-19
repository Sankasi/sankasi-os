//! BL10115 (owner, 18 Dec, fresh install on the Zenbook): "why does the Terminal render in a
//! wrong, hand-drawn-looking font (colons look like dots)?" A fresh
//! `~/.config/sankasi/terminal.json` carries `"font_family":""`, the old code answered that with
//! "DejaVu Sans Mono" - a family no Sankasi package installs - and `FontCache::with_family`
//! answers a family the machine does not have with the embedded Inter. Inter in a fixed cell grid
//! is what the owner saw.
//!
//! These tests pin the two halves of the fix on the real `window_font`: the default is a family
//! the terminal's own package guarantees, and a family with no installed face behind it lands on a
//! monospace, never on Inter.

use super::*;

/// A face is monospace when every glyph shares one advance: a narrow `i` and a wide `W` measure
/// the same. Inter does not, which is what makes this a test of the fix rather than of the size.
fn advance(font: &FontCache, ch: char) -> f32 {
    font.measure(&ch.to_string())
}

fn is_monospace(font: &FontCache) -> bool {
    let narrow = advance(font, 'i');
    let wide = advance(font, 'W');
    let dot = advance(font, '.');
    (narrow - wide).abs() < 0.01 && (narrow - dot).abs() < 0.01 && narrow > 0.0
}

#[test]
fn bl10115_empty_family_paints_a_monospace_not_inter() {
    let config = TermConfig::default();
    assert!(config.font_family.trim().is_empty(), "the default config leaves the family empty, as a fresh terminal.json does");
    let font = window_font(&config);
    assert!(is_monospace(&font), "an empty font_family must paint a monospace: i={:.2} W={:.2} .= {:.2}",
        advance(&font, 'i'), advance(&font, 'W'), advance(&font, '.'));
}

#[test]
fn bl10115_a_family_with_no_installed_face_stays_monospace() {
    let mut config = TermConfig::default();
    config.font_family = "Sankasi NoSuch Mono 42".into();
    let font = window_font(&config);
    assert!(is_monospace(&font), "an uninstalled family must fall back to a monospace, not to Inter: i={:.2} W={:.2}",
        advance(&font, 'i'), advance(&font, 'W'));
}

#[test]
fn bl10115_the_default_family_is_not_the_one_no_package_ships() {
    // DejaVu Sans Mono is what the old default named and what apps/settings still names as its
    // monospace default; no Sankasi package installs it, so the terminal must not lean on it.
    assert_ne!(DEFAULT_MONO_FAMILY, "DejaVu Sans Mono");
    // ...and the family it does name is the one sankasi-terminal Depends on (fonts-noto-mono):
    // image/tests/test-bl10115-terminal-mono.sh checks the two stay together.
    assert_eq!(DEFAULT_MONO_FAMILY, "Noto Sans Mono");
}

#[test]
fn bl10115_an_installed_family_is_the_one_painted() {
    // Whatever this machine has, a family that resolves is painted as itself: the fix may only
    // replace a family that is missing, never one that is there.
    let mut config = TermConfig::default();
    config.font_family = "Noto Sans Mono".into();
    let chosen = window_font(&config);
    if !FontCache::family_installed("Noto Sans Mono") {
        // no such face here: the bundled monospace answers, and it is still a monospace
        assert!(is_monospace(&chosen));
        return;
    }
    let direct = FontCache::with_family(config.font_size, "Noto Sans Mono");
    assert!((chosen.measure("Terminal 123") - direct.measure("Terminal 123")).abs() < 0.01,
        "an installed family is painted as itself, not replaced by the fallback");
}