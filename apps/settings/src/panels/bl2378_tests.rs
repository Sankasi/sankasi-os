//! BL2378 (design review 2026-11-28-2025, look-and-feel section 4): in the Users pane "Add User" is the primary action (accent
//! fill) and "Add online account" the secondary one (the raised, outlined button)
use super::*;
use crate::accounts::{install_fake_accounts, FakeAccountsService};

fn sample(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[y as usize * buf.size_px().0 as usize + x as usize])
}

#[test]
fn bl2378_add_user_is_primary_and_add_online_account_is_secondary() {
    let fa = FakeAccountsService::new();
    fa.add_user("alice", "Alice Smith", true).unwrap();
    install_fake_accounts(fa);
    let theme = Theme::dark();
    let mut buf = Renderer::new(960, 1400);
    buf.clear(theme.bg);
    hits::clear();
    PRIMARY_LOG.with(|l| l.borrow_mut().clear());
    SECONDARY_LOG.with(|l| l.borrow_mut().clear());
    draw_users(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 640);
    let primaries: Vec<String> = PRIMARY_LOG.with(|l| l.borrow().iter().map(|(t, _)| t.clone()).collect());
    let secondaries: Vec<String> = SECONDARY_LOG.with(|l| l.borrow().iter().map(|(t, _)| t.clone()).collect());
    assert!(primaries.iter().any(|t| t == "Add User") && !primaries.iter().any(|t| t == "Add online account"), "primary: {primaries:?}");
    assert_eq!(secondaries, ["Add online account"]);
    let rect = |want: &dyn Fn(&Act) -> bool| hits::all().into_iter().find(|h| want(&h.act)).map(|h| (h.x, h.y, h.w, h.h)).expect("the button's hit rectangle");
    let (ax, ay, _, ah) = rect(&|a| matches!(a, Act::AddUser { .. }));
    let (ox, oy, _, oh) = rect(&|a| matches!(a, Act::OnlineAdd));
    let accent = theme.token("accent").unwrap();
    assert_eq!(sample(&buf, ax + 4, ay + ah / 2), accent, "Add User is the accent fill");
    let face = sample(&buf, ox + 4, oy + oh / 2);
    assert_eq!(face, sankasi_toolkit::controls::raised(&theme), "Add online account is the raised face");
    assert_ne!(face, accent);
}

/// BL2380 (design review 2026-11-28-2049, look-and-feel section 1.3): each account's avatar in the Users list has the 1 px `border` ring.
#[test]
fn bl2380_the_users_list_avatar_has_a_one_pixel_border_ring() {
    let fa = FakeAccountsService::new();
    fa.add_user("alice", "Alice Smith", true).unwrap();
    install_fake_accounts(fa);
    for theme in [Theme::dark(), Theme::light()] {
        let mut buf = Renderer::new(960, 1400);
        buf.clear(theme.bg);
        hits::clear();
        draw_users(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 640);
        let a = hits::all().into_iter().find(|h| matches!(h.act, Act::AvatarOpen(_))).expect("the avatar");
        // the avatar is a 32 px circle since BL3986 (the unified account row; BL2548 had 20 px in a 28 px target): its box is the centred 32 px
        let inset = (a.w - 32) / 2;
        let (ax, ay, aw, ah) = (a.x + inset, a.y + inset, 32, 32);
        let border = theme.token("border").unwrap();
        let cy = ay + ah / 2;
        let near = |p: [u8; 3]| (0..3).all(|c| (p[c] as i32 - border[c] as i32).abs() <= 2);
        assert!(near(sample(&buf, ax, cy)), "the ring on the left edge");
        assert!(near(sample(&buf, ax + aw - 1, cy)), "and the right edge");
        assert!(!near(sample(&buf, ax + 2, cy)), "one pixel wide: the avatar colour inside it");
    }
}
