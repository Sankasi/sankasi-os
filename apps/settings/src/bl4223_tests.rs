//! BL4223: Settings > Users — Online Accounts section gap uses space.3 (12 px).
use super::*;

/// The gap between the Add User button's bottom edge and the Online Accounts
/// section header's top edge must be exactly 12 logical px (space.3).
#[test]
fn bl4223_online_accounts_section_gap_is_space_3() {
    let theme = Theme::dark();
    let mut state = SettingsState::new();
    state.set_active_panel(
        crate::state::PANELS.iter().position(|p| p.label() == "Users").unwrap(),
    );
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut fm = FocusManager::new();
    panels::hits::clear();
    panels::SPACING_LOG.with(|l| *l.borrow_mut() = Default::default());
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

    // Find the Add User button hit rect.
    let all = panels::hits::all();
    let add_user = all.iter()
        .find(|h| matches!(h.act, panels::hits::Act::AddUser { .. }))
        .expect("Add User button must have a hit rect");

    // Add User button bottom edge (Rect has f32 fields x, y, w, h).
    let btn_rect = add_user.visual();
    let btn_bottom = (btn_rect.y + btn_rect.h) as i32;

    // SPACING_LOG.0 contains every section header Y drawn during this frame.
    // The Online Accounts section header is one of them. We need to find which one
    // corresponds to "ONLINE ACCOUNTS". Since we know the gap should be 12px,
    // we look for a section header Y that is btn_bottom + 12.
    // But to be robust, we find the section header Y closest to (but above) the OnlineAdd hit.
    let online_add = all.iter()
        .find(|h| matches!(h.act, panels::hits::Act::OnlineAdd))
        .expect("OnlineAdd button must have a hit rect");
    let online_add_y = online_add.visual().y as i32;

    // The section header Y is logged in SPACING_LOG.0. The Online Accounts header
    // is the one whose Y + section_h() <= online_add_y (header sits above the button).
    let section_headers = panels::SPACING_LOG.with(|l| l.borrow().0.clone());
    let sh = panels::section_h();
    let oa_header_y = section_headers.iter()
        .filter(|&&sy| sy + sh <= online_add_y)
        .max()
        .copied()
        .expect("there must be a section header above the OnlineAdd button");

    let gap = oa_header_y - btn_bottom;
    assert_eq!(
        gap, 12,
        "BL4223: gap between Add User button and Online Accounts section must be 12 px (space.3), got {gap}"
    );
}