//! BL2021 / BL3752: the layout list names each layout cleanly (no leading symbol cluster).
//! BL3752: pills flow-wrap by label size; column tracks no longer apply (BL4056 replaced
//! the fixed grid with a flow of pills sized to their labels).
use super::*;

#[test]
fn bl2021_a_layout_row_starts_with_the_language_name_and_pills_flow_within_card() {
    let mut s = crate::state::SettingsState::new();
    s.jump_to_panel(crate::state::SettingsState::panel_from_env(Some("Keyboard")).unwrap());
    let theme = Theme::dark();
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    let mut buf = Renderer::new(1000, 900);
    buf.clear(theme.bg);
    // a width with three tracks: the layouts do not fill the last row. BL9899: the layout rows are the
    // Input Sources sheet, which the state opens here for the draw.
    s.set_keyboard_sheet(2);
    s.draw_active_panel(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 520);
    s.set_keyboard_sheet(0);
    let texts: Vec<String> = TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    let chips = keyboard_chips_named();
    assert!(!chips.is_empty(), "BL4267: the card lists the enabled sources (the others come with Add Source)");
    // the labels: the name first, then the state in words; no tick, plus or other symbol at the leading edge
    // BL4389: the active source says "Active" in words
    let labels: Vec<&String> = texts.iter().filter(|t| t.contains(" \u{b7} On") || t.contains(" \u{b7} Off") || t.contains(" \u{b7} Active")).collect();
    assert_eq!(labels.len(), chips.len());
    for l in &labels {
        let first = l.chars().next().unwrap();
        assert!(first.is_alphanumeric(), "the label starts with the language name, not a symbol: {l:?}");
    }
    let selected = labels.iter().find(|l| l.contains(" \u{b7} On") || l.contains(" \u{b7} Active")).expect("an enabled layout");
    assert_eq!(labels.iter().filter(|l| l.contains(" \u{b7} Active")).count(), 1, "BL4389: one source is marked Active");
    assert!(selected.chars().next().unwrap().is_alphabetic(), "{selected:?}");
    // BL3752: every pill stays within the card's inner width (flow layout).
    let layout = keyboard::KEYBOARD_LAYOUT.with(|l| l.borrow().clone());
    let group = layout.chips.expect("chips group");
    let right = group.0 + group.2 as i32;
    for c in &chips {
        assert!(c.0 + c.2 as i32 <= right, "pill at x={} w={} exceeds card right edge {}", c.0, c.2, right);
        assert!(c.0 >= group.0, "pill at x={} starts before card left edge {}", c.0, group.0);
    }
}