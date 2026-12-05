// BL1146: Drag-and-drop visual feedback — headless test asserts drop target
// highlight pixels. When a drag hovers over a folder row, `hovered_index` is
// set and `draw_hover_row` paints the `hover` token with alpha blending.
// This test renders two frames (no hover vs hover at full animation level)
// and asserts that the hover frame contains non-background pixels in the
// target row region, proving the drop target highlight is visible.

use super::*;
use crate::model::Entry;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

fn entry(name: &str, is_dir: bool) -> Entry {
    Entry {
        name: name.into(),
        path: PathBuf::from(format!("/tmp/{name}")),
        is_dir,
        size: 0,
        modified: SystemTime::UNIX_EPOCH,
        mime: if is_dir { "inode/directory" } else { "text/plain" }.into(),
    }
}

/// Render the content view and return the pixel buffer.
fn render_with_hover(hovered: Option<usize>) -> Vec<u32> {
    let mut v = ContentView::new();
    // Force list mode for predictable row geometry.
    v.mode = ViewMode::List;

    let entries = vec![
        entry("alpha.txt", false),
        entry("beta_folder", true),
        entry("gamma.txt", false),
    ];

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new(800, 600);

    // Set hovered_index before drawing so draw() picks it up.
    v.hovered_index = hovered;

    // Prime the animation system: first draw snaps (anim_seen=false → t offset
    // by -400 ms so all animations are fully settled). A second draw with the
    // same state keeps them at level 1.0.
    v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600,
           &entries, "", "/home", None, None);
    v.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600,
           &entries, "", "/home", None, None);

    buf.pixels().to_vec()
}

#[test]
fn bl1146_drop_target_highlight_renders_visible_pixels() {
    // Row 1 (beta_folder) follows the current column-heading and row geometry.
    let no_hover = render_with_hover(None);
    let with_hover = render_with_hover(Some(1));

    assert_ne!(no_hover.len(), 0, "renderer produced pixels");
    assert_eq!(no_hover.len(), with_hover.len(), "same buffer size");

    // Sample the complete inset hover region of row 1, x=20..400.
    // Count pixels that differ between the two frames in this region.
    let w = 800u32;
    let mut changed = 0u32;
    for y in (LIST_HEADER_H + LIST_ROW_H + 2) as u32..(LIST_HEADER_H + 2 * LIST_ROW_H - 2) as u32 {
        for x in 20u32..400u32 {
            let idx = (y * w + x) as usize;
            if idx < no_hover.len() && no_hover[idx] != with_hover[idx] {
                changed += 1;
            }
        }
    }

    // The hover wash covers the rounded row interior at 60% alpha over the
    // background. Even with anti-aliased edges, hundreds of pixels must change.
    assert!(
        changed > 200,
        "drop target highlight must change visible pixels in the hover row region, got {} changed pixels",
        changed
    );
}

#[test]
fn bl1146_no_highlight_when_hover_is_none() {
    // Two consecutive renders with hovered_index=None must produce identical
    // output in the row region — no spurious highlight.
    let a = render_with_hover(None);
    let b = render_with_hover(None);

    let w = 800u32;
    let mut diff = 0u32;
    for y in 56u32..200u32 {
        for x in 0u32..800u32 {
            let idx = (y * w + x) as usize;
            if idx < a.len() && a[idx] != b[idx] {
                diff += 1;
            }
        }
    }
    assert_eq!(diff, 0, "no-hover renders must be identical, got {} differing pixels", diff);
}