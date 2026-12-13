//! BL5169 (owner/card-glass-adopt-shell-cards, P1): tests verifying that
//! Control Centre and Notifications centre content regions use card glass
//! fill (material 4 from docs/design/card-glass.md §1.1) instead of popover
//! hover tint. Each test renders the relevant surface and asserts the card
//! region pixels match the card glass tint colour and alpha, not the old
//! popover hover fill.

use tiny_skia::Pixmap;

/// The card glass tint colours from docs/design/card-glass.md §1.1.
const CARD_TINT_DARK: [u8; 3] = [18, 18, 24];
const CARD_TINT_LIGHT: [u8; 3] = [240, 242, 246];
// BL9059 (newer): the shell cards are a light frost (0.20 / 0.28, draw::SHELL_CARD_ALPHA_*), card-glass.md 1.1's 0.42 / 0.48 superseded for them
const CARD_ALPHA_DARK: f32 = crate::draw::SHELL_CARD_ALPHA_DARK;
const CARD_ALPHA_LIGHT: f32 = crate::draw::SHELL_CARD_ALPHA_LIGHT;

/// Blend a tint colour over a black background at the given alpha, returning
/// the expected premultiplied pixel value (approximate, for assertion bounds).
fn expected_card_pixel(tint: [u8; 3], alpha: f32) -> [u8; 3] {
    tint.map(|c| (c as f32 * alpha).round() as u8)
}

/// BL5169: Control Centre tile backgrounds use card glass fill (material 4)
/// in dark theme. The off-state tile's interior pixels must match the card
/// glass tint [18,18,24] at α 0.42, not the old popover hover fill.
#[test]
fn bl5169_cc_tile_uses_card_glass_fill_dark() {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 1.0_f32;
    let r = crate::control_center::Row2 { x: 0.0, y: 0.0, w: 280.0, h: 44.0 };
    let mut pm = Pixmap::new(280, 44).expect("tile pixmap");
    // Fill with black background first (simulating clear gutter beneath)
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 255));
    crate::draw::draw_cc_tile_bg(
        &mut pm, &r, crate::control_center::TileState::Off,
        false, theme.accent, theme.hover, theme.fg, scale,
    );
    // Sample centre of the tile (away from edges/ring)
    let p = pm.pixel(140, 22).expect("centre pixel");
    let expected = expected_card_pixel(CARD_TINT_DARK, CARD_ALPHA_DARK);
    let diff: i32 = (0..3)
        .map(|c| (p.red() as i32 - expected[c] as i32).abs())
        .sum();
    assert!(
        diff < 12,
        "BL5169: CC tile dark must use card glass tint {:?} α {} (got [{},{},{}], diff={})",
        CARD_TINT_DARK, CARD_ALPHA_DARK, p.red(), p.green(), p.blue(), diff
    );
}

/// BL5169: Control Centre tile backgrounds use card glass fill (material 4)
/// in light theme. The off-state tile's interior pixels must match the card
/// glass tint [240,242,246] at α 0.48.
#[test]
fn bl5169_cc_tile_uses_card_glass_fill_light() {
    let theme = sankasi_ui::theme::Theme::light();
    let scale = 1.0_f32;
    let r = crate::control_center::Row2 { x: 0.0, y: 0.0, w: 280.0, h: 44.0 };
    let mut pm = Pixmap::new(280, 44).expect("tile pixmap");
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 255));
    crate::draw::draw_cc_tile_bg(
        &mut pm, &r, crate::control_center::TileState::Off,
        false, theme.accent, theme.hover, theme.fg, scale,
    );
    let p = pm.pixel(140, 22).expect("centre pixel");
    let expected = expected_card_pixel(CARD_TINT_LIGHT, CARD_ALPHA_LIGHT);
    let diff: i32 = (0..3)
        .map(|c| (p.red() as i32 - expected[c] as i32).abs())
        .sum();
    assert!(
        diff < 12,
        "BL5169: CC tile light must use card glass tint {:?} α {} (got [{},{},{}], diff={})",
        CARD_TINT_LIGHT, CARD_ALPHA_LIGHT, p.red(), p.green(), p.blue(), diff
    );
}

/// BL5169: Control Centre connectivity rows use card glass fill (material 4).
/// The glass row's interior must match card glass tint, not popover hover.
#[test]
fn bl5169_cc_glass_row_uses_card_glass_fill() {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 1.0_f32;
    let r = crate::control_center::Row2 { x: 0.0, y: 0.0, w: 280.0, h: 44.0 };
    let mut pm = Pixmap::new(280, 44).expect("row pixmap");
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    crate::draw::draw_cc_glass_row(
        &mut pm, &mut text, &theme, &r,
        "wifi", "Wi-Fi", "", true, true, 1.0, scale,
    );
    // Sample a point inside the row but away from icon/text/switch
    let p = pm.pixel(140, 22).expect("centre pixel");
    let expected = expected_card_pixel(CARD_TINT_DARK, CARD_ALPHA_DARK);
    let diff: i32 = (0..3)
        .map(|c| (p.red() as i32 - expected[c] as i32).abs())
        .sum();
    assert!(
        diff < 15,
        "BL5169: CC glass row must use card glass tint {:?} α {} (got [{},{},{}], diff={})",
        CARD_TINT_DARK, CARD_ALPHA_DARK, p.red(), p.green(), p.blue(), diff
    );
}

/// BL5169: Control Centre slider groups use card glass fill (material 4).
#[test]
fn bl5169_cc_slider_group_uses_card_glass_fill() {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 1.0_f32;
    let g = crate::control_center::Row2 { x: 0.0, y: 0.0, w: 280.0, h: 56.0 };
    let mut pm = Pixmap::new(280, 56).expect("slider pixmap");
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 255));
    crate::draw::draw_cc_slider_bg(&mut pm, &g, 0.5, true, false, &theme, scale);
    // Sample top-left area of the group (above the slider track)
    let p = pm.pixel(20, 10).expect("sample pixel");
    let expected = expected_card_pixel(CARD_TINT_DARK, CARD_ALPHA_DARK);
    let diff: i32 = (0..3)
        .map(|c| (p.red() as i32 - expected[c] as i32).abs())
        .sum();
    assert!(
        diff < 12,
        "BL5169: CC slider group must use card glass tint {:?} α {} (got [{},{},{}], diff={})",
        CARD_TINT_DARK, CARD_ALPHA_DARK, p.red(), p.green(), p.blue(), diff
    );
}

/// BL5169: Control Centre media card uses card glass fill (material 4).
#[test]
fn bl5169_cc_media_card_uses_card_glass_fill() {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 1.0_f32;
    let m = crate::control_center::Row2 { x: 0.0, y: 0.0, w: 280.0, h: 68.0 };
    let data = crate::control_center::CcData {
        title: "Test Song".into(),
        artist: "Test Artist".into(),
        playing: false,
        art: None,
        ..Default::default()
    };
    let mut pm = Pixmap::new(280, 68).expect("media pixmap");
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    crate::draw::draw_cc_media_card(&mut pm, &mut text, &theme, &data, &m, None, scale);
    // Sample area away from album art and buttons
    let p = pm.pixel(140, 34).expect("centre pixel");
    let expected = expected_card_pixel(CARD_TINT_DARK, CARD_ALPHA_DARK);
    let diff: i32 = (0..3)
        .map(|c| (p.red() as i32 - expected[c] as i32).abs())
        .sum();
    assert!(
        diff < 15,
        "BL5169: CC media card must use card glass tint {:?} α {} (got [{},{},{}], diff={})",
        CARD_TINT_DARK, CARD_ALPHA_DARK, p.red(), p.green(), p.blue(), diff
    );
}

/// BL5169: Notifications centre cards use card glass fill (material 4).
/// The notification item's card background must match card glass tint, not
/// the old 0.55-alpha hover fill.
#[test]
fn bl5169_notification_card_uses_card_glass_fill() {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 1.0_f32;
    let pw = 360.0_f32;
    let ph = 80.0_f32;
    let mut pm = Pixmap::new(pw as u32, ph as u32).expect("notif pixmap");
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let pal = crate::today_draw::Palette {
        fg: theme.fg,
        muted: theme.token("text_muted").unwrap_or([120, 120, 120]),
        accent: theme.accent,
        accent2: theme.x.get("success").copied().unwrap_or([85, 198, 152]),
        hover: theme.hover,
        border: theme.token("border").unwrap_or(theme.line),
    };
    let item = crate::notif_draw::ItemView {
        app_name: "Test App",
        summary: "Test notification",
        body: "Test body text",
        age_secs: 0,
        read: false,
        lines: &["Test body text".to_string()],
        actions: &[],
        action_ink: theme.accent,
        reply: None,
        slide: 0.0,
    };
    crate::notif_draw::draw_item(&mut pm, &mut text, &pal, None, &item, 4.0, pw, scale);
    // Sample the card interior (away from icon plate, text, and edges)
    let p = pm.pixel(180, 30).expect("card centre pixel");
    let expected = expected_card_pixel(CARD_TINT_DARK, CARD_ALPHA_DARK);
    let diff: i32 = (0..3)
        .map(|c| (p.red() as i32 - expected[c] as i32).abs())
        .sum();
    assert!(
        diff < 15,
        "BL5169: notification card must use card glass tint {:?} α {} (got [{},{},{}], diff={})",
        CARD_TINT_DARK, CARD_ALPHA_DARK, p.red(), p.green(), p.blue(), diff
    );
}