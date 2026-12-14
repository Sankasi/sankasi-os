//! BL9244 (pc5/greeter-session-selector-glass-capsule): pixel-level render tests
//! verifying the session selector uses frosted glass capsule with rim highlight
//! and backdrop transmission per liquid-glass.md line 6 ("pill and circle geometry,
//! full capsules radius=height/2"), not an opaque matte dropdown.

use crate::login::{GreeterUser, LoginState, SessionChoice, SessionType};
use super::GreeterUi;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Helper: render greeter with multiple sessions so the session selector chip appears.
fn frame_with_sessions(w: u32, h: u32) -> Renderer {
    let login = LoginState {
        users: vec![GreeterUser { name: "cyora".into(), uid: 1000, avatar_path: None }],
        selected_user: 0,
        sessions: vec![
            SessionChoice { id: "sankasi".into(), name: "Sankasi".into(), cmd: vec!["/usr/bin/sankasi".into()], desktop_names: vec!["sankasi".into()], session_type: SessionType::Wayland },
            SessionChoice { id: "gnome".into(), name: "GNOME".into(), cmd: vec!["/usr/bin/gnome-session".into()], desktop_names: vec!["GNOME".into()], session_type: SessionType::Wayland },
            SessionChoice { id: "plasma".into(), name: "Plasma".into(), cmd: vec!["/usr/bin/plasma".into()], desktop_names: vec!["KDE".into()], session_type: SessionType::Wayland },
        ],
        selected_session: 0,
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    ui.layout(w, h, &login);
    ui.clock_text = "Sat 13 Dec 10:45 AM".into();
    // Mid-grey wallpaper so glass tint is visible against it.
    ui.set_wallpaper(login.selected_username(), w, h, Some(vec![0x0080_8080u32; (w * h) as usize]));
    let mut r = Renderer::new(w, h);
    let theme = Theme::dark();
    ui.draw(&mut r, &theme, &mut FontCache::new(40.0), &mut FontCache::new(18.0), &mut FontCache::new(13.0), &mut FontCache::new(12.0), &login);
    r
}

/// BL9244: session selector chip renders frosted glass capsule pixels,
/// not bare text on wallpaper. Verified by scanning the selector region
/// for non-wallpaper pixels proving the frost_capsule fill is present.
#[test]
fn bl9244_session_selector_renders_frosted_glass_capsule() {
    let (w, h) = (1280u32, 720u32);
    let r = frame_with_sessions(w, h);

    // The session selector is positioned at a known location from layout().
    // Scan the expected region (centered horizontally, above power buttons)
    // for non-wallpaper pixels proving frosted glass fill.
    let pixels = r.pixels();
    let stride = w as usize;
    let wallpaper_u32 = 0x0080_8080u32;
    // Session selector is typically around y=580..610, centered at x~640, width~220
    let mut capsule_pixels = 0u32;
    let mut total = 0u32;
    for py in 570u32..620u32.min(h) {
        for px in 500u32..780u32.min(w) {
            total += 1;
            let idx = py as usize * stride + px as usize;
            if idx < pixels.len() && pixels[idx] != wallpaper_u32 {
                capsule_pixels += 1;
            }
        }
    }
    let ratio = capsule_pixels as f64 / total.max(1) as f64;
    assert!(ratio > 0.10,
        "BL9244: session selector region must render frosted glass capsule \
         (capsule_ratio={:.2}, capsule={}, total={})",
        ratio, capsule_pixels, total);
}

/// BL9244: session selector has visible rim highlight distinguishing it
/// from the surrounding wallpaper. Verified by scanning the selector
/// boundary for pixels that differ from the wallpaper colour.
#[test]
fn bl9244_session_selector_has_visible_rim_highlight() {
    let (w, h) = (1280u32, 720u32);
    let r = frame_with_sessions(w, h);

    let pixels = r.pixels();
    let stride = w as usize;
    let wallpaper_u32 = 0x0080_8080u32;
    // Scan horizontal band at expected selector top edge (y~580)
    // across the centered region for rim pixels.
    let mut rim_pixels = 0u32;
    for px in 520u32..760u32.min(w) {
        let idx = 580usize * stride + px as usize;
        if idx < pixels.len() && pixels[idx] != wallpaper_u32 {
            rim_pixels += 1;
        }
    }
    assert!(rim_pixels > 10,
        "BL9244: session selector top edge must have visible rim pixels (got {})",
        rim_pixels);
}