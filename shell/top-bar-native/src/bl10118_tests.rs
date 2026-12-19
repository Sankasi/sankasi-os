//! BL10118 (design review 18 Dec 9:15 PM on the Zenbook, loop 215: "there is no logout button" and "no restart as well"): the
//! launcher footer's Power button opens the Apple menu's five session actions — Sleep, Restart…, Shut Down…, Lock Screen,
//! Log Out \<name\>… — instead of BL10051's three (Restart, Shut Down, Log Out) with Lock and Sleep acting at once. Every row
//! asks first on the system dialog; the compositor runs the three that end the session through logind for this session.
//!
//! Pinned here: the rows, in Apple's order and with the footer menu's own words; that they are the account menu's actions
//! (BL4398's one model, so the two menus cannot disagree); the card's geometry (BL10051's card, taller, the group gaps above
//! Restart and Log Out); the drawn pixels (the selection is the one filled row, Shut Down the one danger row); and that the
//! rows ask on the system dialog rather than running, and run through logind only once confirmed.
#![allow(dead_code)]

use super::*;
use crate::launcher_grid as lg;
use crate::state::HubConfirmAction as A;

const PW: f32 = 584.0;
/// A grid part tall enough for the menu to sit entirely above the power row.
const BODY: f32 = 320.0;
const NAME: &str = "Jane Goldberg";

fn render_menu(theme: &sankasi_ui::theme::Theme, name: &str, selected: Option<usize>, scale: f32) -> Pixmap {
    let h = BODY + lg::POWER_ROW_H;
    let mut pm = Pixmap::new((PW * scale) as u32, (h * scale) as u32).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    text.glass_shadow = false;
    draw_launcher_session_menu(&mut pm, &mut text, theme, PW, BODY, name, selected, scale);
    pm
}

/// The rows, in Apple's order: the footer's own words (Sleep, Lock Screen) on the account menu's actions.
#[test]
fn bl10118_the_footer_offers_the_apple_menus_five_session_actions() {
    let rows: Vec<_> = (0..lg::POWER_MENU_ROWS.len()).map(|i| lg::power_menu_entry(i)).collect();
    let actions: Vec<_> = rows.iter().map(|&(_, a)| a).collect();
    assert_eq!(
        actions,
        vec![A::Suspend, A::Restart, A::PowerOff, A::Lock, A::LogOut],
        "Sleep, Restart…, Shut Down…, Lock Screen, Log Out"
    );
    let labels: Vec<_> = rows.iter().map(|&(l, _)| l).collect();
    assert_eq!(labels, ["Sleep", "Restart…", "Shut Down…", "Lock Screen", "Log Out"]);
    // the three that were missing from BL10051's menu are there
    for a in [A::LogOut, A::Restart, A::Lock] {
        assert!(actions.contains(&a), "{a:?} is on offer");
    }
    // and a row past the last is the last, never a panic
    assert_eq!(lg::power_menu_entry(99).1, A::LogOut);
}

/// BL4398's one model: every footer row is an action of the account menu, with the account menu's glyph, and Shut Down alone
/// is danger.
#[test]
fn bl10118_the_rows_are_the_account_menus_actions_with_its_glyphs() {
    for &(_, action) in lg::POWER_MENU_ROWS.iter() {
        let entry = crate::popover_data::SESSION_ACTIONS
            .entries
            .iter()
            .find(|e| e.action == action)
            .unwrap_or_else(|| panic!("{action:?} is not a session action of the account menu"));
        assert_eq!(lg::power_menu_row_icon(action), entry.icon, "{}'s glyph", entry.label);
        assert_eq!(lg::power_menu_row_danger(action), action == A::PowerOff, "{} is danger", entry.label);
        assert!(entry.confirm, "{} asks first in the account menu too", entry.label);
    }
}

/// The card: BL10051's (same width, right-aligned with the power row, opening upward from it, inside the grid's padding),
/// taller by the two extra rows and the group gaps; its rows inside it, in order, with the group gaps above Restart and
/// Log Out; and drawn (the card's glass is ink where the grid was), in both looks at 1x and 2x.
#[test]
fn bl10118_the_card_is_bl10051s_taller_with_the_group_gaps() {
    let n = lg::POWER_MENU_ROWS.len();
    let gaps = (0..n).filter(|&i| lg::power_menu_group_gap_before(i)).count();
    assert_eq!(gaps, 2, "a gap above Restart and one above Log Out");
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let (x, y, w, h) = lg::power_menu_rect_bl10118(PW, BODY);
            let (rx, _, rw, _) = lg::power_row_rect(PW, BODY);
            assert!((x + w - (rx + rw)).abs() < 0.01, "right-aligned with the power row");
            assert!(x >= lg::PAD - 0.01, "inside the grid's left padding: {x}");
            assert_eq!(w, lg::POWER_MENU_W, "BL10051's card width");
            assert!((y + h - (BODY - lg::POWER_MENU_GAP)).abs() < 0.01, "POWER_MENU_GAP above the power row");
            assert!(y >= 0.0, "the card stays inside the popup: y {y}");
            assert!(
                (h - (lg::POWER_MENU_PAD * 2.0 + n as f32 * lg::POWER_MENU_ITEM_H + gaps as f32 * lg::POWER_MENU_GROUP_GAP)).abs() < 0.01,
                "height {h}"
            );
            // BL10051's three-row card would not fit the five rows: the two extra rows and the gaps are taller than its card
            assert!(h > lg::POWER_MENU_PAD * 2.0 + 3.0 * lg::POWER_MENU_ITEM_H);
            // the card's padding is the space above its first row; each later row follows the previous one by the row
            // pitch, plus the group gap above a row that opens a group
            let pitch = lg::POWER_MENU_ITEM_H;
            let (_, cy, _, _) = lg::power_menu_rect_bl10118(PW, BODY);
            for i in 0..n {
                let (ix, iy, iw, ih) = lg::power_menu_item_rect_bl10118(PW, BODY, i);
                assert!(ix >= x && ix + iw <= x + w && iy >= y && iy + ih <= y + h, "row {i} inside the card");
                assert_eq!(ih, lg::POWER_MENU_ITEM_H);
                let gaps_before = (0..=i).filter(|&k| lg::power_menu_group_gap_before(k)).count() as f32;
                let want = lg::POWER_MENU_PAD + i as f32 * pitch + gaps_before * lg::POWER_MENU_GROUP_GAP;
                let got = iy - cy;
                assert!((got - want).abs() < 0.01, "row {i} sits {got} px below the card's top, expected {want}");
            }

            let pm = render_menu(&theme, NAME, None, scale);
            let p = pm.pixel(((x + w / 2.0) * scale) as u32, ((y + h / 2.0) * scale) as u32).unwrap();
            assert!(p.alpha() > 8, "the card is painted at its centre: {p:?}");
        }
    }
}

/// The keyboard selection is the one filled row: measured against the menu opened with no selection, the selected row's
/// pixels change and the others do not.
#[test]
fn bl10118_the_selection_is_the_one_filled_row() {
    let theme = sankasi_ui::theme::Theme::dark();
    let plain = render_menu(&theme, NAME, None, 1.0);
    for sel in 0..lg::POWER_MENU_ROWS.len() {
        let pm = render_menu(&theme, NAME, Some(sel), 1.0);
        let mut changed = vec![0usize; lg::POWER_MENU_ROWS.len()];
        for i in 0..lg::POWER_MENU_ROWS.len() {
            let (x, y, w, h) = lg::power_menu_item_rect_bl10118(PW, BODY, i);
            for py in (y + 1.0) as u32..(y + h - 1.0) as u32 {
                for px in (x + 1.0) as u32..(x + w - 1.0) as u32 {
                    if pm.pixel(px, py).unwrap() != plain.pixel(px, py).unwrap() {
                        changed[i] += 1;
                    }
                }
            }
        }
        assert!(changed[sel] > 20, "selection {sel} paints its row: {changed:?}");
        for (other, c) in changed.iter().enumerate() {
            if other != sel {
                assert_eq!(*c, 0, "selection {sel} leaves row {other} bare: {changed:?}");
            }
        }
    }
}

/// Shut Down is the one row in the danger colour; the other four are in the ordinary text ink.
#[test]
fn bl10118_shut_down_is_the_one_danger_row() {
    let theme = sankasi_ui::theme::Theme::dark();
    let fg = theme.token("text_primary").unwrap_or(theme.fg);
    let danger = theme.token("danger").unwrap_or(theme.danger);
    let pm = render_menu(&theme, NAME, None, 1.0);
    // the danger token and the text ink differ enough to tell apart at the glyph: sample the glyph column of each row
    let ink_of = |i: usize| -> [u8; 3] {
        let (x, y, _, h) = lg::power_menu_item_rect_bl10118(PW, BODY, i);
        // the glyph sits at ix + 16, on the row's middle line
        let (gx, gy) = ((x + 16.0) as u32, (y + h / 2.0) as u32);
        // the darkest-opaque pixel in the glyph's box: whichever of the two inks the glyph is drawn in
        let mut best = [255u8; 3];
        let mut best_lum = u32::MAX;
        for py in (gy.saturating_sub(8))..(gy + 8).min(pm.height()) {
            for px in gx.saturating_sub(8)..(gx + 8).min(pm.width()) {
                let p = pm.pixel(px, py).unwrap();
                if p.alpha() < 200 {
                    continue;
                }
                let lum = p.red() as u32 + p.green() as u32 + p.blue() as u32;
                if lum < best_lum {
                    best_lum = lum;
                    best = [p.red(), p.green(), p.blue()];
                }
            }
        }
        best
    };
    let dist = |a: [u8; 3], b: [u8; 3]| (a[0] as i32 - b[0] as i32).abs() + (a[1] as i32 - b[1] as i32).abs() + (a[2] as i32 - b[2] as i32).abs();
    let off = (0..lg::POWER_MENU_ROWS.len()).filter(|&i| !lg::power_menu_row_danger(lg::power_menu_entry(i).1));
    for i in off {
        let ink = ink_of(i);
        assert!(dist(ink, danger) > dist(ink, fg), "row {i} ({}) is not in the danger colour: {ink:?}", lg::power_menu_entry(i).0);
    }
    let shut = (0..lg::POWER_MENU_ROWS.len()).find(|&i| lg::power_menu_row_danger(lg::power_menu_entry(i).1)).unwrap();
    let ink = ink_of(shut);
    assert!(dist(ink, danger) < dist(ink, fg), "Shut Down is in the danger colour: {ink:?}");
}

/// Each row asks first: the shipped handler's chosen row goes to `ask_confirm` (the system dialog, BL733), which requests
/// `confirm-session <word>` — and the bar itself makes no logind call for it (BL733). The same holds for the searching
/// variant's keyboard path.
#[test]
fn bl10118_every_row_asks_on_the_system_dialog_before_anything_runs() {
    let src = include_str!("state.rs");
    let pointer = &src[src.find("launcher: session menu -> {label}").unwrap()..];
    let pointer = &pointer[..pointer.find("}\n                    }\n                    // BL9855").unwrap()];
    assert!(pointer.contains("state.ask_confirm(action);"), "the clicked row asks first");
    assert!(!pointer.contains("action.run()") && !pointer.contains("run_confirmed_session"), "the clicked row runs nothing");
    let keys = &src[src.find("launcher: session menu (keyboard)").unwrap()..];
    let keys = &keys[..keys.find("_ => {}").unwrap()];
    assert!(keys.contains("state.ask_confirm(action);"), "the keyboard-picked row asks first");
    // ask_confirm itself requests the system dialog first (BL733) and the word is the action's own
    for &(_, action) in lg::POWER_MENU_ROWS.iter() {
        let _ = crate::dbus::take_recorded_commands();
        assert!(crate::dbus::request_system_confirm(action.word()).is_ok());
        assert_eq!(
            crate::dbus::take_recorded_commands(),
            vec![("launch.sock".to_string(), vec!["confirm-session".to_string(), action.word().to_string()])],
            "{action:?}: one request to the system dialog, no logind call"
        );
    }
}

/// The compositor end: the three that end the session are the logind calls the row names, and only after the dialog confirmed.
#[test]
fn bl10118_the_three_that_end_the_session_run_through_logind_once_confirmed() {
    let comp = include_str!("../../../compositor/src/main.rs");
    let run = &comp[comp.find("for a in state.consent.take_confirmed_sessions()").unwrap()..];
    let run = &run[..run.find("S::Suspend =>").unwrap()];
    assert!(run.contains("PowerAction::PowerOff"), "Shut Down -> logind PowerOff");
    assert!(run.contains("PowerAction::Reboot"), "Restart -> logind Reboot");
    assert!(run.contains("PowerAction::Logout"), "Log Out -> logind Logout (TerminateSession)");
    // and the bar's confirmed path is logind's own call (BL726, pinned there): nothing the footer adds
    let st = include_str!("state.rs");
    for (a, call) in [
        (A::Restart, "Self::Restart => crate::dbus::power_reboot()"),
        (A::PowerOff, "Self::PowerOff => crate::dbus::power_off()"),
        (A::LogOut, "Self::LogOut => crate::dbus::log_out()"),
        (A::Suspend, "Self::Suspend => crate::dbus::power_suspend()"),
    ] {
        let _ = a;
        assert!(st.contains(call), "{call}");
    }
}

/// While a query is typed the footer is the search capsule's: Power opens the menu in the grid's place, over the capsule,
/// and the grid's part is scrolled by the menu's height so the menu fits the popup.
#[test]
fn bl10118_under_a_query_the_menu_takes_the_capsules_place() {
    let st = include_str!("state.rs");
    let open = &st[st.find("if state.launcher_searching() {").unwrap()..];
    let open = &open[..open.find("} else {\n                                    // BL10051").unwrap()];
    assert!(open.contains("state.launcher_session_menu = Some(0);"), "Power under a query opens the session menu");
    assert!(open.contains("state.sync_launcher_escape_flag();"), "Escape closes the menu before the popup");
    // the searching variant is measured against the popup's own width and the footer row's height
    let pw = include_str!("popup.rs");
    let dims = &pw[pw.find("pub fn launcher_session_menu_dims").unwrap()..];
    let dims = &dims[..dims.find("pub fn popup_dims").unwrap()];
    assert!(dims.contains("popup_dims(PopupKind::Launcher)"), "the popup's own width");
    assert!(dims.contains("self.launcher_power_h()"), "the footer row's height");
    assert!(dims.contains("self.launcher_session_menu_h()"), "at least the menu's height");
    // the grid is scrolled by the same figure the menu is laid out in
    let dr = include_str!("draw.rs");
    let grid = &dr[dr.find("let grid_h = if state.launcher_session_menu.is_some()").unwrap()..];
    let grid = &grid[..grid.find(";\n").unwrap()];
    assert!(grid.contains("state.launcher_session_menu_h()"), "the grid's part is scrolled by the menu's height");
    assert!(dr.contains("state.launcher_scroller.follow(follow, grid_h as f32, shown, now);"), "and scrolled with it");
}

/// Writes the open menu at scale 2 to `BL10118_OUT`/session-menu.png, to look at.
#[test]
#[ignore = "writes a picture"]
fn bl10118_preview() {
    let Ok(dir) = std::env::var("BL10118_OUT") else { return };
    let theme = sankasi_ui::theme::Theme::dark();
    let mut pm = Pixmap::new(((PW + 40.0) * 2.0) as u32, ((BODY + lg::POWER_ROW_H + 20.0) * 2.0) as u32).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    text.glass_shadow = false;
    draw_launcher_power_row(&mut pm, &mut text, &theme, false, NAME, "jane", PW, BODY, 2.0);
    draw_launcher_session_menu(&mut pm, &mut text, &theme, PW, BODY, NAME, Some(1), 2.0);
    pm.save_png(format!("{dir}/session-menu.png")).unwrap();
}
