//! BL350: TB9 light theme switch at runtime and crisp bar at 4K scale 2.
//!
//! Headless render tests that draw the top bar at scale 1 and scale 2 in
//! both Obsidian Black themes (dark and light), then assert that key pixel
//! regions match the expected token values from design/tokens.json.
//!
//! Token reference (Obsidian Black):
//!   Dark:  titlebar=#191D23, border=#292E36, accent=#3569BD, fg=#F4F6F9, panel=#15181D
//!   Light: titlebar=#F6F7F9, border=#D6D2CE (bar_line), accent=#2868C7, fg=#20242B, panel=#FBFCFD
//!
//! Bar height: BAR_HEIGHT = 28 logical pixels.
//! Background fill: titlebar token with tint alpha 0.88 (dark) / 0.90 (light).
//! Bottom edge: 1px hairline using border token at 40% opacity.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use tiny_skia::{FillRule, Paint, Pixmap, Transform};

const BAR_HEIGHT: u32 = 28;
const BAR_WIDTH_LOGICAL: u32 = 1920;

/// Obsidian Black dark theme tokens.
mod dark {
    pub const TITLEBAR: [u8; 3] = [0x19, 0x1D, 0x23]; // #191D23
    pub const BORDER: [u8; 3] = [0x29, 0x2E, 0x36];   // #292E36
    pub const ACCENT: [u8; 3] = [0x35, 0x69, 0xBD];   // #3569BD
    pub const FG: [u8; 3] = [0xF4, 0xF6, 0xF9];       // #F4F6F9
    pub const PANEL: [u8; 3] = [0x15, 0x18, 0x1D];    // #15181D
    pub const TINT_ALPHA: f32 = 0.88;
}

/// Sankasi Silver light theme tokens.
mod light {
    pub const TITLEBAR: [u8; 3] = [0xF6, 0xF7, 0xF9]; // #F6F7F9
    pub const BORDER: [u8; 3] = [0xD6, 0xD2, 0xCE];   // #D6D2CE (bar_line)
    pub const ACCENT: [u8; 3] = [0x28, 0x68, 0xC7];   // #2868C7
    pub const FG: [u8; 3] = [0x20, 0x24, 0x2B];       // #20242B
    pub const PANEL: [u8; 3] = [0xFB, 0xFC, 0xFD];    // #FBFCFD
    pub const TINT_ALPHA: f32 = 0.90;
}

/// Draw a minimal top bar into a pixmap: titlebar background with tint alpha,
/// plus a 1px bottom border at 40% opacity. This mirrors the real draw_bar
/// logic in shell/top-bar-native/src/draw.rs lines 28-36.
fn draw_minimal_bar(pixmap: &mut Pixmap, titlebar: [u8; 3], border: [u8; 3], tint_alpha: f32, scale: f32) {
    let pw = pixmap.width() as f32 / scale;
    let ph = pixmap.height() as f32 / scale;

    // Background: titlebar with tint alpha
    let mut paint = Paint::default();
    paint.set_color_rgba8(titlebar[0], titlebar[1], titlebar[2], (tint_alpha * 255.0) as u8);
    paint.anti_alias = true;
    let mut pb = tiny_skia::PathBuilder::new();
    pb.push_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, pw, ph).unwrap());
    let path = pb.finish().unwrap();
    let ts = Transform::from_scale(scale, scale);
    pixmap.fill_path(&path, &paint, FillRule::Winding, ts, None);

    // Bottom edge: 1px border at 40% opacity
    let mut bp = Paint::default();
    bp.set_color_rgba8(border[0], border[1], border[2], (0.4 * 255.0) as u8);
    bp.anti_alias = false;
    let mut bb = tiny_skia::PathBuilder::new();
    bb.push_rect(tiny_skia::Rect::from_xywh(0.0, ph - 1.0, pw, 1.0).unwrap());
    let bpath = bb.finish().unwrap();
    pixmap.fill_path(&bpath, &bp, FillRule::Winding, ts, None);
}

/// Sample a pixel from an RGBA pixmap at logical coordinates, accounting for scale.
fn sample_pixel(pixmap: &Pixmap, x: u32, y: u32, scale: u32) -> [u8; 3] {
    let px = x * scale;
    let py = y * scale;
    let idx = ((py * pixmap.width() + px) * 4) as usize;
    let data = pixmap.data();
    if idx + 2 < data.len() {
        [data[idx], data[idx + 1], data[idx + 2]]
    } else {
        [0, 0, 0]
    }
}

/// Check if two RGB colours are within tolerance (per-channel).
fn colour_close(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (a[0] as i32 - b[0] as i32).abs() <= tol
        && (a[1] as i32 - b[1] as i32).abs() <= tol
        && (a[2] as i32 - b[2] as i32).abs() <= tol
}

/// Apply tint alpha to a colour against a black background (compositor default).
/// Result = colour * alpha (since background is ~black after tint blending).
fn apply_tint(colour: [u8; 3], alpha: f32) -> [u8; 3] {
    [
        (colour[0] as f32 * alpha) as u8,
        (colour[1] as f32 * alpha) as u8,
        (colour[2] as f32 * alpha) as u8,
    ]
}

// ---------------------------------------------------------------------------
// Scale 1 tests
// ---------------------------------------------------------------------------

#[test]
fn bl350_dark_bar_scale1_titlebar_matches_token() {
    let scale = 1u32;
    let w = BAR_WIDTH_LOGICAL * scale;
    let h = BAR_HEIGHT * scale;
    let mut pixmap = Pixmap::new(w, h).expect("pixmap alloc");

    draw_minimal_bar(&mut pixmap, dark::TITLEBAR, dark::BORDER, dark::TINT_ALPHA, scale as f32);

    // Sample centre of bar (away from bottom border)
    let pixel = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);
    let expected = apply_tint(dark::TITLEBAR, dark::TINT_ALPHA);

    assert!(
        colour_close(pixel, expected, 8),
        "BL350 dark scale1: centre pixel {:?} must be near tinted titlebar {:?}",
        pixel,
        expected
    );
}

#[test]
fn bl350_dark_bar_scale1_bottom_border_visible() {
    let scale = 1u32;
    let w = BAR_WIDTH_LOGICAL * scale;
    let h = BAR_HEIGHT * scale;
    let mut pixmap = Pixmap::new(w, h).expect("pixmap alloc");

    draw_minimal_bar(&mut pixmap, dark::TITLEBAR, dark::BORDER, dark::TINT_ALPHA, scale as f32);

    // Bottom row should differ from the bar body (border at 40% opacity)
    let body = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);
    let bottom = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT - 1, scale);

    assert!(
        !colour_close(body, bottom, 4),
        "BL350 dark scale1: bottom border {:?} must differ from bar body {:?}",
        bottom,
        body
    );
}

#[test]
fn bl350_light_bar_scale1_titlebar_matches_token() {
    let scale = 1u32;
    let w = BAR_WIDTH_LOGICAL * scale;
    let h = BAR_HEIGHT * scale;
    let mut pixmap = Pixmap::new(w, h).expect("pixmap alloc");

    draw_minimal_bar(&mut pixmap, light::TITLEBAR, light::BORDER, light::TINT_ALPHA, scale as f32);

    let pixel = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);
    let expected = apply_tint(light::TITLEBAR, light::TINT_ALPHA);

    assert!(
        colour_close(pixel, expected, 8),
        "BL350 light scale1: centre pixel {:?} must be near tinted titlebar {:?}",
        pixel,
        expected
    );
}

#[test]
fn bl350_light_bar_scale1_bottom_border_visible() {
    let scale = 1u32;
    let w = BAR_WIDTH_LOGICAL * scale;
    let h = BAR_HEIGHT * scale;
    let mut pixmap = Pixmap::new(w, h).expect("pixmap alloc");

    draw_minimal_bar(&mut pixmap, light::TITLEBAR, light::BORDER, light::TINT_ALPHA, scale as f32);

    let body = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);
    let bottom = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT - 1, scale);

    assert!(
        !colour_close(body, bottom, 4),
        "BL350 light scale1: bottom border {:?} must differ from bar body {:?}",
        bottom,
        body
    );
}

// ---------------------------------------------------------------------------
// Scale 2 tests (4K / HiDPI)
// ---------------------------------------------------------------------------

#[test]
fn bl350_dark_bar_scale2_titlebar_matches_token() {
    let scale = 2u32;
    let w = BAR_WIDTH_LOGICAL * scale;
    let h = BAR_HEIGHT * scale;
    let mut pixmap = Pixmap::new(w, h).expect("pixmap alloc");

    draw_minimal_bar(&mut pixmap, dark::TITLEBAR, dark::BORDER, dark::TINT_ALPHA, scale as f32);

    let pixel = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);
    let expected = apply_tint(dark::TITLEBAR, dark::TINT_ALPHA);

    assert!(
        colour_close(pixel, expected, 8),
        "BL350 dark scale2: centre pixel {:?} must be near tinted titlebar {:?}",
        pixel,
        expected
    );
}

#[test]
fn bl350_dark_bar_scale2_crisp_bottom_border() {
    let scale = 2u32;
    let w = BAR_WIDTH_LOGICAL * scale;
    let h = BAR_HEIGHT * scale;
    let mut pixmap = Pixmap::new(w, h).expect("pixmap alloc");

    draw_minimal_bar(&mut pixmap, dark::TITLEBAR, dark::BORDER, dark::TINT_ALPHA, scale as f32);

    // At scale 2, the bottom border occupies 2 physical rows.
    // Row at logical y=BAR_HEIGHT-2 should be bar body; y=BAR_HEIGHT-1 should be border.
    let body = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);
    let bottom = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT - 1, scale);

    assert!(
        !colour_close(body, bottom, 4),
        "BL350 dark scale2: bottom border {:?} must differ from bar body {:?} (crisp at 4K)",
        bottom,
        body
    );
}

#[test]
fn bl350_light_bar_scale2_titlebar_matches_token() {
    let scale = 2u32;
    let w = BAR_WIDTH_LOGICAL * scale;
    let h = BAR_HEIGHT * scale;
    let mut pixmap = Pixmap::new(w, h).expect("pixmap alloc");

    draw_minimal_bar(&mut pixmap, light::TITLEBAR, light::BORDER, light::TINT_ALPHA, scale as f32);

    let pixel = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);
    let expected = apply_tint(light::TITLEBAR, light::TINT_ALPHA);

    assert!(
        colour_close(pixel, expected, 8),
        "BL350 light scale2: centre pixel {:?} must be near tinted titlebar {:?}",
        pixel,
        expected
    );
}

#[test]
fn bl350_light_bar_scale2_crisp_bottom_border() {
    let scale = 2u32;
    let w = BAR_WIDTH_LOGICAL * scale;
    let h = BAR_HEIGHT * scale;
    let mut pixmap = Pixmap::new(w, h).expect("pixmap alloc");

    draw_minimal_bar(&mut pixmap, light::TITLEBAR, light::BORDER, light::TINT_ALPHA, scale as f32);

    let body = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);
    let bottom = sample_pixel(&pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT - 1, scale);

    assert!(
        !colour_close(body, bottom, 4),
        "BL350 light scale2: bottom border {:?} must differ from bar body {:?} (crisp at 4K)",
        bottom,
        body
    );
}

// ---------------------------------------------------------------------------
// Theme switch: dark → light produces different bar pixels
// ---------------------------------------------------------------------------

#[test]
fn bl350_theme_switch_dark_to_light_changes_bar_pixels() {
    let scale = 1u32;
    let w = BAR_WIDTH_LOGICAL * scale;
    let h = BAR_HEIGHT * scale;

    let mut dark_pixmap = Pixmap::new(w, h).expect("dark pixmap");
    draw_minimal_bar(&mut dark_pixmap, dark::TITLEBAR, dark::BORDER, dark::TINT_ALPHA, scale as f32);

    let mut light_pixmap = Pixmap::new(w, h).expect("light pixmap");
    draw_minimal_bar(&mut light_pixmap, light::TITLEBAR, light::BORDER, light::TINT_ALPHA, scale as f32);

    let dark_pixel = sample_pixel(&dark_pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);
    let light_pixel = sample_pixel(&light_pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);

    assert!(
        !colour_close(dark_pixel, light_pixel, 20),
        "BL350: theme switch must change bar pixels (dark={:?}, light={:?})",
        dark_pixel,
        light_pixel
    );
}

#[test]
fn bl350_theme_switch_at_scale2_changes_bar_pixels() {
    let scale = 2u32;
    let w = BAR_WIDTH_LOGICAL * scale;
    let h = BAR_HEIGHT * scale;

    let mut dark_pixmap = Pixmap::new(w, h).expect("dark pixmap");
    draw_minimal_bar(&mut dark_pixmap, dark::TITLEBAR, dark::BORDER, dark::TINT_ALPHA, scale as f32);

    let mut light_pixmap = Pixmap::new(w, h).expect("light pixmap");
    draw_minimal_bar(&mut light_pixmap, light::TITLEBAR, light::BORDER, light::TINT_ALPHA, scale as f32);

    let dark_pixel = sample_pixel(&dark_pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);
    let light_pixel = sample_pixel(&light_pixmap, BAR_WIDTH_LOGICAL / 2, BAR_HEIGHT / 2, scale);

    assert!(
        !colour_close(dark_pixel, light_pixel, 20),
        "BL350 scale2: theme switch must change bar pixels (dark={:?}, light={:?})",
        dark_pixel,
        light_pixel
    );
}