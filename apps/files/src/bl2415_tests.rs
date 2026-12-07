//! BL2415 (files/overview, P1): Files Overview storage summary must explain
//! collapsed sidebar values when navigation is hidden; design review screen
//! 30-two-windows finds storage becomes an unexplained tiny line at half width.
//!
//! Design decision: when sidebar width < 180 px, replace the miniature
//! progress bar with a text-only summary "X GB used · Y GB free" using
//! caption role, stacked vertically at space.2 = 8 px gap.
//!
//! The design team's sysui spec 3.2/3.3 (docs/design/sysui-gpu-hotplug-storage.md) settles it with BL1712 (nothing paints outside the 56 px
//! strip): the text summary is for 56 px < width < 180 px; the 56 px icon strip shows a 28 px storage ring (3 px stroke, `border` track,
//! `accent` arc clockwise from 12 o'clock, nothing inside) with the figures in a 400 ms hover tooltip and the accessible name.
//!
//! Test: resize Files window to trigger sidebar collapse and verify the ring renders, and the text summary at the in-between width.

use super::*;
use crate::drives::Drive;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::PathBuf;

fn rgb_at(buf: &Renderer, x: u32, y: u32) -> [u8; 3] {
    let w = buf.size().0 as usize;
    let px = buf.pixels()[y as usize * w + x as usize];
    [
        ((px >> 16) & 0xFF) as u8,
        ((px >> 8) & 0xFF) as u8,
        (px & 0xFF) as u8,
    ]
}

/// Count non-background pixels in a rectangular region.
fn ink_in_rect(
    buf: &Renderer,
    x_start: u32,
    x_end: u32,
    y_start: u32,
    y_end: u32,
    bg: [u8; 3],
) -> u32 {
    let mut count = 0u32;
    for y in y_start..y_end.min(buf.size().1) {
        for x in x_start..x_end.min(buf.size().0) {
            if rgb_at(buf, x, y) != bg {
                count += 1;
            }
        }
    }
    count
}

/// Create a test drive with known sizes for predictable label output.
fn test_drive(label: &str, mount: &str, total: u64, free: u64) -> Drive {
    Drive {
        label: label.into(),
        mount_point: PathBuf::from(mount),
        total_bytes: total,
        free_bytes: free,
        is_removable: false,
        object_path: String::new(),
        is_mounted: true,
        device_path: "/dev/sda1".into(),
    }
}

// ---------------------------------------------------------------------------
// BL2415-1: the 56 px strip shows the storage ring (design sysui spec 3.3), no text and no bar.
// ---------------------------------------------------------------------------

fn strip_with_one_drive(hover: Option<usize>, tip_age_ms: u64) -> (Renderer, Sidebar, [u8; 3], [u8; 3], [u8; 3]) {
    crate::layout::reset_sidebar_w();
    crate::layout::set_window_w(960);
    assert!(crate::layout::collapsed(), "BL2415: window width 960 must trigger the icon strip");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut sidebar = Sidebar::new();
    sidebar.drives = vec![test_drive("System", "/", 500_000_000_000, 370_000_000_000)];
    let idx = sidebar.places.len() + 1; // the fixture drive is storage row 1
    if hover.is_some() {
        sidebar.storage_tip.set(Some((idx, std::time::Instant::now() - std::time::Duration::from_millis(tip_age_ms))));
    }
    // a buffer wider than the strip, so anything painted beyond 56 px is seen
    let mut buf = Renderer::new(400, 1000);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);
    sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, crate::layout::COLLAPSED_W, hover.map(|_| idx));
    let track = theme.token("border").unwrap_or(theme.line);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    (buf, sidebar, bg, track, accent)
}

fn count_colour(buf: &Renderer, x0: u32, x1: u32, y0: u32, y1: u32, c: [u8; 3]) -> u32 {
    let mut n = 0;
    for y in y0..y1.min(buf.size().1) {
        for x in x0..x1.min(buf.size().0) {
            if rgb_at(buf, x, y) == c {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn bl2415_collapsed_strip_shows_a_storage_ring_with_track_and_accent_arc() {
    let (buf, sidebar, _bg, track, accent) = strip_with_one_drive(None, 0);
    let y0 = sidebar.storage_first_row_y() as u32 + 36; // row 0 is the system drive; the fixture drive is row 1
    let (ring_accent, ring_track) = (count_colour(&buf, 0, 56, y0, y0 + 36, accent), count_colour(&buf, 0, 56, y0, y0 + 36, track));
    // 28 px across, 3 px stroke: about 2 * pi * 12.5 * 3 = 236 px in all; the drive is 26 percent used
    assert!(ring_accent > 30 && ring_track > 100, "BL2415: the ring has an accent arc ({ring_accent}) and a track ({ring_track})");
    let share = ring_accent as f32 / (ring_accent + ring_track) as f32;
    assert!((share - 0.26).abs() < 0.08, "BL2415: the arc is the used share of the ring ({share:.2} for 26 percent used)");
    // clockwise from 12 o'clock: the arc starts at the top, to the right of the vertical through the centre; the left half is track only
    let (cx, cy) = (28u32, y0 + 18);
    assert_eq!(rgb_at(&buf, cx + 1, cy - 12), accent, "BL2415: the arc starts at 12 o'clock and runs to the right");
    assert_eq!(count_colour(&buf, 0, cx - 1, y0, y0 + 36, accent), 0, "BL2415: nothing of the arc on the left half at 26 percent");
    // the middle is empty
    assert_eq!(rgb_at(&buf, cx, cy), rgb_at(&buf, cx, cy - 6), "BL2415: nothing in the middle of the ring (the card shows through)");
    // no text: the ring's own colours span 28 px at most
    let (mut lo, mut hi) = (u32::MAX, 0u32);
    for y in y0..y0 + 36 {
        for x in 0..55 {
            if rgb_at(&buf, x, y) == track || rgb_at(&buf, x, y) == accent {
                lo = lo.min(x);
                hi = hi.max(x);
            }
        }
    }
    assert!(hi - lo <= 28, "BL2415: the ring is 28 px across ({lo}..{hi})");
    // BL1712: nothing right of the strip
    let spill = ink_in_rect(&buf, 56, 400, 0, 1000, _bg_of(&buf));
    assert_eq!(spill, 0, "BL1712: nothing paints outside the 56 px strip while the pointer is elsewhere");
    crate::layout::set_window_w(0);
}

fn _bg_of(_: &Renderer) -> [u8; 3] {
    let theme = Theme::dark();
    theme.token("bg").unwrap_or(theme.bg)
}

#[test]
fn bl2415_the_ring_tooltip_shows_the_figures_after_400_ms_on_the_ring_and_not_before() {
    let (early, ..) = strip_with_one_drive(Some(0), 100);
    assert_eq!(ink_in_rect(&early, 56, 400, 0, 1000, _bg_of(&early)), 0, "BL2415: no tooltip before 400 ms");
    let (late, sidebar, ..) = strip_with_one_drive(Some(0), 500);
    let y0 = sidebar.storage_first_row_y() as u32 + 36; // row 0 is the system drive; the fixture drive is row 1
    let n = ink_in_rect(&late, 56, 400, y0, y0 + 40, _bg_of(&late));
    assert!(n > 100, "BL2415: the tooltip with the figures shows after 400 ms");
    assert!(sidebar.drives[0].storage_summary_label().contains("used") && sidebar.drives[0].storage_summary_label().contains("free"));
    crate::layout::set_window_w(0);
}

#[test]
fn bl2415_the_accessible_name_always_carries_the_figures() {
    let d = test_drive("System", "/", 500_000_000_000, 370_000_000_000);
    assert_eq!(d.storage_accessible_name(), format!("Storage: {} used, {} free", crate::drives::format_human_bytes(130_000_000_000), crate::drives::format_human_bytes(370_000_000_000)));
}

// ---------------------------------------------------------------------------
// BL2415-2: between the strip and the full row (56 px < width < 180 px) the text-only summary replaces the bar (spec 3.2),
// in caption-sized glyphs, used over free.
// ---------------------------------------------------------------------------

#[test]
fn bl2415_in_between_width_renders_storage_text_not_bar() {
    crate::layout::reset_sidebar_w();
    crate::layout::set_window_w(1920);
    assert!(!crate::layout::collapsed());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut sidebar = Sidebar::new();
    sidebar.drives = vec![test_drive("Data", "/mnt/data", 1_000_000_000_000, 600_000_000_000)];
    let w = 150u32;
    let buf_h = 1000u32;
    let mut buf = Renderer::new(w, buf_h);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);
    sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, w, None);
    let y0 = sidebar.storage_first_row_y() as u32 + 36; // row 0 is the system drive; the fixture drive is row 1
    let ink = ink_in_rect(&buf, 0, w, y0, y0 + 36, bg);
    assert!(ink > 50, "BL2415: the in-between sidebar shows the text summary ({ink} px of ink)");
    let (mut first, mut last) = (u32::MAX, 0u32);
    for y in y0..y0 + 36 {
        if (0..w).any(|x| rgb_at(&buf, x, y) != bg) {
            first = first.min(y);
            last = last.max(y);
        }
    }
    assert!(last - first > 10, "BL2415: the summary spans two caption lines, not one thin bar ({} px)", last.saturating_sub(first));
    crate::layout::set_window_w(0);
}

// ---------------------------------------------------------------------------
// BL2415-3: Wide sidebar still shows the full storage row (not collapsed).
// Regression guard: the change must not affect the expanded sidebar.
// ---------------------------------------------------------------------------

#[test]
fn bl2415_wide_sidebar_keeps_full_storage_row() {
    crate::layout::reset_sidebar_w();
    crate::layout::set_window_w(1920);
    assert!(
        !crate::layout::collapsed(),
        "BL2415: window width 1920 must NOT trigger collapsed sidebar"
    );

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut sidebar = Sidebar::new();
    sidebar.drives = vec![test_drive("System", "/", 500_000_000_000, 370_000_000_000)];

    let wide_w = crate::layout::sidebar_w();
    let buf_h = 400u32;
    let mut buf = Renderer::new(wide_w, buf_h);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);

    sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, wide_w, None);

    // The wide sidebar must have significant ink in the storage region.
    let storage_region_y = buf_h / 2;
    let ink = ink_in_rect(&buf, 0, wide_w, storage_region_y, buf_h, bg);
    assert!(
        ink > 100,
        "BL2415: wide sidebar must render full storage row with labels \
         ({} ink pixels, expected >100)",
        ink
    );

    crate::layout::set_window_w(0);
}

// ---------------------------------------------------------------------------
// BL2415-4: Unmounted drives show no two-line caption text in collapsed sidebar.
// The icon still renders, but within a single 36 px row the vertical ink
// extent must be compact (icon height only, not multi-line text span).
// ---------------------------------------------------------------------------

#[test]
fn bl2415_unmounted_drive_shows_no_caption_text_when_collapsed() {
    crate::layout::reset_sidebar_w();
    crate::layout::set_window_w(960);

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut sidebar = Sidebar::new();
    // An unmounted drive should not produce storage caption text.
    let mut d = test_drive("USB", "/media/usb", 64_000_000_000, 32_000_000_000);
    d.is_mounted = false;
    sidebar.drives = vec![d];

    let collapsed_w = crate::layout::COLLAPSED_W;
    let buf_h = 400u32;
    let mut buf = Renderer::new(collapsed_w, buf_h);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);

    sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, collapsed_w, None);

    // The unmounted drive is the second storage row (index 1: System + USB).
    // Each row is 36 px tall. Scan only that single row's band to avoid
    // picking up ink from network rows or other elements below.
    let drive_row_y = sidebar.storage_first_row_y() as u32 + 36; // row index 1
    let row_end = drive_row_y + 36;
    let mut first_ink_y = row_end;
    let mut last_ink_y = drive_row_y;
    for y in drive_row_y..row_end.min(buf_h) {
        for x in 0..collapsed_w {
            if rgb_at(&buf, x, y) != bg {
                if y < first_ink_y {
                    first_ink_y = y;
                }
                if y > last_ink_y {
                    last_ink_y = y;
                }
                break;
            }
        }
    }

    if last_ink_y > first_ink_y {
        let ink_height = last_ink_y - first_ink_y;
        // Two caption lines + 8 px gap would be at least 30 px tall.
        // An icon-only row should be well under that (~16-20 px).
        assert!(
            ink_height < 30,
            "BL2415: unmounted drive must not render two-line caption text in collapsed sidebar \
             (ink height={} px, expected <30 for icon-only)",
            ink_height
        );
    }

    crate::layout::set_window_w(0);
}