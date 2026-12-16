//! BL9943: the launcher's tab chip ("All apps" and its Tab glyph) has the same padding left and right of its label.
use super::*;
use crate::launcher_grid as lg;
use tiny_skia::{Color, Pixmap};

const DARK: [u8; 3] = [0x22, 0x27, 0x30];
const LIGHT: [u8; 3] = [0xE8, 0xEA, 0xEE];
const PW: f32 = 584.0;
const PH: f32 = 480.0;

fn render(tab: usize, dark: bool, ink: [u8; 3], scale: f32) -> Pixmap {
    let (pw, ph) = (PW, PH);
    let list = [];
    let (bg, fg) = (if dark { DARK } else { LIGHT }, ink);
    let mut pm = Pixmap::new((pw * scale) as u32, (ph * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(bg[0], bg[1], bg[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let sel = SelectionSpec::from_theme(&sankasi_ui::theme::Theme::dark());
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: &list, query: "", tab, recents: &[],
        scroll: 0.0, scrolling: false, scroll_to: None, hover: None, press: None, selected_raw: -1,
        running: vec![], reduce_motion: true,
        fg, mut_: [0x9A, 0xA0, 0xA8], accent: [0x6E, 0xA8, 0xD7],
        hover_c: [0x2A, 0x2F, 0x38],
        sel,
        menu_edge_alpha: material_value("popover", "edge_alpha", true, 0.12),
        menu: None, menu_hover: None, menu_pinned: false, info: None,
        panel: bg, line: [0x3A, 0x40, 0x4A], rows: vec![],
        drag: None, combine: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
        folders: vec![], folder: None,
                hover_start: None,
    };
    draw_launcher(&mut ctx, &mut pm, pw, ph, scale);
    pm
}

/// The space between the chip's ends and its label's first and last columns, in logical px. The label's pixels are the ones that
/// change with the ink (two renders that differ in nothing else), so the chip's own shading does not count.
fn gaps(tab: usize, dark: bool, scale: f32) -> (f32, f32) {
    let (a, b) = (render(tab, dark, [0; 3], scale), render(tab, dark, [255; 3], scale));
    let name = if tab == 0 { "All apps" } else { lg::TABS[tab] };
    let mut text = crate::text::TextRenderer::new(13.0);
    text.metrics = cosmic_text::Metrics::new(lg::LABEL_SIZE, lg::LABEL_LINE_H);
    let cw = text.measure_width(&format!("{name}  \u{21E5}")) + 20.0;
    let right = PW - lg::PAD - 6.0;
    let left = right - cw;
    let rows = (lg::PAD * scale) as u32..((lg::PAD + lg::SEARCH_H) * scale) as u32;
    let cols: Vec<u32> = ((left * scale) as u32..(right * scale).ceil() as u32)
        .filter(|&x| rows.clone().any(|y| a.pixel(x, y).unwrap().green().abs_diff(b.pixel(x, y).unwrap().green()) > 40))
        .collect();
    (cols[0] as f32 / scale - left, right - (cols[cols.len() - 1] + 1) as f32 / scale)
}

#[test]
fn bl9943_the_tab_chips_label_has_equal_padding_on_both_sides() {
    for dark in [true, false] {
        for scale in [1.0, 1.5, 2.0] {
            for tab in 0..lg::TABS.len() {
                let (l, r) = gaps(tab, dark, scale);
                assert!((l - r).abs() <= 2.0, "tab {tab} at {scale}x (dark {dark}): {l} px left, {r} px right");
                assert!(l >= 8.0 && r >= 8.0, "tab {tab} at {scale}x (dark {dark}): {l} px left, {r} px right");
            }
        }
    }
}
