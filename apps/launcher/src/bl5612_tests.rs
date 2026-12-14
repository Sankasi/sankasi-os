//! BL5612: the launcher's result rows draw real text, not one placeholder block per character. Two result sets whose names have the same
//! length but different letters must paint different pixels in the label area (blocks depend only on the length).
use super::*;

fn frame(name: &str) -> Vec<u32> {
    let theme = Theme::dark();
    let apps = vec![AppEntry { app_id: "bl5612-app".into(), name: name.into(), generic_name: None, icon_png: None, instance_count: 0, update_count: 0 }];
    let mut buf = Renderer::new(400, 500);
    let u = std::collections::HashMap::new();
    draw_frame_with(&mut buf, &theme, &apps, "term", 0, FocusRegion::Results, CategoryFilter::All, &u);
    buf.pixels().to_vec()
}

#[test]
fn bl5612_result_rows_render_real_labels_not_blocks() {
    let (a, b) = (frame("Terminal"), frame("Termzxkj"));
    let w = 400usize;
    // right of the icon placeholders, over the whole card height: only label glyphs can differ
    let differing = (0..500usize).flat_map(|y| (100..300usize).map(move |x| (x, y))).filter(|&(x, y)| a[y * w + x] != b[y * w + x]).count();
    assert!(differing > 30, "different letters must paint different pixels (got {differing}); same-length names painting the same pixels means placeholder blocks");
}
