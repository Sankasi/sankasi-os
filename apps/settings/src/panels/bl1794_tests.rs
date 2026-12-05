//! BL1794: the Orientation explanation is a helper row inside its group, wrapped to the group's inner width.
use super::*;
use super::DisplayItem::{Group, HelperLine};
use wayland_client::protocol::wl_output::Transform;

const REASON: &str = "This display does not report rotation";

fn head() -> crate::wlr_outputs::WlrHead {
    crate::wlr_outputs::WlrHead {
        name: "BL1794-DP".into(),
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        scale: 1.0,
        enabled: true,
        position: (0, 0),
        transform: Transform::Normal,
    }
}

/// The Display pane as the Settings window lays it out for a window of `window_w`: content starts at 272 and is at most 760 wide.
fn draw_window(window_w: u32, text_scale: f32) -> (Vec<DisplayItem>, i32) {
    DISPLAY_LOG.with(|l| l.borrow_mut().clear());
    crate::desktop_config::with_live_heads_for_test(vec![head()], || {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0 * text_scale);
        let mut buf = Renderer::new(window_w, 1400);
        buf.clear(theme.bg);
        hits::clear();
        let content_w = window_w.saturating_sub(240 + 64).min(crate::search_view::MAX_CONTENT_W);
        draw_display(&mut buf, &theme, &mut font, 272, 40, content_w);
    });
    (DISPLAY_LOG.with(|l| l.borrow().clone()), window_w as i32)
}

#[test]
fn bl1794_the_orientation_explanation_lies_inside_its_group_and_the_window_in_full() {
    for (window_w, text_scale) in [(1920u32, 1.0f32), (900, 1.0), (900, 1.25)] {
        let (items, window) = draw_window(window_w, text_scale);
        let group = items.iter().find_map(|i| match i { Group(x, y, w, h) => Some((*x, *y, *w, *h)), _ => None }).expect("the group");
        let lines: Vec<_> = items.iter().filter_map(|i| match i { HelperLine(x, y, w, h, t) => Some((*x, *y, *w, *h, t.clone())), _ => None }).collect();
        assert!(!lines.is_empty() && lines.len() <= 3, "{window_w}: one to three lines, got {}", lines.len());
        let (gx, gy, gw, gh) = group;
        for (x, y, w, h, text) in &lines {
            assert!(*x >= gx + 16 && x + w <= gx + gw - 16, "{window_w}: line {text:?} ({x}..{}) inside the group's inner width ({}..{})", x + w, gx + 16, gx + gw - 16);
            assert!(*y >= gy && y + h <= gy + gh, "{window_w}: line {text:?} inside the group vertically ({y}..{}) in ({gy}..{})", y + h, gy + gh);
            assert!(x + w <= window, "{window_w}: line {text:?} inside the window");
        }
        // the whole reason, every word, no ellipsis
        let joined = lines.iter().map(|l| l.4.as_str()).collect::<Vec<_>>().join(" ");
        assert_eq!(joined, REASON, "{window_w}: the wrapped text is the full reason");
        assert!(!joined.contains('…'));
    }
}
