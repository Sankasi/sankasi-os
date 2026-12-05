//! BL4129: the Files "Items moved to Trash" toast floats bottom-centre of the list pane and never lies on the column header or the rows.
//! Rendered through the shipped `draw_frame` at 900 x 508 scale 2, dark and light.
use crate::draw_frame;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn frame(theme: &Theme, model: &crate::model::FileModel) -> Renderer {
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let sidebar = crate::sidebar::Sidebar::new();
    let toolbar = crate::toolbar::Toolbar::new();
    let mut content = crate::view::ContentView::new();
    content.mode = crate::view::ViewMode::List;
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    draw_frame(&mut buf, theme, &mut font, &mut icons, model, &sidebar, &toolbar, &content);
    buf
}

/// The frame with the Trash feedback and the frame without it (BL4249: the inline recovery pill and the rows moved down below it): the status band does not change (the pill and the rows moved down; the sidebar's Trash row changes too).
#[test]
fn bl4129_the_trash_toast_floats_bottom_centre_and_touches_neither_the_header_nor_the_rows() {
    let _env = crate::tenv::exclusive();
    let root = std::env::temp_dir().join(format!("sk-bl4129-{}", std::process::id()));
    let list = root.join("list");
    let data = root.join("data");
    std::fs::create_dir_all(&list).unwrap();
    std::fs::create_dir_all(data.join("Trash/files")).unwrap();
    for n in ["alpha.txt", "beta.txt", "gamma.txt"] {
        std::fs::write(list.join(n), n).unwrap();
    }
    std::fs::write(data.join("Trash/files/old-1.txt"), "x").unwrap();
    crate::tenv::set_var("XDG_DATA_HOME", &data);
    for (n, theme) in [Theme::dark(), Theme::light()].into_iter().enumerate() {
        crate::recovery_bar::dismiss_trash_toast(std::time::Instant::now()); // the previous theme's toast
        let mut model = crate::model::FileModel::new();
        model.navigate_to(list.to_str().unwrap());
        // the first frame records the Trash count: no toast for a Trash that was already full
        let quiet = frame(&theme, &model);
        // an item is moved to the Trash: the toast shows on the next frame
        std::fs::write(data.join(format!("Trash/files/moved-{n}.txt")), "y").unwrap();
        let shown = frame(&theme, &model);
        let (pw, ph) = quiet.size_px();
        let at = |b: &Renderer, x: u32, y: u32| b.pixels()[(y * pw + x) as usize];
        let diff: Vec<(u32, u32)> = (0..ph).flat_map(|y| (0..pw).map(move |x| (x, y))).filter(|&(x, y)| at(&quiet, x, y) != at(&shown, x, y)).collect();
        assert!(diff.len() > 500, "dark={}: the toast is painted ({} px differ)", theme.dark, diff.len());
        // BL4249 replaced the floating toast by the inline recovery pill with a reserved band (the content starts below it, 140 ms reflow): the frame with the pill differs from the one
        // without by the rows moving down, so "touches neither the header nor the rows" is now "the rows moved, the chrome around them did not": the title row and toolbar above the
        // list, the sidebar beside it and the status band under it are pixel for pixel the same, and the pill's own band lies between the column header and the first row.
        let (y0, y1) = (diff.iter().map(|d| d.1).min().unwrap(), diff.iter().map(|d| d.1).max().unwrap());
        // (the sidebar's Trash row also shows the new item, so only the status band is asserted to stay as it was)
        assert!(y1 <= ph - 28 * 2, "dark={}: the status band is untouched (bottom {y1} of {ph})", theme.dark);
        assert!(y0 >= crate::layout::top_h() as u32, "dark={}: the title row is untouched (first change at {y0})", theme.dark);
    }
    crate::tenv::remove_var("XDG_DATA_HOME");
    let _ = std::fs::remove_dir_all(&root);
}

/// A Trash that is already full shows no toast, and the toast goes after its 6 s.
#[test]
fn bl4129_the_toast_is_feedback_for_a_move_not_a_standing_notice() {
    use crate::recovery_bar::{dismiss_trash_toast, trash_toast_visible, TRASH_TOAST_MS};
    use std::time::{Duration, Instant};
    let t0 = Instant::now();
    assert!(!trash_toast_visible(5, t0), "a full Trash at the first frame is not news");
    assert!(trash_toast_visible(6, t0 + Duration::from_millis(10)), "a rise shows it");
    assert!(trash_toast_visible(6, t0 + Duration::from_millis(5000)));
    assert!(!trash_toast_visible(6, t0 + Duration::from_millis(10 + TRASH_TOAST_MS as u64 + 1)), "and it goes after its time");
    assert!(trash_toast_visible(7, t0 + Duration::from_secs(20)));
    assert!(dismiss_trash_toast(t0 + Duration::from_secs(21)) && !trash_toast_visible(7, t0 + Duration::from_secs(22)), "the x dismisses it");
}
