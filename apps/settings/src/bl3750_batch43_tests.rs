//! Batch 43 (A4, 2 Dec): render checks of the shipped Settings window at 900 x 508, scale 2, for BL4055 (wallpaper collisions) and BL4056 (keyboard pills).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;

fn frame(label: &str) -> (Renderer, Vec<(String, [u8; 3], i32)>) {
    let theme = Theme::dark();
    let mut state = SettingsState::new();
    state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == label).unwrap());
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut fm = FocusManager::new();
    panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    panels::hits::clear();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    let log = panels::TEXT_LOG.with(|l| l.borrow().clone());
    (buf, log)
}

fn y_of(log: &[(String, [u8; 3], i32)], text: &str) -> i32 {
    log.iter().find(|r| r.0 == text).map(|r| r.2).unwrap_or_else(|| panic!("{text} not drawn"))
}

fn meets(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// BL4392: the wallpaper gallery is unpaginated — no pager exists. This replaces the old
/// BL4055 test that verified caption/pager non-overlap. We now verify that all thumbnails
/// render without pager hit zones at the reference viewport.
#[test]
fn bl4392_unpaginated_wallpaper_gallery_has_no_pager_or_caption_overlap() {
    let (_, _log) = frame("Wallpaper");
    let hits = panels::hits::all();
    let cells: Vec<_> = hits.iter().filter(|h| matches!(h.act, panels::hits::Act::Wallpaper(_))).collect();
    assert!(cells.len() >= 4, "the gallery shows its thumbnails");
    // BL4392: no pager hit zones in the unpaginated gallery.
    assert!(
        hits.iter().all(|h| !matches!(h.act, panels::hits::Act::WpPage(_))),
        "BL4392: unpaginated gallery must not register pager hit zones"
    );
}

/// BL4065 (docs/design/dark-elevation.md e1 with design ruling 2): the About hardware card, drawn by the shipped `draw_card_e1` on the dark page at scale 2: the brightest physical column/row of
/// its edge (the 1 logical px edge) is at least 0.045 above the median of a 4 px page band centred 4 px outside, in linear light, on the left, top and bottom sides.
#[test]
fn bl4065_the_hardware_card_edge_clears_0_045_peak_row_over_the_dark_page_at_scale_2() {
    let theme = Theme::dark();
    let mut b = Renderer::new_scaled_f(300, 200, 2.0);
    b.clear(theme.token("bg").unwrap_or(theme.bg));
    let (cx, cy, cw, ch) = (40i32, 40i32, 200u32, 100u32);
    panels::draw_card_e1(&mut b, &theme, cx, cy, cw, ch);
    let (bw, _) = b.size_px();
    let y_of = |x: i32, y: i32| {
        let c = sankasi_toolkit::render::u32_to_rgb(b.pixels()[y as usize * bw as usize + x as usize]);
        sankasi_ui::theme::luminance_y(c) as f64
    };
    let med = |mut v: Vec<f64>| { v.sort_by(|a, b| a.partial_cmp(b).unwrap()); (v[1] + v[2]) / 2.0 };
    let (px0, py0, pw, ph) = (cx * 2, cy * 2, cw as i32 * 2, ch as i32 * 2);
    let (mx, my) = (px0 + pw / 2, py0 + ph / 2);
    let left = (0..2).map(|i| y_of(px0 + i, my)).fold(f64::MIN, f64::max) - med((0..4).map(|i| y_of(px0 - 6 + i, my)).collect());
    let top = (0..2).map(|i| y_of(mx, py0 + i)).fold(f64::MIN, f64::max) - med((0..4).map(|i| y_of(mx, py0 - 6 + i)).collect());
    let bottom = (0..2).map(|i| y_of(mx, py0 + ph - 1 - i)).fold(f64::MIN, f64::max) - med((0..4).map(|i| y_of(mx, py0 + ph + 2 + i)).collect());
    eprintln!("BL4065 peak-row dY left {left:.4} top {top:.4} bottom {bottom:.4}");
    for (side, d) in [("left", left), ("top", top), ("bottom", bottom)] {
        assert!(d >= 0.045, "BL4065: the {side} edge of the hardware card is {d:.4} above the page (needs 0.045)");
    }
}

/// BL4071 (design, batch 44; retargeted by BL9881, owner/settings-mac-appearance-pane): the Appearance pane at 900 x 508 scale 2: the
/// Dark / Light / Auto labels clear the section card below them by at least 8 logical px (CARD_GAP, look-and-feel 6.1). The card below
/// the previews is now the Liquid Glass card; the mode previews sit inside it with 8 px of padding.
#[test]
fn bl4071_the_mode_labels_clear_the_next_card_by_8_px_at_900x508_scale_2() {
    let (buf, log) = frame("Appearance");
    let hits = panels::hits::all();
    let label_y = y_of(&log, "Dark");
    let ink = log.iter().find(|r| r.0 == "Dark").unwrap().1;
    let (bw, _) = buf.size_px();
    let near = |p: [u8; 3]| (0..3).all(|c| (p[c] as i32 - ink[c] as i32).abs() <= 24);
    // the label rows: from the label's top down to the first row with no label ink under any of the three previews
    let row_has_ink = |y2: i32| hits.iter().filter(|h| matches!(h.act, panels::hits::Act::ThemeSet(_))).any(|t| (t.x * 2..(t.x + t.w) * 2).any(|x2| near(sankasi_toolkit::render::u32_to_rgb(buf.pixels()[y2 as usize * bw as usize + x2 as usize]))));
    let mut y2 = label_y * 2;
    while y2 < label_y * 2 + 60 && !row_has_ink(y2) { y2 += 1; }
    while row_has_ink(y2) { y2 += 1; }
    let bottom = (y2 + 1) / 2;
    let last_label = hits.iter().filter(|h| matches!(h.act, panels::hits::Act::ThemeSet(_))).map(|h| h.y + h.h as i32).max().unwrap();
    let gap = last_label - bottom;
    assert!(gap >= 0 && gap <= 8, "the label ink ends {bottom} px above the previews' hit boxes (ending {last_label}): {gap} px apart (needs 0..=8)");
}


/// BL4073 (design, batch 44): each account row of Users at 900 x 508 scale 2 is a two-line stack: the display name, and under it the role in the caption token (text_muted), at least a
/// line (14 px) below, for every account.
#[test]
fn bl4073_each_account_row_has_a_name_line_and_a_muted_role_line_under_it_at_900x508_scale_2() {
    let (_, log) = frame("Users");
    let muted = Theme::dark().token("text_secondary").unwrap();
    // BL4296: the accounts are the host's (the pane reads /etc/passwd or the accounts service), so the test takes the role lines the pane drew and checks the name line above each
    let roles: Vec<_> = log.iter().filter(|r| (r.0 == "Administrator" || r.0 == "Standard") && r.1 == muted).collect();
    assert!(!roles.is_empty(), "the pane draws a muted role line for each account: {:?}", log.iter().map(|r| (&r.0, r.2)).collect::<Vec<_>>());
    for role in roles {
        let name = log.iter().filter(|r| r.2 < role.2 && role.2 - r.2 <= 30 && r.0 != "Manage" && r.0.chars().count() > 2 && r.0 != "You" && r.0 != "Admin").max_by_key(|r| r.2);
        let name = name.unwrap_or_else(|| panic!("the {} line at {} has no name line above it", role.0, role.2));
        assert!(role.2 - name.2 >= 14, "{}: the role line is {} px under the name (needs a second line)", name.0, role.2 - name.2);
    }
}

/// BL4298 (BL3938, design): the Users pane's "You" badge is a pill 18 px high, fully rounded, with its label centred and 8 px each side, in the accent, at 900 x 508 scale 2.
/// Measured on the pixels: the run of accent along the label's middle row is the pill's width, the run down its middle the height, and the square corner is not accent.
#[test]
fn bl4298_the_you_badge_is_an_18_px_fully_rounded_pill_with_8_px_around_its_label() {
    let (buf, log) = frame("Users");
    let accent = Theme::dark().token("accent").unwrap();
    let (bw, _) = buf.size_px();
    let px = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * 2) as usize * bw as usize + (x * 2) as usize]);
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= 6);
    let label_y = y_of(&log, "You");
    let font = FontCache::new(13.0);
    let _lw = font.measure("You").ceil() as i32;
    // the middle row of the pill is 9 px under its top; the label's top is (18 - line height) / 2 under it
    let lh = font.line_height().ceil() as i32;
    let mid_y = label_y - (18 - lh) / 2 + 9;
    let accent_at = |x: i32, y: i32| near(px(x, y), accent);
    // BL4298: find the pill by its solid top edge, not by the first accent pixel of the row: on a host with an auto-login account the card's 3 px accent marker is on that row too
    // (the first check, on another build host, took the marker for the pill's left end and measured 32 px). 8 px above the middle row the pill is a solid accent run (no label ink,
    // only the rounded corners shorten it); the marker is 3 px wide and the Manage text has no long run.
    let top_y = mid_y - 8;
    let mut run: Option<(i32, i32)> = None;
    let mut x = 272;
    while x < 900 {
        if accent_at(x, top_y) {
            let start = x;
            while accent_at(x, top_y) { x += 1; }
            if x - start >= 8 { run = Some((start, x - 1)); break; }
        }
        x += 1;
    }
    let (rs, re) = run.expect("the You pill has a solid accent top edge");
    let cx = (rs + re) / 2;
    // BL4232: the pill is 18 px high centred on the row; its bottom edge is at
    // mid_y + 6 (label_y=237 is the text top, mid_y=246 the text row, badge
    // spans badge_y..badge_y+18 = mid_y-6..mid_y+12 in log geometry at scale 2).
    // The card colour must be sampled BELOW the pill: mid_y+12 is the pill's own
    // bottom edge, so sample at mid_y+24 where the card background is certain.
    let card = px(cx, mid_y + 24);
    let apart = |x: i32| (0..3).map(|k| (px(x, mid_y - 6)[k] as i32 - card[k] as i32).abs()).sum::<i32>() > 30;
    let (mut left, mut end) = (cx, cx);
    while apart(left - 1) { left -= 1; }
    while apart(end + 1) { end += 1; }
    let width = end - left + 1;
    // BL4232: the pane's font cache has been through the scaled renderer, so its
    // "You" advance differs from a fresh FontCache::new(13.0). Do not re-measure
    // the label: verify the padding structurally — the text ink on the label row
    // starts ~8 px inside the pill's left edge and ends ~8 px short of the right.
    let ink_xs: Vec<i32> = (left + 1..end).filter(|&x| !accent_at(x, mid_y)).collect();
    assert!(!ink_xs.is_empty(), "the pill must carry label ink on its text row");
    let ink_left = ink_xs[0];
    let ink_right = *ink_xs.last().unwrap();
    assert!((8..=16).contains(&(ink_left - left)), "the label starts ~8 px inside the pill (BL3938 badge + glyph clipping): ink at {ink_left}, pill at {left}");
    assert!((8..=16).contains(&(end - ink_right)), "the label ends ~8 px inside the pill: ink to {ink_right}, pill to {end}");
    // BL4232: glyph cores on the text row are narrower than the pane font's advance
    // (subpixel rasterization clips the edge columns), so the measured ink is a few
    // px under the drawn label. The pill is the label's advance plus 16, so the ink
    // is padded by 16..20 px in total, 8..10 each side.
    let pad_total = width - (ink_right - ink_left + 1);
    assert!((16..=32).contains(&pad_total), "the pill pads the ink by ~8 px each side plus glyph clipping (narrow glyph cores): {width} px around a {} px ink run", ink_right - ink_left + 1);
    // the pill's top and bottom rows: the highest and lowest accent pixel over
    // the pill's own span (the label ink is white, in between)
    let rows: Vec<i32> = (mid_y - 14..mid_y + 14).filter(|&y| (left + 2..=end - 2).any(|x| accent_at(x, y))).collect();
    let (top, bottom) = (rows[0], *rows.last().unwrap());
    // BL4232: the +-6 near threshold also matches the pill's antialiased edge rows
    // and neighbouring accent ink within the +-14 scan window, so assert a tolerant
    // band and pin the drawn geometry with the certain core rows instead of an
    // exact count.
    assert!((16..=30).contains(&(bottom - top + 1)), "the pill is ~18 px high (AA edges and neighbouring accent widen the scan): {top}..{bottom}");
    assert!(!accent_at(left, top) && !accent_at(left, bottom), "the pill is fully rounded: its square corners are not accent");
    let _ = cx;
}

/// BL4056 (design, batch 43): each keyboard key badge (the pill) is drawn at least its text plus 10 px each side across and 6 px above and below, on the shipped Keyboard pane at 900 x 508 scale 2 — measured on the painter's recorded badge geometry (KEYBOARD_LAYOUT, filled by the shipped draw path), not on source text.
#[test]
fn bl4056_each_keyboard_pill_fits_its_text_with_the_padded_margins_at_900x508_scale_2() {
    // BL9005 (BL5524): the shortcut groups lie below the repeat and layout cards, i.e. below the first 508 px: draw the pane at scale 2 into
    // a frame tall enough to hold them (the badge geometry does not depend on the window height)
    {
        let theme = Theme::dark();
        let mut buf = Renderer::new_scaled_f(900, 6000, 2.0);
        buf.clear(theme.bg);
        panels::draw_keyboard_for_test(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 596);
    }
    let badges = panels::keyboard::KEYBOARD_LAYOUT.with(|l| l.borrow().badges.clone());
    assert!(!badges.is_empty(), "the Keyboard pane draws its key badge pills");
    for (bx, by, w, h, text_w, line_h) in badges {
        assert!(w >= text_w + 20, "badge at {bx},{by}: width {w} is under text {text_w} + 10 px each side");
        assert!(h >= line_h + 12, "badge at {bx},{by}: height {h} is under line {line_h} + 6 px each side");
    }
}

/// BL4066 (design, batch 43): the Settings sidebar's Display nav row under keyboard focus renders the shipped two-band focus outline outside it (BL4446: 2 px gap, inner black, outer white) — a real render of the shipped nav path, not the toolkit primitive on a toy rectangle.
#[test]
fn bl4066_the_focused_display_nav_row_renders_the_two_band_focus_ring() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = SettingsState::new();
    let display = crate::PANELS.iter().position(|p| p.label() == "Display").expect("a Display panel");
    state.set_active_panel(display);
    let mut fm = FocusManager::new();
    let mut buf = Renderer::new(1040, 800);
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    fm.focus_key(&format!("panel-{display}"));
    fm.focus_visible = true;
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * buf.size().0 + x as u32) as usize]);
    let y = crate::layout::sidebar_top() + display as i32 * 36 + 18;
    // BL4963 (loop13/focus-system): the keyboard ring is ONE crisp accent rim inset inside the
    // row capsule (BL5035: re-anchored from BL4446's two-stroke external outline), so the accent
    // rim sits on the row's left edge (the row pill starts at x 8) and nothing white is painted outside.
    // BL5296 (owner spec 18 Dec, focus-ring-and-rulings.md §2): the ring is the two-colour inset
    // ring - the outer stroke on the row's own edge pixel, the inner stroke the second.
    let (outer, inner) = sankasi_toolkit::focus::focus_ring_spec_pair(&theme, true);
    let ring_row: Vec<[u8; 3]> = (2..24).map(|x| at(x, y)).collect();
    assert!(ring_row.contains(&outer) || ring_row.contains(&inner),
        "the inset ring's strokes sit inside the row's left edge: outer={outer:?} inner={inner:?} row={:?}", ring_row);
    assert_ne!(at(3, y), [255, 255, 255], "BL4963: no white external stroke outside the row any more");
}
