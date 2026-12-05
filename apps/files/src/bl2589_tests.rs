//! BL2589 (files/overview, P0): the Files Overview draws one empty state per section, each inside its own bounds: "Continue your work"
//! holds the Frequent folders composition, "RECENT FILES" its own below it, no two blocks intersect, no label or button appears twice
//! (the 2026-11-29-0515 capture drew them on top of each other, with the Browse files button twice and the label off to the side).
use crate::controls::{self, Act};
use crate::home::{self, PATH};
use std::fs;

fn sandbox() -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    fs::create_dir_all(&home).unwrap();
    crate::tenv::set_var("HOME", &home);
    crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", d.path().join("data"));
    fs::create_dir_all(d.path().join("cfg")).unwrap();
    fs::create_dir_all(d.path().join("data")).unwrap();
    crate::advanced::set(false);
    (d, home)
}

fn inside(r: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    r.0 >= b.0 && r.1 >= b.1 && r.0 + r.2 <= b.0 + b.2 && r.1 + r.3 <= b.1 + b.3
}

fn intersects(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// The overview drawn empty at `w` x `h`: the frame, and the registered controls.
fn empty_overview(w: u32, h: u32) -> (sankasi_toolkit::render::Renderer, Vec<(Act, (i32, i32, i32, i32))>) {
    let mut view = crate::view::ContentView::new();
    view.home = home::HomeState::default();
    controls::clear();
    let theme = sankasi_ui::theme::Theme::dark();
    let mut f = sankasi_toolkit::render::Renderer::new_scaled_f(w, h, 1.0);
    f.clear(theme.bg);
    view.draw(&mut f, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 0, w, h, &[], "", PATH, None, None);
    let hits = controls::all().into_iter().map(|c| (c.act, (c.x, c.y, c.w, c.h))).collect();
    (f, hits)
}

/// Ink (pixels that are not the background) inside `r`, as a bounding box.
fn ink_box(f: &sankasi_toolkit::render::Renderer, r: (i32, i32, i32, i32), bg: u32) -> Option<(i32, i32, i32, i32)> {
    let (pw, ph) = f.size_px();
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in r.1.max(0)..(r.1 + r.3).min(ph as i32) {
        for x in r.0.max(0)..(r.0 + r.2).min(pw as i32) {
            if f.pixels()[(y as u32 * pw + x as u32) as usize] != bg {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x1 >= x0).then_some((x0, y0, x1 - x0 + 1, y1 - y0 + 1))
}

#[test]
fn bl2589_the_two_empty_states_have_their_own_bounds_and_no_label_appears_twice() {
    let (_d, _home) = sandbox();
    for (w, h) in [(1920u32, 1080u32), (1200, 760)] {
        let (frame, hits) = empty_overview(w, h);
        let content_w = w as i32 - 232;
        let l = home::layout(content_w.min(w as i32), 0);
        let blocks = home::empty_blocks(&l, 0);
        // blocks are relative to the content origin: find it from the Frequent button, which is centred in its block
        let freq_btn = hits.iter().find(|(a, _)| *a == Act::EmptyStateAction(false)).expect("the Frequent folders action is drawn").1;
        let rec_btn = hits.iter().find(|(a, _)| *a == Act::EmptyStateAction(true)).expect("the Recent files action is drawn").1;
        let oy = freq_btn.1 - (l.continue_y + 8 + 24 + 4 + 48 + 52); // block 0 top = continue_y + heading line + 8; button at +4+48+52
        let oy = oy; // content origin y
        let b0 = (0, oy + blocks[0].1, i32::MAX / 4, blocks[0].3);
        let b1 = (0, oy + blocks[1].1, i32::MAX / 4, blocks[1].3);
        assert!(!intersects(b0, b1), "BL2589: the two empty-state blocks do not intersect ({b0:?} / {b1:?}) at {w}x{h}");
        assert!(inside(freq_btn, (freq_btn.0 - 1, b0.1, freq_btn.2 + 2, b0.3)), "the Frequent action is inside its block");
        assert!(freq_btn.1 + freq_btn.3 <= b0.1 + b0.3, "the Frequent block holds its button: {freq_btn:?} in {b0:?}");
        assert!(rec_btn.1 >= b1.1 && rec_btn.1 + rec_btn.3 <= b1.1 + b1.3, "the Recent block holds its button: {rec_btn:?} in {b1:?}");
        assert!(rec_btn.1 >= b0.1 + b0.3, "the Recent files action is below the whole Frequent block");

        // each label sits in its own section: "Continue your work" above the first block, "RECENT FILES" between the blocks and above the second
        let recent_label_y = oy + l.recent_y;
        assert!(recent_label_y >= b0.1 + b0.3 && recent_label_y + 24 <= b1.1, "RECENT FILES sits between the blocks, above its own content");
        assert!(oy + l.continue_y + 24 <= b0.1, "Continue your work sits above the first block");

        // rendered frame: the ink of the two blocks is disjoint and inside the blocks (nothing of one spills into the other)
        let bg = frame.pixels()[(5 * frame.size_px().0 + frame.size_px().0 - 5) as usize];
        let wide = |b: (i32, i32, i32, i32)| (232, b.1, content_w, b.3);
        let ink0 = ink_box(&frame, wide(b0), bg).expect("the Frequent block has ink");
        let ink1 = ink_box(&frame, wide(b1), bg).expect("the Recent block has ink");
        assert!(!intersects(ink0, ink1), "BL2589: the drawn blocks do not intersect: {ink0:?} / {ink1:?} at {w}x{h}");
        assert!(ink0.1 + ink0.3 <= b0.1 + b0.3 && ink1.1 >= b1.1, "ink stays in its own block");
    }
    // no label or button appears twice
    let mut all: Vec<&str> = home::EMPTY_FREQUENT.iter().chain(home::EMPTY_RECENT.iter()).copied().collect();
    all.sort();
    let n = all.len();
    all.dedup();
    assert_eq!(all.len(), n, "BL2589: no empty-state text is used twice (Browse files was drawn twice)");
}
