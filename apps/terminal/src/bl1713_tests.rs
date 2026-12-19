//! BL1713: the terminal's chrome reads as one block: the strip's top edge has no divider row, the split and new-tab
//! buttons are one right-hand group inside the strip and work, the footer text is 4.5:1, the active tab keeps its accent bar.
use super::*;
use sankasi_ui::theme::contrast;

const W: u32 = 900;

fn manager(config: &TermConfig) -> TabManager {
    let mut tm = TabManager::new(config);
    if tm.len() == 0 {
        tm.new_tab(config);
    }
    tm
}

fn render(theme: &Theme, scale: u32) -> (Renderer, TabManager) {
    let config = TermConfig::default();
    let tabs = manager(&config);
    let mut buf = Renderer::new_scaled(W, 320, scale);
    let mut font = FontCache::new(13.0);
    draw_frame(&mut buf, theme, &mut font, &tabs);
    (buf, tabs)
}

fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize])
}

#[test]
fn the_split_and_new_tab_buttons_are_one_group_at_the_strip_end_and_do_their_jobs() {
    let split = tabs::strip_button_rect(W, tabs::StripButton::Split);
    let new = tabs::strip_button_rect(W, tabs::StripButton::NewTab);
    // BL2412: buttons are 22 × 22, vertically centred in the bar band.
    let btn = tabs::STRIP_BTN;
    assert_eq!((split.2, split.3, new.2, new.3), (btn, btn, btn, btn), "BL2412: 22 × 22 icon buttons");
    assert!(split.0 >= (W - tabs::STRIP_RIGHT_GROUP) as i32, "the split button is inside the strip's trailing group");
    assert_eq!(new.0 - (split.0 + btn as i32), 4, "side by side with the new-tab button");
    assert_eq!(new.0 + btn as i32 + 14, W as i32, "ending 14 px from the strip's edge (BL5292: STRIP_EDGE 14, was 8)");
    // tabs never run into the group
    let config = TermConfig::default();
    let mut tm = manager(&config);
    for _ in 0..12 {
        tm.new_tab(&config);
    }
    let layout = tm.strip_layout_in(W, 0);
    let last = layout.last().unwrap();
    assert!(last.0 + last.1 as i32 <= split.0, "the last tab ends before the split button: {last:?} vs {}", split.0);
    // hit testing
    assert_eq!(tabs::strip_button_hit(W, split.0 as f64 + 5.0, 10.0), Some(tabs::StripButton::Split));
    // BL4108: the new-tab button follows the last tab, not this group
    assert_eq!(tabs::strip_button_hit(W, new.0 as f64 + 5.0, 10.0), None);
    let (nx, ny, _, _) = tm.new_tab_rect(W);
    assert!(tm.new_tab_hit(W, nx as f64 + 5.0, ny as f64 + 5.0));
    assert_eq!(tabs::strip_button_hit(W, 100.0, 10.0), None);
    assert!(tm.strip_hit(W, split.0 as f64 + 5.0, 10.0).is_none(), "a tab is not hit under the buttons");
    // the actions are the terminal's own
    let mut tm = manager(&config);
    let tabs_before = tm.len();
    strip_button_action(&mut tm, &config, tabs::StripButton::NewTab);
    assert_eq!(tm.len(), tabs_before + 1, "the + button opens a tab");
    let panes = tm.active_pane_count();
    strip_button_action(&mut tm, &config, tabs::StripButton::Split);
    assert_eq!(tm.active_pane_count(), panes + 1, "the split button splits the active tab");
}

#[test]
fn the_strip_has_no_divider_row_at_its_top_and_the_buttons_are_painted() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1u32, 2] {
            let (buf, _tm) = render(&theme, scale);
            let strip_bg = theme.token("surface").unwrap_or(theme.panel);  // BL5222/BL5292 (newer than BL4108): the strip is the flat `surface` token (frosted on the glass pass), not `titlebar`
            let s = scale as i32;
            // rows 0..3 (above the tab pills): one uniform chrome material, no hairline between the bars
            for y in 0..3 * s {
                for x in 0..(W as i32 * s) {
                    assert_eq!(px(&buf, x, y), strip_bg, "row {y} is plain chrome at x={x}, scale {scale}");
                }
            }
            // the two buttons have ink
            let (_, tm) = (0, &_tm);
            for b in [tabs::StripButton::Split, tabs::StripButton::NewTab] {
                let (x, y, w, h) = if b == tabs::StripButton::NewTab { tm.new_tab_rect(W) } else { tabs::strip_button_rect(W, b) };
                let ink = ((y * s)..((y + h as i32) * s)).flat_map(|py| ((x * s)..((x + w as i32) * s)).map(move |px_| (px_, py))).filter(|&(ax, ay)| px(&buf, ax, ay) != strip_bg).count();
                assert!(ink > 10, "{b:?} is painted at scale {scale}");
            }
        }
    }
}

#[test]
fn the_footer_text_is_4_5_to_1_and_the_active_tab_keeps_its_accent_bar() {
    for theme in [Theme::dark(), Theme::light()] {
        let bg = theme.token("surface").unwrap_or(theme.panel);  // BL5222/BL5292 (newer than BL4108): the strip is the flat `surface` token (frosted on the glass pass), not `titlebar`
        let ink = status_ink(&theme, bg);
        assert!(contrast(ink, bg) >= 4.5, "footer ink {ink:?} on {bg:?}: {:.2}:1", contrast(ink, bg));
        // it is the secondary (muted) token unless that is too faint
        assert!(contrast(theme.mut_, bg) >= 4.5 || ink != theme.mut_);
        // painted: the status strip uses it
        // BL3783: BL4113 removed the footer (STATUS_H=0); this assertion is obsolete.
        // The active tab accent bar test remains valid below.
        // the active tab's underline is the accent
        let (buf, tm) = render(&theme, 1);
        let layout = tm.strip_layout_in(W, tabs::strip_inset());
        let (x, _) = layout[tm.active_index()];
        let accent = theme.token("accent").unwrap();
        assert_eq!(px(&buf, x + 24, tabs::tab_bar_h() as i32 - 5), accent, "the active tab's bar stays accent");
    }
}

#[test]
fn the_strip_buttons_are_keyboard_reachable_and_activate_the_terminals_own_actions() {
    use crate::focusnav::{Action, Outcome, TerminalFocus};
    use sankasi_toolkit::window::Modifiers;
    let config = TermConfig::default();
    let mut tm = manager(&config);
    let rail = rail::Rail::new(rail::RailMode::Hidden);
    let mut focus = TerminalFocus::default();
    focus.sync(&tm, &rail, &config, (W, 300));
    let m = Modifiers::default();
    focus.key(64, &Modifiers { ctrl: true, ..m }); // BL10039: Ctrl+F6 into the controls: tab-0
    let mut seen = vec![];
    for _ in 0..8 {
        if let Some(k) = focus.fm.focused_key() {
            seen.push(k.to_string());
        }
        if matches!(focus.fm.focused_key(), Some("split")) {
            break;
        }
        focus.key(15, &m);
    }
    assert!(seen.contains(&"split".to_string()), "Tab reaches the split button: {seen:?}");
    assert!(matches!(focus.key(28, &m), Outcome::Activate(Action::Split)));
    focus.key(15, &m);
    assert_eq!(focus.fm.focused_key(), Some("new-tab"), "then the new-tab button");
    let Outcome::Activate(a) = focus.key(28, &m) else { panic!("Enter activates") };
    assert_eq!(a, Action::NewTab);
    let tabs_before = tm.len();
    focus.activate(a, &mut tm, &rail, &config);
    assert_eq!(tm.len(), tabs_before + 1);
    focus.activate(Action::Split, &mut tm, &rail, &config);
    assert!(tm.active_pane_count() >= 2);
}

/// BL4049 (design; supersedes BL4017's expansion), rendered at scale 2: a single tab in a wide strip is capped at 240 px and sits at the left of the strip: its accent
/// bar is no longer than the tab, which is no wider than 240 px, and starts at the strip's inset, so the close button is not carried across the window.
#[test]
fn bl4049_a_single_tab_is_capped_at_240_px_and_left_aligned_at_scale_2() {
    let theme = Theme::dark();
    let (buf, tm) = render(&theme, 2);
    let accent = theme.token("accent").unwrap();
    let y = (tabs::tab_bar_h() as i32 - 5) * 2;
    let (w, _) = buf.size_px();
    let on: Vec<i32> = (0..w as i32).filter(|&x| px(&buf, x, y) == accent).collect();
    assert!(!on.is_empty(), "the accent bar is painted");
    let run = (on.last().unwrap() - on.first().unwrap() + 1) as f32 / 2.0;
    let layout = tm.strip_layout_in(W, tabs::strip_inset());
    let (left, tab_w) = layout[tm.active_index()];
    assert!(tab_w <= 240, "the laid-out tab is at most 240 px: {tab_w}");
    assert!(run <= 241.0 && run <= tab_w as f32 + 1.0, "the painted accent bar ({run} px) is within the 240 px tab ({tab_w} px)");
    assert_eq!(left, tabs::strip_inset() as i32, "the tab starts at the strip's inset");
    assert!((on[0] as f32 / 2.0) < left as f32 + 40.0, "and the bar is at the left: {}", on[0] as f32 / 2.0);
}
