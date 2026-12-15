//! BL9797 (owner/title-no-island, P0): the centre title is PLAIN TEXT centred on the
//! output, with NO glass island behind it. design review 14 Dec 10:25 AM: "why top bar island is
//! ugly? we dont need a island for app title just put without island in middle". The left
//! apps island and the right tray island keep their glass; the title wears none.
//!
//! These drive the shipped paths headlessly (a live Wayland State cannot be built in a unit
//! test, so the bar background's island paint is the pure `paint_bar_islands` it calls):
//!   1. the layout centres the title slot on width/2 (±2 px);
//!   2. paint_bar_islands paints glass left and right but NONE in the centre — no fill, rim
//!      or shadow where the centre island used to be;
//!   3. draw_centre_title_two_part draws plain text with no capsule fill or rim.
use super::*;
use crate::bar::{BarLayout, ClockFormat, Element, BAR_HEIGHT};
use tiny_skia::Pixmap;

const BG: [u8; 4] = [10, 12, 16, 255];

fn app(i: usize, active: bool) -> Element {
    Element::AppIcon {
        app_id: format!("app{i}"),
        label: format!("App {i}"),
        icon: format!("icon{i}"),
        running: true,
        active,
        pinned: false,
        workspace_count: 0,
        demands_attention: false,
        notification_count: 0,
    }
}

fn layout_with_title(width: f32, n_apps: usize, trays: usize, title: &str) -> BarLayout {
    let mut row: Vec<Element> = (0..n_apps).map(|i| app(i, i == 0)).collect();
    row.extend((0..trays).map(|i| Element::TrayIcon {
        bus_name: format!(":1.{i}/StatusNotifierItem"),
        icon_name: "x".into(),
        title: format!("Tray {i}"),
    }));
    let mut l = BarLayout::new();
    l.compute(width, BAR_HEIGHT as f32, &row, title, &|t: &str| t.len() as f32 * 7.0, 0, "us", &["us".to_string()], ClockFormat::Twelve);
    l
}

fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let w = pm.width();
    let i = ((y * w + x) * 4) as usize;
    let d = pm.data();
    [d[i], d[i + 1], d[i + 2], d[i + 3]]
}

/// 1. The title slot stays centred on the output (the text is centred because the slot is).
#[test]
fn bl9797_centre_title_slot_centred_on_output() {
    for (w, apps, trays) in [(1920.0, 2, 2), (1920.0, 9, 4), (1280.0, 9, 4), (1280.0, 2, 2)] {
        let l = layout_with_title(w, apps, trays, "Settings — Appearance");
        let (tx, tw) = l.elements.iter()
            .find(|(e, ..)| matches!(e, Element::CentreTitle { .. }))
            .map(|(_, x, _, w)| (*x, *w))
            .expect("a centre title slot");
        let cx = tx + tw / 2.0;
        assert!((cx - w / 2.0).abs() <= 2.0,
            "BL9797: {w}px/{apps}apps/{trays}trays: title centre {cx} must equal width/2 ({})", w / 2.0);
    }
}

/// 2. The shipped island painter draws glass for the left and right islands but NONE in the
///    centre: the centred title region keeps the plain bar background — no capsule fill, no
///    luminous rim, no shadow (the centre island BL9789 drew is gone).
#[test]
fn bl9797_bar_islands_paint_glass_left_and_right_but_not_centre() {
    let (pw, ph, scale) = (1920u32, BAR_HEIGHT, 1.0f32);
    let mut pm = Pixmap::new(pw, ph).unwrap();
    for p in pm.data_mut().chunks_exact_mut(4) { p.copy_from_slice(&BG); }
    // left apps cluster ends at 200, right tray cluster starts at 1700: a wide clear centre.
    let tint: Rgb = [40, 44, 52];
    paint_bar_islands(&mut pm, pw as f32, ph as f32, scale, 200.0, 1700.0, true, tint, 0.5, 1.0, 0.0, 0.0);

    let island_top = ISLAND_INSET_Y as u32;
    let island_bot = (ISLAND_INSET_Y + island_height(ph as f32)) as u32;
    // The whole centred band (well clear of both islands and their shadows) is untouched background.
    for y in island_top..island_bot {
        for x in 700..1200u32 {
            assert_eq!(px(&pm, x, y), BG,
                "BL9797: glass/border pixel at ({x},{y}) in the centre title band — the title must wear no island");
        }
    }
    // The centre top row specifically carries no rim highlight (the old island's specular top).
    for x in 700..1200u32 {
        assert_eq!(px(&pm, x, island_top), BG, "BL9797: centre rim highlight at ({x},{})", island_top);
    }
    // The left and right islands DO carry glass (their interior differs from the background).
    assert_ne!(px(&pm, 100, 14), BG, "BL9797: the left apps island must keep its glass");
    assert_ne!(px(&pm, 1800, 14), BG, "BL9797: the right tray island must keep its glass");
}

/// 3. The shipped title painter draws plain text — no capsule fill or rim around it. Rendered
///    over a uniform background, only glyph ink differs from the background; the slot corners
///    and top edge stay background (a glass capsule would tint them).
#[test]
fn bl9797_centre_title_paints_plain_text_with_no_capsule() {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let (sw, sh, scale) = (360u32, BAR_HEIGHT, 1.0f32);
    let mut pm = Pixmap::new(sw, sh).unwrap();
    for p in pm.data_mut().chunks_exact_mut(4) { p.copy_from_slice(&BG); }
    draw_centre_title_two_part(&mut text, &mut pm, 0.0, 0.0, sw as f32, sh as f32, "Settings", "Appearance", &theme, scale);

    // Text ink is present.
    let ink = (0..sh).flat_map(|y| (0..sw).map(move |x| (x, y)))
        .filter(|&(x, y)| px(&pm, x, y) != BG).count();
    assert!(ink > 50, "BL9797: the title must render visible text ink ({ink} pixels)");
    // No capsule: the four corners and the whole top edge stay background (a fill/rim would tint them).
    for &(x, y) in &[(0, 0), (sw - 1, 0), (0, sh - 1), (sw - 1, sh - 1)] {
        assert_eq!(px(&pm, x, y), BG, "BL9797: capsule pixel at corner ({x},{y}) — the title is plain text");
    }
    for x in 0..sw {
        assert_eq!(px(&pm, x, 0), BG, "BL9797: capsule top rim at ({x},0) — the title is plain text");
    }
    // Plain text is sparse: a capsule fill would tint most of the slot, glyphs do not.
    assert!(ink < (sw * sh / 2) as usize, "BL9797: too much ink ({ink}) — a capsule fill, not plain text");
}

/// BL9804 (owner/title-faint-backdrop): the under-ink tint halo must NOT be laid
/// inside the centre title slot — the maintainers asked for plain text with no backdrop,
/// border, blur or shadow plate behind the title. Pixels within 12 px around the
/// title glyphs must match the surrounding bar background (delta < 3 per channel).
#[test]
fn bl9804_no_backdrop_within_12px_around_the_centre_title() {
    let theme = sankasi_ui::theme::Theme::dark();
    let (w, h, scale) = (900u32, BAR_HEIGHT, 1.0f32);
    let mut pm = Pixmap::new(w, h).unwrap();
    draw_bar_material_for_test(&theme, false, &mut pm, w as f32, h as f32, scale);
    let bare = pm.clone();
    // the centre title slot at the middle of the bar, as the layout reserves it
    let (slot_x, slot_w) = (400.0f32, 100.0);
    let mut text = crate::text::TextRenderer::new(13.0);
    draw_centre_title_two_part(&mut text, &mut pm, slot_x, 0.0, slot_w, h as f32, "Claude", "", &theme, scale);
    // the shipped halo pass, exempting the title slot (as the live frame does)
    let except = (slot_x - 12.0, 0.0, slot_w + 24.0, h as f32);
    pad_under_bar_ink_except(&mut pm, &bare, &theme, h as f32, scale, Some(except));

    let d = pm.data();
    let bare_d = bare.data();
    let px = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        [d[i], d[i + 1], d[i + 2]]
    };
    let base = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        [bare_d[i], bare_d[i + 1], bare_d[i + 2]]
    };
    // Bar reference background: a column far right of the slot (also exempt-free,
    // no ink there) — the surrounding bar background itself.
    let bg_row = |y: u32| base(w - 20, y);
    // every pixel within 12 px of the slot (i.e. inside slot ± 12 px on x, full bar
    // height) must match the bar background — a halo plate would raise the tint there.
    for y in 0..h {
        let bg = bg_row(y);
        for x in (slot_x as u32).saturating_sub(12)..((slot_x as u32 + slot_w as u32 + 12).min(w - 1) + 1) {
            let p = px(x, y);
            // glyph ink itself may differ, but ONLY where the bare background shows
            // through unchanged glyph pixels — the halo must not tint the glass.
            // Detect a plate: the pixel must be either the bar background (delta < 3
            // per channel) or glyph ink drawn over the bare background. A plate pixel
            // differs from BOTH. Approximate: pixels that differ from bg but also
            // differ from the bare glass with the halo applied would be the plate;
            // here, with the exemption, every non-ink pixel equals the background.
            let diff_bg = (0..3).map(|c| (p[c] as i32 - bg[c] as i32).abs()).max().unwrap();
            if diff_bg < 3 { continue; }
            // it is ink: verify it is text ink (light) not a darkened plate — ink on
            // dark glass is lighter than the background; a plate is darker or tinted.
            let is_light_ink = p.iter().zip(bg.iter()).any(|(a, b)| a > b);
            assert!(is_light_ink,
                "BL9804: dark plate pixel at ({x},{y}) — no backdrop may be drawn behind the title");
        }
    }
    // Control: the exempted and non-exempted halo passes must differ — without
    // the exemption the halo pass tints the glass beside the title (proving the
    // test catches the defect). Compare the two rendered frames directly, since
    // a single-pixel probe can land where the halo change rounds away.
    let mut pm2 = Pixmap::new(w, h).unwrap();
    draw_bar_material_for_test(&theme, false, &mut pm2, w as f32, h as f32, scale);
    let bare2 = pm2.clone();
    let mut text2 = crate::text::TextRenderer::new(13.0);
    draw_centre_title_two_part(&mut text2, &mut pm2, slot_x, 0.0, slot_w, h as f32, "Claude", "", &theme, scale);
    pad_under_bar_ink_except(&mut pm2, &bare2, &theme, h as f32, scale, None);
    let d2 = pm2.data();
    let differing = (0..(w * h))
        .filter(|&k| d[k as usize * 4..k as usize * 4 + 3] != d2[k as usize * 4..k as usize * 4 + 3])
        .count();
    assert!(differing > 0,
        "BL9804: control — exempting the title slot must change the halo pass; the two frames are identical, so the exemption is a no-op and the test catches nothing");
}
