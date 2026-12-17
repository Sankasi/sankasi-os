//! Batch 41 (design review g4ce3389b6a): render checks of the shipped Settings window at 900 x 508, scale 2.
use super::*;

fn pane(label: &str) -> usize {
    crate::state::PANELS.iter().position(|p| p.label() == label).unwrap_or_else(|| panic!("no pane {label}"))
}

/// The shipped window frame of pane `label` at 900 x 508, scale 2, scrolled to `scroll`; with the text that was drawn (text, ink, top y in logical px).
fn shipped(label: &str, scroll: i32) -> (Renderer, Vec<(String, [u8; 3], i32)>) {
    let theme = Theme::dark();
    let mut state = SettingsState::new();
    state.set_active_panel(pane(label));
    if scroll != 0 {
        state.scroll_by(scroll);
    }
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut fm = FocusManager::new();
    panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    let log = panels::TEXT_LOG.with(|l| l.borrow().clone());
    (buf, log)
}

fn y_of(log: &[(String, [u8; 3], i32)], text: &str) -> i32 {
    log.iter().find(|(t, _, _)| t.starts_with(text)).map(|r| r.2).unwrap_or_else(|| panic!("{text} was not drawn: {:?}", log.iter().map(|r| r.0.as_str()).collect::<Vec<_>>()))
}

/// The footer band of a Settings pane (the Reset to Defaults footer, 44 px) and the clearance design asks above it (look-and-feel 6.1, space.8 = 32 px).
fn controls_limit() -> i32 {
    508 - crate::panels::links_ui::FOOTER_H - 32
}

const ROW_H: i32 = 36;

/// BL4037 (design): the text-size controls of Appearance sit fully above the 32 px clearance over the footer, at 900 x 508 scale 2, scrolled to the top.
/// BL3730: fixed by reducing preview_h from PREVIEW_H + 36 to PREVIEW_H + 20 so the Text size row fits above the clearance.
#[test]
fn bl4037_the_text_size_row_is_above_the_footer_clearance_at_900x508() {
    let (_, log) = shipped("Appearance", 0);
    let bottom = y_of(&log, "Text size") + ROW_H;
    assert!(bottom <= controls_limit(), "the Text size row ends at {bottom}, below the clearance line {} (footer top {})", controls_limit(), 508 - crate::panels::links_ui::FOOTER_H);
}

/// BL4037 (design design decision): the Auto theme preview is a 50/50 horizontal split (dark above, light below) with a 1 px divider, not a diagonal blend.
#[test]
fn bl4037_the_auto_preview_is_a_horizontal_split_with_a_divider_at_scale_2() {
    let (w, h) = (120i32, 80i32);
    let accent = [53u8, 105, 189];
    let paint = |mode: &str| {
        let mut b = Renderer::new_scaled_f(200, 120, 2.0);
        b.clear([0, 0, 0]);
        panels::draw_theme_preview(&mut b, mode, accent, 10, 10, w, h);
        b
    };
    let (auto, dark, light) = (paint("auto"), paint("dark"), paint("light"));
    let (bw, _) = auto.size_px();
    let at = |b: &Renderer, x: i32, y: i32| b.pixels()[(y * 2) as usize * bw as usize + (x * 2) as usize];
    for x in [10 + 20, 10 + 60, 10 + 100] {
        assert_eq!(at(&auto, x, 10 + 20), at(&dark, x, 10 + 20), "x={x}: the upper half is the dark preview");
        assert_eq!(at(&auto, x, 10 + 62), at(&light, x, 10 + 62), "x={x}: the lower half is the light preview");
    }
    // a horizontal split: one row is one colour left to right where nothing is drawn on it, and the divider row differs from both halves
    let mid = 10 + h / 2;
    let divider = at(&auto, 10 + 60, mid);
    assert_ne!(divider, at(&auto, 10 + 60, mid - 6), "the divider row is not the upper half");
    assert_ne!(divider, at(&auto, 10 + 60, mid + 6), "and not the lower half");
    assert_eq!(at(&auto, 10 + 14, mid), at(&auto, 10 + 106, mid), "the divider runs the full width, level");
}

/// BL3731: the Keyboard pane's repeat controls sit fully above the 32 px clearance over the footer at 900 x 508 scale 2, scrolled to the top.
/// Verifies both Delay and Rate labels exist in the render log (proving controls are drawn)
/// and that their bottom edge is at or above the clearance line.
#[test]
fn bl4038_the_keyboard_repeat_rows_are_above_the_footer_clearance_at_900x508() {
    let (_, log) = shipped("Keyboard", 0);
    let limit = controls_limit();
    for label in ["Key repeat rate", "Delay until repeat"] { // BL9899: the capture's first-card labels
        let y = y_of(&log, label);
        assert!(y >= 0, "BL3731: {label} must be present in the render log");
        let bottom = y + ROW_H;
        assert!(bottom <= limit, "the {label} row ends at {bottom}, below the clearance line {limit}");
    }
}

// BL4039 (design): the Display controls above the footer clearance moved to bl3750_display_tests.rs (check 4b): it measured every row as 36 px high from its label, the
// Display rows are 28 px, and the real row rectangles are what it must measure.

// BL3750: the two-monitor caption-clearance and tile-size checks moved to bl3750_display_tests.rs (checks 1 and 2), which feeds the pane two real heads: the shipped() frame here only ever drew one.

/// BL4020 (look-and-feel 6.1, design screens 20-28), rendered at 900 x 508, scale 2 through the shared Settings frame: at the end of the scroll (and at rest when a
/// pane fits) the last painted row of the content is at least space.8 (32 px) above the bottom of the pane's viewport: the top of the Reset to Defaults band when the
/// pane has one, else the window's bottom edge. Several panes, one rule.
#[test]
fn bl4020_the_last_content_row_is_32_px_above_the_viewport_bottom_on_every_pane() {
    let mut theme = Theme::dark();
    // BL5035: reduce_motion skips the pane crossfade - its stale blended frame (old offset
    // + new offset at once, the test clock barely advancing) leaves residual ink at the
    // viewport bottom the pixel check below reads as content. The rule under test is
    // layout, not motion.
    theme.reduce_motion = true;
    let (w, h) = (900i32, 508i32);
    let side = crate::layout::sidebar_w() as i32;
    let content_x0 = side + 32;
    let content_x1 = content_x0 + (w - side - 64).min(crate::search_view::MAX_CONTENT_W as i32);
    let k = 2usize;
    let mut worst: Vec<String> = vec![];
    for label in ["Display", "Network", "Sound", "Appearance", "Keyboard", "Power", "Users", "About"] {
        for at_end in [false, true] {
            let mut state = SettingsState::new();
            state.set_active_panel(pane(label));
            let (mut font, mut icons) = (FontCache::new(13.0), IconCache::new());
            let mut fm = FocusManager::new();
            let mut buf = Renderer::new_scaled_f(w as u32, h as u32, 2.0);
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            if at_end {
                // BL5035: reduce_motion skips the pane crossfade, whose stale blended frame
                // (old offset + new offset drawn at once when the clock barely advances in a
                // test) both leaves residual ink at the viewport bottom for the pixel check
                // and double-registers the content bottom. The rule under test is layout,
                // not motion. Scroll once and draw: the clamp puts the last row clearance
                // px above the viewport bottom.
                // BL5035: reaching end-of-scroll is iterative - scroll_by clamps against
                // the PREVIOUS frame's max, and each draw recomputes the content bottom
                // and the clamp at the new offset. Keep scroll+draw until the offset sits
                // at the current max (the shipped event loop does the same); the pane's
                // crossfade is disabled by reduce_motion above so no stale blend remains.
                for _ in 0..20 {
                    state.scroll_by(1_000_000);
                    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
                    if state.scroll_offset() == state.max_scroll() { break; }
                }
            } else if state.max_scroll() > 0 {
                continue; // overflowing at rest: the end-of-scroll pass checks it
            }
            let band = if crate::pane_reset::has_reset(label) { crate::panels::links_ui::FOOTER_H } else { 0 };
            let viewport_bottom = h - band;
            let (bw, _) = buf.size_px();
            let px = |x: usize, y: usize| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[y * bw as usize + x]);
            let gutter = |y: usize| px((side as usize + 8) * k, y);
            let ink = |y: usize| (content_x0 as usize * k..content_x1 as usize * k).step_by(2).any(|x| { let (p, g) = (px(x, y), gutter(y)); (0..3).map(|c| (p[c] as i32 - g[c] as i32).abs()).sum::<i32>() > 24 });
            let last = (0..viewport_bottom as usize * k - 2).rev().find(|&y| ink(y)).map(|y| (y + 1) as f32 / k as f32).unwrap_or(0.0);
                        
            let clear = viewport_bottom as f32 - last;
            if clear < 31.5 {
                worst.push(format!("{label} (end {at_end}): {clear:.1} px"));
            }
        }
    }
    assert!(worst.is_empty(), "panes whose last content row is under 32 px above the viewport bottom: {worst:?}");
}

/// BL4062 (design): with ONE monitor the arrangement card is shorter (nothing to arrange) so controls sit higher,
/// and the resolution caption sits at least 8 px above the card's bottom edge. Render/pixel test at 900×508 scale 2.
#[test]
fn bl4062_single_monitor_card_is_shorter_and_caption_has_8px_clearance() {
    crate::desktop_config::install_fake_output_backend(crate::desktop_config::FakeOutputBackend::single_hdmi());
    let (buf, _) = shipped("Display", 0);
    let card_h = panels::ARRANGE.with(|a| a.borrow().card_h);
    crate::desktop_config::remove_fake_output_backend();
    // The single-monitor card must be shorter than the two-monitor card (160 px per BL4039).
    assert!(card_h < 160, "BL4062: single-monitor card height {card_h} must be less than 160 px (two-monitor height)");
    // Pixel-based clearance check: find the tile region, then verify no text pixels appear
    // in the bottom 8 px of the card below the caption.
    let k = 2usize;
    let (bw, bh) = buf.size_px();
    let at = |x: i32, y: i32| buf.pixels()[(y.max(0) as usize * k).min(bh as usize - 1) * bw as usize + (x.max(0) as usize * k).min(bw as usize - 1)];
    // Find the tile by locating the arrangement card's surface fill region.
    let bg = at(290, 10);
    // BL5295: the card's top is what the pane recorded (the single display now carries a monitor glyph at x = 290, which the old probe mistook for the card top)
    let _ = bg;
    let card_top = panels::ARRANGE.with(|a| a.borrow().card_y);
    let card_bottom = card_top + card_h;
    let fill = at(290, card_top + 10);
    // Find the lowest caption ink: scan from tile area downward for non-fill, non-border pixels within the card.
    let cx = 450; // centre of the arrangement card (content area ~280-880)
    let border_px = at(290, card_bottom - 1); // card border colour at bottom edge
    let lowest_caption = (card_top..card_bottom - 2).rev().find(|&y| {
        (cx - 80..cx + 80).any(|x| {
            let c = at(x, y);
            c != fill && c != bg && c != border_px && c != 0
        })
    }).unwrap_or(card_top + 50);
    let clearance = card_bottom - lowest_caption;
    assert!(clearance >= 8, "BL4062: resolution caption clearance is {clearance} px, need at least 8 px (lowest caption at {lowest_caption}, card bottom at {card_bottom}, card_h={card_h})");
}
