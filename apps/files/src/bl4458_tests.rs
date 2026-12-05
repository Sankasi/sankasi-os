//! BL4458 (design core review, Files at a tiled width: "Restore your last tab?" ran behind Restore and the toolbar was crowded): at every width a Files window can
//! have, the restoration offer and every toolbar action stay fully visible with no overlap.

use crate::banner::{session_layout, session_pill};
use crate::toolbar::layout;
use sankasi_toolkit::text::FontCache;

const WIDTHS: [u32; 12] = [240, 320, 400, 480, 560, 683, 820, 960, 1100, 1280, 1536, 1920];

#[test]
fn bl4458_the_session_offer_fits_its_band_with_no_overlap_at_every_width() {
    let mut font = FontCache::new(13.0);
    for w in WIDTHS {
        let l = session_layout(&mut font, 0, 0, w);
        let (px, _, pw, _) = l.pill;
        let (band_x0, band_x1) = (8, w as i32 - 8);
        assert!(px >= band_x0 && px + pw as i32 <= band_x1, "{w}: the pill {px}+{pw} is inside the band");
        // the parts, left to right, each inside the pill and clear of the one before
        let mut parts: Vec<(&str, i32, i32)> = Vec::new();
        if let Some((qx, q)) = &l.question {
            parts.push(("question", *qx, *qx + font.measure(q).ceil() as i32));
        }
        parts.push(("Restore", l.restore.0, l.restore.0 + l.restore.1 as i32));
        if let Some((ex, ew, label)) = &l.every {
            assert!(font.measure(label).ceil() as u32 + 28 <= *ew, "{w}: {label:?} fits its button");
            parts.push(("every time", *ex, *ex + *ew as i32));
        }
        parts.push(("close", l.close.0, l.close.0 + l.close.1 as i32));
        let mut edge = px;
        for (name, x0, x1) in &parts {
            assert!(*x0 >= edge, "{w}: {name} starts at {x0}, the part before ends at {edge}");
            assert!(*x1 <= px + pw as i32, "{w}: {name} ends at {x1}, past the pill's {}", px + pw as i32);
            edge = *x1;
        }
        assert!(l.restore.1 >= 80, "{w}: Restore is a real target");
    }
}

#[test]
fn bl4458_the_offer_gives_up_its_words_in_order_as_the_window_narrows() {
    let mut font = FontCache::new(13.0);
    // the richness of the offer at each width: 4 everything, 3 the label shortened, 2 the question gone, 1 the label shortened too, 0 only Restore and close
    let rank = |w: u32, font: &mut FontCache| {
        let l = session_layout(font, 0, 0, w);
        match (&l.question, l.every.as_ref().map(|e| e.2.as_str())) {
            (Some(_), Some("Restore every time")) => 4,
            (Some(_), Some(_)) => 3,
            (None, Some("Restore every time")) => 2,
            (None, Some(_)) => 1,
            (None, None) => 0,
            (Some(_), None) => panic!("the question is never kept without the remembered Restore"),
        }
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut last = 0;
    for w in (150..=1000).step_by(4) {
        let r = rank(w, &mut font);
        assert!(r >= last, "{w}: a wider window never shows less ({r} after {last})");
        last = r;
        seen.insert(r);
    }
    assert_eq!(seen.iter().copied().collect::<Vec<_>>(), vec![0, 1, 2, 3, 4], "every step of the order is used: {seen:?}");
    assert_eq!(rank(1920, &mut font), 4);
    let _ = session_pill;
}

#[test]
fn bl4458_every_toolbar_control_stays_inside_the_toolbar_and_clear_of_its_neighbours_at_every_width() {
    for w in WIDTHS {
        let l = layout(w);
        let mut ctl: Vec<(&str, i32, i32)> = vec![
            ("back", l.back.0, l.back.0 + l.back.1),
            ("forward", l.forward.0, l.forward.0 + l.forward.1),
            ("up", l.up.0, l.up.0 + l.up.1),
            ("path", l.path.0, l.path.0 + l.path.1),
            ("search", l.search.0, l.search.0 + l.search.1),
            ("sort", l.sort.0, l.sort.0 + l.sort.1),
            ("new folder", l.new_folder.0, l.new_folder.0 + l.new_folder.1),
            ("columns", l.columns.0, l.columns.0 + l.columns.1),
            ("view", l.view.0, l.view.0 + l.view.1),
            ("modes", l.modes.0, l.modes.0 + l.modes.1),
            ("cycle", l.cycle.0, l.cycle.0 + l.cycle.1),
        ];
        ctl.retain(|c| c.2 > c.1); // a control with no width is not shown at this width
        ctl.sort_by_key(|c| c.1);
        for c in &ctl {
            assert!(c.1 >= 0 && c.2 <= w as i32, "{w}: {} ({}..{}) is outside the toolbar", c.0, c.1, c.2);
        }
        for pair in ctl.windows(2) {
            assert!(pair[1].1 >= pair[0].2, "{w}: {} ({}..{}) overlaps {} ({}..{})", pair[1].0, pair[1].1, pair[1].2, pair[0].0, pair[0].1, pair[0].2);
        }
    }
}
