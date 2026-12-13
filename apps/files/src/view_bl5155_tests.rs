//! BL5155: glass-style dialog buttons on transparent modal backdrops.
use super::*;
use crate::dialogs::ActiveDialog;

/// The Ask Sankasi prompt dialog renders its Cancel and Send buttons with the
/// shared glass control style (translucent fill, rim highlight) instead of
/// opaque raised faces. The Send button (primary/active) must be visually
/// distinct from the Cancel button (inactive).
#[test]
fn bl5155_ask_prompt_dialog_buttons_use_glass_style() {
    let mut model = FileModel::new();
    let sidebar = Sidebar::new();
    let toolbar = Toolbar::new();
    let content = ContentView::new();
    // Open the Ask Sankasi prompt so draw_ask_prompt is exercised on the shipped path.
    model.active_dialog = Some(ActiveDialog::AskPrompt(crate::dialogs::AskPrompt {
        text: String::new(),
        disclosure: "Files and sizes would be sent.".to_string(),
        pending: false,
    }));
    let mut buf = Renderer::new(800, 600);
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    // Find the Cancel and Send button controls registered by draw_ask_prompt.
    let all_controls = controls::all();
    let cancel = all_controls.iter().find(|h| matches!(h.act, controls::Act::AskPromptCancel));
    let send = all_controls.iter().find(|h| matches!(h.act, controls::Act::AskSend));
    assert!(cancel.is_some(), "BL5155: Ask prompt Cancel button must be registered");
    assert!(send.is_some(), "BL5155: Ask prompt Send button must be registered");
    let cancel = cancel.unwrap();
    let send = send.unwrap();
    let (bw, _bh) = buf.size();
    // Sample the button face interior (inset from edges to avoid rim pixels).
    let at_face = |h: &controls::Hit, dx: i32, dy: i32| -> [u8; 3] {
        let px = h.x + dx;
        let py = h.y + dy;
        let idx = (py as u32 * bw + px as u32) as usize;
        let p = buf.pixels()[idx];
        // Renderer pixels are 0xAABBGGRR u32 (little-endian ARGB).
        [(p >> 16) as u8 & 0xFF, (p >> 8) as u8 & 0xFF, p as u8 & 0xFF]
    };
    let cancel_face = at_face(cancel, 20, 16);
    let send_face = at_face(send, 20, 16);
    // Glass buttons are translucent over the dark backdrop — their face luma
    // must be lower than an opaque white raised button (>200) but higher than
    // the pure backdrop (<30). This confirms the glass fill is active.
    let cancel_luma = cancel_face[0] as i32 + cancel_face[1] as i32 + cancel_face[2] as i32;
    let send_luma = send_face[0] as i32 + send_face[1] as i32 + send_face[2] as i32;
    assert!(cancel_luma > 30 && cancel_luma < 600,
        "BL5155: Cancel button face luma {cancel_luma} should be in glass range (30..600), got {:?}", cancel_face);
    assert!(send_luma > 30 && send_luma < 600,
        "BL5155: Send button face luma {send_luma} should be in glass range (30..600), got {:?}", send_face);
    // The active (Send) button must be brighter than the inactive (Cancel)
    // button — the glass_control active wash lifts the fill toward white.
    assert!(send_luma > cancel_luma,
        "BL5155: active Send button luma {send_luma} must exceed inactive Cancel luma {cancel_luma}");
}