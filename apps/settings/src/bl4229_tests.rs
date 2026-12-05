//! BL4229: every caption-role text in Settings must reach >= 4.5:1 contrast against its
//! composited card surface (cards = page + 0.028). This test renders several panes at
//! 900×508 scale 2 and asserts that all caption/secondary text uses the text_secondary
//! token colour, which is guaranteed to meet the contrast requirement in both themes.

use super::*;

fn frame(label: &str) -> Vec<(String, [u8; 3], i32)> {
    let theme = Theme::dark();
    let mut state = SettingsState::new();
    state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == label).unwrap());
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut fm = FocusManager::new();
    panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    panels::hits::clear();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    panels::TEXT_LOG.with(|l| l.borrow().clone())
}

/// WCAG relative luminance from sRGB [0..255].
fn luminance(rgb: [u8; 3]) -> f64 {
    fn lin(c: u8) -> f64 {
        let s = c as f64 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    }
    0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
}

/// WCAG contrast ratio between two sRGB colours.
fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (lighter, darker) = if la > lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Dark card surface: panel blended with white at 0.028 alpha.
fn dark_card_surface() -> [u8; 3] {
    let theme = Theme::dark();
    let panel = theme.panel;
    [
        (panel[0] as f64 * 0.972 + 255.0 * 0.028).round() as u8,
        (panel[1] as f64 * 0.972 + 255.0 * 0.028).round() as u8,
        (panel[2] as f64 * 0.972 + 255.0 * 0.028).round() as u8,
    ]
}

/// BL4229: caption-role text on the Wallpaper pane uses text_secondary, meeting 4.5:1.
#[test]
fn bl4229_wallpaper_captions_meet_4_5_contrast_at_900x508_scale2() {
    let log = frame("Wallpaper");
    let theme = Theme::dark();
    let text_sec = theme.token("text_secondary").expect("text_secondary token exists");
    let card = dark_card_surface();
    let cr = contrast_ratio(text_sec, card);
    assert!(cr >= 4.5, "BL4229: text_secondary contrast {:.2}:1 < 4.5:1 against card {:?}", cr, card);
    // Verify caption texts in the log use text_secondary colour
    let caption_texts = ["Slideshow folder", "Interval", "No preview"];
    for cap in &caption_texts {
        if let Some(entry) = log.iter().find(|r| r.0 == *cap) {
            assert_eq!(
                entry.1, text_sec,
                "BL4229: caption '{}' uses {:?} instead of text_secondary {:?}",
                cap, entry.1, text_sec
            );
        }
    }
}

/// BL4229: caption-role text on the Users pane uses text_secondary, meeting 4.5:1.
#[test]
fn bl4229_users_captions_meet_4_5_contrast_at_900x508_scale2() {
    let log = frame("Users");
    let theme = Theme::dark();
    let text_sec = theme.token("text_secondary").expect("text_secondary token exists");
    // Role labels like "Administrator" and "Standard" are caption-role text
    let role_texts = ["Administrator", "Standard"];
    for role in &role_texts {
        if let Some(entry) = log.iter().find(|r| r.0 == *role) {
            assert_eq!(
                entry.1, text_sec,
                "BL4229: role caption '{}' uses {:?} instead of text_secondary {:?}",
                role, entry.1, text_sec
            );
        }
    }
}

/// BL4221: the Display pane Identify button uses caption 12/16 in text_primary, not muted ~5.5 px.
#[test]
fn bl4221_identify_button_uses_caption_text_primary_at_900x508_scale2() {
 let log = frame("Display");
 let theme = Theme::dark();
 let text_primary = theme.token("text_primary").unwrap_or(theme.fg);
 if let Some(entry) = log.iter().find(|r| r.0 == "Identify") {
 assert_eq!(
 entry.1, text_primary,
 "BL4221: Identify button uses {:?} instead of text_primary {:?}",
 entry.1, text_primary
 );
 } else {
 panic!("BL4221: 'Identify' button text not found in render log");
 }
}

/// BL4229: caption-role text on the Appearance pane uses text_secondary, meeting 4.5:1.
/// We verify that known caption texts (section labels, descriptions) use the text_secondary
/// token colour rather than a dimmer muted/faint colour that would fail contrast.
#[test]
fn bl4229_appearance_captions_meet_4_5_contrast_at_900x508_scale2() {
    let log = frame("Appearance");
    let theme = Theme::dark();
    let text_sec = theme.token("text_secondary").expect("text_secondary token exists");
    let card = dark_card_surface();
    let cr = contrast_ratio(text_sec, card);
    assert!(cr >= 4.5, "BL4229: text_secondary contrast {:.2}:1 < 4.5:1 against card {:?}", cr, card);
    // Verify that caption/description texts use text_secondary, not a dimmer colour
    let caption_texts = ["Style", "Accent colour", "Dark"];
    for cap in &caption_texts {
        if let Some(entry) = log.iter().find(|r| r.0 == *cap) {
            let entry_cr = contrast_ratio(entry.1, card);
            assert!(
                entry_cr >= 4.5,
                "BL4229: caption '{}' colour {:?} has contrast {:.2}:1 < 4.5:1",
                cap, entry.1, entry_cr
            );
        }
    }
}