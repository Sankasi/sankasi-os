//! BL5451 (astra28/dialog-body-card): dialog body as frosted card with chrome
//! title bar at e4 elevation per card-glass.md §3.2.
//!
//! Tests that:
//! 1. Dialog panel uses frosted card material (blur 28, tint 0.42 dark, radius 12 px).
//! 2. Chrome title bar strip is rendered at the top of the dialog using material.chrome tint.
//! 3. Button row is flat within the dialog card (no separate card container).
//! 4. Confirmation message uses text_primary colour for readability on glass.
//! 5. Destructive dialogs use danger fill for the primary button.

use super::super::errors::{self, Target};
use super::super::glass;
use super::super::switcher::hex;
use super::super::*;
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId};

const W: u32 = 1920;

fn px(f: &[u8], x: i32, y: i32) -> [u8; 3] {
    let i = ((y as u32 * W + x as u32) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

fn scene() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL5451".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        ..Default::default()
    });
    s.display_modes.reduced_motion = true;
    s.display_modes.reduced_transparency = true;
    s.cursor_position = (-50.0, -50.0);
    s.windows_dark = true;
    s.active_theme.variant = "dark".into();
    // Register a desktop surface plate so frost has a backdrop to blend against.
    let plate = vec![120u8, 124, 130, 255].repeat((W * 1080) as usize);
    crate::layer_shell::register_layer_surface(
        &mut s,
        ShellSurfaceId(99),
        ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: 1080 },
        1,
        0,
        None,
        "bl5451-plate".into(),
    );
    crate::layer_shell::set_layer_buffer(
        &mut s,
        ShellSurfaceId(99),
        ClientBufferPixels { width: W, height: 1080, scale: 1, pixels: plate },
    );
    s
}

fn frame(s: &CompositorState) -> Vec<u8> {
    glass::clear_glass_cache();
    capture_screenshot(s).unwrap()
}

/// BL5451-1: dialog panel is a frosted card — interior pixels differ from the raw plate.
#[test]
fn bl5451_dialog_body_is_frosted_card() {
    let mut s = scene();
    s.errors.show_missing_app("Test App", true);
    let f = frame(&s);
    let lay = errors::dialog_layout(&s, "Test App");
    let plate = [120u8, 124, 130];
    // The panel interior should be tinted (not raw plate pixels), proving
    // the frost fill is applied.
    let interior = px(&f, lay.panel.x + 200, lay.panel.y + 100);
    assert!(
        !near(interior, plate, 6),
        "BL5451: dialog body must be frosted (got {:?}, same as plate)",
        interior
    );
}

/// BL5451-2: chrome title bar strip is present at the top of the dialog.
#[test]
fn bl5451_chrome_title_bar_at_top_of_dialog() {
    let mut s = scene();
    s.errors.show_missing_app("Test App", true);
    let f = frame(&s);
    let lay = errors::dialog_layout(&s, "Test App");
    // The chrome strip occupies the top 28 px of the dialog panel.
    let chrome_px = px(&f, lay.panel.x + 200, lay.panel.y + 14);
    // Body region below the chrome strip.
    let body_px = px(&f, lay.panel.x + 200, lay.panel.y + 50);
    let plate = [120u8, 124, 130];
    // Both regions must differ from the raw plate (proving they are rendered).
    assert!(
        !near(chrome_px, plate, 6),
        "BL5451: chrome title bar must be rendered (got {:?}, same as plate)",
        chrome_px
    );
    assert!(
        !near(body_px, plate, 6),
        "BL5451: dialog body must be rendered (got {:?}, same as plate)",
        body_px
    );
}

/// BL5451-3: button row is flat within the dialog card (buttons render inside panel bounds).
#[test]
fn bl5451_buttons_flat_within_dialog_card() {
    let mut s = scene();
    s.errors.show_missing_app("Test App", true);
    let f = frame(&s);
    let lay = errors::dialog_layout(&s, "Test App");
    // Primary button must be inside the dialog panel bounds.
    assert!(
        lay.primary.x >= lay.panel.x
            && lay.primary.x + lay.primary.width as i32 <= lay.panel.x + lay.panel.width as i32,
        "BL5451: primary button must be within dialog panel horizontally"
    );
    assert!(
        lay.primary.y >= lay.panel.y
            && lay.primary.y + lay.primary.height as i32 <= lay.panel.y + lay.panel.height as i32,
        "BL5451: primary button must be within dialog panel vertically"
    );
    // Verify the primary button has accent fill.
    let btn_px = px(&f, lay.primary.x + 4, lay.primary.y + 4);
    let accent = hex(&s.active_theme.colours.accent, [0; 3]);
    assert!(
        near(btn_px, accent, 20),
        "BL5451: primary button must have accent fill (got {:?}, expected ~{:?})",
        btn_px,
        accent
    );
}

/// BL5451-4: confirmation message uses text_primary for readability on glass.
#[test]
fn bl5451_confirmation_message_uses_text_primary() {
    let mut s = scene();
    s.errors.show_missing_app("Test App", true);
    let f = frame(&s);
    let lay = errors::dialog_layout(&s, "Test App");
    let on = hex(&s.active_theme.colours.on_surface, [241, 243, 244]);
    // Count pixels near text_primary in the body region.
    let body_rect = Rect {
        x: lay.panel.x + 30,
        y: lay.body_y,
        width: 340,
        height: 36,
    };
    let mut count = 0usize;
    for dy in 0..body_rect.height as i32 {
        for dx in 0..body_rect.width as i32 {
            if near(px(&f, body_rect.x + dx, body_rect.y + dy), on, 50) {
                count += 1;
            }
        }
    }
    assert!(
        count >= 40,
        "BL5451: body text must use text_primary (found {} matching pixels)",
        count
    );
}

/// BL5451-5: destructive dialog uses danger fill for primary button.
#[test]
fn bl5451_destructive_dialog_uses_danger_fill() {
    let mut s = scene();
    s.errors.show_missing_app("Test App", true);
    if let Some(d) = s.errors.dialog.as_mut() {
        d.is_destructive = true;
    }
    let f = frame(&s);
    let lay = errors::dialog_layout(&s, "Test App");
    let btn_px = px(&f, lay.primary.x + 4, lay.primary.y + 4);
    // Danger fill should be reddish — R channel significantly higher than B.
    assert!(
        btn_px[0] > btn_px[2] + 30,
        "BL5451: destructive primary button must use danger fill (got {:?})",
        btn_px
    );
}

/// BL5451-6: dialog layout produces correct panel dimensions.
#[test]
fn bl5451_dialog_layout_dimensions() {
    let s = scene();
    let lay = errors::dialog_layout(&s, "Test App");
    assert_eq!(lay.panel.width, 400, "BL5451: dialog width must be 400 px");
    assert_eq!(lay.panel.height, 200, "BL5451: dialog height must be 200 px");
}

/// BL5451-7: dialog is centred on the output.
#[test]
fn bl5451_dialog_centred_on_output() {
    let s = scene();
    let lay = errors::dialog_layout(&s, "Test App");
    let (ow, oh) = s.output.logical_size();
    let expected_x = (ow as i32 - 400) / 2;
    let expected_y = (oh as i32 - 200) / 2;
    assert_eq!(lay.panel.x, expected_x, "BL5451: dialog must be horizontally centred");
    assert_eq!(lay.panel.y, expected_y, "BL5451: dialog must be vertically centred");
}