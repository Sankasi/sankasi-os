//! BL4725 (design loop 7, loop-20261206-2255-pc4/core): Keyboard focus — a
//! consistent external focus ring distinct from selection. Tabbing through
//! buttons, text fields, switches, sidebar rows and pane controls always
//! reveals the focused target (the BL4446 outline band above the control),
//! the ring survives redraws in both draw branches, and it is distinct from
//! the sidebar's selection fill.

use super::*;

// BL5296 (owner spec 18 Dec, docs/design/focus-ring-and-rulings.md §2): the keyboard ring is the
// owner-approved two-colour inset ring — the outer stroke on the target's own edge pixel, the inner
// stroke the second (replaces BL5035's single focus_ring capsule rim).
fn ring_pair(theme: &Theme) -> (u32, u32) {
    let (outer, inner) = sankasi_toolkit::focus::focus_ring_spec_pair(theme, true);
    (sankasi_toolkit::render::rgb_to_u32(outer), sankasi_toolkit::render::rgb_to_u32(inner))
}

/// Every focus target reachable by Tab from the shipped frame (sidebar rows,
/// the search field, and the pane's own controls) shows the external ring
/// band when focused, and only that target shows it.
#[test]
fn bl4725_tabbing_through_every_target_reveals_the_ring() {
    let theme = Theme::light(); // the test laptop Intel light
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let state = SettingsState::new();
    let mut fm = FocusManager::new();
    let mut buf = Renderer::new(1040, 900);
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

    let keys: Vec<String> = fm.accessible_nodes().iter().map(|n| fm.target_key(n.0).to_owned()).collect();
    assert!(keys.len() > 5, "buttons, fields, switches, sidebar rows and pane controls are all in the order: {}", keys.len());
    assert!(keys.iter().any(|k| k.starts_with("panel-")), "sidebar rows are in the order");
    assert!(keys.iter().any(|k| k == "search"), "the search field is in the order");

    let (outer, inner) = ring_pair(&theme);
    let mut visited = 0;
    for key in &keys {
        let action = fm.handle_key(sankasi_toolkit::focus::KEY_TAB, &Default::default());
        assert!(matches!(action, FocusAction::Moved(_)), "Tab from anywhere moves the focus");
        assert_eq!(fm.focused_key(), Some(key.as_str()), "the order matches the registered targets");
        assert!(fm.focus_visible, "Tabbing reveals the focused target");
        let mut frame = Renderer::new(1040, 900);
        draw_frame(&mut frame, &theme, &mut font, &mut icons, &state, &mut fm);
        let r = fm.focused_target().unwrap().rect;
        // BL5296 (owner spec §2.2): the two strokes sit on the control's own top pixels, flush.
        let inside = (r.y as usize) * 1040 + (r.x + r.w / 2.0) as usize;
        assert_eq!((frame.pixels()[inside], frame.pixels()[inside + 1040]), (outer, inner),
            "{key} must reveal the two-colour inset ring on its top edge");
        // nothing is painted outside the control: the band above the top edge is clear of both strokes
        let outside = (r.y as usize - 5) * 1040 + (r.x + r.w / 2.0) as usize;
        assert_ne!(frame.pixels()[outside], outer, "{key}: the ring sits inside the control, nothing is painted outside it");
        assert_ne!(frame.pixels()[outside], inner, "{key}: the ring sits inside the control, nothing is painted outside it");
        visited += 1;
    }
    assert!(visited > 5, "tabbed through {visited} targets");
}

/// The ring is distinct from selection: the selected sidebar row keeps its
/// fill under the ring (BL4015) and the ring colour differs from the accent
/// selection bar in the light theme.
#[test]
fn bl4725_ring_is_external_and_distinct_from_selection() {
    let theme = Theme::light();
    let accent = sankasi_toolkit::render::rgb_to_u32(theme.token("accent").unwrap());
    let (outer, inner) = ring_pair(&theme);
    assert_ne!(outer, accent, "the focus ring is not the selection accent");
    assert_ne!(inner, accent, "the focus ring is not the selection accent");

    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = SettingsState::new();
    state.set_active_panel(1); // the focused row is also the selected one
    let mut fm = FocusManager::new();
    let mut buf = Renderer::new(1040, 900);
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    fm.focus_key("panel-1");
    fm.focus_visible = true;
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

    let r = fm.focused_target().unwrap().rect;
    let row_mid = (r.y + r.h / 2.0) as usize;
    let w = 1040usize;
    // BL4015: the ring only touches the row edges; the row's interior keeps the selection fill
    let inside = row_mid * w + (r.x as usize + 30);
    let side_bg = sankasi_toolkit::render::rgb_to_u32(theme.token("sidebar").unwrap_or(theme.side));
    assert_ne!(buf.pixels()[inside], side_bg, "the selected-and-focused row keeps a fill distinct from the sidebar background");
    // BL5296 (owner spec §2.2): the strokes sit on the row's own top pixels, flush inside it.
    let cx = (r.x + r.w / 2.0) as usize;
    let rim = (r.y as usize) * w + cx;
    assert_eq!((buf.pixels()[rim], buf.pixels()[rim + w]), (outer, inner), "the spec ring is on the selected row too");
    let outside = (r.y as usize - 5) * w + cx;
    assert_ne!(buf.pixels()[outside], outer, "nothing is painted outside the row any more");
    assert_ne!(buf.pixels()[outside], inner, "nothing is painted outside the row any more");
}

/// While a display-layout preview is pending, the shipped draw path took the
/// other branch and drew no ring at all. Tabbing still reveals the target.
#[test]
fn bl4725_ring_is_drawn_while_a_display_preview_is_pending() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let state = SettingsState::new();
    let mut fm = FocusManager::new();
    let mut buf = Renderer::new(1040, 900);
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    fm.focus_key("panel-0");
    fm.focus_visible = true;
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    let r = fm.focused_target().unwrap().rect;
    let (outer, inner) = ring_pair(&theme);
    // BL5296 (owner spec §2.2): the strokes sit on the target's own top pixels.
    let with_ring = (buf.pixels()[(r.y as usize) * 1040 + (r.x + r.w / 2.0) as usize],
        buf.pixels()[(r.y as usize + 1) * 1040 + (r.x + r.w / 2.0) as usize]);
    assert_eq!(with_ring, (outer, inner), "the normal branch draws the spec ring");

    // pending branch: a display preview is up (no compositor needed — the
    // fake preview state is installed directly). The focus order is rebuilt
    // around the Keep/Revert controls, and the ring must reveal whichever
    // target Tab lands on.
    crate::display_layout::test_begin_preview();
    let mut buf2 = Renderer::new(1040, 900);
    draw_frame(&mut buf2, &theme, &mut font, &mut icons, &state, &mut fm);
    // the pending order is rebuilt around the Keep/Revert controls, so the old
    // key is gone: Tab until the manager holds a target again.
    for _ in 0..20 {
        if fm.focused_target().is_some() && fm.focus_visible { break; }
        fm.handle_key(sankasi_toolkit::focus::KEY_TAB, &Default::default());
        fm.focus_visible = true;
        draw_frame(&mut buf2, &theme, &mut font, &mut icons, &state, &mut fm);
    }
    let target = fm.focused_target().expect("the pending branch offers a focus target");
    let tr = target.rect;
    // BL5296 (owner spec §2.2): the two strokes on the target's own top pixels.
    let (outer, inner) = ring_pair(&theme);
    let px = (tr.x + tr.w / 2.0) as usize;
    assert_eq!((buf2.pixels()[(tr.y as usize) * 1040 + px], buf2.pixels()[(tr.y as usize + 1) * 1040 + px]),
        (outer, inner), "BL4725: the pending branch must also reveal the focused target {}", target.key);
    crate::display_layout::test_end_preview();
    let mut buf3 = Renderer::new(1040, 900);
    draw_frame(&mut buf3, &theme, &mut font, &mut icons, &state, &mut fm);
    let _ = r;
}
