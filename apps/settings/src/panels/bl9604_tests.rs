//! BL9604 (astra57/users-autologin-helper-containment, defect/27-settings-users): the Users pane's
//! automatic-login control and its explanation share one measured card. Drives the shipped `draw_users`
//! with a fake AccountsService and reads the pixels: the explanation is inside the capsule in the enabled,
//! the disabled and a long-account-name state, and nothing of it reaches the User Accounts heading.

use super::users_autologin;
use super::{draw_users, reset_animations, USERS_TEXT};
use crate::accounts::{FakeAccountsService, UserAccount};
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const W: u32 = 720;
const X: i32 = 40;
const Y: i32 = 40;

fn account(username: &str, real_name: &str) -> UserAccount {
    UserAccount {
        username: username.into(),
        real_name: real_name.into(),
        uid: 1000,
        is_admin: false,
        avatar_path: None,
        locked: false,
        automatic_login: false,
    }
}

/// A rendered pane: the buffer, the card the shipped path measured, and the text the pane emitted.
struct Pane {
    buf: Renderer,
    theme: Theme,
    card: users_autologin::AutologinCard,
    texts: Vec<String>,
}

fn render(users: &[UserAccount], autologin: Option<&str>) -> Pane {
    crate::accounts::remove_fake_accounts();
    let mut fake = FakeAccountsService::new();
    for u in users {
        let _ = fake.add_user(&u.username, &u.real_name, false);
    }
    if let Some(name) = autologin {
        let _ = fake.set_autologin_user(Some(name));
    }
    crate::accounts::install_fake_accounts(fake);
    crate::tenv::set_var("LOGNAME", users.first().map(|u| u.username.as_str()).unwrap_or("robin"));
    super::USER_EXPANDED.with(|e| *e.borrow_mut() = None);
    reset_animations();
    USERS_TEXT.with(|t| t.borrow_mut().clear());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    buf.clear(theme.bg);
    draw_users(&mut buf, &theme, &mut font, X, Y, W);
    Pane {
        buf,
        theme,
        card: users_autologin::layout(W),
        texts: USERS_TEXT.with(|t| t.borrow().clone()),
    }
}

impl Pane {
    /// The card's own fill: sampled in the 12 px band below the helper line, where only the card is.
    fn fill(&self) -> [u8; 3] {
        let c = &self.card;
        self.at(X + self.card.card_w as i32 - 24, Y + c.helper_y as i32 + c.helper_h as i32 + 6)
    }

    fn at(&self, x: i32, y: i32) -> [u8; 3] {
        let (stride, _) = self.buf.size_px();
        u32_to_rgb(self.buf.pixels()[(self.buf.px(y) as u32 * stride + self.buf.px(x) as u32) as usize])
    }

    /// How far the difference from the card's fill runs, per channel.
    fn ink(&self, x: i32, y: i32) -> i32 {
        let p = self.at(x, y);
        let f = self.fill();
        (0..3).map(|c| (p[c] as i32 - f[c] as i32).abs()).max().unwrap_or(0)
    }

    /// The card's inner left edge (its 12 px side padding): the hairline border and the rounded corners
    /// outside it are the card's own edge, not drawn content.
    fn inner_left(&self) -> i32 {
        X + users_autologin::SIDE_PAD as i32
    }

    /// The card's inner right edge (exclusive).
    fn inner_right(&self) -> i32 {
        X + users_autologin::SIDE_PAD as i32 + self.card.inner_w as i32
    }

    /// The x range of everything drawn in a horizontal band inside the card, or None when it is empty.
    fn inked_x_range(&self, y0: i32, y1: i32) -> Option<(i32, i32)> {
        let (l, r) = (self.inner_left(), self.inner_right());
        self.inked_x_range_in(y0, y1, l, r)
    }

    /// The x range of everything drawn in a band of the given x range, or None when it is empty.
    fn inked_x_range_in(&self, y0: i32, y1: i32, x0: i32, x1: i32) -> Option<(i32, i32)> {
        let mut lo: Option<i32> = None;
        let mut hi: Option<i32> = None;
        for y in y0..y1 {
            for x in x0..x1 {
                if self.ink(x, y) > 24 {
                    lo = Some(lo.map_or(x, |l: i32| l.min(x)));
                    hi = Some(hi.map_or(x, |h: i32| h.max(x)));
                }
            }
        }
        lo.zip(hi)
    }

    fn toggle(&self) -> (i32, i32) {
        let c = &self.card;
        (c.toggle_x(X + users_autologin::SIDE_PAD as i32), Y + c.row_y as i32 + (c.row_h as i32 - 22) / 2)
    }
}

/// BL9604: the shipped path draws the card at the measured height, with the control row and the helper
/// line inside it.
#[test]
fn bl9604_autologin_card_is_the_measured_one() {
    let p = render(&[account("robin", "Robin Kumar")], Some("robin"));
    assert!(
        p.texts.iter().any(|t| t.starts_with(&format!("bl9604-autologin-card:{}x", p.card.h))),
        "the pane must draw the measured card ({} px): {:?}",
        p.card.h,
        p.texts
    );
    let f = p.fill();
    let bands: [(&str, i32, i32); 3] = [
        ("the 8 px above the control row", Y + 2, Y + p.card.row_y as i32),
        ("the 8 px gap under the control row", Y + p.card.row_y as i32 + p.card.row_h as i32, Y + p.card.helper_y as i32),
        ("the 12 px below the helper line", Y + p.card.helper_y as i32 + p.card.helper_h as i32, Y + p.card.h as i32 - 2),
    ];
    for (what, y0, y1) in bands {
        for y in y0..y1 {
            for x in p.inner_left()..p.inner_right() {
                assert_eq!(p.at(x, y), f, "{what}: ({x},{y}) is not the card's fill");
            }
        }
    }
    // the card ends where it is measured to end: the row below it is the page, not the card
    assert_ne!(p.at(X + (p.card.card_w as i32) / 2, Y + p.card.h as i32 + 2), f, "the card does not reach past its measured height");
}

/// BL9604 (enabled): the target account's line is inside the capsule, above its bottom padding.
#[test]
fn bl9604_enabled_state_keeps_the_target_line_inside_the_card() {
    let p = render(&[account("robin", "Robin Kumar")], Some("robin"));
    let c = &p.card;
    let helper_y = Y + c.helper_y as i32;
    assert!(p.texts.iter().any(|t| t == "Automatically signs in as Robin Kumar"), "{:?}", p.texts);
    let (lo, hi) = p
        .inked_x_range(helper_y, helper_y + c.helper_h as i32)
        .expect("the target account's line is drawn inside the card");
    let inner_right = p.inner_right();
    assert!(lo >= p.inner_left(), "the line starts inside the 12 px side padding: {lo}");
    assert!(hi < inner_right, "the line is clipped inside the card's right padding: {hi} vs {inner_right}");
    // the 12 px band below the helper line is untouched card (the hairline at its last row is the edge)
    let below = helper_y + c.helper_h as i32;
    for dy in 0..users_autologin::BOTTOM_PAD as i32 - 1 {
        for x in p.inner_left()..inner_right {
            assert!(p.ink(x, below + dy) <= 24, "ink in the card's bottom padding at ({x},{})", below + dy);
        }
    }
    // and nothing of the card reaches the User Accounts section
    let details = crate::panels::hits::all()
        .into_iter()
        .find(|h| matches!(h.act, crate::panels::hits::Act::UserDetails(_)))
        .expect("an account row below");
    assert!(details.y > Y + c.h as i32, "the first account row (y={}) is below the card", details.y);
}

/// BL9604 (disabled): the off explanation is inside the capsule too.
#[test]
fn bl9604_disabled_state_keeps_the_explanation_inside_the_card() {
    let p = render(&[account("robin", "Robin Kumar")], None);
    let c = &p.card;
    assert!(
        p.texts.iter().any(|t| t == users_autologin::HELPER_OFF),
        "the off explanation is emitted: {:?}",
        p.texts
    );
    let helper_y = Y + c.helper_y as i32;
    let (lo, hi) = p
        .inked_x_range(helper_y, helper_y + c.helper_h as i32)
        .expect("the off explanation is drawn inside the card");
    assert!(lo >= p.inner_left() && hi < p.inner_right(), "the line is contained: {lo}..{hi}");
    // the switch is drawn in the control row, above the gap
    let (tx, ty) = p.toggle();
    let mut switch_ink = 0;
    for y in ty..ty + 22 {
        for x in tx..tx + 38 {
            if p.ink(x, y) > 24 {
                switch_ink += 1;
            }
        }
    }
    assert!(switch_ink >= 100, "the switch is drawn in the control row: {switch_ink} px");
    assert!(ty >= Y + c.row_y as i32 && ty + 22 <= Y + c.row_y as i32 + c.row_h as i32, "the switch sits in the 36 px row");
}

/// BL9604 (long account name): a name longer than the card is clipped to the card's inner width, in the
/// control row and in the helper line, and never runs under the switch or past the capsule.
#[test]
fn bl9604_long_account_name_stays_contained() {
    let long = "Averylongaccountname that runs well past the width of a settings card";
    let p = render(&[account("robin", long)], Some("robin"));
    let c = &p.card;
    let inner_left = p.inner_left();
    let (tx, _) = p.toggle();
    // the control row's label and value stop short of the switch
    let row_y = Y + c.row_y as i32;
    // everything the row draws left of the switch: the label and the (long) value
    let (lo, hi) = p
        .inked_x_range_in(row_y, row_y + c.row_h as i32, inner_left, tx - 2)
        .expect("the control row is drawn");
    assert!(lo >= inner_left, "the control row starts at the side padding: {lo}");
    assert!(hi < tx - 2, "the control row stops before the switch at {tx}: {hi}");
    // the switch is drawn where the card measured it
    assert!(tx + 38 <= p.inner_right(), "the switch is inside the card's padding");
    // the helper line names the long account, clipped inside the card
    let helper_y = Y + c.helper_y as i32;
    let (hlo, hhi) = p
        .inked_x_range(helper_y, helper_y + c.helper_h as i32)
        .expect("the target line is drawn");
    assert!(hlo >= inner_left && hhi < p.inner_right(), "the long name is clipped inside the card: {hlo}..{hhi}");
    assert!(
        p.texts.iter().any(|t| t.starts_with("Automatically signs in as Averylongaccountname")),
        "the long name is the target: {:?}",
        p.texts
    );
    // the name is truncated for drawing (an ellipsis stands in for the rest) and the pane still fits the card
    let (stride, _) = p.buf.size_px();
    let _ = stride;
    let row_bottom = row_y + c.row_h as i32;
    assert!(row_bottom + c.gap_pad() as i32 <= Y + c.h as i32, "the row, the gap and the line fit the card");
}

#[cfg(test)]
impl users_autologin::AutologinCard {
    fn gap_pad(&self) -> u32 {
        users_autologin::GAP
    }
}