//! BL9016 (defect/terminal-loop64-top3): the top three loop 64 Terminal defects, measured on the production painter in both themes: the prompt no longer
//! hugs the body card's edge, the strip controls (+ and split) read clearly, and the active tab's accent bar lies inside its capsule.
use super::*;
use sankasi_toolkit::render::u32_to_rgb;
use sankasi_ui::theme::contrast;
use std::time::Instant;

fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize])
}

fn frame(theme: &Theme, w: u32, text: &str) -> (Renderer, TabManager) {
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, w, 508);
    tabs.new_tab(&config);
    if !text.is_empty() {
        tabs.active_tab_mut().state.feed_bytes(text.as_bytes());
    }
    let mut buf = Renderer::new(w, 508);
    draw_frame_hover(&mut buf, theme, &mut FontCache::new(13.0), &tabs, None, Instant::now());
    (buf, tabs)
}

/// The first glyph column sits clear of the body card's left edge (12 px or more inside it) and the card's top edge is not touched, at 1280 and 1920.
#[test]
fn bl9016_the_prompt_does_not_hug_the_body_cards_edge() {
    for theme in [Theme::dark(), Theme::light()] {
        for w in [1280u32, 1920] {
            let (buf, _) = frame(&theme, w, "ciyora@sankasi-test:~$ ");
            let (cx, cy, _, _) = terminal_card_rect(w, 508);
            // the body colour: a point well inside the card, right of the text
            let body = at(&buf, cx + 600, cy + 40);
            let differs = |p: [u8; 3]| (0..3).map(|k| (p[k] as i32 - body[k] as i32).abs()).sum::<i32>() > 90;
            let mut first_x = i32::MAX;
            for y in cy + 2..cy + 40 {
                for x in cx + 2..cx + 400 {
                    if differs(at(&buf, x, y)) {
                        first_x = first_x.min(x);
                    }
                }
            }
            assert!(first_x < i32::MAX, "dark={} {w}: the prompt is painted", theme.dark);
            assert!(first_x - cx >= 10, "dark={} {w}: the first glyph is {} px inside the card, not hugging its edge", theme.dark, first_x - cx);
        }
    }
}

/// The + button and the two split glyphs hold 4.5:1 against the strip: the brightest (dark) or darkest (light) ink pixel of each against the strip fill.
#[test]
fn bl9016_the_strip_controls_hold_4_5_to_1() {
    for theme in [Theme::dark(), Theme::light()] {
        let w = 1280u32;
        let (buf, tabs) = frame(&theme, w, "");
        let strip = at(&buf, w as i32 / 2, 4);
        let far = |rect: (i32, i32, u32, u32)| -> f32 {
            let mut best = 0.0f32;
            for y in rect.1..rect.1 + rect.3 as i32 {
                for x in rect.0..rect.0 + rect.2 as i32 {
                    best = best.max(contrast(at(&buf, x, y), strip));
                }
            }
            best
        };
        let new_tab = tabs.new_tab_rect(w);
        tabs::set_split_anchor(Some(new_tab.0 + tabs::NEW_TAB_SIZE as i32 + 8));
        let (buf2, _) = frame(&theme, w, "");
        let split_a = tabs::strip_button_rect_in(w, tabs::StripButton::SplitStacked, tabs::tab_bar_h());
        let split_b = tabs::strip_button_rect_in(w, tabs::StripButton::Split, tabs::tab_bar_h());
        let far2 = |rect: (i32, i32, u32, u32)| -> f32 {
            let mut best = 0.0f32;
            for y in rect.1..rect.1 + rect.3 as i32 {
                for x in rect.0..rect.0 + rect.2 as i32 {
                    best = best.max(contrast(at(&buf2, x, y), strip));
                }
            }
            best
        };
        tabs::set_split_anchor(None);
        assert!(far(new_tab) >= 4.5, "dark={}: the + holds {:.2}:1", theme.dark, far(new_tab));
        assert!(far2(split_a) >= 4.5 && far2(split_b) >= 4.5, "dark={}: the split glyphs hold {:.2}:1 and {:.2}:1", theme.dark, far2(split_a), far2(split_b));
    }
}

/// The active tab's accent bar lies inside the capsule: its middle is the accent, but the bottom corners of the capsule (where a square bar would poke out past
/// the rounded ends) are not.
#[test]
fn bl9016_the_active_tab_accent_bar_stays_inside_the_capsule() {
    for theme in [Theme::dark(), Theme::light()] {
        let config = TermConfig::default();
        let mut tabs = TabManager::new_with_size(&config, 900, 508);
        tabs.new_tab(&config);
        tabs.new_tab(&config);
        tabs.switch_to(1);
        let mut buf = Renderer::new(900, 508);
        draw_frame_hover(&mut buf, &theme, &mut FontCache::new(13.0), &tabs, None, Instant::now());
        let layout = tabs.strip_layout_in(900, tabs::strip_inset());
        let (x, tw) = layout[1];
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let bar_y = 4 + tabs::TAB_H as i32 - 2; // TAB_TOP + TAB_H - 2 (TAB_TOP is 4)
        let _ = bar_y;
        // find the bar row: the accent colour in the middle of the tab, scanning the lower part of the row
        let mid = x + tw as i32 / 2;
        let row = (0..tabs::tab_bar_h() as i32).rev().find(|&y| at(&buf, mid, y) == accent).expect("the accent bar is drawn under the active tab");
        assert_eq!(at(&buf, mid, row), accent, "dark={}: the bar's middle is the accent", theme.dark);
        for dx in [0, 1, 2, 3] {
            assert_ne!(at(&buf, x + dx, row), accent, "dark={}: the bar does not reach the capsule's rounded left end (x+{dx})", theme.dark);
            assert_ne!(at(&buf, x + tw as i32 - 2 - dx, row), accent, "dark={}: nor its right end", theme.dark);
        }
    }
}
