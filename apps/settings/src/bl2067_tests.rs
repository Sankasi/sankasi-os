//! BL2067: every pane lays out inside the detail area at the minimum, default and maximum window widths, with the
//! sidebar expanded and collapsed: no control leaves the detail area, no two interactive rectangles overlap, and no
//! text run is wider than the detail area.
use crate::layout;
use crate::panels::hits;
use crate::state::{SettingsState, PANELS};
use sankasi_toolkit::{focus::FocusManager, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

fn overlap(a: &hits::Hit, b: &hits::Hit) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

#[test]
fn bl2067_every_pane_fits_the_detail_area_at_three_widths_expanded_and_collapsed() {
    let theme = Theme::dark();
    let mut problems: Vec<String> = Vec::new();
    for collapsed in [false, true] {
        layout::set_sidebar_collapsed(collapsed);
        for width in [crate::state::MIN_WINDOW_W, 1040, 1920] {
            for pane in 0..PANELS.len() {
                let mut state = SettingsState::new();
                state.set_active_panel(pane);
                let mut font = FontCache::new(sankasi_toolkit::BODY_SIZE);
                let mut buf = Renderer::new(width, 900);
                crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
                crate::draw_frame(&mut buf, &theme, &mut font, &mut crate::IconCache::new(), &state, &mut FocusManager::new());
                let left = layout::sidebar_w();
                let name = format!("pane {pane} at {width} px, sidebar {}", if collapsed { "collapsed" } else { "expanded" });
                let hs = hits::all();
                for h in &hs {
                    if h.x < left || h.x + h.w > width as i32 {
                        problems.push(format!("{name}: {:?} at x {} w {} leaves the detail area {left}..{width}", h.act, h.x, h.w));
                    }
                }
                for (i, a) in hs.iter().enumerate() {
                    for b in &hs[i + 1..] {
                        let nested = |o: &hits::Hit, i: &hits::Hit| i.x >= o.x && i.y >= o.y && i.x + i.w <= o.x + o.w && i.y + i.h <= o.y + o.h;
                        // a control drawn on its own row is the row's inner target, not an overlap
                        if overlap(a, b) && a.act != b.act && !nested(a, b) && !nested(b, a) {
                            problems.push(format!("{name}: {:?} ({},{},{},{}) overlaps {:?} ({},{},{},{})", a.act, a.x, a.y, a.w, a.h, b.act, b.x, b.y, b.w, b.h));
                        }
                    }
                }
                let avail = (width as i32 - left) as f32;
                let texts = crate::panels::TEXT_LOG.with(|l| l.borrow().clone());
                for (t, _, _) in texts {
                    if font.measure(&t) > avail {
                        problems.push(format!("{name}: text {t:?} is wider than the detail area"));
                    }
                }
            }
        }
    }
    layout::set_sidebar_collapsed(false);
    problems.sort();
    problems.dedup();
    assert!(problems.is_empty(), "{} layout problems:\n{}", problems.len(), problems.iter().take(400).cloned().collect::<Vec<_>>().join("\n"));
}
