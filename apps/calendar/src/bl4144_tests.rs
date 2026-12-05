//! BL4144 / BL4300 (ux-audit-apps-2dec.md): the mini calendar's keyboard focus ring: 2 px inset, on the keyboard-focused cell only.
//! Rendered at 900x508 scale 2 in both looks: the same state drawn with the ring and without it differs in the pixels of ONE cell (the selected day after an arrow
//! key), and a pointer press clears it. Before BL4300 every one of the 42 cells was ringed on every frame.

use crate::ui::*;
use chrono::{NaiveDate, NaiveTime};
use sankasi_appui::Fonts;
use sankasi_calendar::Store;
use sankasi_toolkit::focus::KEY_RIGHT;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
}

fn render(ui: &mut CalendarUi, theme: &Theme) -> Vec<u32> {
    let (w, h) = (900u32, 508u32);
    let mut buf = Renderer::new_scaled(w, h, 2);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    let mut fonts = Fonts::default();
    ui.draw(&mut buf, theme, &mut fonts, (w, h));
    buf.pixels().to_vec()
}

#[test]
fn bl4144_the_keyboard_focus_ring_is_on_one_mini_calendar_cell_only() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut ui = CalendarUi::new(Store::new(), day(15), NaiveTime::from_hms_opt(10, 30, 0).unwrap());
        // no key yet: no ring on any cell (a fresh window shows no focus ring)
        assert!(!ui.kbd_focus, "a fresh calendar has no keyboard focus ring");
        let before = render(&mut ui, &theme);
        ui.nav_key(KEY_RIGHT);
        assert!(ui.kbd_focus && ui.selected == day(16), "an arrow key moves the selection and shows the ring");
        let with = render(&mut ui, &theme);
        ui.kbd_focus = false;
        let without = render(&mut ui, &theme);
        assert_eq!(before.len(), with.len());
        let w = 1800usize;
        let diff: Vec<usize> = (0..with.len()).filter(|&i| with[i] != without[i]).collect();
        assert!(diff.len() > 20, "the ring is drawn: {} pixels differ", diff.len());
        // every pixel of the ring lies round the one cell of the selected day (the mini calendar's hit for it): BL4446 (design), the
        // keyboard outline is outside the cell, within FOCUS_OUTLINE_EXTENT of it, and centred on it
        let want = "mini:2026-12-16";
        let cell: Vec<(i32, i32)> = (0..240).flat_map(|y| (0..240).map(move |x| (x, y))).filter(|&(x, y)| ui.hits.at(x, y) == Some(want)).collect();
        assert!(!cell.is_empty(), "the focused cell is in the mini calendar");
        let (cx0, cy0) = (cell.iter().map(|p| p.0).min().unwrap(), cell.iter().map(|p| p.1).min().unwrap());
        let (cx1, cy1) = (cell.iter().map(|p| p.0).max().unwrap(), cell.iter().map(|p| p.1).max().unwrap());
        let e = sankasi_toolkit::focus::FOCUS_OUTLINE_EXTENT as i32;
        let ring: Vec<(i32, i32)> = diff.iter().map(|&i| ((i % w) as i32 / 2, (i / w) as i32 / 2)).collect();
        for &(x, y) in &ring {
            assert!(x >= cx0 - e && x <= cx1 + e && y >= cy0 - e && y <= cy1 + e, "a ring pixel at ({x}, {y}) is round the focused cell only, not any other of the 42");
        }
        let (rx0, rx1) = (ring.iter().map(|p| p.0).min().unwrap(), ring.iter().map(|p| p.0).max().unwrap());
        let (ry0, ry1) = (ring.iter().map(|p| p.1).min().unwrap(), ring.iter().map(|p| p.1).max().unwrap());
        assert!(((rx0 + rx1) - (cx0 + cx1)).abs() <= 2 && ((ry0 + ry1) - (cy0 + cy1)).abs() <= 2, "the ring is centred on the focused cell");
        // a pointer press clears it
        ui.kbd_focus = true;
        ui.click(5, 5);
        assert!(!ui.kbd_focus, "a click ends the keyboard focus ring");
    }
}
