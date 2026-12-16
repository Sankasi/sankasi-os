//! BL9941 (pc5audit/display-scale-control-overprint, P0): the lower "Looks like" card of Settings > Display had
//! its scale controls printed over the workspace text — the long line ran under the chevrons and the "All scales"
//! button and the two read as one overprinted mess. The fix measures every part before drawing: the control column
//! (previous chevron, next chevron, "All scales" — said once) is right-aligned in the 12 px side gutter, the text
//! column is the measured region between the miniature and the controls, fitted to it and drawn inside a clipping
//! region of the same rect; the card keeps its 8 px top and 12 px side/bottom gutters.
//!
//! Test per the row: collapsed AND expanded selectors checked (and capturable at 2x) across the supported pane
//! widths — labels and controls never overlap, and each control activates only its own action.
use super::*;

const MON: &str = "BL9941-DP";

/// The five modes of a 1920 x 1080 panel with no EDID size (the fixture the BL1127 tests use): at 1.0x the mode
/// in use is (1920, 1080); its neighbour below is PREV and its neighbour above is NEXT.
const PREV: (u32, u32) = (1792, 1008);
const NEXT: (u32, u32) = (2048, 1152);

fn heads(scale: f64) -> Vec<crate::wlr_outputs::WlrHead> {
    vec![crate::wlr_outputs::WlrHead {
        name: MON.into(),
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        scale,
        enabled: true,
        position: (0, 0),
        transform: wayland_client::protocol::wl_output::Transform::Normal,
    }]
}

/// Pane widths to check: the narrowest a folded card gets in a window at the shipped MIN_WINDOW_W (640) through
/// the widest pane the tests draw.
const PANE_WIDTHS: [u32; 6] = [320, 380, 440, 520, 600, 700];

fn rect_overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> i32 {
    let ox = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
    let oy = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
    if ox > 2 && oy > 2 {
        ox * oy
    } else {
        0
    }
}

fn text_boxes() -> Vec<(String, i32, i32, i32, i32)> {
    TEXT_BOXES.with(|b| b.borrow().clone())
}

/// The monitor's control and card hits as (Act, rect), in the order drawn.
fn mon_hits() -> Vec<(Act, (i32, i32, i32, i32))> {
    hits::all()
        .into_iter()
        .filter_map(|h| match &h.act {
            Act::LooksLike(n, ..) | Act::LooksLikeToggle(n) if n == MON => {
                Some((h.act.clone(), (h.x, h.y, h.w as i32, h.h as i32)))
            }
            _ => None,
        })
        .collect()
}

fn is_step(hit: &Act, m: (u32, u32)) -> bool {
    matches!(hit, Act::LooksLike(n, w, h) if n == MON && *w == m.0 && *h == m.1)
}

/// Draw the folded row of `MON` on a clear frame at `w` px and return (frame, block height).
fn draw_folded(theme: &Theme, w: u32) -> (Renderer, i32) {
    looks_like::begin_frame();
    hits::clear();
    TEXT_BOXES.with(|b| b.borrow_mut().clear());
    let mut frame = Renderer::new(w.max(40), 160);
    frame.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    let h = looks_like::block(&mut frame, theme, &mut font, 24, 40, w, MON, None, (1920, 1080), None, 1.0);
    (frame, h)
}

/// The folded row at every pane width: the card gutters (8 px top, 12 px sides and bottom) hold; no text box shares
/// a pixel column with a control; the three controls are disjoint, previous leftmost; "All scales" is drawn once.
#[test]
fn bl9941_folded_row_measured_regions_never_overlap_at_any_width() {
    crate::desktop_config::with_live_heads_for_test(heads(1.0), || {
        let theme = Theme::dark();
        for w in PANE_WIDTHS {
            let (frame, h) = draw_folded(&theme, w);
            // gutters: miniature 8 px below the card top, 12 px from the side, 12 px above the card bottom
            let mini = looks_like::card_rects().first().copied().expect("the folded row drew its miniature");
            assert_eq!(mini.1 - 40, 8, "w={w}: the card's top gutter is 8 px");
            assert_eq!(mini.0 - 24, 12, "w={w}: the side gutter is 12 px");
            assert_eq!(40 + h - (mini.1 + mini.3 as i32), 12, "w={w}: the bottom gutter is 12 px");
            // the row ends at the control column's right edge, 12 px inside the card
            let right = looks_like::row_right_edge(MON).expect("the row drew");
            assert_eq!(right, 24 + w as i32 - 12, "w={w}: the toggle ends in the 12 px side gutter");
            // controls: the previous chevron, the next chevron and the toggle — three disjoint rects
            let hits = mon_hits();
            let prev: Vec<_> = hits.iter().filter(|(a, _)| is_step(a, PREV)).collect();
            let next: Vec<_> = hits.iter().filter(|(a, _)| is_step(a, NEXT)).collect();
            let toggle: Vec<_> = hits.iter().filter(|(a, _)| matches!(a, Act::LooksLikeToggle(_))).collect();
            assert_eq!((prev.len(), next.len(), toggle.len()), (1, 1, 1), "w={w}: prev, next and All scales: {hits:?}");
            let ctrls = [prev[0].1, next[0].1, toggle[0].1];
            for i in 0..ctrls.len() {
                for j in i + 1..ctrls.len() {
                    assert_eq!(rect_overlap(ctrls[i], ctrls[j]), 0, "w={w}: the controls {i} and {j} overlap: {ctrls:?}");
                }
            }
            assert!(prev[0].1.0 < next[0].1.0, "w={w}: previous is left of next: {:?}", prev[0].1);
            assert_eq!(toggle[0].1.0 + toggle[0].1.2, 24 + w as i32 - 12, "w={w}: All scales ends in the gutter");
            // no text shares a column with a control: every text box outside the toggle's own label
            // ends before the leftmost control (the chevrons — the toggle's label belongs to its button)
            let first_ctrl_x = ctrls.iter().map(|c| c.0).min().unwrap();
            for (text, x, ty, tw, th) in text_boxes() {
                if text.is_empty() || text == "All scales" {
                    continue;
                }
                for c in &ctrls[..2] {
                    assert_eq!(rect_overlap((x, ty, tw, th), *c), 0, "w={w}: \"{text}\" overlaps a control {c:?}");
                }
                assert!(x + tw <= first_ctrl_x, "w={w}: \"{text}\" ends past the chevrons ({} > {})", x + tw, first_ctrl_x);
            }
            // "All scales" is said once
            assert_eq!(text_boxes().iter().filter(|t| t.0 == "All scales").count(), 1, "w={w}: \"All scales\" is rendered once");
            let _ = frame;
        }
    });
}

/// The expanded row (the five cards): the header title is measured against the "Fewer scales" button; the five
/// cards are disjoint regions; the button is drawn once.
#[test]
fn bl9941_expanded_row_header_and_cards_never_overlap() {
    crate::desktop_config::with_live_heads_for_test(heads(1.0), || {
        let theme = Theme::dark();
        for w in [320, 440, 600, 700u32] {
            looks_like::begin_frame();
            hits::clear();
            TEXT_BOXES.with(|b| b.borrow_mut().clear());
            looks_like::expand(MON, true);
            let mut frame = Renderer::new(w.max(40), 400);
            frame.clear(theme.bg);
            let mut font = FontCache::new(13.0);
            let h = looks_like::block(&mut frame, &theme, &mut font, 24, 40, w, MON, Some("Looks like"), (1920, 1080), None, 1.0);
            looks_like::expand(MON, false);
            assert_eq!(text_boxes().iter().filter(|t| t.0 == "Fewer scales").count(), 1, "w={w}: Fewer scales once");
            let fewer = mon_hits()
                .into_iter()
                .find(|(a, _)| matches!(a, Act::LooksLikeToggle(_)))
                .map(|(_, r)| r)
                .expect("the toggle hit");
            for (text, x, ty, tw, th) in text_boxes() {
                if text.is_empty() || text == "Fewer scales" {
                    continue;
                }
                assert_eq!(
                    rect_overlap((x, ty, tw, th), fewer),
                    0,
                    "w={w}: \"{text}\" overlaps the Fewer scales button {fewer:?}"
                );
            }
            // five disjoint card regions
            let cards: Vec<(i32, i32, i32, i32)> = mon_hits()
                .into_iter()
                .filter(|(a, _)| matches!(a, Act::LooksLike(..)))
                .map(|(_, r)| r)
                .collect();
            assert_eq!(cards.len(), 5, "w={w}: five cards: {cards:?}");
            for i in 0..cards.len() {
                for j in i + 1..cards.len() {
                    assert_eq!(rect_overlap(cards[i], cards[j]), 0, "w={w}: cards {i} and {j} overlap");
                }
            }
            assert!(h > 0, "w={w}: the row drew");
            let _ = frame;
        }
    });
}

struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        crate::desktop_config::remove_fake_output_backend();
    }
}

fn raw_config() -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(crate::desktop_config::config_path()).unwrap_or_else(|_| "{}".into())).unwrap()
}

/// Each control activates only its own action: clicking the previous chevron previews PREV only, the next chevron
/// NEXT only, the toggle only folds and expands (never a scale), a card only its own mode.
#[test]
fn bl9941_each_control_activates_only_its_own_action() {
    use crate::desktop_config::{self as dc, DisplayOutput, FakeOutputBackend};
    dc::install_fake_output_backend(FakeOutputBackend::new(vec![DisplayOutput {
        name: MON.into(),
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        scale: 1.0,
        primary: true,
    }]));
    let _reset = Reset;
    crate::display_layout::install_test_positions(vec![(MON.into(), 0, 0)]);
    crate::desktop_config::with_live_heads_for_test(heads(1.0), || {
        let theme = Theme::dark();
        let mut state = crate::state::SettingsState::new();
        state.set_active_panel(0);
        let draw = |expanded: bool| {
            looks_like::expand(MON, expanded);
            let mut f = Renderer::new(1000, 1200);
            f.clear(theme.bg);
            hits::clear();
            draw_display(&mut f, &theme, &mut FontCache::new(13.0), 260, 20, 700);
        };
        let click = |state: &mut crate::state::SettingsState, act: &Act| {
            let hit = hits::all().into_iter().find(|h| h.act == *act).unwrap_or_else(|| panic!("no hit for {act:?}"));
            let (cx, cy) = (hit.x + hit.w as i32 / 2, hit.y + hit.h as i32 / 2);
            state.pointer_down(cx, cy);
            state.pointer_up();
        };
        // folded: the previous chevron previews only PREV
        draw(false);
        let before = raw_config();
        click(&mut state, &Act::LooksLike(MON.into(), PREV.0, PREV.1));
        assert!(crate::display_layout::pending(), "the previous chevron starts the preview");
        assert_eq!(raw_config()["display_looks_like"], serde_json::json!([PREV.0, PREV.1]), "the chevron previews PREV only");
        crate::display_layout::revert().unwrap();
        assert_eq!(raw_config(), before, "revert restores the file exactly");
        // folded: the next chevron previews only NEXT
        draw(false);
        click(&mut state, &Act::LooksLike(MON.into(), NEXT.0, NEXT.1));
        assert_eq!(raw_config()["display_looks_like"], serde_json::json!([NEXT.0, NEXT.1]), "the chevron previews NEXT only");
        crate::display_layout::revert().unwrap();
        // the toggle only folds and expands: no scale preview
        draw(false);
        click(&mut state, &Act::LooksLikeToggle(MON.into()));
        assert!(!crate::display_layout::pending(), "the toggle never changes a scale");
        assert!(looks_like::is_expanded(MON), "the toggle expands");
        // expanded: a card previews only its own mode
        draw(true);
        click(&mut state, &Act::LooksLike(MON.into(), 1600, 900));
        assert_eq!(raw_config()["display_looks_like"], serde_json::json!([1600, 900]), "the card previews only itself");
        crate::display_layout::revert().unwrap();
        // expanded: "Fewer scales" folds back
        draw(true);
        click(&mut state, &Act::LooksLikeToggle(MON.into()));
        assert!(!looks_like::is_expanded(MON), "the toggle folds");
        assert!(!crate::display_layout::pending(), "folding changes no scale");
    });
}

/// The row's captures: collapsed and expanded at 2x (set SK_BL9941_CAPTURE to a directory to write the PNGs,
/// like the other pane captures).
#[test]
fn bl9941_capture_folded_and_expanded_at_2x() {
    let Ok(dir) = std::env::var("SK_BL9941_CAPTURE") else { return };
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    crate::desktop_config::with_live_heads_for_test(heads(1.0), || {
        let theme = Theme::dark();
        for w in [520u32, 700] {
            for (expanded, label) in [(false, "folded"), (true, "expanded")] {
                looks_like::begin_frame();
                looks_like::expand(MON, expanded);
                hits::clear();
                // the frame is 24 px wider than the card's x offset so the card's right gutter
                // and its controls are inside the capture, not cropped by the frame edge
                let mut frame = Renderer::new_scaled_f(w + 48, 300, 2.0);
                frame.clear(theme.bg);
                let mut font = FontCache::new(13.0);
                let _ = looks_like::block(&mut frame, &theme, &mut font, 24, 24, w, MON, Some("Looks like"), (1920, 1080), None, 1.0);
                looks_like::expand(MON, false);
                let px = frame.pixels();
                let (pw, _) = frame.size_px();
                let mut rgb = Vec::with_capacity(px.len() * 3);
                for p in px {
                    rgb.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
                }
                let img = image::RgbImage::from_raw(pw, (px.len() / pw as usize) as u32, rgb).unwrap();
                img.save(dir.join(format!("bl9941-{label}-{w}x-2x.png"))).unwrap();
            }
        }
    });
}