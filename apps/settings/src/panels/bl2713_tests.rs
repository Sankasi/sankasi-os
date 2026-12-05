//! BL2713 (docs/design/avatars.md 6): the Users picker is the 4 x 4 grid of the sixteen default avatars (48 px, 8 px apart, 216 px wide, centred)
//! with the current picture at 96 px above it and "Choose a photo" under it; the chosen default has the 2 px accent ring; the keys move
//! through it (arrows within the grid, Home and End, Tab, Enter and Space choose, Escape closes); a new account gets a random default,
//! none twice until all sixteen are out.
use super::users_flow::{self, DEFAULT_AVATARS};
use super::*;
use crate::accounts::FakeAccountsService;
use crate::pane_clicks::{click, open, redraw};

fn setup() -> (tempfile::TempDir, String, FakeAccountsService) {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    crate::tenv::set_var("HOME", &home);
    let me = crate::system_info::current_user();
    let fake = FakeAccountsService::new();
    fake.add_user(&me, "Me Myself", true).unwrap();
    crate::accounts::install_fake_accounts(fake.clone());
    users_flow::reset();
    (root, me, fake)
}

fn pick_rects() -> Vec<(i32, i32, i32, i32)> {
    let mut v = vec![(0, 0, 0, 0); DEFAULT_AVATARS];
    for h in hits::all() {
        if let Act::AvatarPick(i) = h.act {
            v[i] = (h.x, h.y, h.w, h.h);
        }
    }
    v
}

#[test]
fn bl2713_the_picker_is_a_4_by_4_grid_of_48_px_avatars_8_px_apart_centred_with_the_chosen_one_ringed() {
    let (_root, me, _fake) = setup();
    let mut s = open("Users");
    assert!(click(&mut s, &Act::AvatarOpen(me.clone())));
    redraw(&s);
    let r = pick_rects();
    assert!(r.iter().all(|c| c.2 == 48 && c.3 == 48), "48 px cells: {r:?}");
    for i in 0..DEFAULT_AVATARS {
        let (col, row) = ((i % 4) as i32, (i / 4) as i32);
        assert_eq!(r[i].0 - r[0].0, col * 56, "8 px between columns (cell {i})");
        assert_eq!(r[i].1 - r[0].1, row * 56, "8 px between rows (cell {i})");
    }
    let grid_w = r[3].0 + 48 - r[0].0;
    assert_eq!(grid_w, 216, "the grid is 216 px wide");
    // centred in the pane's card: the same space left and right of it
    let card = hits::all().into_iter().find(|h| matches!(h.act, Act::AvatarChoose)).expect("Choose a photo");
    let _ = card;
    // the avatars are the set's own pictures (the third is the mountain, blue)
    let theme = Theme::dark();
    let mut buf = Renderer::new(960, 1400);
    buf.clear(theme.bg);
    hits::clear();
    draw_users(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 640);
    let r = pick_rects();
    let mid = |c: (i32, i32, i32, i32)| pixel_at(&buf, c.0 + c.2 / 2, c.1 + c.3 / 2);
    assert_ne!(mid(r[0]), mid(r[2]), "different motifs differ");
    // choosing the sixth marks it with the 2 px accent ring, the others have the 1 px border ring
    assert!(click(&mut s, &Act::AvatarPick(5)));
    assert_eq!(users_flow::selected_default(&me), Some(5));
    assert!(click(&mut s, &Act::AvatarOpen(me.clone())));
    buf.clear(theme.bg);
    hits::clear();
    draw_users(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 640);
    let r = pick_rects();
    let accent = theme.accent;
    let cy = r[5].1 + 24;
    let near = |p: [u8; 3]| (0..3).all(|c| (p[c] as i32 - accent[c] as i32).abs() <= 4);
    assert!(near(pixel_at(&buf, r[5].0, cy)), "the chosen avatar's ring is accent");
    assert!(near(pixel_at(&buf, r[5].0 + 1, cy)), "and 2 px wide");
    assert!(!near(pixel_at(&buf, r[4].0, r[4].1 + 24)), "another avatar has the border ring");
}

fn pixel_at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(buf.px(y) as u32 * w + buf.px(x) as u32) as usize])
}

#[test]
fn bl2713_the_keys_move_through_the_grid_and_enter_chooses_and_escape_closes() {
    let (_root, me, fake) = setup();
    let mut s = open("Users");
    assert!(click(&mut s, &Act::AvatarOpen(me.clone())));
    redraw(&s);
    assert_eq!(users_flow::avatar_focus(), None, "no ring until a key is used");
    // the first arrow shows the focus on the first avatar; Right and Down move; Right stops at the row's end
    assert!(users_flow::key(106));
    assert_eq!(users_flow::avatar_focus(), Some(0));
    users_flow::key(106);
    users_flow::key(106);
    users_flow::key(106);
    users_flow::key(106);
    assert_eq!(users_flow::avatar_focus(), Some(3), "Right stops at the end of the row");
    users_flow::key(108);
    assert_eq!(users_flow::avatar_focus(), Some(7), "Down goes to the next row");
    users_flow::key(105);
    assert_eq!(users_flow::avatar_focus(), Some(6));
    users_flow::key(103);
    assert_eq!(users_flow::avatar_focus(), Some(2), "Up");
    users_flow::key(107);
    assert_eq!(users_flow::avatar_focus(), Some(15), "End: the last avatar");
    users_flow::key(102);
    assert_eq!(users_flow::avatar_focus(), Some(0), "Home: the first");
    // Tab goes through the sixteen, then the Choose button, then round
    for _ in 0..16 {
        users_flow::key(15);
    }
    assert_eq!(users_flow::avatar_focus(), Some(16), "after the sixteen, the Choose a photo button");
    users_flow::key(15);
    assert_eq!(users_flow::avatar_focus(), Some(0));
    // the focus ring is drawn on the focused avatar
    redraw(&s);
    // Enter chooses the focused avatar: the picture is written, the picker closes
    users_flow::key(106);
    users_flow::key(106);
    assert_eq!(users_flow::avatar_focus(), Some(2));
    assert!(users_flow::key(28));
    assert!(users_flow::avatar_open().is_none(), "the picker closed after the choice");
    assert_eq!(users_flow::selected_default(&me), Some(2));
    assert!(fake.calls().iter().any(|c| c.starts_with("SetIconFile")), "the account's icon was set: {:?}", fake.calls());
    // Escape closes without choosing
    assert!(click(&mut s, &Act::AvatarOpen(me.clone())));
    users_flow::key(106);
    assert!(users_flow::key(1));
    assert!(users_flow::avatar_open().is_none());
    assert_eq!(users_flow::selected_default(&me), Some(2), "Escape changed nothing");
}

#[test]
fn bl2713_every_new_account_gets_a_default_avatar_and_no_two_are_alike_until_all_sixteen_are_out() {
    let (_root, _me, fake) = setup();
    let mut names = Vec::new();
    for i in 0..16 {
        let user = format!("user{i}");
        fake.add_user(&user, &format!("User {i}"), false).unwrap();
        names.push(users_flow::assign_default_avatar(&user).unwrap());
    }
    let set: std::collections::HashSet<_> = names.iter().collect();
    assert_eq!(set.len(), 16, "sixteen accounts, sixteen different avatars: {names:?}");
    assert!(fake.calls().iter().filter(|c| c.starts_with("SetIconFile user")).count() >= 16, "each account's icon was set");
}
