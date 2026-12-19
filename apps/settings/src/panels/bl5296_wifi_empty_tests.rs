//! BL5296 (review 2026-12-18-0434 and 2026-12-18-0247, defect/20-settings-focus-ring): the no-adapter Wi-Fi pane's
//! empty state is actionable ("add 'Use wired connection' and hardware troubleshooting actions"), centred in the
//! drawable band instead of leaving the window empty, and wears a quieter card edge than a section card.
#![cfg(test)]

use crate::network;
use crate::panels::hits::{self, Act};
use crate::panels::{wifi_pane, users_motion};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn paint_no_adapter(theme: &Theme, wired: bool, drawable_bottom: i32) -> Renderer {
    network::set_test_snapshot(Some(network::Snapshot {
        adapter: false,
        available: true,
        status: network::NetworkStatus { wired_connected: wired, ..Default::default() },
        ..Default::default()
    }));
    users_motion::begin_frame(std::time::Instant::now());
    hits::clear();
    crate::panels::reset_content_bottom();
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    crate::panels::set_drawable_bottom(drawable_bottom);
    let mut r = Renderer::new_scaled_f(900, 700, 1.0);
    r.clear(theme.bg);
    wifi_pane::draw(&mut r, theme, &mut FontCache::new(13.0), 20, 40, 860);
    crate::panels::set_drawable_bottom(i32::MAX);
    network::set_test_snapshot(None);
    r
}

fn px(r: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (stride, _) = r.size_px();
    let p = r.pixels()[(y as u32 * stride + x as u32) as usize];
    sankasi_toolkit::render::u32_to_rgb(p)
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= tol)
}

/// The empty state offers the two actions the review asked for, and they do what they say: the wired route steps
/// to the Network pane, the detection refresh runs the adapter scan.
#[test]
fn bl5296_no_adapter_empty_state_offers_the_two_reviewed_actions() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        hits::clear();
        let _r = paint_no_adapter(&theme, true, i32::MAX);
        let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
        assert!(acts.contains(&Act::OpenNetworkPane), "dark={dark}: the empty state registers the wired route: {acts:?}");
        assert!(acts.contains(&Act::WifiRedetect), "dark={dark}: the empty state registers the detection refresh: {acts:?}");
        let wired = hits::perform(&Act::OpenNetworkPane).map_err(|e| e.to_string());
        assert!(wired.is_ok(), "dark={dark}: the wired route performs: {wired:?}");
        let index = crate::state::panel_position(|p| matches!(p, crate::panels::Panel::Network)).expect("Network pane");
        assert_eq!(hits::take_nav(), Some(index), "dark={dark}: the wired route steps to the Network pane");
        // The detection refresh re-scans through NetworkManager; the test box has none, so install the
        // fake one for the perform (the pane's no-adapter state still comes from the test snapshot).
        network::install_fake(network::FakeNetworkManager::new());
        let re = hits::perform(&Act::WifiRedetect);
        network::remove_fake();
        assert!(re.is_ok(), "dark={dark}: the detection refresh performs: {re:?}");
    }
}

/// The single card is centred in the drawable band (the review's "extensive empty space makes the window feel
/// oversized"): with a 700 px band and the card at its top, the card's top edge sits at the band's centre, not at
/// the content top; with no band (`i32::MAX`) it stays at the content top.
#[test]
fn bl5296_no_adapter_card_is_centred_in_the_drawable_band() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        let bg = theme.bg;
        let r = paint_no_adapter(&theme, true, 660);
        // the card's top edge: the first row below the content top whose pixel is no longer the page background
        let card_top = (40..660).find(|&y| !near(px(&r, 300, y), bg, 6)).expect("the empty-state card is drawn");
        assert!(card_top > 40 + 40, "dark={dark}: the card is not pinned to the content top (top {card_top})");
        // and it is centred: the space above and below the card's drawn band is within a line of each other
        let card_bottom = (card_top..660).rev().find(|&y| !near(px(&r, 300, y), bg, 6)).expect("the card's bottom edge");
        let above = card_top - 40;
        let below = 660 - card_bottom;
        assert!((above - below).abs() <= 24, "dark={dark}: the card sits centred in the band ({above} above, {below} below)");
        // with no footer band the card stays at the content top, as before
        let r2 = paint_no_adapter(&theme, true, i32::MAX);
        let top2 = (40..660).find(|&y| !near(px(&r2, 300, y), bg, 6)).expect("the empty-state card is drawn");
        assert_eq!(top2, 40, "dark={dark}: with no band the card keeps the content top");
    }
}

/// The card's edge is quieter than a section card's (review 2026-12-18-0434: "the empty-state card's border is
/// stronger than needed"): the one-pixel rim over the card's own fill is a faint lift, not the section card's bright
/// perimeter — measured on the rendered card's top edge against its fill.
#[test]
fn bl5296_no_adapter_card_rim_is_quiet() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        let r = paint_no_adapter(&theme, true, i32::MAX);
        let bg = theme.bg;
        let card_top = (40..660).find(|&y| !near(px(&r, 300, y), bg, 6)).expect("the empty-state card is drawn");
        let rim = px(&r, 300, card_top);
        let fill = px(&r, 300, card_top + 12);
        // the rim is a lift of at most a sixth of the way to white over the fill (0.11 dark / 0.13 light), never the
        // section card's 0.45/0.50 perimeter
        let lift = ((rim[0] as f32 - fill[0] as f32).abs() + (rim[1] as f32 - fill[1] as f32).abs()
            + (rim[2] as f32 - fill[2] as f32).abs()) / 3.0;
        assert!(lift <= 40.0, "dark={dark}: the card's rim is a faint lift, not a bright perimeter (lift {lift})");
        assert!(lift > 2.0, "dark={dark}: the card still has a visible edge (lift {lift})");
    }
}