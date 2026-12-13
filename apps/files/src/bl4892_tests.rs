//! BL4892 (ux/footers-and-scaling): no fixed footer or status bar ever covers
//! controls in Files. The frame reserves a 28 px status bar; when the view is
//! scrolled to its end the last rows must stop clear of it — a clearance band
//! above the bar holds nothing but the background, at 100, 125, 150 and 200
//! percent scale and at half-screen tiled width, in dark and light themes.

use crate::model::{Entry, FileModel};
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::SystemTime;

fn entry(name: &str, is_dir: bool) -> Entry {
    Entry {
        name: name.to_string(),
        path: std::path::PathBuf::from(name),
        is_dir,
        size: 128,
        modified: SystemTime::UNIX_EPOCH,
        mime: if is_dir { "inode/directory".into() } else { "text/plain".into() },
    }
}

/// A frame at `scale` (logical size `w` × `h`) with 200 entries, scrolled hard
/// to the end. Returns the buffer and the background the frame cleared with.
fn scrolled_frame(w: u32, h: u32, scale: f32, theme: &Theme) -> (Renderer, u32) {
    let mut model = FileModel::new();
    let entries: Vec<Entry> = (0..200).map(|i| entry(&format!("file-{i:03}.txt"), false)).collect();
    model.show_root_listing(std::path::Path::new("/tmp"), entries);
    let sidebar = Sidebar::new();
    let toolbar = Toolbar::new();
    let mut content = ContentView::new();
    content.set_sort_key(model.sort_key());
    // Scrolling hard past the end must clamp, never place rows over the status bar.
    content.scroll_offset = 100_000;
    content.sync_location(&model);

    let mut buf = Renderer::new_scaled_f(w, h, scale);
    let mut font = FontCache::new(13.0 * scale);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("window").unwrap_or(theme.panel));
    (buf, bg)
}

/// Counts pixels that differ from `bg` inside a physical-pixel band.
fn ink(buf: &Renderer, bg: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> u32 {
    let (pw, ph) = buf.size_px();
    let pw = pw as usize;
    let px = buf.pixels();
    let mut n = 0;
    for y in y0..y1.min(ph) {
        for x in x0..x1.min(pw as u32) {
            if px[y as usize * pw + x as usize] != bg {
                n += 1;
            }
        }
    }
    n
}

/// BL4892: at each scale and window size, scrolled to the end, the 8 px
/// clearance band directly above the status bar (right of the sidebar, left of
/// the scrollbar thumb column) holds only background — no clipped row, text or
/// selection pill — and the right half of the status bar itself is bare (the
/// bar owns only its left status text, its hairline and the loading spinner).
/// Dark = the test machine, light = the test laptop.
#[test]
fn bl4892_status_bar_clearance_at_every_scale_and_tiled_width() {
    let mut checked = 0;
    for theme in [Theme::dark(), Theme::light()] {
        let name = if theme.dark { "dark" } else { "light" };
        // 100 %: 1280×720; 125/150/200 %: the same logical window; half-screen tiled width.
        for (w, h, scale) in [
            (1280u32, 720u32, 1.0f32),
            (1280, 720, 1.25),
            (1280, 720, 1.5),
            (1280, 720, 2.0),
            (640, 720, 1.0),
        ] {
            let (buf, bg) = scrolled_frame(w, h, scale, &theme);
            let (pw, ph) = buf.size_px();
            // Physical pixels: layout returns logical px, the buffer is physical.
            let bar_phys = buf.px(28).max(0) as u32;
            let status_y = ph.saturating_sub(bar_phys);
            let side = buf.px(crate::layout::sidebar_w() as i32).max(0) as u32;
            // The scrollbar thumb column: give up the rightmost 14 logical px.
            let x_end = pw.saturating_sub(buf.px(14).max(0) as u32);
            let band_top = status_y.saturating_sub(buf.px(8).max(0) as u32);
            // Start past the sidebar divider's edge (a 1 logical px rule at x = sidebar_w
            // can round up to 2 physical px at fractional scales): chrome, not content.
            // BL9045 (re-derived): the list card (BL5290/BL5508) now runs down to the footer, so the band's background is the card tint, not the window colour:
            // the band must hold only ONE colour (its most common one), no clipped row, text or selection pill
            let band = {
                let (pw, ph) = buf.size_px();
                let (x0, y0, x1, y1) = (side + buf.px(2).max(0) as u32, band_top, x_end, status_y.saturating_sub(1).min(ph));
                let mut counts: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
                let mut total = 0u32;
                for y in y0..y1 { for x in x0..x1.min(pw) { *counts.entry(buf.pixels()[y as usize * pw as usize + x as usize]).or_default() += 1; total += 1; } }
                total - counts.values().copied().max().unwrap_or(0)
            };
            assert_eq!(
                band, 0,
                "BL4892 ({name}, {w}×{h} @{scale}): {band} ink pixels in the clearance band above the status bar - a row or control is clipped at the footer"
            );
            // Skip the scrolling-edge hairline under the bar top (a 1 logical px
            // rule can round to 2 physical rows at fractional scales): chrome, not covered content.
            let bar_ink = ink(&buf, bg, pw / 2, status_y + buf.px(2).max(0) as u32, x_end, ph);
            assert_eq!(
                bar_ink, 0,
                "BL4892 ({name}, {w}×{h} @{scale}): {bar_ink} ink pixels over the right half of the status bar - content covers the footer"
            );
            checked += 1;
        }
    }
    assert!(checked == 10, "10 frame configurations checked, got {checked}");
}
