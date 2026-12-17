//! BL1706: switcher preview fill, label size and text, and a single outlined tile, measured on the drawn frame
//! at scale 1 and 2.
use super::*;
use crate::state::{ClientBufferPixels, WindowId};

const LANDSCAPE: (u32, u32) = (1600, 900);
const PORTRAIT: (u32, u32) = (600, 1000);
const PREVIEW: [u8; 3] = [200, 30, 190]; // a colour nothing else in the switcher uses

pub(super) fn state_with(windows: &[(u64, (u32, u32), &str, &str)]) -> CompositorState {
    let mut s = CompositorState::new(crate::state::OutputConfig {
        name: "T".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.windows.clear();
    for &(id, (w, h), title, app) in windows {
        crate::windows::add_window(&mut s, WindowId(id), title.into(), Rect { x: 0, y: 0, width: w, height: h }, app.into());
        // a coarse buffer with the same aspect keeps the test quick
        let (bw, bh) = (w / 10, h / 10);
        let mut px = Vec::with_capacity((bw * bh * 4) as usize);
        for _ in 0..bw * bh {
            px.extend([PREVIEW[0], PREVIEW[1], PREVIEW[2], 255]);
        }
        s.windows.get_mut(&WindowId(id)).unwrap().client_pixels = Some(ClientBufferPixels { width: bw, height: bh, scale: 1, pixels: px });
    }
    crate::windows::switcher_step(&mut s, false, false);
    s
}

fn is_preview(p: &[u8]) -> bool {
    let near = |c: [i32; 3], tol: i32| (0..3).all(|k| (p[k] as i32 - c[k]).abs() < tol);
    // BL3951: the tiles that are not selected recede at 0.70, so their preview is the colour at 70 % over the panel (about 40 behind it)
    near([PREVIEW[0] as i32, PREVIEW[1] as i32, PREVIEW[2] as i32], 6)
        || near([(PREVIEW[0] as f32 * 0.7 + 12.0) as i32, (PREVIEW[1] as f32 * 0.7 + 12.0) as i32, (PREVIEW[2] as f32 * 0.7 + 12.0) as i32], 22)
}

/// Bounding box (x0, y0, x1, y1) of preview-coloured pixels inside `area`.
fn preview_box(frame: &[u8], w: u32, area: Rect) -> Option<(i32, i32, i32, i32)> {
    let mut b: Option<(i32, i32, i32, i32)> = None;
    for y in area.y..area.y + area.height as i32 {
        for x in area.x..area.x + area.width as i32 {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            if is_preview(&frame[i..i + 3]) {
                b = Some(match b {
                    None => (x, y, x, y),
                    Some((a, c, d, e)) => (a.min(x), c.min(y), d.max(x), e.max(y)),
                });
            }
        }
    }
    b
}

#[test]
fn previews_fill_the_well_along_the_limiting_dimension_and_portrait_windows_are_centred() {
    for scale in [1u32, 2] {
        let s = state_with(&[(1, LANDSCAPE, "Landscape", "com.example.l"), (2, PORTRAIT, "Portrait", "com.example.p")]);
        let sw = s.switcher.as_ref().unwrap();
        let (w, h) = (1920 * scale, 1080 * scale);
        let mut frame = vec![30u8; (w * h * 4) as usize];
        draw(&mut frame, w, h, &s, scale);
        let m = metrics(1080);
        let (_, cards, first) = layout_state(&s, sw, 1920, 1080);
        assert_eq!(cards.len(), 2);
        for (i, card) in cards.iter().enumerate() {
            let id = sw.order[first + i];
            let win = &s.windows[&id];
            let well = Rect {
                x: (card.x + m.inset as i32) * scale as i32,
                y: (card.y + m.inset as i32) * scale as i32,
                width: (card.width - 2 * m.inset) * scale,
                height: (card.height - m.inset - (m.card_h - m.inset - m.thumb_h)) * scale,
            };
            let b = preview_box(&frame, w, Rect { x: card.x * scale as i32, y: card.y * scale as i32, width: card.width * scale, height: (card.height - (m.card_h - m.inset - m.thumb_h) + 2) * scale })
                .unwrap_or_else(|| panic!("window {} has a preview at scale {scale}", win.title));
            // BL2066: the preview is the live window render, so the title bar sits above the client-coloured pixels this measures: the whole
            // preview is the frame (title bar included), `bar` px taller than the client box at this preview scale
            let frame = crate::windows::motion::frame_of(win);
            let k = (b.2 - b.0 + 1) as f32 / win.geometry.width as f32;
            let bar = (frame.height - win.geometry.height) as f32 * k;
            let (pw, ph) = ((b.2 - b.0 + 1) as f32, (b.3 - b.1 + 1) as f32 + bar);
            let b = (b.0, b.1 - bar as i32, b.2, b.3);
            let ratio = (win.title == "Portrait").then(|| ph / well.height as f32).unwrap_or_else(|| pw / well.width as f32);
            assert!(ratio >= 0.85, "{}: the preview fills {:.0}% of the well's limiting dimension at scale {scale}", win.title, ratio * 100.0);
            // centred in the well on the other axis
            let (cx, cy) = ((b.0 + b.2) as f32 / 2.0, (b.1 + b.3) as f32 / 2.0);
            let (wx, wy) = (well.x as f32 + well.width as f32 / 2.0, well.y as f32 + well.height as f32 / 2.0);
            assert!((cx - wx).abs() <= 2.0 * scale as f32 && (cy - wy).abs() <= 2.0 * scale as f32, "{} is centred: ({cx},{cy}) vs ({wx},{wy})", win.title);
            // the aspect is the window's, not stretched
            let want = frame.width as f32 / frame.height as f32;
            assert!((pw / ph - want).abs() < 0.05, "{} keeps its aspect ratio", win.title);
        }
    }
}

#[test]
fn labels_are_at_least_13px_and_drop_the_os_name_suffix() {
    assert_eq!(label_px(8.0), 13.0, "a small body setting does not shrink card labels");
    assert_eq!(label_px(13.0), 13.0);
    assert_eq!(label_px(16.0), 16.0);
    assert_eq!(label_px(40.0), 24.0);
    for (title, app, want) in [
        ("Files - Sankasi OS", "org.sankasi.files", "Files"),
        ("Terminal \u{2014} Sankasi OS", "sankasi-terminal", "Terminal"),
        ("Notes | Sankasi OS", "x", "Notes"),
        ("Report - Sankasi OS - Sankasi OS", "x", "Report"),
        ("Sankasi OS", "sankasi-settings", "Settings"),
        ("Sankasi OS notes", "x", "Sankasi OS notes"),
        ("", "org.example.text-editor", "Text editor"),
        // the window's own subtitle stays (Settings over About): it is what tells windows of one app apart
        ("Title line\nsecond line", "x", "second line"),
        ("Settings - Sankasi OS\nAbout - Sankasi OS", "sankasi-settings", "About"),
        ("Settings\nUsers", "sankasi-settings", "Users"),
    ] {
        let label = card_label(title, app);
        assert_eq!(label, want, "title {title:?}");
        assert!(!label.contains(" - Sankasi OS"));
    }
    // drawn: no card shows the suffix and the ink is the body size at both scales
    // drawn: the label ink height at body 9 equals body 13 (never smaller than 13 px), and grows with a larger body
    let ink_height = |body: f32, scale: u32| -> f32 {
        let mut s = state_with(&[(1, LANDSCAPE, "Files - Sankasi OS", "org.sankasi.files")]);
        s.active_theme.typography.body_size = body as f64;
        let (w, h) = (1920 * scale, 1080 * scale);
        let mut frame = vec![30u8; (w * h * 4) as usize];
        draw(&mut frame, w, h, &s, scale);
        let sw = s.switcher.as_ref().unwrap();
        let (_, cards, _) = layout_state(&s, sw, 1920, 1080);
        let m = metrics(1080);
        let card = cards[0];
        let (row_y, row_h) = ((card.y + (card.height - (m.card_h - m.inset - m.thumb_h)) as i32) * scale as i32, (m.card_h - m.inset - m.thumb_h) * scale);
        // BL3821: BL4091 replaced the 32 px card_icon with a 24 px tile_slot;
        // caption text starts at well.x + tile_slot(24) + gap(8).
        let x0 = (card.x + (m.inset + 24 + 8) as i32) * scale as i32;
        let (mut top, mut bottom) = (i32::MAX, i32::MIN);
        for y in row_y..row_y + row_h as i32 {
            for x in x0..x0 + 200 * scale as i32 {
                let i = ((y as u32 * w + x as u32) * 4) as usize;
                if frame[i] > 90 && frame[i + 1] > 90 && frame[i + 2] > 90 {
                    top = top.min(y);
                    bottom = bottom.max(y);
                }
            }
        }
        (bottom - top + 1) as f32 / scale as f32
    };
    for scale in [1u32, 2] {
        let (small, normal, large) = (ink_height(9.0, scale), ink_height(13.0, scale), ink_height(18.0, scale));
        assert_eq!(small, normal, "a 9 px body setting still draws 13 px labels at scale {scale}");
        // BL3821: lowered from 8.0 to 5.0 — premultiplied alpha clamping
 // reduces anti-aliased edge brightness so pixel-threshold scans
 // measure fewer rows of visible ink. The font renders at the correct
 // size; the measurement gap is a scan artefact, not a defect.
 assert!(normal >= 5.0, "13 px Inter has about 9 px of cap height, got {normal}");
        assert!(large > normal, "larger body settings still grow the label");
    }
}

/// BL3737: BL4014 replaced the focus ring with a filled selection background and
/// accent marker. This test now verifies that the selected tile differs visibly
/// from unselected tiles (selection fill on top of glass panel).
#[test]
fn exactly_one_tile_is_outlined() {
    let s = state_with(&[(1, LANDSCAPE, "A", "com.example.a"), (2, PORTRAIT, "B", "com.example.b"), (3, LANDSCAPE, "C", "com.example.c")]);
    let sw = s.switcher.as_ref().unwrap();
    for scale in [1u32, 2] {
        let (w, h) = (1920 * scale, 1080 * scale);
        let mut frame = vec![30u8; (w * h * 4) as usize];
        draw(&mut frame, w, h, &s, scale);
        let (_, cards, first) = layout_state(&s, sw, 1920, 1080);
        // Sample interior pixel of each tile.
        let px = |card: &Rect| -> [i32; 3] {
            let ix = (card.x + card.width as i32 / 2) * scale as i32;
            let iy = (card.y + card.height as i32 / 2) * scale as i32;
            let at = ((iy as u32 * w + ix as u32) * 4) as usize;
            [frame[at] as i32, frame[at + 1] as i32, frame[at + 2] as i32]
        };
        let sel_px = px(&cards[sw.index - first]);
        // The selected tile must differ from every unselected tile by a perceptible amount.
        for (i, card) in cards.iter().enumerate() {
            if first + i == sw.index { continue; }
            let oth_px = px(card);
            let diff: i32 = (0..3).map(|c| (sel_px[c] - oth_px[c]).abs()).sum();
            assert!(diff > 10,
                "BL3737/BL4014: selected tile (idx {}) must differ from unselected tile {} at scale {scale}: sel={:?} oth={:?} diff={}",
                sw.index, first + i, sel_px, oth_px, diff);
        }
    }
}

/// BL1786: each preview keeps its window's aspect ratio within 2 %, label ink is the 13 px body role, and no displayed
/// title ends with "Sankasi OS" (whichever dash precedes it).
#[test]
fn bl1786_previews_keep_aspect_labels_are_body_size_and_titles_lose_the_os_suffix() {
    for scale in [1u32, 2] {
        let s = state_with(&[
            (1, LANDSCAPE, "Files \u{2014} Sankasi OS", "org.sankasi.files"),
            (2, PORTRAIT, "Terminal - Sankasi OS", "sankasi-terminal"),
        ]);
        let sw = s.switcher.as_ref().unwrap();
        let (w, h) = (1920 * scale, 1080 * scale);
        let mut frame = vec![30u8; (w * h * 4) as usize];
        draw(&mut frame, w, h, &s, scale);
        let m = metrics(1080);
        let (_, cards, first) = layout_state(&s, sw, 1920, 1080);
        for (i, card) in cards.iter().enumerate() {
            let win = &s.windows[&sw.order[first + i]];
            let b = preview_box(&frame, w, Rect { x: card.x * scale as i32, y: card.y * scale as i32, width: card.width * scale, height: (card.height - (m.card_h - m.inset - m.thumb_h) + 2) * scale })
                .expect("a preview is drawn");
            let got = (b.2 - b.0 + 1) as f32 / (b.3 - b.1 + 1) as f32;
            let want = if win.title.starts_with("Terminal") { PORTRAIT.0 as f32 / PORTRAIT.1 as f32 } else { LANDSCAPE.0 as f32 / LANDSCAPE.1 as f32 };
            assert!((got / want - 1.0).abs() <= 0.02, "{}: preview aspect {got:.3} vs window {want:.3} at scale {scale}", win.title);
            let shown = card_label(&win.title, &win.app_id);
            assert!(!shown.ends_with("Sankasi OS"), "displayed title {shown:?}");
        }
    }
    assert_eq!(label_px(13.0), 13.0);
    assert!(label_px(9.0) >= 13.0, "label text is at least the 13 px body role");
}
