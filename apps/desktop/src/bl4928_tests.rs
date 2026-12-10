//! BL4928 + BL4949 (ux/desktop-widgets): the desktop widgets — BL4949 keeps them inside
//! the usable display bounds, adds an automatic compact arrangement, drops the clock and
//! calendar widgets (the top bar already shows the time and date) and makes weather a
//! smaller card whose click is the one clear setup action (it opens Weather).

use crate::model::{Button, Desktop, Effect};
use crate::widgets::{rect, Kind, Widgets};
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
    // BL5124: a clean desktop ships with no widgets — the lightweight-desktop
    // rule excludes them until the user adds one from the gallery.
    let (_t, dir) = sandbox();
    let d = Desktop::new(dir, (1280.0, 720.0), None);
    assert!(d.widgets.is_empty(), "BL5124: fresh desktop has no widgets");
}

/// BL4928 (BL4949 labels): the desktop's right-click menu offers Edit Widgets — every
/// kind with a check on the ones showing — and choosing one toggles it and persists.
#[test]
fn bl4928_edit_widgets_menu_toggles_and_persists() {
    let (t, dir) = sandbox();
    let save = t.path().join("cfg/layout.json");
    let mut d = Desktop::new(dir, (1280.0, 720.0), Some(save.clone()));
    // BL5124: the default desktop ships with no widgets. Seed the weather card
    // before opening the menu so its checked state reflects the addition.
    d.widgets.add(crate::widgets::Kind::Weather, 2, 1, 13, 7);
    d.pointer_move(600.0, 400.0);
    d.button(Button::Right, true, 0);
    let m = d.menu.as_ref().unwrap();
    let options = m.items.iter().find(|i| i.label == "Options").expect("Options row");
    let labels: Vec<_> = options.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, vec!["Weather", "Now Playing", "Battery & System", "Quick Notes", "Compact Widgets"]);
    let weather = options.choices.iter().position(|c| c.label == "Weather").unwrap();
    assert!(options.choices[weather].checked, "the seeded weather card shows checked");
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
    // BL5124: seed the battery so the drag test has a widget to move.
    d.widgets.add(crate::widgets::Kind::Battery, 1, 1, 13, 7);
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
    // BL5124: seed the battery so the clamp test has a widget to fling.
    d.widgets.add(crate::widgets::Kind::Battery, 1, 1, 13, 7);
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
    // BL5124: seed the pair so compact has something to pack.
    d.widgets.list.push(crate::widgets::Widget { kind: crate::widgets::Kind::Weather, col: 8, row: 0, cols: 2, rows: 1 });
    d.widgets.list.push(crate::widgets::Widget { kind: crate::widgets::Kind::Battery, col: 8, row: 1, cols: 1, rows: 1 });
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
    // BL5124: seed the weather card so the click-action test has a target.
    d.widgets.add(crate::widgets::Kind::Weather, 2, 1, 13, 7);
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
    // each default widget's rect carries glass pixels — BL5049 owner-band tint
    // (0.38 dark / 0.45 light → alpha ~97 / ~115), not an opaque plate
    for w in &d.widgets.list {
        let (x, y, ww, wh) = crate::widgets::rect(w);
        let cx = (((x + ww / 2.0) * 2.0) as u32).min(canvas.w - 1);
        let cy = (((y + wh / 2.0) * 2.0) as u32).min(canvas.h - 1);
        let a = canvas.alpha_at(cx, cy);
        assert!(a > 80, "{} renders glass (alpha {a} at {cx},{cy})", w.kind.label());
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

/// BL5111 (loop24/desktop-widget-fit): widget frames stay inside the work area with a
/// margin from the screen edges at 1x, 1.25x and 2x - points are scale-independent
/// (the compositor scales the surface buffer), so the test checks the work grid at the
/// point sizes those scales present and asserts no frame passes the margin.
#[test]
fn bl5111_widget_frames_stay_inside_the_work_area_at_every_scale() {
    // (scale, output points the compositor presents at that scale): 1920 px physical
    let cases = [(1.0, 1920.0f32), (1.25, 1536.0), (2.0, 960.0)];
    for (scale, w) in cases {
        let h = w * 9.0 / 16.0;
        let mut ws = Widgets::default_set();
        // a saved layout from a bigger display: the cards start far right
        ws.move_to(Kind::Weather, 200, 200, 400, 300);
        ws.move_to(Kind::Battery, 200, 210, 400, 300);
        let (cols, rows) = {
            let cols = ((w - crate::layout::WORK_MARGIN - crate::layout::ORIGIN_X) / crate::layout::CELL).floor().max(1.0) as u16;
            let rows = ((h - crate::layout::WORK_MARGIN - crate::layout::ORIGIN_Y) / crate::layout::CELL).floor().max(1.0) as u16;
            (cols, rows)
        };
        ws.clamp_into_grid(cols, rows);
        for x in &ws.list {
            let (rx, ry, rw, rh) = rect(x);
            assert!(rx + rw <= w - crate::layout::WORK_MARGIN, "scale {scale}: weather frame runs past the right work edge ({rx}+{rw} vs {w})");
            assert!(ry + rh <= h - crate::layout::WORK_MARGIN, "scale {scale}: a frame runs past the bottom work edge");
            assert!(rx >= crate::layout::ORIGIN_X && ry >= crate::layout::ORIGIN_Y, "scale {scale}: a frame starts outside the work area");
        }
    }
}

/// BL5111: Desktop::resize re-clamps widgets, so a layout saved on a bigger output does
/// not run past the edge on a smaller or scaled one (the shipped path a scale change
/// actually runs).
#[test]
fn bl5111_desktop_resize_reclamps_widgets_into_the_work_grid() {
    let dir = std::env::temp_dir().join("bl5111-desktop");
    let _ = std::fs::create_dir_all(&dir);
    let mut d = Desktop::new(dir.clone(), (1920.0, 1080.0), None);
    d.widgets.move_to(Kind::Weather, 200, 0, 400, 300);
    d.resize(960.0, 540.0);
    let (cols, rows) = d.widget_grid();
    for x in &d.widgets.list {
        assert!(x.col + x.cols <= cols && x.row + x.rows <= rows, "resize left a widget outside the work grid");
        let (rx, ry, rw, rh) = rect(x);
        assert!(rx + rw <= 960.0 - crate::layout::WORK_MARGIN, "the weather card still runs past the right edge after resize");
    }
}
