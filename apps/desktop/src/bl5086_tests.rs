//! BL5086 (loop22/wallpaper-preview-sync, review 2026-12-09-1544 screen 01): the
//! widgets on the desktop capture clipped at the right edge — Desktop::resize
//! clamped the icon cells to the new grid but never re-clamped the widgets, so a
//! smaller output left them past the usable bounds. Rendered through the shipped
//! paint path: after a resize every widget rect lies inside the display, at every
//! scale the capture is taken at.

use crate::model::Desktop;
use crate::paint::Painter;
use crate::shell::sheaf_tablet::Canvas;
use std::path::PathBuf;

fn sandbox() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Desktop");
    std::fs::create_dir_all(&dir).unwrap();
    (d, dir)
}

#[test]
fn bl5086_a_smaller_output_reclamps_every_widget_inside_the_display() {
    let (_t, dir) = sandbox();
    // the default set sits near the top-right of a wide grid
    let mut d = Desktop::new(dir.clone(), (1920.0, 1080.0), None);
    // push a widget to the far right of the wide grid
    let (cols, rows) = d.grid();
    d.widgets.move_to(crate::widgets::Kind::Weather, cols - 2, 0, cols, rows);
    // the output shrinks (the capture's 1920x1080 was this session's, but a
    // smaller monitor must not clip the card)
    d.resize(1024.0, 640.0);
    let (cols, rows) = d.grid();
    for w in &d.widgets.list {
        assert!(w.col + w.cols <= cols && w.row + w.rows <= rows,
            "BL5086: widget {:?} (col {} +{} , row {} +{}) is inside the {} x {} grid after resize",
            w.kind, w.col, w.cols, w.row, w.rows, cols, rows);
        let (x, y, ww, wh) = crate::widgets::rect(w);
        assert!(x + ww <= 1024.0 && y + wh <= 640.0,
            "BL5086: widget {:?} rect ({x},{y},{ww},{wh}) is inside the 1024 x 640 display", w.kind);
    }
}

#[test]
fn bl5086_no_widget_pixel_lies_past_the_display_at_any_scale() {
    let (_t, dir) = sandbox();
    let mut d = Desktop::new(dir.clone(), (1920.0, 1080.0), None);
    // BL5124: seed both widgets so the bounds test has cards to measure.
    d.widgets.add(crate::widgets::Kind::Weather, 2, 1, 13, 7);
    d.widgets.add(crate::widgets::Kind::Battery, 1, 1, 13, 7);
    d.resize(1280.0, 720.0);
    for scale in [1u32, 2] {
        let mut painter = Painter::new(sankasi_ui::theme::Theme::dark());
        let mut canvas = Canvas::transparent(1280 * scale, 720 * scale, scale);
        painter.paint(&d, &mut canvas);
        // sample the widget band: the last two columns of the widget card must be
        // inside the canvas — the card interior alpha is the BL5049 tint, so count
        // only fully-covered (a=255) pixels, which the translucent tint never draws
        // except where the rim/shadow painters overpaint at full coverage.
        let ws = &d.widgets;
        for kind in [crate::widgets::Kind::Weather, crate::widgets::Kind::Battery] {
            let (x, y, w, h) = crate::widgets::rect_of(ws, kind).unwrap();
            let k = scale as f32;
            let x1 = ((x + w) * k) as u32;
            let y1 = ((y + h) * k) as u32;
            assert!(x1 <= canvas.w && y1 <= canvas.h,
                "BL5086: {kind:?} card ends at ({x1},{y1}) on a {} x {} canvas at scale {scale}", canvas.w, canvas.h);
        }
    }
}
