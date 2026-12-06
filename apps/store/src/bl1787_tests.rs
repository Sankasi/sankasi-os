//! BL1787: Store cards use the flat card material (no vertical gradient ramp in the header), long titles wrap to two lines
//! before they are cut, and the full title is the tooltip while the card is hovered. Painted through the production card path.
use super::*;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_ui::theme::Theme;

const LONG: &str = "Sankasi Extended Photo Layout Studio"; // 36 chars
const FORTY: &str = "Sankasi Extended Photo Layout Studio Pro"; // 40 chars

fn state_with(name: &str) -> crate::state::StoreState {
    let mut s = crate::state::StoreState::new_for_test();
    s.discover_all = true;
    let app: crate::store_core::AppInfo = serde_json::from_value(serde_json::json!({
        "id": "x", "name": name, "summary": "A summary", "pkgname": "x", "origin": "sankasi-main", "categories": {"category": ["Utility"]},
    }))
    .unwrap();
    s.catalog = crate::store_core::Catalog::new(vec![app]);
    s
}

fn frame(state: &crate::state::StoreState, theme: &Theme, scale: u32) -> Renderer {
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled(1200, 800, scale);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    draw(std::time::Instant::now(), &mut buf, theme, &mut font, 0, 0, 1200, 772, state);
    buf
}

fn px(buf: &Renderer, x: i32, y: i32, scale: u32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[(y as u32 * scale) as usize * w as usize + (x as u32 * scale) as usize])
}

/// Rows (logical y) of the name column that carry text ink.
fn ink_rows(buf: &Renderer, scale: u32, x0: i32, x1: i32, y0: i32, y1: i32, bg: [u8; 3]) -> Vec<i32> {
    (y0..y1).filter(|&y| (x0..x1).any(|x| { let c = px(buf, x, y, scale); c != bg && c.iter().zip(bg.iter()).any(|(a, b)| (*a as i32 - *b as i32).abs() > 60) })).collect()
}

#[test]
fn a_forty_character_title_renders_on_two_lines_and_exposes_its_full_text_as_the_tooltip() {
    assert_eq!(FORTY.len(), 40);
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1u32, 2] {
            let (cx, cy, cw, _) = crate::browse_model::card_rect_t(0, 1200, crate::browse_model::grid_top(true));
            let raised = sankasi_toolkit::controls::raised(&theme);
            let (x0, x1) = (cx + 76, cx + cw - 20);
            let long = frame(&state_with(FORTY), &theme, scale);
            let short = frame(&state_with("Files"), &theme, scale);
            // BL4600: BL4514 compacted card title positions — single-line at cy+12,
            // two-line at cy+6 and cy+22, line height 16. Scan cy+4..cy+28 to cover
            // both cases without catching the origin line at cy+30/38.
            let rows = |b: &Renderer| ink_rows(b, scale, x0, x1, cy + 4, cy + 28, raised);
            let (long_rows, short_rows) = (rows(&long), rows(&short));
            let bands = |r: &[i32]| r.windows(2).filter(|w| w[1] - w[0] > 1).count() + usize::from(!r.is_empty());
            assert_eq!(bands(&long_rows), 2, "the long title paints two text lines at scale {scale}: rows {long_rows:?}");
            assert_eq!(bands(&short_rows), 1, "a short title stays on one line");
            // the tooltip carries the full, normalised title
            let mut font = FontCache::new(13.0);
            assert_eq!(crate::design::title_tooltip(&mut font, FORTY, cw - 76 - 16), Some(FORTY.to_string()));
            assert_eq!(crate::design::title_tooltip(&mut font, "Files", cw - 76 - 16), None, "a title that fits needs none");
            // the bubble itself: the full title, wrapped, painted on the card surface with a hairline
            let mut tip = Renderer::new_scaled(300, 120, scale);
            tip.clear(theme.token("bg").unwrap_or(theme.bg));
            let lines = crate::design::wrap_lines(&mut font, FORTY, cw - 2 * 16 - 16, 3);
            assert!(lines.len() >= 2 && lines.join(" ") == FORTY, "all of the title is in the tooltip: {lines:?}");
            crate::design::draw_tooltip(&mut tip, &theme, &mut font, 10, 10, &lines);
            assert_eq!(px(&tip, 13, 22, scale), raised, "the bubble is card material");
            assert!(ink_rows(&tip, scale, 14, 280, 12, 50, raised).len() > 10, "its text is painted");
        }
    }
}

#[test]
fn the_card_header_is_flat_material_with_no_vertical_gradient_ramp() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1u32, 2] {
            let b = frame(&state_with("Files"), &theme, scale);
            let (cx, cy, cw, _) = crate::browse_model::card_rect_t(0, 1200, crate::browse_model::grid_top(true));
            let x = cx + cw - 24; // right of the text, above the button
            let samples: Vec<[u8; 3]> = (cy + 3..cy + 30).step_by(3).map(|y| px(&b, x, y, scale)).collect();
            let spread = samples.iter().map(|c| (0..3).map(|k| c[k].abs_diff(samples[0][k])).max().unwrap()).max().unwrap();
            let max_step = samples.windows(2).map(|w| w[0].iter().zip(w[1].iter()).map(|(a, b)| a.abs_diff(*b)).max().unwrap()).max().unwrap();
            assert!(max_step <= 2 && spread <= 3, "no vertical ramp down the header: {samples:?}");
        }
    }
}
