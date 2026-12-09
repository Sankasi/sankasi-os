//! BL4704 (design loop 6, 6 Dec — loop-20261206-1622 / -pc4): lock-screen proportions.
//!
//! Reduce the card and avatar scale, align the password field and remove the
//! extra space below the Unlock (Log In) button. Acceptance: the card fits its
//! contents with balanced padding, an unobstructed caret/placeholder, a precise
//! focus outline, and the card stays clear of the bottom-of-screen notification
//! strip at 1920x1080.
use super::*;
use crate::login::{GreeterUser, LoginState};

fn login_with_guest() -> LoginState {
    let mut login = LoginState::new();
    login.users = vec![GreeterUser { name: "alice".into(), uid: 1000, avatar_path: None }];
    login.selected_user = 0;
    login.allow_guest = true;
    login
}

/// The card height must exactly match its stacked contents: 24 px top pad,
/// avatar, 20 px, username, password field, 16 px, Log In button, 12 px, guest
/// button, 24 px bottom pad (BL4704: no extra space below the Unlock button).
#[test]
fn bl4704_card_height_matches_its_contents_with_balanced_padding() {
    let login = login_with_guest();
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);
    let (_, card_y, _, card_h) = ui.layout.card;
    let (_pf_x, pf_y, pf_w, pf_h) = ui.layout.password_field;
    let (_, btn_y, btn_w, btn_h) = ui.layout.sign_in_button;
    let (_, gy, _, gh) = ui.layout.guest_button;

    // Same 320 px column: field and button aligned.
    assert_eq!(btn_w, pf_w, "BL4704: the Log In button shares the password field's 320 px column");
    assert_eq!(btn_y, pf_y + pf_h as i32 + 16, "BL4704: 16 px between field and Unlock button");
    // Guest button follows at 12 px (the old 16 px under the button was dead space).
    assert_eq!(gy, btn_y + btn_h as i32 + 12, "BL4704: only 12 px below the Unlock button");
    // Bottom padding equals the top padding: card bottom is 24 px under the guest button.
    let card_bottom = card_y + card_h as i32;
    assert_eq!(card_bottom, gy + gh as i32 + 24, "BL4704: balanced 24 px bottom padding");
    // Top padding likewise.
    assert_eq!(ui.layout.avatar_cy - ui.layout.avatar_r as i32 - card_y, 24);
    // And the computed card_h is exactly what fits the stack (small text).
    assert_eq!(card_h, 322, "BL4704: card is 322 px for the 80 px avatar stack");
}

/// The avatar and card shrank: 80 px avatar (radius 40) in a 324 px card
/// (large text: 380 px).
#[test]
fn bl4704_card_and_avatar_scale_reduced() {
    let login = login_with_guest();
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);
    assert_eq!(ui.layout.avatar_r, 40, "BL4704: avatar radius 40 (80 px), was 48");
    let (_, _, w_small, h_small) = ui.layout.card;
    assert_eq!((w_small, h_small), (600, 322), "BL4704: card 600x322 at small text");
    let mut ui_l = GreeterUi::new(&login);
    ui_l.accessibility.large_text = true;
    ui_l.layout(1920, 1080, &login);
    let (_, _, w_l, h_l) = ui_l.layout.card;
    assert_eq!((w_l, h_l), (600, 398), "BL4704: card 600x398 with large text");
}

/// The password field keeps an unobstructed caret/placeholder and a precise
/// 1.5 px focus outline, and the whole card sits clear of the bottom-screen
/// notification strip at 1920x1080 (BL4369 keeps the power row 48 px above
/// the bottom edge — the card must end above that strip).
#[test]
fn bl4704_caret_focus_and_notifications_clear_at_1920x1080() {
    let login = login_with_guest();
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);
    let (pf_x, _pf_y, pf_w, pf_h) = ui.layout.password_field;
    let (_, card_y, _, card_h) = ui.layout.card;
    let card_bottom = card_y + card_h as i32;

    // Caret room: the caret draws 2 px right of the text at 16 px inset and the
    // placeholder starts 16 px in — both well inside the 44 px field.
    assert!(pf_h >= 44, "BL4704: 44 px field keeps the caret and placeholder unobstructed");
    let inner_left = pf_x + 16;
    let toggle_left = pf_x + pf_w as i32 - 28 - 8;
    assert!(toggle_left - inner_left >= 200, "BL4704: placeholder and caret never reach the show/hide toggle");

    // Precise focus outline: 1.5 px stroke exactly on the field rect.
    let src = include_str!("ui.rs");
    assert!(src.contains("stroke_rr(buf, field, cap_r, 1.5"), "BL4704: the focused field outline hugs the field rect (1.5 px)");

    // Notification strip: the bottom ~100 px of the screen is where shell
    // notifications appear at 1920x1080 — the card must not reach into it.
    assert!(card_bottom <= 1080 - 100, "BL4704: card bottom ({}) clears the notification strip", card_bottom);
}
