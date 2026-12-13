//! BL4064 (design defect-hunt 2 Dec): Settings > Power pane card-based grouping.
//! BL4081 superseded the original divider-width check: long dividers are replaced
//! by separate e1 cards per group. This test now verifies that cards are rendered
//! and any remaining divider lines stay within card bounds.
//! BL4081 adds a dedicated render test verifying multiple distinct cards exist.

use super::*;

/// BL4081: the Power pane uses card-based grouping (no long dividers).
/// At 900x508 scale 2, at least 3 distinct cards must be rendered
/// (Battery/Profiles/Idle Controls minimum; Battery Health and Graph if present).
#[test]
fn bl4081_power_pane_uses_card_based_grouping_at_900x508() {
    let theme = Theme::dark();
    let mut state = SettingsState::new();
    state.set_active_panel(
        crate::state::PANELS.iter().position(|p| p.label() == "Power").unwrap(),
    );
    // BL9005: the Profiles and Battery cards exist on a machine with a battery: install one (a test host has none)
    crate::power::install_fake_power(crate::power::FakePowerManager::new().with_battery(crate::power::BatteryState {
        present: true, percent: 72, charging: false, time_remaining: Some("3h 10m".into()),
    }));
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut fm = FocusManager::new();
    panels::SPACING_LOG.with(|l| *l.borrow_mut() = Default::default());
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    let cards = panels::SPACING_LOG.with(|l| l.borrow().1.clone());
    // BL4081: at minimum 3 cards (Profiles, Idle Controls, and either Battery or Charge History).
    // A laptop with battery + health + history will have 5+ cards.
    assert!(
        cards.len() >= 3,
        "BL4081: Power pane must have at least 3 cards (card-based grouping), got {}",
        cards.len()
    );
    // Cards must not overlap vertically (each group is a separate card).
    for i in 0..cards.len() {
        for j in (i + 1)..cards.len() {
            let (_, bottom_i) = cards[i];
            let (top_j, _) = cards[j];
            assert!(
                bottom_i <= top_j,
                "BL4081: card {} (bottom={}) must not overlap card {} (top={})",
                i, bottom_i, j, top_j
            );
        }
    }
}

/// BL4064/BL4081: the Power pane renders cards for each group at 900x508 scale 2.
/// Any remaining divider lines must stay within card inner width.
#[test]
fn bl4064_power_dividers_stay_within_card_inner_width_at_900x508() {
    let theme = Theme::dark();
    let mut state = SettingsState::new();
    state.set_active_panel(
        crate::state::PANELS.iter().position(|p| p.label() == "Power").unwrap(),
    );
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut fm = FocusManager::new();
    panels::LINE_LOG.with(|l| l.borrow_mut().clear());
    panels::SPACING_LOG.with(|l| *l.borrow_mut() = Default::default());
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    let lines = panels::LINE_LOG.with(|l| l.borrow().clone());
    let cards = panels::SPACING_LOG.with(|l| l.borrow().1.clone());
    // BL4081: cards must exist (card-based grouping replaces long dividers).
    assert!(!cards.is_empty(), "BL4064/BL4081: expected at least one card in Power pane");
    // If any divider lines remain, they must stay within card bounds.
    let card_pad = sankasi_toolkit::spacing::CARD_PAD as i32;
    for (dx, dy, dw) in &lines {
        let line_left = *dx;
        let line_right = *dx + *dw as i32;
        let containing_card = cards.iter().find(|(top, bottom)| *dy >= *top && *dy < *bottom);
        if let Some(&(_card_top, _card_bottom)) = containing_card {
            assert!(
                line_left >= card_pad,
                "BL4064: divider at y={} starts at x={}, must be >= {} (CARD_PAD)",
                dy, line_left, card_pad,
            );
            assert!(
                line_right <= 900 - card_pad,
                "BL4064: divider at y={} ends at x={}, must be <= {} (900 - CARD_PAD)",
                dy, line_right, 900 - card_pad,
            );
            assert!(
                *dw <= 860 - 2 * sankasi_toolkit::spacing::CARD_PAD,
                "BL4064: divider at y={} has width {}, exceeds card inner width {}",
                dy, dw, 860 - 2 * sankasi_toolkit::spacing::CARD_PAD,
            );
        }
    }
}