//! BL10051 (design review 17 Dec 4:00 PM: the launcher footer's actions "like the macOS Apple menu / Control Center quality"): the
//! footer's Power button opens a power menu of the three session actions instead of shutting down on one press. Measured on
//! the pixels the menu is drawn to, and on the model it is drawn from.
use super::*;
use crate::launcher_grid as lg;

const PW: f32 = 584.0;
/// A grid part tall enough for the menu to sit entirely above the power row.
const BODY: f32 = 320.0;

fn render_menu(theme: &sankasi_ui::theme::Theme, name: &str, selected: Option<usize>, scale: f32) -> Pixmap {
    let h = BODY + lg::POWER_ROW_H;
    let mut pm = Pixmap::new((PW * scale) as u32, (h * scale) as u32).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    text.glass_shadow = false;
    draw_launcher_power_menu(&mut pm, &mut text, theme, PW, BODY, name, selected, scale);
    pm
}

/// BL10051: the menu lists exactly the three session actions macOS puts there, in macOS's order, and Shut Down is the one
/// destructive row (BL4398 reserves the danger colour for it).
#[test]
fn bl10051_the_power_menu_lists_the_three_session_actions() {
    let actions: Vec<_> = lg::POWER_MENU_ACTIONS.iter().copied().collect();
    assert_eq!(
        actions,
        vec![
            crate::state::HubConfirmAction::Restart,
            crate::state::HubConfirmAction::PowerOff,
            crate::state::HubConfirmAction::LogOut
        ],
        "Restart, Shut Down, Log Out"
    );
    // the words come from BL4398's session model, so this menu cannot disagree with the user menu's
    for (i, action) in actions.iter().enumerate() {
        let entry = crate::popover_data::SESSION_ACTIONS
            .entries
            .iter()
            .find(|e| e.action == *action)
            .unwrap_or_else(|| panic!("{} is not a session action", action.label()));
        let label = lg::power_menu_label(i, "");
        assert!(label.starts_with(entry.label), "{label} does not lead with the session model's {:?}", entry.label);
        assert!(label.ends_with('\u{2026}'), "{label} says it asks first");
        assert_eq!(lg::power_menu_icon(i), entry.icon, "row {i} draws the model's glyph");
        assert_eq!(lg::power_menu_danger(i), *action == crate::state::HubConfirmAction::PowerOff, "only Shut Down is danger");
    }
    // the account is named, as macOS names it
    assert_eq!(lg::power_menu_label(2, "Jane Goldberg"), "Log Out Jane Goldberg\u{2026}");
    assert_eq!(lg::power_menu_label(2, "  "), "Log Out\u{2026}", "no account, no trailing space");
    // and a row past the last is the last, never a panic
    assert_eq!(lg::power_menu_action(99), crate::state::HubConfirmAction::LogOut);
}

/// BL10051: the menu opens upward from the power row, right-aligned with it and inside the grid's own side padding, and its
/// rows are the rows a click is matched against.
#[test]
fn bl10051_the_menu_sits_above_the_power_row_inside_the_grid() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let (x, y, w, h) = lg::power_menu_rect(PW, BODY);
            let (rx, _, rw, rh) = lg::power_row_rect(PW, BODY);
            assert!((x + w - (rx + rw)).abs() < 0.01, "right-aligned with the power row: {x}+{w} against {}", rx + rw);
            assert!(x >= lg::PAD - 0.01, "inside the grid's left padding: {x}");
            assert!((y + h - (BODY - lg::POWER_MENU_GAP)).abs() < 0.01, "POWER_MENU_GAP above the row: {} against {}", y + h, BODY - lg::POWER_MENU_GAP);
            assert!(y >= 0.0, "the card stays inside the popup: y {y}");
            // BL10118 made the card its five rows tall; power_menu_h() is the one figure, and the card still holds
            // BL10051's three rows plus room to grow (pinned exactly by bl10118_the_card_is_bl10051s_taller_with_the_group_gaps)
            assert!(h >= lg::POWER_MENU_PAD * 2.0 + 3.0 * lg::POWER_MENU_ITEM_H);
            // every row is inside the card, and the rows do not overlap
            let mut prev_bottom = y;
            for i in 0..lg::POWER_MENU_ACTIONS.len() {
                let (ix, iy, iw, ih) = lg::power_menu_item_rect(PW, BODY, i);
                assert!(ix >= x && ix + iw <= x + w && iy >= y && iy + ih <= y + h, "row {i} {ix},{iy},{iw},{ih} inside {x},{y},{w},{h}");
                assert!(iy >= prev_bottom, "row {i} starts at {iy}, the row above ends at {prev_bottom}");
                prev_bottom = iy + ih;
            }
            // and it is drawn: the card's own glass is ink where the grid was
            let pm = render_menu(&theme, "Jane", None, scale);
            let (cx, cy) = ((x + w / 2.0) * scale, (y + h / 2.0) * scale);
            let p = pm.pixel(cx as u32, cy as u32).unwrap();
            assert!(p.alpha() > 8, "the card is painted at its centre: {p:?}");
        }
    }
}

/// BL10051: the keyboard selection is the one filled row. Measured against the same menu opened with no selection: the fill
/// is the only thing that differs, so the selected row is the one whose pixels changed, and by a wide margin.
#[test]
fn bl10051_the_selection_is_the_one_filled_row() {
    let theme = sankasi_ui::theme::Theme::dark();
    let plain = render_menu(&theme, "Jane", None, 1.0);
    for sel in 0..lg::POWER_MENU_ACTIONS.len() {
        let pm = render_menu(&theme, "Jane", Some(sel), 1.0);
        let mut changed = [0usize; lg::POWER_MENU_ACTIONS.len()];
        for (i, _) in lg::POWER_MENU_ACTIONS.iter().enumerate() {
            let (x, y, w, h) = lg::power_menu_item_rect(PW, BODY, i);
            for py in (y + 1.0) as u32..(y + h - 1.0) as u32 {
                for px in (x + 1.0) as u32..(x + w - 1.0) as u32 {
                    if pm.pixel(px, py).unwrap() != plain.pixel(px, py).unwrap() {
                        changed[i] += 1;
                    }
                }
            }
        }
        assert!(changed[sel] > 20, "selection {sel} paints its row: {changed:?}");
        for other in 0..lg::POWER_MENU_ACTIONS.len().min(3) {
            if other != sel {
                assert_eq!(changed[other], 0, "selection {sel} leaves the other rows bare: {changed:?}");
            }
        }
    }
}

/// BL10051: with no selection (a pointer-driven opening) no row is filled, so the menu never looks like a dialog by accident.
#[test]
fn bl10051_an_open_menu_with_no_selection_fills_no_row() {
    let theme = sankasi_ui::theme::Theme::dark();
    let pm_none = render_menu(&theme, "Jane", None, 1.0);
    let pm_sel = render_menu(&theme, "Jane", Some(0), 1.0);
    let (x, y, w, h) = lg::power_menu_item_rect(PW, BODY, 0);
    let mut differs = 0usize;
    for py in (y + 2.0) as u32..(y + h - 2.0) as u32 {
        for px in (x + 2.0) as u32..(x + w - 2.0) as u32 {
            if pm_none.pixel(px, py).unwrap() != pm_sel.pixel(px, py).unwrap() {
                differs += 1;
            }
        }
    }
    assert!(differs > 20, "the selected row is painted differently: {differs} px");
}

/// Writes the open menu at scale 2 to `BL10051_OUT`/power-menu.png, to look at.
#[test]
#[ignore = "writes a picture"]
fn bl10051_preview() {
    let Ok(dir) = std::env::var("BL10051_OUT") else { return };
    let theme = sankasi_ui::theme::Theme::dark();
    let mut pm = Pixmap::new(((PW + 40.0) * 2.0) as u32, ((BODY + lg::POWER_ROW_H + 20.0) * 2.0) as u32).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    text.glass_shadow = false;
    draw_launcher_power_row(&mut pm, &mut text, &theme, false, "Jane Goldberg", "jane", PW, BODY, 2.0);
    draw_launcher_power_menu(&mut pm, &mut text, &theme, PW, BODY, "Jane Goldberg", Some(1), 2.0);
    pm.save_png(format!("{dir}/power-menu.png")).unwrap();
}
