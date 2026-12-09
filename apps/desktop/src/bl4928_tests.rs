//! BL4928 + BL4949 (ux/desktop-widgets): the desktop widgets — BL4949 keeps them inside
//! the usable display bounds, adds an automatic compact arrangement, drops the clock and
//! calendar widgets (the top bar already shows the time and date) and makes weather a
//! smaller card whose click is the one clear setup action (it opens Weather).

use crate::model::{Button, Desktop, Effect};
use sankasi_ui::theme::Theme;
use std::path::PathBuf;

fn sandbox() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Desktop");
    std::fs::create_dir_all(&dir).unwrap();
    (d, dir)
}

/// BL4949: a fresh desktop ships a small default widget set — weather and battery, no
/// clock and no calendar (the top bar already shows the time and date).
#[test]
fn bl4949_first_boot_ships_the_small_default_widget_set() {
    let (_t, dir) = sandbox();
    let d = Desktop::new(dir, (1280.0, 720.0), None);
    assert_eq!(d.widgets.list.len(), 2, "weather and battery only");
    assert!(d.widgets.list.iter().all(|w| w.kind != crate::widgets::Kind::Weather || w.rows == 1), "weather is a small card");
}

/// BL4928 (BL4949 labels): the desktop's right-click menu offers Edit Widgets — every
/// kind with a check on the ones showing — and choosing one toggles it and persists.
#[test]
fn bl4928_edit_widgets_menu_toggles_and_persists() {
    let (t, dir) = sandbox();
    let save = t.path().join("cfg/layout.json");
    let mut d = Desktop::new(dir, (1280.0, 720.0), Some(save.clone()));
    d.pointer_move(600.0, 400.0);
    d.button(Button::Right, true, 0);
    let m = d.menu.as_ref().unwrap();
    let options = m.items.iter().find(|i| i.label == "Options").expect("Options row");
    let labels: Vec<_> = options.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, vec!["Weather", "Now Playing", "Battery & System", "Quick Notes", "Compact Widgets"]);
    let weather = options.choices.iter().position(|c| c.label == "Weather").unwrap();
    assert!(options.choices[weather].checked, "the default weather card shows checked");
    // click the Options row, then the Weather choice: it is removed
    let row = m.row_rect(m.items.iter().position(|i| i.label == "Options").unwrap()).centre();
    d.pointer_move(row.x as f32, row.y as f32);
    d.button(Button::Left, true, 10);
    d.button(Button::Left, false, 11);
    let m = d.menu.as_ref().unwrap();
    let ch = m.choice_rect(m.items.iter().position(|i| i.label == "Options").unwrap(), weather).centre();
    d.pointer_move(ch.x as f32, ch.y as f32);
    d.button(Button::Left, true, 20);
    d.button(Button::Left, false, 21);
    assert!(!d.widgets.list.iter().any(|w| w.kind == crate::widgets::Kind::Weather));
    // the removal persisted
    let again = Desktop::new(d.dir.clone(), (1280.0, 720.0), Some(save));
    assert!(!again.widgets.list.iter().any(|w| w.kind == crate::widgets::Kind::Weather));
}

/// BL4928: dragging a widget moves it onto the nearest free cells (no other widget there).
#[test]
fn bl4928_widget_drag_snaps_to_free_cells() {
    let (_t, dir) = sandbox();
    let mut d = Desktop::new(dir, (1280.0, 720.0), None);
    // battery is 1x1 at cell (8,1): drag it to the empty (0,0)
    let (bx, by, bw, bh) = crate::widgets::rect_of(&d.widgets, crate::widgets::Kind::Battery).unwrap();
    d.pointer_move(bx + bw / 2.0, by + bh / 2.0);
    d.button(Button::Left, true, 0);
    d.pointer_move(50.0, 70.0);
    d.button(Button::Left, false, 10);
    let (col, row) = d.widgets.list.iter().find(|w| w.kind == crate::widgets::Kind::Battery).map(|w| (w.col, w.row)).unwrap();
    assert!(col <= 1 && row <= 1, "battery snapped near (0,0), got ({col},{row})");
    assert_eq!(d.widgets.at_cell(col, row), Some(crate::widgets::Kind::Battery));
}

/// BL4949: a widget dragged past the display edges stays inside the usable bounds.
#[test]
fn bl4949_widget_drag_is_clamped_into_the_display_bounds() {
    let (_t, dir) = sandbox();
    let mut d = Desktop::new(dir, (1280.0, 720.0), None);
    let (bx, by, bw, bh) = crate::widgets::rect_of(&d.widgets, crate::widgets::Kind::Battery).unwrap();
    d.pointer_move(bx + bw / 2.0, by + bh / 2.0);
    d.button(Button::Left, true, 0);
    // fling it far off the bottom-right corner
    d.pointer_move(5000.0, 5000.0);
    d.button(Button::Left, false, 10);
    let (cols, rows) = d.grid();
    let b = d.widgets.list.iter().find(|w| w.kind == crate::widgets::Kind::Battery).unwrap();
    assert!(b.col + b.cols <= cols && b.row + b.rows <= rows, "battery stayed inside the usable bounds");
}

/// BL4949: the Options row carries a Compact Widgets action — the automatic compact
/// arrangement packs every widget into the top-right of the usable bounds, no overlaps.
#[test]
fn bl4949_compact_widgets_menu_action_packs_top_right() {
    let (_t, dir) = sandbox();
    let mut d = Desktop::new(dir, (1280.0, 720.0), None);
    // scatter: battery to the far bottom-left corner
    d.widgets.move_to(crate::widgets::Kind::Battery, 0, 6, 13, 7);
    d.compact_widgets();
    let (cols, rows) = d.grid();
    for (i, a) in d.widgets.list.iter().enumerate() {
        assert!(a.col + a.cols <= cols && a.row + a.rows <= rows, "{} inside the bounds", a.kind.label());
        for b in d.widgets.list.iter().skip(i + 1) {
            assert!(!(a.col < b.col + b.cols && b.col < a.col + a.cols && a.row < b.row + b.rows && b.row < a.row + a.rows), "{} and {} overlap", a.kind.label(), b.kind.label());
        }
    }
    let rightmost = d.widgets.list.iter().map(|w| w.col + w.cols).max().unwrap();
    assert!(rightmost >= cols - 2, "the compact stack hugs the top-right");
}

/// BL4949: a click (no cell change) on the weather card is the one clear setup action —
/// it opens Weather. A drag that moved the card does not open it.
#[test]
fn bl4949_weather_card_click_opens_weather_setup() {
    let (_t, dir) = sandbox();
    let mut d = Desktop::new(dir, (1280.0, 720.0), None);
    let (wx, wy, ww, wh) = crate::widgets::rect_of(&d.widgets, crate::widgets::Kind::Weather).unwrap();
    d.pointer_move(wx + ww / 2.0, wy + wh / 2.0);
    d.button(Button::Left, true, 0);
    let fx = d.button(Button::Left, false, 10);
    assert!(fx.iter().any(|e| matches!(e, Effect::LaunchApp(app) if app == "sankasi-weather")), "the click opened Weather, got {fx:?}");
    // a real drag to a free cell does not open it
    let (wx, wy, ww, wh) = crate::widgets::rect_of(&d.widgets, crate::widgets::Kind::Weather).unwrap();
    d.pointer_move(wx + ww / 2.0, wy + wh / 2.0);
    d.button(Button::Left, true, 20);
    d.pointer_move(wx - 400.0, wy + 200.0);
    let fx = d.button(Button::Left, false, 30);
    assert!(!fx.iter().any(|e| matches!(e, Effect::LaunchApp(_))), "a moved card does not open Weather");
}

/// BL4928: the widgets render on the desktop canvas — glass panels with ink inside.
#[test]
fn bl4928_widgets_render_glass_panels() {
    let (_t, dir) = sandbox();
    let d = Desktop::new(dir, (900.0, 508.0), None);
    let theme = Theme::dark();
    let mut painter = crate::paint::Painter::new(theme);
    // the canvas covers the whole 900 x 508 output at scale 2; widgets outside it are skipped
    let mut canvas = crate::shell::sheaf_tablet::Canvas::transparent(3600, 2400, 2);
    painter.paint(&d, &mut canvas);
    // each default widget's rect carries opaque glass pixels (the panel fill at 0.62)
    for w in &d.widgets.list {
        let (x, y, ww, wh) = crate::widgets::rect(w);
        let cx = (((x + ww / 2.0) * 2.0) as u32).min(canvas.w - 1);
        let cy = (((y + wh / 2.0) * 2.0) as u32).min(canvas.h - 1);
        let a = canvas.alpha_at(cx, cy);
        assert!(a > 100, "{} renders glass (alpha {a} at {cx},{cy})", w.kind.label());
    }
}

/// BL4949: a saved layout carrying the removed clock and calendar widgets drops them on
/// load and clamps survivors into the display's usable bounds.
#[test]
fn bl4949_saved_clock_calendar_and_out_of_bounds_are_fixed_on_load() {
    let (t, dir) = sandbox();
    let save = t.path().join("cfg/layout.json");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    let (cols, rows) = (13u16, 7u16);
    let saved = serde_json::json!({
        "widgets": [
            {"kind":"clock","col":0,"row":0,"cols":2,"rows":1},
            {"kind":"calendar","col":0,"row":1,"cols":2,"rows":2},
            {"kind":"battery","col":20,"row":0,"cols":1,"rows":1}
        ]
    });
    std::fs::write(&save, saved.to_string()).unwrap();
    let d = Desktop::new(dir, (1280.0, 720.0), Some(save));
    assert!(!d.widgets.list.iter().any(|w| w.kind.label() == "Clock & Date"), "clock dropped");
    assert!(!d.widgets.list.iter().any(|w| w.kind.label() == "Today"), "calendar dropped");
    assert!(d.widgets.list.iter().all(|w| w.col + w.cols <= cols && w.row + w.rows <= rows), "survivors clamped into the bounds");
}
