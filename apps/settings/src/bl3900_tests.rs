//! BL3900: the "Learn more" link of the pane title row sits right of the title and its description with a 16 px gutter,
//! is drawn at 13 px (not in the 20 px title font), and the icon after it is the external-link line glyph, not a solid block.
use crate::{host, layout, panels::settings_links as sl, state::SettingsState, PANELS};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

const WIN_W: u32 = 910;

fn row(scale: f32, panel: usize) -> (Renderer, SettingsState) {
    let mut state = SettingsState::new();
    state.set_active_panel(panel);
    let mut buf = Renderer::new_scaled_f(WIN_W, 40, scale);
    let theme = Theme::dark();
    buf.fill_rect(0, 0, WIN_W, 40, theme.token("window").unwrap_or(theme.panel));
    crate::draw_title_row_content(&mut buf, &theme, &state);
    (buf, state)
}

fn is_ink(buf: &Renderer, bg: u32, x: i32, y: i32) -> bool {
    buf.pixels()[buf.px(y) as usize * buf.size_px().0 as usize + buf.px(x) as usize] != bg
}

#[test]
fn bl3900_learn_more_clears_the_title_and_has_no_solid_block() {
    let theme = Theme::dark();
    for scale in [1.0f32, 2.0] {
        for panel in 0..PANELS.len().min(6) {
            let (buf, state) = row(scale, panel);
            let bg = buf.pixels()[buf.px(layout::ROW_H - 2) as usize * buf.size_px().0 as usize + buf.px(WIN_W as i32 - 4) as usize];
            let (lx, ly, lw, lh) = sl::learn_more_rect(crate::learn_more_area_w(WIN_W), layout::ROW_H as u32);
            let (lx, ly) = (lx as i32 + 240, ly as i32);
            // right-aligned with the 16 px gutter
            assert_eq!(lx + lw as i32 + sl::GUTTER as i32, layout::sidebar_toggle(WIN_W as i32).0, "the link ends 16 px before the collapse control");
            // the label is 13 px: its ink is at most 13 px tall, nowhere near the 20 px title
            let label_w = sl::label_width() as i32;
            let (mut top, mut bot) = (i32::MAX, i32::MIN);
            for y in 0..layout::ROW_H { for x in lx..lx + label_w { if is_ink(&buf, bg, x, y) { top = top.min(y); bot = bot.max(y); } } }
            assert!(top <= bot && bot - top + 1 <= 14, "scale {scale} panel {panel}: label ink spans {top}..{bot}");
            // the icon: ink, but never a solid 16 x 16 block (the old fill_rect), and the label text is not covered by it
            let ix = lx + label_w + sl::LABEL_ICON_GAP as i32;
            let mut filled = 0; let total = (sl::ICON_SIZE * sl::ICON_SIZE) as i32;
            for y in ly..ly + sl::ICON_SIZE as i32 { for x in ix..ix + sl::ICON_SIZE as i32 { if is_ink(&buf, bg, x, y) { filled += 1; } } }
            assert!(filled > total / 10 && filled < total * 6 / 10, "scale {scale} panel {panel}: icon covers {filled}/{total}");
            // the "o" of the label: ink in its last glyph columns stays (nothing solid over x = ix-4..ix)
            let mut solid_rows = 0;
            for y in ly..ly + lh as i32 { if (ix - 3..ix).all(|x| is_ink(&buf, bg, x, y)) { solid_rows += 1; } }
            assert!(solid_rows < 8, "scale {scale} panel {panel}: a solid block touches the label");
            // the link is 16 px clear of the title and its description: no ink between them and the link
            let title_w = sankasi_toolkit::text::with_semibold(crate::PAGE_TITLE_PX, |f| f.measure(PANELS[state.active_panel_index()].label()).ceil() as i32);
            assert!(lx >= host::header::TITLE_X + title_w + 16, "the link starts at {lx}, the title ends at {}", host::header::TITLE_X + title_w);
            for y in 0..layout::ROW_H { for x in lx - 16..lx { assert!(!is_ink(&buf, bg, x, y), "scale {scale} panel {panel}: ink in the 16 px gutter at ({x},{y})"); } }
            let _ = &theme;
        }
    }
}

#[test]
fn bl3900_click_target_covers_the_measured_label_and_icon() {
    let (_, _, w, _) = sl::learn_more_rect(670, layout::ROW_H as u32);
    assert_eq!(w, sl::label_width() + sl::LABEL_ICON_GAP + sl::ICON_SIZE);
    assert!(sl::label_width() > 50 && sl::label_width() < 110, "13 px label width {}", sl::label_width());
}

/// BL3931: in the non-unified layout the "Learn more" link sits on the title's own 26 px line (y 16..42), not across the line below it:
/// the first painted pixel of the body is then the body's (bl994 measures the same).
#[test]
fn bl3931_the_learn_more_link_stays_inside_the_title_line_in_the_non_unified_layout() {
    layout::set_unified(false);
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 400);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    crate::panels::hits::clear();
    let panel = crate::panels::Panel::Sound;
    panel.draw_with_focus(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 596, 0);
    let hit = crate::panels::hits::all().into_iter().find(|h| matches!(h.act, crate::panels::hits::Act::LearnMore(_))).expect("the link is registered");
    layout::set_unified(false);
    // (the registered target is padded to 28 px: its centre is the link's)
    let centre = hit.y + hit.h as i32 / 2;
    assert!((16 + 5..16 + 26 - 5).contains(&centre), "the link is centred at {centre} on the title line 16..42");
}
