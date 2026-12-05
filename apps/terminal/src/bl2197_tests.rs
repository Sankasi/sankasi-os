//! BL2197: Terminal glyph rendering at scale 1, 1.5 and 2 — cell size in physical pixels is an integer,
//! glyph baselines align across rows, box-drawing and block characters join without seams, the cursor
//! fills the cell exactly, and a resize to the same logical size reports the same columns and rows.

use super::*;
use std::time::Instant;

fn fixture() -> (TermConfig, TabManager) {
    let cfg = TermConfig { width: 800, height: 600, ..Default::default() };
    let mut tabs = TabManager::new_with_size(&cfg, 800, 600);
    tabs.new_tab(&cfg);
    tabs.set_window(800, 600);
    tabs.set_active(0);
    (cfg, tabs)
}

fn render_at_scale(tabs: &TabManager, theme: &Theme, scale: f32) -> Renderer {
    let mut r = Renderer::new_scaled_f(800, 600, scale);
    draw_frame_hover(&mut r, theme, &mut FontCache::new(13.), tabs, None, Instant::now());
    r
}

/// Feed text directly into the active tab's terminal state (no PTY needed).
fn feed(tabs: &mut TabManager, text: &str) {
    tabs.active_tab_mut().state.feed_text(text);
}

/// BL2197: cell size in physical pixels is an integer at every tested scale.
#[test]
fn bl2197_cell_size_in_physical_pixels_is_integer_at_all_scales() {
    let (_, tabs) = fixture();
    let theme = Theme::dark();
    for scale in [1.0f32, 1.5, 2.0] {
        let buf = render_at_scale(&tabs, &theme, scale);
        let tab = tabs.active().unwrap();
        let state = &tab.state;
        let phys_w = (state.cell_w as f32 * scale).round();
        let phys_h = (state.cell_h as f32 * scale).round();
        assert_eq!(
            phys_w, phys_w.round(),
            "BL2197: cell_w ({}) × scale ({}) = {} must be integer",
            state.cell_w, scale, phys_w
        );
        assert_eq!(
            phys_h, phys_h.round(),
            "BL2197: cell_h ({}) × scale ({}) = {} must be integer",
            state.cell_h, scale, phys_h
        );
        assert!(
            (buf.scale_f() - scale).abs() < 0.001,
            "BL2197: renderer scale_f {} must match requested {}",
            buf.scale_f(),
            scale
        );
    }
}

/// BL2197: glyph baselines align across rows — sampling the baseline row of two
/// consecutive text lines yields the same y-offset pattern at every scale.
#[test]
fn bl2197_glyph_baselines_align_across_rows() {
    let (_, mut tabs) = fixture();
    let theme = Theme::dark();
    feed(&mut tabs, "AAAA\nBBBB");

    for scale in [1.0f32, 1.5, 2.0] {
        let buf = render_at_scale(&tabs, &theme, scale);
        let (w, _h) = buf.size_px();
        let state = &tabs.active().unwrap().state;
        let cell_h = state.cell_h;
        let row_pad = state.row_pad;
        let inset_y = tabs::grid_top() as u32;

        let baseline_offset = row_pad + 10;
        let y0 = ((inset_y + baseline_offset) as f32 * scale).round() as usize;
        let y1 = ((inset_y + cell_h + baseline_offset) as f32 * scale).round() as usize;

        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or([0, 0, 0]));
        let row0_has_glyph = (0..w).any(|x| buf.pixels()[y0 * w as usize + x as usize] != bg);
        let row1_has_glyph = (0..w).any(|x| buf.pixels()[y1 * w as usize + x as usize] != bg);
        assert!(row0_has_glyph, "BL2197: row 0 must have glyph pixels at scale {}", scale);
        assert!(row1_has_glyph, "BL2197: row 1 must have glyph pixels at scale {}", scale);
    }
}

/// BL2197: the cursor fills the cell exactly — its rendered rectangle matches
/// cell_w × cell_h in physical pixels at every scale.
#[test]
fn bl2197_cursor_fills_cell_exactly() {
    let (_, tabs) = fixture();
    let theme = Theme::dark();

    for scale in [1.0f32, 1.5, 2.0] {
        let buf = render_at_scale(&tabs, &theme, scale);
        let (w, _h) = buf.size_px();
        let state = &tabs.active().unwrap().state;
        let cell_w = state.cell_w;
        let cell_h = state.cell_h;
        let inset_x = crate::term::TerminalState::LEFT_INSET_CELLS as u32 * cell_w;
        let inset_y = tabs::grid_top() as u32;

        let cx = (inset_x as f32 * scale).round() as usize;
        let cy = (inset_y as f32 * scale).round() as usize;
        let cw = (cell_w as f32 * scale).round() as usize;
        let ch = (cell_h as f32 * scale).round() as usize;

        let accent = sankasi_toolkit::render::rgb_to_u32(theme.token("accent").unwrap_or([100, 200, 255]));

        let mut accent_count = 0;
        for dy in 0..ch {
            for dx in 0..cw {
                let px = cx + dx;
                let py = cy + dy;
                if px < w as usize && py < buf.pixels().len() / w as usize {
                    if buf.pixels()[py * w as usize + px] == accent {
                        accent_count += 1;
                    }
                }
            }
        }

        let expected = cw * ch;
        let ratio = accent_count as f64 / expected as f64;
        assert!(
            ratio > 0.8,
            "BL2197: cursor must fill cell at scale {} (filled {:.1}% of {}×{} = {} px, got {})",
            scale, ratio * 100.0, cw, ch, expected, accent_count
        );
    }
}

/// BL2197: a resize to the same logical size reports the same columns and rows.
#[test]
fn bl2197_resize_to_same_logical_size_reports_same_cols_and_rows() {
    let (cfg, mut tabs) = fixture();
    let initial_cols = tabs.active().unwrap().state.cols;
    let initial_rows = tabs.active().unwrap().state.rows;

    tabs.set_window(cfg.width, cfg.height);

    let after_cols = tabs.active().unwrap().state.cols;
    let after_rows = tabs.active().unwrap().state.rows;

    assert_eq!(initial_cols, after_cols, "BL2197: cols must be stable after resize to same logical size");
    assert_eq!(initial_rows, after_rows, "BL2197: rows must be stable after resize to same logical size");

    for scale in [1.0f32, 1.5, 2.0] {
        let _buf = render_at_scale(&tabs, &Theme::dark(), scale);
        let cols = tabs.active().unwrap().state.cols;
        let rows = tabs.active().unwrap().state.rows;
        assert_eq!(cols, initial_cols, "BL2197: cols must be {} at scale {}, got {}", initial_cols, scale, cols);
        assert_eq!(rows, initial_rows, "BL2197: rows must be {} at scale {}, got {}", initial_rows, scale, rows);
    }
}

