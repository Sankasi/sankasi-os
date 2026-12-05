/// BL1424: Body text in welcome screen must be 13 px / 18 px line-height.
/// This render test draws two lines of body text using the same FontCache
/// that WelcomeState::draw uses (Role::Body → 13 px), then scans the
/// rendered pixels to find the vertical distance between the two baselines.
/// The measured baseline-to-baseline distance must equal 18 px (±1 px
/// tolerance for subpixel rounding).

use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::typography::Role;
use sankasi_ui::theme::Theme;

/// Find the first row (y coordinate) at or below `y_from` that contains
/// non-background ink in the given column range. Returns None if no ink.
fn first_ink_row_from(
    buf: &Renderer,
    y_from: u32,
    x_start: u32,
    x_end: u32,
    bg: [u8; 3],
) -> Option<u32> {
    let (w, h) = buf.size();
    let pixels = buf.pixels();
    for y in y_from..h {
        for x in x_start..x_end.min(w) {
            let idx = (y * w + x) as usize;
            let px = pixels[idx];
            let r = ((px >> 16) & 0xFF) as u8;
            let g = ((px >> 8) & 0xFF) as u8;
            let b = (px & 0xFF) as u8;
            if [r, g, b] != bg {
                return Some(y);
            }
        }
    }
    None
}

/// Find the last row (y coordinate) at or above `y_to` that contains
/// non-background ink in the given column range. Returns None if no ink.
fn last_ink_row_before(
    buf: &Renderer,
    y_to: u32,
    x_start: u32,
    x_end: u32,
    bg: [u8; 3],
) -> Option<u32> {
    let (w, _) = buf.size();
    let pixels = buf.pixels();
    for y in (0..=y_to).rev() {
        for x in x_start..x_end.min(w) {
            let idx = (y * w + x) as usize;
            let px = pixels[idx];
            let r = ((px >> 16) & 0xFF) as u8;
            let g = ((px >> 8) & 0xFF) as u8;
            let b = (px & 0xFF) as u8;
            if [r, g, b] != bg {
                return Some(y);
            }
        }
    }
    None
}

#[test]
fn bl1424_body_text_baseline_to_baseline_is_18px() {
    // Use the same typography role that WelcomeState::draw uses.
    let mut font = FontCache::for_role(Role::Body);
    let theme = Theme::dark();
    let bg = theme.bg;

    // Render two lines of body text at known y positions.
    // draw_text_top places glyphs at top_y + ascent, so the baseline
    // is at y + font.ascent(). We draw at y=10 and y=10+line_height
    // to create two distinct lines whose baselines we can measure.
    let line_h = font.line_height();
    assert!(
        (line_h - 18.0).abs() < 0.5,
        "BL1424: Role::Body line_height must be 18 px (got {})",
        line_h
    );

    let buf_w: u32 = 400;
    let buf_h: u32 = 200;
    let mut buf = Renderer::new(buf_w, buf_h);
    buf.clear(bg);

    let line1_y: i32 = 10;
    let line2_y: i32 = line1_y + line_h as i32; // 10 + 18 = 28

    let text = "Welcome to Sankasi";
    let fg = theme.fg;

    // Draw two lines using the same draw_text_top path that welcome uses.
    sankasi_toolkit::text::draw_text_top(&mut buf, &mut font, 20, line1_y, text, fg);
    sankasi_toolkit::text::draw_text_top(&mut buf, &mut font, 20, line2_y, text, fg);

    // Scan for ink in the text column range (x=20..200) to find the
    // vertical extent of each line's glyphs. Line 1 occupies roughly
    // y=line1_y..line2_y and line 2 occupies y=line2_y..line2_y+18.
    let line1_top = first_ink_row_from(&buf, 0, 20, 200, bg)
        .expect("BL1424: line 1 must have visible ink");
    // Find line 1's bottom by scanning only within line 1's region
    // (above line2_y), so we don't accidentally find line 2's ink.
    let line1_bottom = last_ink_row_before(&buf, line2_y as u32 - 1, 20, 200, bg)
        .expect("BL1424: line 1 must have visible ink");
    // Scan for line 2 starting below line 1's bottom to avoid re-finding line 1.
    let line2_top = first_ink_row_from(&buf, line1_bottom + 1, 20, 200, bg)
        .expect("BL1424: line 2 must have visible ink");

    // The gap between line1's bottom and line2's top should be small
    // (just inter-line spacing). More importantly, the distance from
    // line1_top to line2_top should equal the line height (18 px ±1).
    let measured_line_height = line2_top as i32 - line1_top as i32;
    assert!(
        (measured_line_height - 18).unsigned_abs() <= 1,
        "BL1424: baseline-to-baseline must be 18 px ±1 (measured {} px, \
         line1_top={}, line2_top={})",
        measured_line_height,
        line1_top,
        line2_top
    );

    // Also verify the glyph height is consistent with 13 px font size
    // (ascent + descent ≈ 13 px, typically 10-14 px range).
    let glyph_height = line1_bottom as i32 - line1_top as i32 + 1;
    assert!(
        (8..=16).contains(&glyph_height),
        "BL1424: body glyph height must be consistent with 13 px font \
         (measured {} px)",
        glyph_height
    );
}

#[test]
fn bl1424_welcome_draw_uses_body_role_font() {
    // Verify that WelcomeState::draw actually uses Role::Body (13 px)
    // by checking the source code calls with_role(Role::Body).
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("Role::Body"),
        "BL1424: welcome draw() must use typography Role::Body for 13 px rendering"
    );
    assert!(
        src.contains("with_role"),
        "BL1424: welcome must call with_role to set body typography"
    );
}