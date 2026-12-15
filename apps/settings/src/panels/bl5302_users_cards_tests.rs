//! BL5302 (defect/26-settings-power, loop #43): the Users account cards read with glass depth (rim +
//! top highlight), the automatic-login explanation is stated once, and the avatar / "You" / details
//! capsule share the row midpoint. Drives the shipped draw_users with a fake AccountsService.

use super::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl5302_autologin_explanation_once_and_account_cards_aligned_with_depth() {
        crate::accounts::install_fake_accounts(crate::accounts::FakeAccountsService::new());
        let _ = crate::accounts::set_autologin_user(Some("robin"));
        let theme = Theme::dark();
        let mut buf = Renderer::new(900, 900);
        let mut font = FontCache::new(13.0);
        draw_users(&mut buf, &theme, &mut font, 0, 0, 900);
        let texts = USERS_TEXT.with(|t| t.borrow().clone());
        // the redundant "{name} signs in at startup and skips…" helper is gone when an account is selected
        assert!(!texts.iter().any(|t| t.contains("signs in at startup and skips")), "autologin explanation must not repeat");
        assert!(texts.iter().any(|t| t.starts_with("Automatically signs in as")), "the single explanation names the target account");
        // avatar and the details capsule share the row midpoint
        let all = hits::all();
        let avatar = all.iter().find(|h| matches!(&h.act, Act::AvatarOpen(u) if u == "robin")).expect("avatar hit");
        let capsule = all.iter().find(|h| matches!(&h.act, Act::UserDetails(u) if u == "robin") && h.h == 32).expect("details capsule hit");
        assert_eq!(avatar.y + avatar.h as i32 / 2, capsule.y + capsule.h as i32 / 2, "avatar and details capsule share the row midpoint");
        // the account card carries a luminous rim / top highlight (depth), not a flat slab
        let centre_y = avatar.y + avatar.h as i32 / 2;
        let row_y = centre_y - 28;
        let (pw, _) = buf.size_px();
        let at = |x: usize, y: usize| buf.pixels()[y * pw as usize + x];
        let top = at(450, (row_y + 1) as usize);
        let interior = at(450, (row_y + 30) as usize);
        assert_ne!(top, interior, "account card top edge carries rim/highlight depth");
        crate::accounts::remove_fake_accounts();
    }
}
