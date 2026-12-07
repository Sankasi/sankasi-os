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
/// BL4662: no Settings pane renders internal diagnostic strings, and the Users
/// pane's sections never overlap: when the Add User control is disabled, the
/// reason line sits below the button and the Online Accounts section starts
/// below that line, leaving the header clear of the button row.
#[test]
fn bl4662_no_pane_renders_developer_diagnostics_and_users_sections_do_not_overlap() {
    // The undeclared-capability reason is plain availability text, never a
    // developer diagnostic naming panes or declarations.
    let reason = crate::host::capability::reason_for("user.create", false);
    assert!(
        !reason.contains("does not declare") && !reason.contains("pane"),
        "BL4662: developer diagnostics must never reach users, got: {reason}"
    );

    // The Users pane lays out: when the Add User control is disabled, the
    // Online Accounts section starts below the button's reason line, so the
    // two sections never overlap.
    let theme = Theme::dark();
    let mut state = SettingsState::new();
    state.set_active_panel(
        crate::state::PANELS.iter().position(|p| p.label() == "Users").unwrap(),
    );
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut fm = FocusManager::new();
    // BL4626 granted user.create/online.add to the accounts pane in the shipped table,
    // so the disabled-control path needs the grantable override to withhold them.
    crate::host::capability::set_grantable_for_test(Some(&["microphone.read"]));
    panels::hits::clear();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    crate::host::capability::set_grantable_for_test(None);

    let all = panels::hits::all();
    // With user.create undeclared the Add User control is disabled: it must not
    // be clickable, and the Online Accounts section header must sit below the
    // whole button + reason-line block (card bottom + 12 gap + 36 button + 4 + 18 line).
    assert!(
        !all.iter().any(|h| matches!(h.act, panels::hits::Act::AddUser { .. })),
        "BL4662: a disabled Add User control must not register a clickable hit"
    );
    let card_bottom = all.iter()
        .filter(|h| matches!(h.act, panels::hits::Act::UserDetails(_)))
        .map(|h| h.visual().y + h.visual().h)
        .fold(0.0_f32, f32::max) as i32;
    // The Online Accounts section header Y is logged in SPACING_LOG.0; the last
    // one on the Users pane is its ONLINE ACCOUNTS heading.
    panels::SPACING_LOG.with(|l| *l.borrow_mut() = Default::default());
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut fm = FocusManager::new();
    // the same withheld grant, so the header measures the disabled path it asserts
    crate::host::capability::set_grantable_for_test(Some(&["microphone.read"]));
    panels::hits::clear();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    crate::host::capability::set_grantable_for_test(None);
    let headers = panels::SPACING_LOG.with(|l| l.borrow().0.clone());
    let oa_header_y = headers.last().copied()
        .expect("BL4662: the Users pane must draw a section header for Online Accounts");
    assert!(
        oa_header_y >= card_bottom + 70,
        "BL4662: Online Accounts header ({oa_header_y}) must start below the disabled Add User block (card bottom {card_bottom})"
    );
}
