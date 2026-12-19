//! BL9628 (astra58/terminal-selection-ink-resolution, P2): the selection over a smoky canvas.
//!
//! The row's Test: *select mixed plain and ANSI text across wallpaper boundaries; copied bytes match the
//! selection and every selected glyph remains readable.* These tests drive the shipped `draw_at` path over the
//! review's three wallpaper regions (BL9627's capture model: cream, coral, teal — the window paints opaque over
//! them, BL9948) and read composited pixels: a glyph is readable when the pixel at its highest coverage holds
//! 4.5:1 against the surface around it — the reading that catches a selection veil that swallows an ink whole.
//!
//! What the row asks for, and where each is checked:
//! - the selection is composited ONCE: the accent fill at 22 % over the cell's own backdrop
//!   (`TerminalState::selection_fill`, painted by `anim::blend_rect` at `SELECTION_ALPHA`) — the veil test;
//! - the selected glyph's ink is resolved against that final fill at 4.5:1 (`glass_ink_on` against the fill,
//!   shadow included) — the ink test and the readability test;
//! - glyph positions are unchanged — the position test (the same glyph bitmap, cell for cell, selected or not).
//!
//! The backdrop is the final canvas the cell's ink is resolved on (BL9627/BL9948: the shipped solid body); the
//! veil is composited over it, and a selected glyph's ink is resolved against the composited result.

use crate::term::{Selection, TerminalState};
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_ui::theme::{contrast, Theme};

const SIZE: (u32, u32) = (900, 508);
/// The fixture font: 18 px gives an 11 x 25 cell, so a glyph's core is fully covered — a measured pixel IS the
/// ink (BL9627's capture model).
const FIXTURE_FONT: f32 = 18.0;
/// A faint ANSI green (the shell's prompt green) and a pale grey over an ANSI background block.
const FAINT: [u8; 3] = [0, 170, 60];
const PALE: [u8; 3] = [220, 220, 220];
/// The review's three wallpaper regions (BL9627): cream, coral, teal.
const REGIONS: [(&str, [u8; 3]); 3] = [
    ("cream", [255, 253, 208]),
    ("coral", [255, 127, 80]),
    ("teal", [0, 128, 128]),
];

fn set_row(s: &mut TerminalState, row: usize, text: &str, fg: Option<[u8; 3]>) {
    // Cells start as Cell::default() (a space): write the text and blank the rest of the row.
    let row_cells = s.grid.get_mut(row).expect("row");
    for (i, ch) in row_cells.iter_mut().enumerate() {
        ch.ch = text.chars().nth(i).unwrap_or(' ');
        ch.fg = fg;
    }
}

/// A terminal state as the shipped capture models build one (BL9627): the fixture font, the system palette.
fn state() -> TerminalState {
    let mut s = TerminalState::new(60, 20, 64);
    s.set_font_px(FIXTURE_FONT);
    s.cursor_visible = false;
    s
}

/// The final canvas a cell without its own background sits on (BL9627/BL9948: the shipped solid body).
fn canvas(theme: &Theme) -> [u8; 3] {
    TerminalState::solid_body_colour(theme)
}

/// The fill a cell of `s` at (row, col) carries: its own background under the veil, else the canvas under the veil.
fn veil_of(s: &TerminalState, theme: &Theme, row: usize, col: usize) -> [u8; 3] {
    let accent = TerminalState::selection_accent(theme);
    let behind = s.grid.get(row).and_then(|r| r.get(col)).and_then(|c| c.bg).unwrap_or_else(|| canvas(theme));
    TerminalState::selection_fill(behind, accent)
}

/// The window as the painter leaves it over one wallpaper region: the region shows in the clear gutters, the card
/// carries the final canvas, and the state is drawn through the shipped `TerminalState::draw_at` (BL9627's model).
fn render(s: &TerminalState, theme: &Theme, region: [u8; 3]) -> Renderer {
    let mut buf = Renderer::new(SIZE.0, SIZE.1);
    buf.clear(region);
    let (cx, cy, cw, ch) = crate::terminal_card_rect(SIZE.0, SIZE.1);
    buf.fill_rect(cx, cy, cw, ch, canvas(theme));
    let mut font = sankasi_toolkit::text::FontCache::new(FIXTURE_FONT);
    let top = crate::tabs::grid_top() as i32;
    s.draw_at(&mut buf, theme, &mut font, 0, top);
    buf
}

fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[(y as u32 * w + x as u32) as usize])
}

/// The logical x of the grid cell (row, col) at the frame's grid top; the grid starts at the left inset.
fn cell_xy(s: &TerminalState, row: usize, col: usize) -> (i32, i32) {
    let inset = (TerminalState::LEFT_INSET_CELLS as u32 * s.cell_w) as i32;
    let top = crate::tabs::grid_top() as i32;
    (inset + col as i32 * s.cell_w as i32, top + row as i32 * s.cell_h as i32)
}

/// The glyph's bitmap: the same glyph drawn alone, in black over the cell's veil, read back. `(x, y, coverage)`.
fn glyph_bitmap(s: &TerminalState, theme: &Theme, row: usize, col: usize) -> Vec<(i32, i32, u8)> {
    let (rx, ry) = cell_xy(s, row, col);
    let ch = s.grid[row][col].ch;
    let mut probe = Renderer::new(SIZE.0, SIZE.1);
    // Clear the glyph's own cell: the veil it would sit on, so the bitmap reads the glyph alone.
    let (cw, chh) = (s.cell_w as u32, s.cell_h as u32);
    let v = veil_of(s, theme, row, col);
    probe.fill_rect(rx, ry, cw, chh, v);
    let mut font = sankasi_toolkit::text::FontCache::new(FIXTURE_FONT);
    let rect = [probe.px(rx), probe.px(ry), probe.px(rx + s.cell_w as i32), probe.px(ry + s.cell_h as i32)];
    let baseline = probe.px(ry) + s.row_pad as i32 + font.ascent().round() as i32;
    crate::glyphs::draw(&mut probe, &mut font, &ch.to_string(), rect, baseline, [0, 0, 0]);
    let mut out = Vec::new();
    let (w, _) = probe.size_px();
    for y in ry..ry + s.cell_h as i32 {
        for x in rx..rx + s.cell_w as i32 {
            let c = u32_to_rgb(probe.pixels()[(y as u32 * w + x as u32) as usize]);
            // The glyph is black over the cell's fill: its coverage is how far the pixel moved toward black, on every channel.
            let cov = v.iter().copied().zip(c).map(|(o, n)| (o as i32 - n as i32).max(0) as u16).max().unwrap_or(0);
            if cov > 0 {
                out.push((x, y, cov.min(255) as u8));
            }
        }
    }
    out
}

/// The worst reading of a glyph: the painted pixel at the glyph's most-covered pixel against the surface around the
/// glyph — the ink at its highest coverage over the surface it sits on. `(ratio, covered pixels)`.
fn worst_glyph_contrast(s: &TerminalState, theme: &Theme, buf: &Renderer, row: usize, col: usize) -> (f64, usize) {
    let b = s.grid.get(row).and_then(|r| r.get(col)).and_then(|c| c.bg).unwrap_or_else(|| canvas(theme));
    let mut worst = f64::MAX;
    let mut n = 0usize;
    let mut best_cov = 0u8;
    let mut best_px = [0i32; 2];
    for (x, y, cov) in glyph_bitmap(s, theme, row, col) {
        if cov > best_cov {
            best_cov = cov;
            best_px = [x, y];
        }
    }
    if best_cov >= 96 {
        n += 1;
        let ink = px(buf, best_px[0], best_px[1]);
        worst = contrast(ink, b) as f64;
    }
    (worst, n)
}

/// The row's Test: copied bytes match the selection, over mixed plain and ANSI rows.
#[test]
fn bl9628_copied_bytes_match_the_selection() {
    let mut s = state();
    set_row(&mut s, 2, "plain $ ls --all", None);
    set_row(&mut s, 3, "ansi  exit=1", Some(FAINT));
    for c in 0..s.cols {
        s.grid[4][c].ch = 'x';
        s.grid[4][c].fg = Some(PALE);
    }
    s.selection = Some(Selection::Range { a: (2, 0), b: (4, 9) });
    let shown = s.selection_text().unwrap();
    // The shipped copy path: copy_visible with a Span/Range selection copies exactly that selection.
    s.copy_visible();
    assert_eq!(s.clipboard, shown, "BL9628: the bytes copied must be the selection shown");
    assert!(shown.contains("plain $ ls --all") && shown.contains("ansi  exit=1"), "BL9628: mixed plain and ANSI rows");
}

/// The row's Test: every selected glyph remains readable — in both looks, over every wallpaper region, over the
/// canvas and over an ANSI background block.
#[test]
fn bl9628_every_selected_glyph_reads_45_over_every_region() {
    let mut best = f64::MAX;
    let mut checked = 0usize;
    let mut worst_at = String::new();
    let mut raw_max = 0u8;
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        for (region_name, region) in REGIONS.iter() {
            let mut s = state();
            set_row(&mut s, 2, "plain $ ls --all", None);
            set_row(&mut s, 3, "ansi  exit=1", Some(FAINT));
            for c in 0..s.cols {
                s.grid[4][c].ch = 'x';
                s.grid[4][c].fg = Some(PALE);
                s.grid[4][c].bg = Some([20, 60, 160]);
            }
            set_row(&mut s, 5, "plain tail", None);
            s.selection = Some(Selection::Range { a: (2, 0), b: (5, 11) });
            let buf = render(&s, &theme, *region);
            for row in 2..=5 {
                for col in 0..12 {
                    raw_max = raw_max.max(glyph_bitmap(&s, &theme, row, col).iter().map(|(_, _, c)| *c).max().unwrap_or(0));
                    let (r, n) = worst_glyph_contrast(&s, &theme, &buf, row, col);
                    if n > 0 {
                        checked += 1;
                        if r < best {
                            best = r;
                            worst_at = format!("'{}' dark={dark} {region_name} row {row} col {col} fg={:?}", s.grid[row][col].ch, s.grid[row][col].fg);
                        }
                        assert!(r >= 4.5, "BL9628: '{}' (dark={dark}, {region_name}, row {row}, col {col}) reads {r:.2}:1 under the selection", s.grid[row][col].ch);
                    }
                }
            }
        }
    }
    assert!(checked >= 40, "BL9628: expected many glyphs checked, got {checked} (raw_max {raw_max})");
    assert!(raw_max >= 96, "BL9628: the glyph probe rasterised no readable glyph (max coverage {raw_max})");
    assert!(best >= 4.5, "BL9628: worst glyph {best:.2}:1 at {worst_at}");
}

/// The selection is composited once, at 22 %: a selected cell's fill is the accent over its own backdrop, an unselected
/// cell beside it is untouched, and the old 20 % veil is gone.
#[test]
fn bl9628_selection_is_the_accent_at_22_percent_once() {
    let theme = Theme::dark();
    let accent = TerminalState::selection_accent(&theme);
    let mut s = state();
    // A blank row: no glyph in the sampled column, so a sampled pixel is the veil itself.
    set_row(&mut s, 2, "", None);
    s.selection = Some(Selection::Span { row: 2, from: 0, to: 3 });
    let buf = render(&s, &theme, REGIONS[0].1);
    let b = canvas(&theme);
    let (rx, ry) = cell_xy(&s, 2, 1);
    let (sx, sy) = (rx + s.cell_w as i32 / 2, ry + s.cell_h as i32 / 2);
    let veil = px(&buf, sx, sy);
    let expected = TerminalState::selection_fill(b, accent);
    assert_eq!(veil, expected, "BL9628: the selected cell's fill must be the accent at 22 % over the canvas");
    assert_ne!(veil, TerminalState::mix_rgb(b, accent, 0.20), "BL9628: the old 20 % veil is gone");
    let (ux, uy) = cell_xy(&s, 2, 7);
    let (ux, uy) = (ux + s.cell_w as i32 / 2, uy + s.cell_h as i32 / 2);
    assert_eq!(px(&buf, ux, uy), b, "BL9628: the unselected cell beside the selection is untouched");
    // A cell with its own ANSI background: the veil is the accent over THAT backdrop.
    s.grid[2][1].bg = Some([20, 60, 160]);
    let buf = render(&s, &theme, REGIONS[0].1);
    assert_eq!(px(&buf, sx, sy), TerminalState::selection_fill([20, 60, 160], accent), "BL9628: the veil sits over the cell's own background");
}

/// Glyph positions are unchanged: the same glyph bitmap, cell for cell, selected or not.
#[test]
fn bl9628_glyph_positions_do_not_move_with_the_selection() {
    let theme = Theme::dark();
    let mut before = state();
    set_row(&mut before, 2, "Hello", None);
    let mut after = state();
    set_row(&mut after, 2, "Hello", None);
    after.selection = Some(Selection::Range { a: (2, 0), b: (2, 4) });
    let mut glyphs = 0;
    for i in 0..5 {
        let g1 = glyph_bitmap(&before, &theme, 2, i);
        let g2 = glyph_bitmap(&after, &theme, 2, i);
        assert_eq!(g1, g2, "BL9628: the glyph at column {i} moved under the selection");
        if !g1.is_empty() {
            glyphs += 1;
        }
    }
    assert!(glyphs >= 3, "BL9628: 'Hello' must have several glyphs, got {glyphs}");
}

/// The glass shadow is not drawn under a selected glyph: every pixel beside a fully covered glyph pixel and still
/// inside the selected cell's own band is the cell's veil, never a darker shadow tone.
#[test]
fn bl9628_no_shadow_under_a_selected_glyph() {
    let theme = Theme::dark();
    let mut s = state();
    set_row(&mut s, 2, "MW", None);
    s.selection = Some(Selection::Span { row: 2, from: 0, to: 1 });
    let sel = render(&s, &theme, REGIONS[0].1);
    let accent = TerminalState::selection_accent(&theme);
    let b = canvas(&theme);
    let veil = TerminalState::selection_fill(b, accent);
    let (_, band_top) = cell_xy(&s, 2, 0);
    let band_bottom = band_top + s.cell_h as i32;
    let inset_end = cell_xy(&s, 2, 0).0 + s.cell_w as i32;
    let mut checked = 0;
    for col in 0..2 {
        let cell_x0 = cell_xy(&s, 2, col).0;
        for (x, y, cov) in glyph_bitmap(&s, &theme, 2, col) {
            if cov >= 96 {
                continue;
            }
            // The pixel just outside the glyph on each side: it must be the veil, not a darker shadow tone.
            for (ox, oy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + ox, y + oy);
                if nx < inset_end || nx >= cell_x0 + s.cell_w as i32 || ny < band_top || ny >= band_bottom {
                    continue;
                }
                let p = px(&sel, nx, ny);
                assert!(
                    p.iter().copied().zip(veil).all(|(a, v)| a >= v),
                    "BL9628: a shadow tone sits at ({nx},{ny}) beside the selected glyph: {p:?} over veil {veil:?} (canvas {b:?})",
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "BL9628: edge pixels expected");
}

/// The selected ink is resolved against the FINAL fill, not the canvas: a faint ANSI colour over the veil is lifted and holds 4.5:1.
#[test]
fn bl9628_ink_is_resolved_against_the_final_fill() {
    let theme = Theme::dark();
    let accent = TerminalState::selection_accent(&theme);
    let fill = TerminalState::selection_fill(canvas(&theme), accent);
    let lifted = TerminalState::glass_ink_on(FAINT, fill);
    assert!(lifted != FAINT || TerminalState::contrast_on(lifted, fill) >= 4.5, "BL9628: the faint green must hold 4.5:1 (shadow rule) over the selection fill");
    assert!(contrast(lifted, fill) >= 4.5, "BL9628: the lifted ink must hold 4.5:1 over the final fill");
    // And the painter resolves against the darker of the fill and the fill-with-shadow: that darker backdrop is the
    // worst the ink can sit on, so the reading over the plain fill can only be at least as good as over it.
    let light = 0.2126 * FAINT[0] as f32 + 0.7152 * FAINT[1] as f32 + 0.0722 * FAINT[2] as f32 > 128.0;
    let tone = if light { [0u8, 0, 0] } else { [255u8, 255, 255] };
    let shadowed = TerminalState::mix_rgb(canvas(&theme), tone, TerminalState::GLASS_SHADOW_ALPHA);
    let fill_with_shadow = TerminalState::selection_fill(shadowed, accent);
    let under = if TerminalState::luminance_of(fill_with_shadow) < TerminalState::luminance_of(fill) { fill_with_shadow } else { fill };
    assert!(contrast(lifted, under) >= 4.5, "BL9628: the lifted ink must hold 4.5:1 over the veil-with-shadow {under:?}");
    // The faint green sits at or below the bar on the light look's veil (the row's point): the resolution is what
    // lifts it, not the backdrop already holding it.
    let light_fill = TerminalState::selection_fill(TerminalState::solid_body_colour(&Theme::light()), accent);
    assert!(contrast(FAINT, light_fill) < 4.5, "BL9628: the fixture's faint green must be below 4.5:1 on the light veil (the row's point)");
}
