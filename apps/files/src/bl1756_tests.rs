//! BL1756: the status bar's busy indicator: while a listing loads, a spinner turns beside the word "Loading"; under Reduce motion
//! the spinner is paused (identical frames over one second) and the label stays; with motion on the frames differ.
use super::*;

fn frame_at(reduce: bool, loading: bool, ms: f64) -> Vec<u32> {
    let mut theme = Theme::dark();
    theme.reduce_motion = reduce;
    busy::FORCE.with(|f| f.set(Some((loading, ms))));
    layout::reset_sidebar_w();
    layout::set_unified(false);
    let model = FileModel::new();
    let content = ContentView::new();
    let sidebar = Sidebar::new();
    let toolbar = Toolbar::new();
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let mut frame = Renderer::new_scaled_f(900, 480, 1.0);
    draw_frame(&mut frame, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    busy::FORCE.with(|f| f.set(None));
    frame.pixels().to_vec()
}

#[test]
fn bl1756_files_busy_indicator_pauses_under_reduced_motion_and_keeps_its_label() {
    let times = [0.0, 300.0, 600.0, 1000.0];
    let still: Vec<_> = times.iter().map(|&t| frame_at(true, true, t)).collect();
    assert!(still.windows(2).all(|w| w[0] == w[1]), "Reduce motion: identical frames over one second");
    let moving: Vec<_> = times.iter().map(|&t| frame_at(false, true, t)).collect();
    assert!(moving.windows(2).any(|w| w[0] != w[1]), "motion on: the spinner turns");
    // the paused frame differs from the idle one by the indicator and its label
    let idle = frame_at(true, false, 0.0);
    let w = 900usize;
    let status_y = 480 - 28usize;
    let differing = (status_y..480).flat_map(|y| (0..300).map(move |x| (x, y))).filter(|&(x, y)| still[0][y * w + x] != idle[y * w + x]).count();
    assert!(differing > 60, "the spinner and its label are drawn while loading: {differing} pixels differ from the idle bar");
}
