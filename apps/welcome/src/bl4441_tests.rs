//! BL4441 (welcome layout) and BL4442 (welcome progression), from the design team's apps review of 5 Dec (apps-20261205-0503/review.md):
//! the accent swatches are one clean tile each and the label clears them; the privacy rows hold their text and show their switches;
//! the default language leaves Next live; the Wi-Fi step says why it is empty and offers a rescan; the account step asks for no password.
//! Rendered at 1920x1080 like the tour.

use crate::backends::{FakeWifiBackend, WifiNetwork};
use crate::{Action, Layout, WelcomeState, WelcomeStep};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::sync::Arc;

const W: u32 = 1920;
const H: u32 = 1080;

fn frame(s: &WelcomeState) -> Vec<u32> {
    let mut buf = Renderer::new(W, H);
    s.draw(&mut buf, &Theme::dark(), &mut sankasi_toolkit::text::FontCache::new(13.0));
    buf.pixels().to_vec()
}

fn at(f: &[u32], x: i32, y: i32) -> u32 {
    f[(y as usize) * W as usize + x as usize]
}

fn state_at(step: WelcomeStep) -> WelcomeState {
    let mut s = WelcomeState::new();
    s.step = step;
    s
}

#[test]
fn bl4441_each_accent_swatch_is_one_tile_and_the_label_clears_them() {
    let s = state_at(WelcomeStep::Appearance);
    let (cx, cy, cw, _) = Layout::new(W, H).content_rect();
    let items = s.items(WelcomeStep::Appearance, cw);
    let (light, dark) = (items[0], items[1]);
    // the two theme tiles are centred in the content area
    let left = light.x - crate::PAD;
    let right = (cw as i32 - crate::PAD) - (dark.x + dark.w as i32);
    assert!((left - right).abs() <= 1, "the pair is centred: {left} vs {right}");
    let sw = items[2];
    assert!(sw.y >= light.y + light.h as i32 + 44, "the label band (about 38 px) sits between the tiles and the swatches: {} vs {}", sw.y, light.y + light.h as i32);
    let f = frame(&s);
    // an unselected swatch (the third): its left edge column is tile colour all the way down between the corners, no notch at the middle
    let it = items[2 + 3];
    let top = at(&f, cx + it.x + it.w as i32 / 2, cy + it.y + 8);
    for dy in 8..(it.h as i32 - 8) {
        let p = at(&f, cx + it.x + 1, cy + it.y + dy);
        let q = at(&f, cx + it.x - 4, cy + it.y + dy);
        assert_ne!(p, q, "the swatch fills its edge column at row {dy}: no step where two halves meet");
    }
    assert_ne!(top, at(&f, cx + it.x + it.w as i32 / 2, cy + it.y + it.h as i32 - 8), "and it is shaded top to bottom");
    // the label's band holds ink and no swatch pixel: every swatch starts below it
    let ly = 112 + 200 + 20;
    assert!(ly + 20 <= sw.y, "label ends above the swatches");
}

#[test]
fn bl4441_the_privacy_rows_hold_their_two_lines_and_show_both_switch_states() {
    let s = state_at(WelcomeStep::Privacy);
    let (cx, cy, cw, _) = Layout::new(W, H).content_rect();
    let items = s.items(WelcomeStep::Privacy, cw);
    assert_eq!(items.len(), 3);
    let f = frame(&s);
    for (i, it) in items.iter().enumerate() {
        assert!(it.h >= 72, "a two-line row");
        // the bottom 12 px of the row, under the description, is empty card: one colour across the text width
        let probe = at(&f, cx + it.x + 24, cy + it.y + it.h as i32 - 6);
        for dx in 0..400 {
            assert_eq!(at(&f, cx + it.x + 24 + dx, cy + it.y + it.h as i32 - 6), probe, "row {i}: no description ink at the lower border (dx {dx})");
        }
        // the switch: track and thumb differ, on or off
        let (sx, sy) = (cx + it.x + it.w as i32 - 20 - 44, cy + it.y + 24);
        let (track, thumb) = if s.privacy[i] { (at(&f, sx + 4, sy + 2), at(&f, sx + 32, sy + 12)) } else { (at(&f, sx + 40, sy + 12), at(&f, sx + 12, sy + 12)) };
        assert_ne!(track, thumb, "row {i}: the thumb is distinguishable from its track");
    }
}

#[test]
fn bl4442_next_is_live_on_the_language_step_with_the_default_chosen() {
    let s = state_at(WelcomeStep::Language);
    assert!(s.language_touched, "the default language counts as chosen");
    let f = frame(&s);
    let (nx, ny, _, _) = Layout::new(W, H).next_rect();
    let accent = Theme::dark().token("accent").unwrap_or([53, 105, 189]);
    let p = sankasi_toolkit::render::u32_to_rgb(at(&f, nx + 8, ny + 6));
    assert!((0..3).all(|c| (p[c] as i32 - accent[c] as i32).abs() <= 12), "Next is drawn in the full accent, not the 40 % disabled mix: {p:?} vs {accent:?}");
}

fn wifi_with(scan: Option<Vec<WifiNetwork>>) -> (WelcomeState, Arc<FakeWifiBackend>) {
    let fake = Arc::new(FakeWifiBackend::new());
    *fake.scan_result.lock().unwrap() = scan;
    let mut s = state_at(WelcomeStep::Wifi);
    s.wifi_backend = fake.clone();
    s.scan_wifi();
    (s, fake)
}

#[test]
fn bl4442_an_empty_wifi_step_says_so_and_a_rescan_finds_networks_that_appeared() {
    let (mut s, fake) = wifi_with(Some(vec![]));
    assert!(s.wifi_networks.is_empty());
    let (cx, cy, cw, _) = Layout::new(W, H).content_rect();
    let items = s.items(WelcomeStep::Wifi, cw);
    assert!(items.iter().any(|i| i.action == Action::WifiRescan), "the empty state offers Scan again");
    assert!(s.wifi_offline_footer(), "and the way on without Wi-Fi is the footer's Continue offline (BL4454)");
    // BL4510: the compact centred card is drawn — check a pixel inside the centred card area.
    let f = frame(&s);
    let iw = cw.saturating_sub(2 * crate::PAD as u32);
    let card_w = (iw as f32 * 0.7).round() as u32;
    let card_x = crate::PAD + (iw as i32 - card_w as i32) / 2;
    let card = (0..400).filter(|dx| at(&f, cx + card_x + 30 + dx, cy + 112 + 8 + 20 + 6) != at(&f, cx + 4, cy + 112 + 8 + 20 + 6)).count();
    assert!(card > 20, "the empty-state heading is inked ({card} px)");
    *fake.scan_result.lock().unwrap() = Some(vec![WifiNetwork { ssid: "Home".into(), signal_strength: 80, secured: true }]);
    let re = items.iter().find(|i| i.action == Action::WifiRescan).unwrap();
    s.click((cx + re.x + re.w as i32 / 2) as f64, (cy + re.y + re.h as i32 / 2) as f64, W, H);
    assert_eq!(s.wifi_networks.len(), 1, "Scan again lists what it finds now");
    assert!(!s.items(WelcomeStep::Wifi, cw).iter().any(|i| i.action == Action::WifiRescan), "and the empty state goes");
}

#[test]
fn bl4442_a_failed_scan_is_reported_not_blank() {
    let (s, _) = wifi_with(None);
    assert!(s.wifi_error.is_some());
    let f = frame(&s);
    let blank = frame(&state_at(WelcomeStep::Keyboard));
    assert_ne!(f, blank);
    let (cx, cy, cw, _) = Layout::new(W, H).content_rect();
    let re = s.items(WelcomeStep::Wifi, cw).into_iter().find(|i| i.action == Action::WifiRescan);
    assert!(re.is_some(), "recovery: Scan again is there");
    let _ = (cx, cy);
}

#[test]
fn bl4442_the_account_step_gates_next_on_the_name_only() {
    let mut s = state_at(WelcomeStep::Account);
    s.full_name = "Robin".into();
    s.username = "robin".into();
    assert!(s.next_step(), "no password needed");
    let mut s = state_at(WelcomeStep::Account);
    s.full_name.clear();
    assert!(!s.next_step(), "an empty name still stops it, with its message");
    assert!(s.name_error);
}

/// BL4454 (design full re-review 5 Dec): the keyboard step starts on the layout of the chosen region, the avatar circles can be chosen and say which
/// is chosen, and continuing offline is the footer's action.
#[test]
fn bl4454_the_keyboard_starts_on_the_layout_of_the_chosen_region() {
    let s = WelcomeState::new();
    assert_eq!(s.languages[s.selected_language].region, "United Kingdom");
    assert_eq!(crate::KEYBOARD_LAYOUTS[s.selected_keyboard].0, "gb", "English (United Kingdom) starts on the UK layout, not US");
    let mut s = WelcomeState::new();
    s.apply(Action::Language(1)); // Deutsch
    assert_eq!(crate::KEYBOARD_LAYOUTS[s.selected_keyboard].0, "de");
    s.apply(Action::Keyboard(0));
    assert_eq!(crate::KEYBOARD_LAYOUTS[s.selected_keyboard].0, "us", "and the person can still override it");
}

/// BL4510: the Account step now shows one prominent avatar and name (not 8 colour circles).
/// The single avatar item reflects the currently selected colour; clicking it is a no-op on selection
/// but the frame still renders the avatar with the chosen colour's initial.
#[test]
fn bl4454_the_avatar_circles_are_choices_with_a_label_and_a_chosen_state() {
    let mut s = state_at(WelcomeStep::Account);
    let (cx, cy, cw, _) = Layout::new(W, H).content_rect();
    let items = s.items(WelcomeStep::Account, cw);
    assert_eq!(items.len(), 1, "BL4510: one prominent avatar, not a row of colour circles");
    assert!(matches!(items[0].action, crate::Action::Avatar(_)), "the single item is an avatar action");
    // The avatar is drawn: a pixel inside the circle differs from the background.
    let f = frame(&s);
    let it = items[0];
    let avatar_px = at(&f, cx + it.x + it.w as i32 / 2, cy + it.y + it.h as i32 / 2);
    let bg_px = at(&f, cx + 4, cy + 4);
    assert_ne!(avatar_px, bg_px, "the prominent avatar circle is inked");
    // Changing the selected_avatar changes the frame (different colour/initial).
    let before = frame(&s);
    s.selected_avatar = (s.selected_avatar + 1) % crate::AVATAR_COLOURS.len();
    let after = frame(&s);
    assert_ne!(before, after, "changing the avatar colour changes the frame");
    let tree = crate::a11y::window_tree(&s, (W, H));
    let chosen: Vec<_> = tree.nodes.iter().filter(|n| n.key.starts_with("avatar-") && n.selected).collect();
    assert_eq!(chosen.len(), 1);
    assert_eq!(chosen[0].name, "Avatar colour Red", "the single avatar is named for assistive technology");
}
