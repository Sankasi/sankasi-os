//! BL2509: split pane focus indicator uses 2 px inner border with focus_ring_outer/focus_ring_inner
//! tokens per focus-ring-and-rulings.md §2.1; unfocused panes dim content to 70% opacity.
//! Test: create vertical split, Tab between panes, capture render and verify ring contrast ≥3:1
//! against terminal background.
use super::*;
use crate::shortcuts::{handle, ClipboardIo, Handled, KEY_E, KEY_RIGHT};
use sankasi_toolkit::controls::focus_ring_outer;
use sankasi_toolkit::focus::focus_ring_inner_for;

#[derive(Default)]
struct NoClip;
impl ClipboardIo for NoClip {
    fn set_text(&mut self, _: &str) {}
    fn read_text(&mut self) -> Option<String> { None }
}

struct Rig {
    config: TermConfig,
    font: FontCache,
    tabs: TabManager,
    win: (u32, u32),
}

impl Rig {
    fn new() -> Self {
        let config = TermConfig::default();
        let mut tabs = TabManager::new_with_size(&config, 800, 600);
        tabs.spawn_shells = false;
        tabs.new_tab(&config);
        tabs.set_window(800, 600);
        Self { font: FontCache::new(config.font_size), config, tabs, win: (800, 600) }
    }

    fn press(&mut self, key: u32) -> Handled {
        handle(key, true, true, &mut self.config, &mut self.font, &mut self.tabs, &mut NoClip, self.win)
    }

    fn frame(&self) -> Vec<u32> {
        let theme = Theme::dark();
        let mut buf = Renderer::new(self.win.0, self.win.1);
        let mut font = FontCache::new(13.0);
        draw_frame(&mut buf, &theme, &mut font, &self.tabs);
        buf.pixels().to_vec()
    }
}

/// Relative luminance per WCAG 2.1.
fn relative_luminance(rgb: [u8; 3]) -> f64 {
    let linearize = |c: u8| -> f64 {
        let s = c as f64 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linearize(rgb[0]) + 0.7152 * linearize(rgb[1]) + 0.0722 * linearize(rgb[2])
}

/// WCAG contrast ratio between two colours.
fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (lighter, darker) = if la > lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

/// BL2509: focused pane has a 2 px inner focus ring using focus_ring_outer/focus_ring_inner tokens,
/// and the outer ring colour has ≥3:1 contrast against the terminal background.
#[test]
fn bl2509_split_focus_ring_contrast_and_dimming() {
    let mut r = Rig::new();
    // Create a vertical split so we have two side-by-side panes.
    assert_eq!(r.press(KEY_E), Handled::Redraw, "Ctrl+Shift+E creates vertical split");
    assert_eq!(r.tabs.active_pane_count(), 2, "two panes after split");
    assert_eq!(r.tabs.active_pane_index(), 1, "BL3041: the new pane is focused after the split");
    r.tabs.focus_pane(0);

    let theme = Theme::dark();
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let outer = focus_ring_outer(&theme);
    let ratio = contrast_ratio(outer, bg);
    assert!(
        ratio >= 3.0,
        "BL2509: focus_ring_outer {:?} must have ≥3:1 contrast against bg {:?}, got {:.2}:1",
        outer, bg, ratio
    );

    // The inner ring token must exist for the dark theme.
    let inner = focus_ring_inner_for(outer);
    assert!(inner.is_some(), "BL2509: focus_ring_inner must be defined for dark theme outer {:?}", outer);

    // Render with pane 0 focused, then switch to pane 1 and verify frames differ
    // (the focus ring moved, proving it is drawn per-pane).
    let frame_pane0 = r.frame();
    assert_eq!(r.press(KEY_RIGHT), Handled::Redraw, "Ctrl+Shift+Right moves focus to pane 1");
    assert_eq!(r.tabs.active_pane_index(), 1, "pane 1 now focused");
    let frame_pane1 = r.frame();
    assert_ne!(frame_pane0, frame_pane1, "BL2509: frames must differ when focus moves between panes");

    // Verify the focus ring pixels exist at the expected inset position on the focused pane.
    // For a vertical split, pane rects are side by side. The ring is drawn 2 px inset from
    // the pane boundary. We sample the outer ring colour at the left edge of pane 1.
    let rects = r.tabs.pane_rects_in(r.win);
    assert_eq!(rects.len(), 2, "two pane rects for vertical split");
    let (_, _, w, h) = rects[1];
    let stride = r.win.0 as usize;
    // Sample at 2 px inset from left edge, vertically centred — should be the outer ring.
    let sample_x = rects[1].0 as usize + 2;
    let sample_y = (rects[1].1 as usize) + (h as usize / 2);
    let pixel = frame_pane1[sample_y * stride + sample_x];
    let pixel_rgb = [((pixel >> 16) & 0xFF) as u8, ((pixel >> 8) & 0xFF) as u8, (pixel & 0xFF) as u8];
    // The pixel should be either the outer or inner ring colour (within tolerance for anti-aliasing).
    let matches_outer = pixel_rgb.iter().zip(outer.iter()).all(|(a, b)| (*a as i32 - *b as i32).abs() <= 20);
    let inner_rgb = inner.unwrap();
    let matches_inner = pixel_rgb.iter().zip(inner_rgb.iter()).all(|(a, b)| (*a as i32 - *b as i32).abs() <= 20);
    assert!(
        matches_outer || matches_inner,
        "BL2509: pixel at ring position ({}, {}) = {:?}, expected outer {:?} or inner {:?}",
        sample_x, sample_y, pixel_rgb, outer, inner_rgb
    );

    // Move focus back to pane 0 (it's currently on pane 1 from the ring check above).
    use crate::shortcuts::KEY_LEFT;
    assert_eq!(r.press(KEY_LEFT), Handled::Redraw, "move focus back to pane 0 for dimming setup");
    assert_eq!(r.tabs.active_pane_index(), 0, "pane 0 focused before feeding text");
    // Feed known text into pane 0 so there are non-background pixels to detect dimming.
    if let Some(pane) = r.tabs.active_pane_mut() {
        pane.feed_line("BL2509DIMTEST");
    }
    // Re-render with pane 0 focused (text visible), then with pane 1 focused (pane 0 dimmed).
    let frame_p0_focused_text = r.frame();
    assert_eq!(r.press(KEY_RIGHT), Handled::Redraw, "move focus to pane 1 for dimming check");
    let frame_p0_unfocused_text = r.frame();
    // Scan pane 0's area for any pixel that changed between focused and unfocused renders.
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
    let mut found_dimmed_pixel = false;
    for row in rects[0].1 as usize..(rects[0].1 as usize + h as usize) {
        for col in rects[0].0 as usize..(rects[0].0 as usize + w as usize) {
            let idx = row * stride + col;
            let focused_px = frame_p0_focused_text[idx];
            let unfocused_px = frame_p0_unfocused_text[idx];
            // Skip pure background pixels — dimming bg over bg produces no change.
            if focused_px == bg_u32 { continue; }
            if focused_px != unfocused_px {
                found_dimmed_pixel = true;
                break;
            }
        }
        if found_dimmed_pixel { break; }
    }
    assert!(
        found_dimmed_pixel,
        "BL2509: unfocused pane content must be visually distinct (dimmed) from focused state"
    );
}