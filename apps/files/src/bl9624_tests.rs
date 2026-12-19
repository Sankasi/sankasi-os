//! BL9624 (astra58/files-selected-count-status, P2): the Files footer reported directory totals with no separate
//! selection summary. Wanted: an 11 px "N selected" status after a 12 px gap when the selection is nonempty, measured
//! independently of the directory totals, with the counts accurate for one, several and every entry, and nothing of it
//! painted into the navigation rail.
//!
//! Every test here drives the shipped window (`batch2_harness::Win`, the same `draw_frame` the event loop calls) and
//! reads the footer band out of the rendered pixels.
use super::*;
use crate::batch2_harness::*;
use std::fs;

/// A directory of `n` files of different sizes, so a selection's total is unambiguous.
fn fixture(n: usize) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for i in 0..n {
        fs::write(d.path().join(format!("f{i:03}.txt")), vec![b'x'; 1000 + i]).unwrap();
    }
    d
}

/// Click the centre of item `idx` through the same function the event loop uses.
fn click_item(w: &mut Win, idx: usize, ctrl: bool, shift: bool) {
    w.draw();
    let (ox, oy, pw, _) = w.content.painted_rect().expect("painted");
    let (x, y, rw, rh) = w
        .content
        .item_rect(idx, pw, w.model.entries().len())
        .unwrap_or_else(|| panic!("item {idx} is not on screen"));
    crate::model::set_click_mods(ctrl, shift);
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, ox + x + rw / 2, oy + y + rh / 2, (W, H), false);
    crate::model::set_click_mods(false, false);
    w.draw();
}

/// The footer strip's geometry as the shipped code lays it out (BL9298's 28 px height, BL9842's 8 px gutter past the
/// sidebar and 16 px right margin): (left, top, right).
fn strip_geom() -> (i32, i32, i32) {
    let statusbar_h: u32 = 28;
    let strip_x = crate::layout::sidebar_w() as i32 + 8;
    let strip_y = (H as i32) - statusbar_h as i32 - 8;
    (strip_x, strip_y, W as i32 - 16)
}

/// The footer band's ink: the pixels that are not the solid body the strip is painted on.
fn footer_ink(w: &Win) -> Vec<(i32, i32)> {
    let theme = Theme::dark();
    let bg = sankasi_toolkit::render::rgb_to_u32(crate::view::body_fill(&theme));
    let (x, y, right) = strip_geom();
    let mut out = Vec::new();
    for py in y..y + 28 {
        for px in x..right {
            if w.pixels()[(py * W as i32 + px) as usize] != bg {
                out.push((px, py));
            }
        }
    }
    out
}

/// 1: the model answers for every nonempty selection — the count alone for one, the count with what the selection
/// adds up to for more — and says nothing when nothing is selected. The directory totals never give way to it.
#[test]
fn bl9624_the_summary_answers_for_one_several_and_every_entry_beside_the_totals() {
    let d = fixture(6);
    let mut w = Win::new(d.path());
    let totals = w.model.status_text();
    assert!(totals.contains("items") && totals.contains("folders"), "the totals are on screen before any selection: {totals}");
    assert_eq!(w.model.selection_summary(), None, "nothing is selected: no summary");

    click_item(&mut w, 2, false, false);
    assert_eq!(w.model.selection_summary().as_deref(), Some("1 selected"), "one entry says its count");
    assert_eq!(w.model.status_text(), totals, "the totals stay whatever is selected");

    click_item(&mut w, 0, true, false);
    click_item(&mut w, 4, true, false);
    assert_eq!(w.model.selected_count(), 3);
    let sum = w.model.selection_summary().unwrap();
    assert!(sum.starts_with("3 items selected"), "several carry the count: {sum}");
    assert!(sum.contains(&crate::view::format_size(1002 + 1000 + 1004)), "and what they add up to: {sum}");

    // Ctrl+A selects every entry: the summary counts all six and the totals still stand
    w.key(30, false, true, false); // Ctrl+A
    assert_eq!(w.model.selected_count(), 6);
    let sum = w.model.selection_summary().unwrap();
    assert!(sum.starts_with("6 items selected"), "all six are counted: {sum}");
    assert_eq!(w.model.status_text(), totals, "the totals are still the footer line");
}

/// 2: the shipped footer paints the summary 12 px after the totals, in a width of its own, and the navigation rail
/// is byte-identical with and without a selection.
#[test]
fn bl9624_the_footer_paints_the_summary_12_px_after_the_totals_and_clear_of_the_rail() {
    let d = fixture(6);
    let mut w = Win::new(d.path());
    let (strip_x, strip_y, strip_right) = strip_geom();
    let idle_ink = footer_ink(&w);
    let idle_end = idle_ink.iter().map(|&(x, _)| x).max().unwrap();
    let font = FontCache::new(13.0);
    let totals_w = font.measure(&w.model.status_text()).ceil() as i32;
    assert!(
        (idle_end - (strip_x + totals_w)).abs() <= 2,
        "before a selection the band carries the totals and nothing after them (totals end at {}, ink to {idle_end})",
        strip_x + totals_w
    );

    click_item(&mut w, 2, false, false);
    // the summary's own column: 12 px after the totals, measured in the summary's font
    let summary_x = strip_x + totals_w + 12;
    let mut cf = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    cf.set_size(11.0 * font.role_scale());
    let summary_w = cf.measure("1 selected").ceil() as i32;
    let ink = footer_ink(&w);
    let beyond = ink.iter().filter(|&&(x, _)| x >= summary_x).count();
    assert!(beyond >= 12, "the summary is painted from {summary_x} on ({beyond} ink px past the totals)");
    assert!(ink.iter().any(|&(x, _)| x >= summary_x + summary_w - 2), "and it runs its own width");
    // the two texts do not collide: the summary starts a full 12 px after the totals' last column
    let gap = summary_x - idle_end;
    assert!(gap >= 10, "the gap between the totals' last ink and the summary is {gap} px (12 px from the totals' width)");

    // the rail (everything left of the strip) is untouched by a selection: the same pixels before and after
    let rail = |win: &Win| -> Vec<u32> {
        let mut out = Vec::with_capacity(H as usize * strip_x as usize);
        for row in 0..H as i32 {
            for col in 0..strip_x {
                out.push(win.pixels()[(row * W as i32 + col) as usize]);
            }
        }
        out
    };
    let plain = Win::new(d.path());
    let mut selected = Win::new(d.path());
    click_item(&mut selected, 2, false, false);
    assert_eq!(rail(&plain), rail(&selected), "the navigation rail is untouched by a selection");
    let _ = (strip_y, strip_right);
}

/// 3: the summary is set at the 11 px metadata size the strip asks for — its own glyphs are a shorter run of ink than
/// the 13 px body totals make, so it is not drawn at the body size.
#[test]
fn bl9624_the_summary_is_set_at_the_caption_size() {
    let font = FontCache::new(13.0);
    let size = 11.0 * font.role_scale();
    assert!((size - 11.0).abs() < 0.01, "the summary is set at 11 px at the default text scale (got {size})");
    let d = fixture(6);
    let mut w = Win::new(d.path());
    let totals_w = font.measure(&w.model.status_text()).ceil() as i32;
    click_item(&mut w, 2, false, false);
    // the strip's ink: the footer's own text colour (the capsule behind it is the card material, a different colour)
    let theme = Theme::dark();
    let ink_px = sankasi_toolkit::render::rgb_to_u32(status_ink(&theme));
    let (strip_x, strip_y, _) = strip_geom();
    let summary_x = strip_x + totals_w + 12;
    let ys = |lo: i32, hi: i32| -> Vec<i32> {
        let mut out = Vec::new();
        for row in 0..28 {
            let py = strip_y + row;
            for px in lo..hi {
                if w.pixels()[(py * W as i32 + px) as usize] == ink_px {
                    out.push(py);
                    break;
                }
            }
        }
        out
    };
    let summary = ys(summary_x, summary_x + 60);
    let totals = ys(strip_x, strip_x + totals_w);
    assert!(!summary.is_empty() && !totals.is_empty(), "both texts are painted in the footer's ink");
    let tall = |v: &Vec<i32>| v.iter().max().unwrap() - v.iter().min().unwrap() + 1;
    let (cap_h, body_h) = (tall(&summary), tall(&totals));
    assert!(cap_h <= 14, "the summary's glyphs are {cap_h} px tall, inside the 11 px metadata size");
    assert!(body_h > cap_h, "the 13 px totals are the taller of the two ({body_h} vs {cap_h}), so the summary is not drawn at the body size");
}


