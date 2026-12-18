//! BL9889 (owner/settings-mac-displays): the Displays pane's footer row — "Advanced…" and "Night Shift…" (the row maps
//! macOS's Night Shift… to our Night Light card) — and what "Advanced…" hides.

use super::*;

/// Draw the Displays pane the way the app does (900x508 at scale 2) and hand back the frame's logs.
fn display_frame(text: &mut Vec<(String, [u8; 3], i32)>) -> SettingsState {
    let mut state = SettingsState::new();
    state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == "Display").expect("Display pane"));
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut fm = FocusManager::new();
    panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    panels::hits::clear();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    text.extend(panels::TEXT_LOG.with(|l| l.borrow().clone()));
    state
}

/// Draw the pane, scroll it to its end (as the visitor does to reach the footer row) and draw it again.
fn display_frame_at_end(text: &mut Vec<(String, [u8; 3], i32)>) -> SettingsState {
    let mut state = display_frame(text);
    state.scroll_by(1_000_000);
    display_frame(text)
}

fn says(text: &[(String, [u8; 3], i32)], word: &str) -> bool {
    text.iter().any(|(s, _, _)| s == word)
}

/// The registered action of a hit at (x, y), if any.
fn act_at(x: i32, y: i32) -> Option<crate::panels::hits::Act> {
    crate::panels::hits::all().into_iter().find(|h| {
        x >= h.x && x < h.x + h.w as i32 && y >= h.y && y < h.y + h.h as i32
    }).map(|h| h.act.clone())
}

/// BL9889: the pane's last row offers macOS's two buttons at its bottom right: "Night Shift…" rightmost, "Advanced…"
/// to its left, both registered as their own actions.
#[test]
fn bl9889_the_footer_row_offers_advanced_and_night_shift() {
    let mut text = Vec::new();
    let state = display_frame_at_end(&mut text);
    if !says(&text, "Advanced\u{2026}") {
        println!("BL9889 DEBUG off={} max={} raw={} tail={:?}", state.scroll_offset(), state.max_scroll(), panels::raw_content_bottom(),
            &text[text.len().saturating_sub(5)..].iter().map(|t| (t.0.clone(), t.2)).collect::<Vec<_>>());
    }
    assert!(says(&text, "Advanced\u{2026}"), "BL9889 FAIL: the footer's Advanced button is not drawn");
    assert!(says(&text, "Night Shift\u{2026}"), "BL9889 FAIL: the footer's Night Shift button is not drawn");
    let hits = crate::panels::hits::all();
    let adv = hits.iter().find(|h| matches!(h.act, crate::panels::hits::Act::DisplayAdvanced)).expect("Advanced hit");
    let ns = hits.iter().find(|h| matches!(h.act, crate::panels::hits::Act::DisplayNightShift)).expect("Night Shift hit");
    assert_eq!(adv.h, ns.h, "BL9889: the two footer buttons are the same height");
    assert_eq!(adv.y, ns.y, "BL9889: the two footer buttons sit on one line");
    assert!(ns.x > adv.x + adv.w as i32, "BL9889: Night Shift stands to the right of Advanced (macOS order)");
    // the row is the pane's last content: below it only the app's own Reset band
    let below = hits.iter().filter(|h| h.y >= ns.y + ns.h as i32).map(|h| format!("{:?}", h.act)).collect::<Vec<_>>();
    assert!(below.iter().all(|a| a.contains("PaneReset")), "BL9889: nothing of the pane's is under the footer row: {below:?}");
}

/// BL9889: "Advanced…" hides the monitor's secondary controls (Identify and, where the display can do it, the variable
/// refresh rate row) and shows them again; while they are hidden none of theirs can be clicked.
#[test]
fn bl9889_advanced_hides_and_shows_the_monitors_secondary_controls() {
    panels::set_display_advanced(false);
    let mut text = Vec::new();
    let mut state = display_frame(&mut text);
    // Identify is on every setup; the variable refresh rate row is a switch only where the display reports it, so it is
    // checked only when the pane drew one.
    let secondary_gone = || {
        !crate::panels::hits::all().iter().any(|h| matches!(h.act, crate::panels::hits::Act::Identify))
            && !crate::panels::hits::all().iter().any(|h| matches!(h.act, crate::panels::hits::Act::VrrOutput(_) | crate::panels::hits::Act::Vrr))
    };
    assert!(says(&text, "Identify"), "BL9889: Identify is drawn while nothing is hidden");
    assert!(!secondary_gone(), "BL9889: the monitor's secondary controls are drawn while nothing is hidden");

    let adv = crate::panels::hits::all().into_iter()
        .find(|h| matches!(h.act, crate::panels::hits::Act::DisplayAdvanced)).expect("Advanced hit");
    state.handle_click(adv.x + adv.w as i32 / 2, adv.y + adv.h as i32 / 2);
    assert!(panels::display_advanced_hidden(), "BL9889: Advanced hid the secondary controls");
    // the pane redraws (each frame clears the hits it registers), then nothing of theirs is left to click
    let _hidden = display_frame(&mut text);
    assert!(secondary_gone(), "BL9889: the monitor's secondary controls are gone while Advanced is on");

    // the button is still there with the controls hidden, and the second press brings them back
    let mut state2 = display_frame(&mut text);
    let adv2 = crate::panels::hits::all().into_iter()
        .find(|h| matches!(h.act, crate::panels::hits::Act::DisplayAdvanced)).expect("Advanced hit again");
    state2.handle_click(adv2.x + adv2.w as i32 / 2, adv2.y + adv2.h as i32 / 2);
    assert!(!panels::display_advanced_hidden(), "BL9889: the second press shows the controls again");
    text.clear();
    let _state3 = display_frame(&mut text);
    assert!(says(&text, "Identify"), "BL9889: Identify is back");
    assert!(!secondary_gone(), "BL9889: the monitor's secondary controls are back");
}

/// BL9889: "Night Shift…" scrolls the pane to the Night Light card: the pane records where the card is and how far below
/// the top of the view it stands, and the click moves the view by exactly that.
#[test]
fn bl9889_night_shift_scrolls_to_the_night_light_card() {
    let mut text = Vec::new();
    let mut state = display_frame(&mut text);
    let card_y = panels::night_light_y();
    let top = panels::display_content_y();
    assert!(card_y > top, "BL9889: the Night Light card is below the top of the pane");
    let delta = panels::display_night_shift_delta();
    assert_eq!(delta, card_y - top, "BL9889: the scroll amount is the card's distance below the view's top");

    let before = state.scroll_offset();
    state.set_max_scroll_for_test(delta + 100);
    let ns = crate::panels::hits::all().into_iter()
        .find(|h| matches!(h.act, crate::panels::hits::Act::DisplayNightShift)).expect("Night Shift hit");
    state.handle_click(ns.x + ns.w as i32 / 2, ns.y + ns.h as i32 / 2);
    assert_eq!(state.scroll_offset(), (before + delta).min(delta + 100), "BL9889: the view moved to the Night Light card");
    assert!(act_at(ns.x + ns.w as i32 / 2, ns.y + ns.h as i32 / 2).is_some(), "BL9889: the button stays registered");
}