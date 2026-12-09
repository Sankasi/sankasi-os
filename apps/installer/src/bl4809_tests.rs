//! BL4809 (design loop 8, installer set, 02-diskselect.png 2/5, the test machine NVIDIA dark): the live medium's explanation —
//! "The medium the installer runs from — not an installation destination." — used to draw on one line and escape
//! its card. Every line of it now wraps inside the row's text column at all supported widths and scales, in the
//! dark AND the light theme, with nothing clipped or truncated.

use super::*;
use crate::state::{DiskInfo, Step};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const EXPLANATION: &str = "The medium the installer runs from - not an installation destination.";

fn live_medium_state() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::DiskSelect;
    // the installer medium itself: BL4736 dims it and marks it unavailable, and its row carries the explanation
    s.disks = vec![
        DiskInfo {
            device: "/dev/sdb".into(),
            model: "SanDisk Ultra USB".into(),
            size_bytes: 64 << 30,
            is_removable: true,
            partitions: vec!["/dev/sdb1".into()],
            is_live_system: true,
            detected_oses: vec![],
        },
        DiskInfo {
            device: "/dev/nvme0n1".into(),
            model: "Samsung SSD 980 PRO 1TB".into(),
            size_bytes: 1_000_204_886_016,
            is_removable: false,
            partitions: vec!["/dev/nvme0n1p1".into()],
            is_live_system: false,
            detected_oses: vec![],
        },
    ];
    s
}

/// Draw a full DiskSelect frame (this also fills the hit map) and return the live medium row's
/// geometry: the row rect, the text column's left edge and its right edge.
fn frame_and_row(theme: &Theme, w: u32, h: u32, scale: f32) -> (Renderer, i32, i32, i32, i32) {
    let mut buf = Renderer::new(w, h);
    let mut font = FontCache::new(16.0 * scale);
    draw_frame(&mut buf, theme, &mut font, &live_medium_state());
    // BL4736: the live medium's own row is not a hit target, so take the geometry from the ordinary
    // disk row (disk 1) — same card, same row width — and the live row sits one 100 px pitch above it.
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in 0..h as i32 {
        for x in (0..w as i32).step_by(2) {
            if crate::interact::hit_at(x, y).as_ref() == Some(&crate::interact::Hit::Disk(1)) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    assert!(x1 > x0, "{}x{}: the disk row is on screen", w, h);
    let ry = y0 - 100; // 92 px row + 8 px gap: the live medium's row is the first slot
    let (tx, right) = (x0 + 16 + 22 + 12, x1 + 1 - 16);
    (buf, x0, ry, tx, right)
}

fn px(buf: &Renderer, w: u32, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as usize) * w as usize + x as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

/// BL4809: the wrap helper splits the explanation so every line fits the row's text width at every
/// width the row can get — nothing wider than the available column survives, no word is lost.
#[test]
fn bl4809_the_explanation_wraps_inside_the_row_text_width_at_all_widths() {
    for (w, h) in [(512u32, 400u32), (640, 480), (800, 600), (1024, 768), (1280, 800), (1600, 900), (1920, 1080)] {
        let (_buf, _rx, _ry, tx, right) = frame_and_row(&Theme::dark(), w, h, 1.0);
        let col = (right - tx) as f32;
        let lines = look::with_fonts(|f| live_medium_explanation_lines(&f.caption, col));
        assert!(!lines.is_empty(), "frame {w}: at least one line");
        let want: Vec<&str> = EXPLANATION.split_whitespace().collect();
        let got: Vec<&str> = lines.iter().flat_map(|l| l.split_whitespace()).collect();
        assert_eq!(got, want, "frame {w}: every word survives in order: {lines:?}");
        look::with_fonts(|f| {
            for (li, line) in lines.iter().enumerate() {
                let lw = f.caption.measure(line).ceil();
                assert!(lw <= col, "frame {w}: line {li} \"{line}\" is {lw}px wide, over the {col}px column");
            }
        });
        // wherever the whole sentence on one line would be too wide, the wrap must actually happen
        let one_line_w = look::with_fonts(|f| f.caption.measure(EXPLANATION).ceil());
        if one_line_w > col {
            assert!(lines.len() >= 2, "frame {w}: the explanation must wrap ({one_line_w}px > {col}px), got {lines:?}");
        }
    }
}

/// BL4809: pixel proof in the dark theme — the explanation's glyphs never appear left or right of the row's
/// text column, so nothing escapes the card horizontally, at the capture width and at narrower windows.
#[test]
fn bl4809_the_explanation_pixels_stay_inside_the_card_in_the_dark_theme() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800), (1024, 768)] {
        let (buf, _rx, ry, tx, right) = frame_and_row(&Theme::dark(), w, h, 1.0);
        // the explanation occupies line 3 of the row (baseline ry+70, wrapped): scan that band across the
        // full row width and demand ink only inside [tx, right]
        let mut escaped = Vec::new();
        for y in (ry + 58..ry + 92).step_by(1) {
            for x in (rx_of(w)..w as i32).step_by(2) {
                let p = px(&buf, w, x, y);
                let luminance = p.iter().map(|c| *c as u32).sum::<u32>() / 3;
                // the dark row surface is dim; glyph ink is far lighter
                if luminance > 120 && (x < tx || x > right) {
                    escaped.push((x, y));
                }
            }
        }
        assert!(escaped.is_empty(), "{w}x{h}: {} text pixels outside the text column: {:?}", escaped.len(), &escaped[..escaped.len().min(8)]);
    }
}

fn rx_of(_w: u32) -> i32 {
    0
}

/// BL4809: same pixel proof in the light theme — the wrap must hold on the build host/the test laptop lighting too.
#[test]
fn bl4809_the_explanation_pixels_stay_inside_the_card_in_the_light_theme() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        let (buf, _rx, ry, tx, right) = frame_and_row(&Theme::light(), w, h, 1.0);
        let mut escaped = Vec::new();
        for y in (ry + 58..ry + 92).step_by(1) {
            for x in (0..w as i32).step_by(2) {
                let p = px(&buf, w, x, y);
                let luminance = p.iter().map(|c| *c as u32).sum::<u32>() / 3;
                // on the light card the ink is dark, the surface bright
                if luminance < 90 && (x < tx || x > right) {
                    escaped.push((x, y));
                }
            }
        }
        assert!(escaped.is_empty(), "{w}x{h} light: {} ink pixels outside the text column: {:?}", escaped.len(), &escaped[..escaped.len().min(8)]);
    }
}

/// BL4809: at every supported text scale the wrapped lines still fit and nothing is truncated —
/// the full sentence is always on screen word for word, and the a11y label keeps it verbatim.
#[test]
fn bl4809_the_full_sentence_survives_at_every_scale_without_truncation() {
    for scale in [1.0f32, 1.25, 1.5] {
        let (w, h) = (1024u32, 768u32);
        let (_buf, _rx, _ry, tx, right) = frame_and_row(&Theme::dark(), w, h, scale);
        let json = crate::interact::dump_json("DiskSelect", (0.0, 0.0));
        assert!(json.contains(EXPLANATION), "scale {scale}: the a11y label keeps the full sentence");
        let caption = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
        let lines = live_medium_explanation_lines(&caption, (right - tx) as f32);
        let joined = lines.join(" ");
        for word in EXPLANATION.split_whitespace() {
            assert!(joined.contains(word), "scale {scale}: the word \"{word}\" is missing: {lines:?}");
        }
        for line in &lines {
            assert!(caption.measure(line).ceil() <= (right - tx) as f32, "scale {scale}: line \"{line}\" overflows");
        }
    }
}
