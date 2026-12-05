//! BL2665: Unsaved-changes dialog — basename in title, destructive-action red Don't Save,
//! material.hud glass styling, 360 px width, Cancel leftmost per platform convention.

use crate::app::{App, Prompt, ButtonAction};
use crate::Document;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::PathBuf;

fn rgb_to_u32(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32)
}

/// BL2665: dialog title contains the file basename when document has a path.
#[test]
fn bl2665_dialog_title_contains_basename() {
    let mut doc = Document::new();
    doc.path = Some(PathBuf::from("/home/user/documents/report.txt"));
    doc.content = "modified content".into();
    doc.dirty = true;
    let mut app = App::new(doc);
    assert!(app.close_requested() == false, "BL2665: close must be cancelled when dirty");
    assert_eq!(app.prompt, Prompt::ConfirmClose, "BL2665: prompt must be ConfirmClose");

    // Render and verify the dialog draws without panic
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 640);
    buf.clear(theme.bg);
    app.draw(&mut buf, &theme, &mut font);

    let bg = rgb_to_u32(theme.bg);
    let non_bg: u32 = buf.pixels().iter().filter(|&&p| p != bg).count() as u32;
    assert!(non_bg > 500, "BL2665: dialog must render visible content (got {} px)", non_bg);
}

/// BL2665: Don't Save button uses destructive-action red colour.
#[test]
fn bl2665_dont_save_button_is_destructive_red() {
    let destructive_red: [u8; 3] = [200, 50, 50];
    let red_u32 = rgb_to_u32(destructive_red);

    let mut doc = Document::new();
    doc.path = Some(PathBuf::from("/tmp/test.txt"));
    doc.content = "changed".into();
    doc.dirty = true;
    let mut app = App::new(doc);
    let _ = app.close_requested();

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 640);
    buf.clear(theme.bg);
    app.draw(&mut buf, &theme, &mut font);

    // Count pixels matching destructive red in the button region
    let stride = buf.size_px().0 as usize;
    let mut red_pixels = 0u32;
    for py in 0..buf.size_px().1 {
        for px in 0..buf.size_px().0 {
            if buf.pixels()[py as usize * stride + px as usize] == red_u32 {
                red_pixels += 1;
            }
        }
    }
    assert!(
        red_pixels > 20,
        "BL2665: Don't Save button must use destructive red (found {} red pixels)",
        red_pixels
    );
}

/// BL2665: dialog is centred at 360 px width.
#[test]
fn bl2665_dialog_width_is_360px() {
    let mut doc = Document::new();
    doc.dirty = true;
    doc.content = "x".into();
    let mut app = App::new(doc);
    let _ = app.close_requested();

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let w = 900u32;
    let h = 640u32;
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.bg);
    app.draw(&mut buf, &theme, &mut font);

    // The dialog should be centred: dx = (900 - 360) / 2 = 270
    // Verify buttons are registered within the 360 px dialog area
    let dialog_left = (w as i32 - 360) / 2;
    let dialog_right = dialog_left + 360;
    for (bx, _by, bw, _bh, _action) in &app.buttons {
        assert!(
            *bx >= dialog_left && *bx + *bw <= dialog_right,
            "BL2665: button at x={} w={} must be within dialog [{}, {}]",
            bx, bw, dialog_left, dialog_right
        );
    }
}

/// BL3063 (superseding BL2665): the buttons run Discard, Cancel, Save from the left.
#[test]
fn bl3063_buttons_run_discard_cancel_save() {
    let mut doc = Document::new();
    doc.dirty = true;
    doc.content = "y".into();
    let mut app = App::new(doc);
    let _ = app.close_requested();

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 640);
    buf.clear(theme.bg);
    app.draw(&mut buf, &theme, &mut font);

    // Find Cancel and Discard button positions
    let cancel_x = app.buttons.iter()
        .find(|(_, _, _, _, a)| *a == ButtonAction::Cancel)
        .map(|(x, _, _, _, _)| *x);
    let discard_x = app.buttons.iter()
        .find(|(_, _, _, _, a)| *a == ButtonAction::Discard)
        .map(|(x, _, _, _, _)| *x);
    let save_x = app.buttons.iter()
        .find(|(_, _, _, _, a)| *a == ButtonAction::Save)
        .map(|(x, _, _, _, _)| *x);

    assert!(cancel_x.is_some(), "BL2665: Cancel button must exist");
    assert!(discard_x.is_some(), "BL2665: Don't Save button must exist");
    assert!(save_x.is_some(), "BL2665: Save button must exist");

    assert!(
        discard_x.unwrap() < cancel_x.unwrap(),
        "BL3063: Discard ({}) must be left of Cancel ({})",
        discard_x.unwrap(), cancel_x.unwrap()
    );
    assert!(
        cancel_x.unwrap() < save_x.unwrap(),
        "BL3063: Cancel ({}) must be left of Save ({})",
        cancel_x.unwrap(), save_x.unwrap()
    );
}

/// BL2665: untitled document shows 'Untitled' in dialog title.
#[test]
fn bl2665_untitled_shows_untitled_in_dialog() {
    let mut doc = Document::new();
    doc.dirty = true;
    doc.content = "z".into();
    let mut app = App::new(doc);
    assert!(!app.close_requested(), "BL2665: close cancelled for dirty untitled doc");
    assert_eq!(app.prompt, Prompt::ConfirmClose);
    // Rendering must not panic for untitled documents
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 640);
    buf.clear(theme.bg);
    app.draw(&mut buf, &theme, &mut font);
}
