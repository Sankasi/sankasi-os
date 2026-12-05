//! BL2520 (login/multi-user, P1): Greeter shows up to 8 user avatars in horizontal scrollable row
//! with 64×64 px circles, 8 px gap; overflow shows gradient fade with arrow affordance. Selected
//! user card expands with password field per lock-switch-user.md §1-2 geometry. Test: create 10
//! users, verify greeter renders 8 visible with scroll affordance and selection expands correct card.

use super::*;
use crate::login::{GreeterUser, LoginState, SessionChoice, SessionType};
use crate::ui::{Action, GreeterUi};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;

/// Create a LoginState with `n` synthetic users and a single session.
fn login_with_users(n: usize) -> LoginState {
 let users: Vec<GreeterUser> = (0..n)
 .map(|i| GreeterUser {
 name: format!("user{}", i),
 uid: 1000 + i as u32,
 avatar_path: None,
 })
 .collect();
 LoginState {
 users,
 selected_user: 0,
 password: String::new(),
 error: None,
 caps_lock: false,
 greetd_sock: "/run/greetd.sock".into(),
 sessions: vec![SessionChoice {
 id: "sankasi".into(),
 name: "Sankasi".into(),
 cmd: vec!["sankasi-session".into()],
 desktop_names: vec!["sankasi".into()],
 session_type: SessionType::Wayland,
 }],
 selected_session: 0,
 remembered_file: None,
 lockout_until: None,
 clock: None,
 ..Default::default()
 }
}

#[test]
fn bl2520_ten_users_renders_five_visible_avatars_with_scroll_arrows() {
 let login = login_with_users(10);
 let mut ui = GreeterUi::new(&login);
 ui.layout(1920, 1080, &login);

 // BL3331 (design decision: max visible tiles 5, scroll reveals the rest) lowered the BL2520 cap of 8: exactly 5 avatar rects in the row.
 let row = ui.avatar_row();
 assert_eq!(row.len(), 5, "must render exactly 5 visible avatars for 10 users, got {}", row.len());

 // Each avatar must be 64×64 px.
 for &(idx, _x, _y, w, h) in &row {
 assert_eq!(w, 64, "avatar {} width must be 64, got {}", idx, w);
 assert_eq!(h, 64, "avatar {} height must be 64, got {}", idx, h);
 }

 // Avatars must have 8 px gaps between them.
 for i in 1..row.len() {
 let prev_right = row[i - 1].1 + row[i - 1].3 as i32;
 let curr_left = row[i].1;
 let gap = curr_left - prev_right;
 assert_eq!(gap, 8, "gap between avatar {} and {} must be 8 px, got {}", i - 1, i, gap);
 }

 // With 10 users and offset 0, right scroll arrow must exist and left must not.
 assert!(ui.has_avatar_scroll_right(), "right scroll arrow must be present when 10 users and offset=0");
 assert!(!ui.has_avatar_scroll_left(), "left scroll arrow must be absent at offset=0");

 // The first 5 users (indices 0..5) must be the visible ones.
 let visible_indices: Vec<usize> = row.iter().map(|&(idx, _, _, _, _)| idx).collect();
 assert_eq!(visible_indices, vec![0, 1, 2, 3, 4], "first 5 users must be visible");
}

#[test]
fn bl2520_scroll_right_shows_next_users_and_enables_left_arrow() {
 let login = login_with_users(10);
 let mut ui = GreeterUi::new(&login);
 ui.set_avatar_scroll_offset(1);
 ui.layout(1920, 1080, &login);

 // Now users 1..9 should be visible.
 let row = ui.avatar_row();
 let visible_indices: Vec<usize> = row.iter().map(|&(idx, _, _, _, _)| idx).collect();
 assert_eq!(visible_indices, vec![1, 2, 3, 4, 5], "after scroll right, users 1-5 must be visible");

 // Both arrows must now be present.
 assert!(ui.has_avatar_scroll_left(), "left arrow must appear after scrolling right");
 assert!(ui.has_avatar_scroll_right(), "right arrow must still be present (users 9 unseen)");
}

#[test]
fn bl2520_scroll_to_end_hides_right_arrow() {
 let login = login_with_users(10);
 let mut ui = GreeterUi::new(&login);
 // Scroll to maximum offset (10 - 5 = 5).
 ui.set_avatar_scroll_offset(5);
 ui.layout(1920, 1080, &login);

 let row = ui.avatar_row();
 let visible_indices: Vec<usize> = row.iter().map(|&(idx, _, _, _, _)| idx).collect();
 assert_eq!(visible_indices, vec![5, 6, 7, 8, 9], "at max offset, last 5 users must be visible");

 assert!(ui.has_avatar_scroll_left(), "left arrow must be present at max offset");
 assert!(!ui.has_avatar_scroll_right(), "right arrow must be hidden at max offset");
}

#[test]
fn bl2520_selected_user_gets_accent_ring_in_avatar_row() {
 let login = login_with_users(10);
 let mut ui = GreeterUi::new(&login);
 ui.layout(1920, 1080, &login);

 // Render the frame and check that the selected user's avatar has distinct pixels (accent ring).
 let (w, h) = (1920u32, 1080u32);
 let mut buf = Renderer::new(w, h);
 let theme = sankasi_ui::theme::Theme::dark();
 let mut fd = FontCache::new(48.0);
 let mut fh = FontCache::new(24.0);
 let mut fb = FontCache::new(13.0);
 let mut fc = FontCache::new(11.0);
 ui.draw(&mut buf, &theme, &mut fd, &mut fh, &mut fb, &mut fc, &login);
 let pixels = buf.pixels();

 // The selected user (index 0) is the first avatar in the row.
 let row = ui.avatar_row();
 let (_, ax, ay, aw, ah) = row[0];
 // Sample the top of the avatar circle — the accent ring should produce
 // non-background pixels at the perimeter.
 let cx = ax + aw as i32 / 2;
 let cy = ay + ah as i32 / 2;
 // A pixel at the ring radius (32+2=34 from centre) should differ from one well outside (40 from centre).
 let ring_px = pixels[((cy - 34) as u32 * w + cx as u32) as usize];
 let outer_px = pixels[((cy - 40) as u32 * w + cx as u32) as usize];
 assert_ne!(ring_px, outer_px, "selected user avatar must have accent ring pixels distinct from background");
}

#[test]
fn bl2520_fewer_than_6_users_shows_all_without_scroll_arrows() {
 let login = login_with_users(5);
 let mut ui = GreeterUi::new(&login);
 ui.layout(1920, 1080, &login);

 let row = ui.avatar_row();
 assert_eq!(row.len(), 5, "5 users must show all 5 avatars");
 assert!(!ui.has_avatar_scroll_left(), "no left arrow for 5 users");
 assert!(!ui.has_avatar_scroll_right(), "no right arrow for 5 users");
}

#[test]
fn bl2520_single_user_shows_no_avatar_row() {
 let login = login_with_users(1);
 let mut ui = GreeterUi::new(&login);
 ui.layout(1920, 1080, &login);

 assert!(ui.avatar_row().is_empty(), "single user must not show avatar row");
 assert!(!ui.has_avatar_scroll_left());
 assert!(!ui.has_avatar_scroll_right());
}

#[test]
fn bl2520_click_avatar_selects_user() {
 let mut login = login_with_users(10);
 let mut ui = GreeterUi::new(&login);
 ui.layout(1920, 1080, &login);

 // Click the 4th visible avatar (user index 3).
 let row = ui.avatar_row();
 let (_, ax, ay, aw, ah) = row[3];
 ui.set_last_click(ax + aw as i32 / 2, ay + ah as i32 / 2);
 let action = ui.handle_click(&mut login);

 assert_eq!(login.selected_user, 3, "clicking avatar must select user index 3");
 assert!(matches!(action, Action::Redraw), "click must trigger redraw");
}

#[test]
fn bl2520_scroll_overflow_does_not_exceed_bounds() {
 let login = login_with_users(10);
 let mut ui = GreeterUi::new(&login);
 // Set offset beyond max — layout should clamp it.
 ui.set_avatar_scroll_offset(100);
 ui.layout(1920, 1080, &login);

 assert_eq!(ui.avatar_scroll_offset(), 5, "offset must be clamped to max (10-5=5)");
 assert_eq!(ui.avatar_row().len(), 5, "must still show 5 avatars after clamping");
}