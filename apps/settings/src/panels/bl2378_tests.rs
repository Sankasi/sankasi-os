//! BL2378 (design review 2026-11-28-2025, look-and-feel section 4), updated by BL4393 (desktop-review-4dec row 27): the Users
//! pane's add actions are SECONDARY (the raised, outlined button): "Add user…" beside the accounts card and "Add online
//! account" in the online-accounts section. No primary (accent fill) button lives on this pane.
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
    // BL4393 renamed the Users pane's add action to "Add user…" and made it secondary; the
    // pane has no primary (accent fill) button — both add actions log as secondary.
    assert!(primaries.is_empty(), "no primary button on the Users pane (BL4393): {primaries:?}");
    assert!(secondaries.iter().any(|t| t == "Add user\u{2026}"), "add-user button is secondary: {secondaries:?}");
    assert!(secondaries.iter().any(|t| t == "Add online account"), "add-online-account is secondary: {secondaries:?}");
    let rect = |want: &dyn Fn(&Act) -> bool| hits::all().into_iter().find(|h| want(&h.act)).map(|h| (h.x, h.y, h.w, h.h)).expect("the button's hit rectangle");
    let (ax, ay, _, ah) = rect(&|a| matches!(a, Act::AddUser { .. }));
    let (ox, oy, _, oh) = rect(&|a| matches!(a, Act::OnlineAdd));
    let accent = theme.token("accent").unwrap();
    let add_face = sample(&buf, ax + 4, ay + ah / 2);
    assert_eq!(add_face, sankasi_toolkit::controls::raised(&theme), "Add user… is the raised (secondary) face per BL4393");
    assert_ne!(add_face, accent);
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
        // BL4393 made the avatar a 40 px circle (was 32 px since BL3986); its hit box is the avatar itself
        let size = a.w.min(a.h);
        let (ax, ay, aw, ah) = (a.x, a.y, size, size);
        // BL9005 (BL5235, later than BL2380): the ring is the 1 px text_primary rim at 10 % alpha, composited over the avatar:
        // its pixel differs from the avatar fill beside it, which is one flat colour.
        let cy = ay + ah / 2;
        let fill = sample(&buf, ax + 4, cy);
        assert_ne!(sample(&buf, ax, cy), fill, "the ring on the left edge");
        assert_ne!(sample(&buf, ax + aw - 1, cy), fill, "and the right edge");
        assert_eq!(sample(&buf, ax + 2, cy), fill, "one pixel wide: the avatar colour inside it");
    }
}
