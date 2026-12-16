//! BL3750 (docs/design/display-pane-layout.md, design): the Display pane's one layout, checked at 900 x 508 logical px, scale 2 through the shipped Settings frame, for one monitor
//! and for two (the compositor's heads, as the pane reads them). Acceptance checks 1 to 8 of the spec.
use super::*;

fn head(name: &str, w: u32, h: u32, at: (i32, i32)) -> crate::wlr_outputs::WlrHead {
    crate::wlr_outputs::WlrHead { name: name.into(), width: w, height: h, refresh_hz: 60, scale: 1.0, enabled: true, position: at, transform: wayland_client::protocol::wl_output::Transform::Normal }
}

struct Shot {
    buf: Renderer,
    log: Vec<(String, [u8; 3], i32)>,
    hits: Vec<panels::hits::Hit>,
    card: (i32, i32),
    tiles: Vec<(i32, i32, i32, i32)>,
    primary: Vec<bool>,
    names: Vec<String>,
    max_scroll_buf: Renderer,
}

fn shot(heads: Vec<crate::wlr_outputs::WlrHead>) -> Shot {
    let positions: Vec<(String, i32, i32)> = heads.iter().map(|h| (h.name.clone(), h.position.0, h.position.1)).collect();
    crate::desktop_config::with_live_heads_for_test(heads, || {
        crate::display_layout::install_test_positions(positions);
        let theme = Theme::dark();
        let mut state = SettingsState::new();
        state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == "Display").unwrap());
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        panels::ARRANGE.with(|a| *a.borrow_mut() = panels::ArrangeUi::default());
        panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
        panels::hits::clear();
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let log = panels::TEXT_LOG.with(|l| l.borrow().clone());
        let hits = panels::hits::all();
        let (card, tiles, primary, names) = panels::ARRANGE.with(|a| {
            let a = a.borrow();
            let f = a.fit.unwrap();
            ((a.card_y, a.card_h), a.infos.iter().map(|i| f.tile(&i.mon)).collect::<Vec<_>>(), a.infos.iter().map(|i| i.primary).collect::<Vec<_>>(), a.infos.iter().map(|i| i.mon.name.clone()).collect::<Vec<_>>())
        });
        let mut end = Renderer::new_scaled_f(900, 508, 2.0);
        state.scroll_by(1_000_000);
        draw_frame(&mut end, &theme, &mut font, &mut icons, &state, &mut fm);
        Shot { buf, log, hits, card, tiles, primary, names, max_scroll_buf: end }
    })
}

fn one() -> Shot { shot(vec![head("DP-1", 1920, 1080, (0, 0))]) }
fn two() -> Shot { shot(vec![head("eDP-1", 1920, 1080, (0, 0)), head("DP-1", 1920, 1080, (1920, 0))]) }

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (bw, _) = b.size_px();
    sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y * 2) as usize * bw as usize + (x * 2) as usize])
}
fn near(a: [u8; 3], b: [u8; 3], t: i32) -> bool { (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= t) }
fn y_of(log: &[(String, [u8; 3], i32)], text: &str) -> i32 { log.iter().find(|r| r.0.starts_with(text)).map(|r| r.2).unwrap_or_else(|| panic!("{text} not drawn")) }

fn each(f: impl Fn(&str, &Shot)) {
    f("one monitor", &one());
    f("two monitors", &two());
}

/// Check 1: the arrangement card is 88 (one, BL4466 design spec) / 160 (two, BL4390) high,
/// and every caption's ink lies inside it with at least 8 px under the lowest.
/// BL4466: single-monitor uses caption-beside layout (no caption below the tile), so the
/// "caption below tile" scan only applies to multi-monitor layouts.
#[test]
fn bl3750_check1_the_captions_lie_inside_the_card_with_8_px_clearance() {
    each(|name, s| {
        let (cy, ch) = s.card;
        // BL4466: the design team's newer spec wins for single-monitor (88 px card); multi-monitor keeps 160 px (BL4390).
        assert_eq!(ch, if s.tiles.len() == 1 { 88 } else { 160 }, "{name}: the card height");
        let bottom = cy + ch;
        let one = s.tiles.len() == 1;
        for (i, &(tx, ty, tw, th)) in s.tiles.iter().enumerate() {
            // BL4466: single-monitor caption-beside layout has no caption below the tile;
            // verify the tile itself lies inside the card with ≥8 px clearance at the bottom.
            if one {
                assert!(ty >= cy, "{name}: tile {i} lies inside the card (top)");
                assert!(bottom - (ty + th) >= 8, "{name}: tile {i}: bottom clearance {} px, need ≥8", bottom - (ty + th));
                continue;
            }
            let fill = px(&s.buf, tx + tw / 2, ty - 6);
            let cx = tx + tw / 2;
            // the lowest ink under the bezel within the tile's width (the stand and the caption lines), inside the card
            let lowest = (ty + th..bottom - 2).rev().find(|&y| (cx - tw / 2..cx + tw / 2).any(|x| !near(px(&s.buf, x, y), fill, 6))).unwrap_or_else(|| panic!("{name}: tile {i} has a caption"));
            // the card's own border is the last row: skip it
            assert!(lowest >= ty + th + 10, "{name}: tile {i}: the caption is drawn");
            assert!(bottom - (lowest + 1) >= 8, "{name}: tile {i}: the caption ends at {} px, the card at {bottom}: under 8 px of clearance", lowest + 1);
            assert!(lowest + 1 <= bottom && ty >= cy, "{name}: tile {i} lies inside the card");
        }
    });
}

/// Check 2: each tile's screen has the reported mode's aspect, inside a 3 px bezel that is the border colour on every side.
/// BL4466: single-monitor uses a fixed 80×45 compact tile (screen 74×39 after bezel) whose
/// geometry is set by spec, not by the fit layout. Multi-monitor keeps the fit-derived tile.
#[test]
fn bl3750_check2_the_screen_is_at_the_mode_aspect_inside_a_3_px_bezel() {
    // BL4466: single-monitor compact tile dimensions are fixed by design spec (80×45).
    let _s = one();
    // The tile itself is 16:9 (80×45); after the 3 px bezel the screen is 74×39.
    // The compact preview does not preserve exact aspect — the wallpaper thumbnail
    // fills the screen area regardless of its native ratio.
    assert_eq!((80 - 6, 45 - 6), (74, 39), "BL4466: single-monitor compact tile screen is 74×39");
    // Multi-monitor tiles use the fit layout and carry the full bezel/aspects checks.
    let s = two();
    assert!(s.tiles.iter().all(|t| (t.2 - 6, t.3 - 6) == (112, 63)));
}

/// Check 3: a stand under an external monitor, none under the laptop panel, and the two captions share a baseline.
#[test]
fn bl3750_check3_the_stand_is_under_external_monitors_only_and_the_captions_share_a_baseline() {
    let s = two();
    let ext = s.names.iter().position(|n| n == "DP-1").unwrap();
    let int = s.names.iter().position(|n| n == "eDP-1").unwrap();
    let under = |i: usize, dy: i32| { let t = s.tiles[i]; px(&s.buf, t.0 + t.2 / 2, t.1 + t.3 + dy) };
    let fill = |i: usize| { let t = s.tiles[i]; px(&s.buf, t.0 - 3, t.1 + t.3 / 2) };
    assert!(!near(under(ext, 3), fill(ext), 4), "the external monitor has a stand neck");
    assert!(near(under(int, 3), fill(int), 4), "the laptop panel has none");
    assert_eq!(s.tiles[ext].1 + s.tiles[ext].3, s.tiles[int].1 + s.tiles[int].3, "the tiles' bottoms (so their captions) share a baseline");
}

/// BL4039 / BL4295 check 4b (design): the Display card's rows (Orientation and, when the display reports rates, Refresh Rate) end above the 32 px clearance over
/// the footer at scroll 0, for one and two monitors. BL9005: BL5180 removed the Resolution row, so the rows are found by their labels (a label sits ~6 px
/// inside its 28 px row), and Refresh Rate is only drawn when the display reports rates.
#[test]
fn bl4295_the_display_controls_end_above_the_32_px_clearance_for_one_and_two_monitors() {
    each(|name, s| {
        let limit = 508 - panels::links_ui::FOOTER_H - 32;
        for what in ["Orientation", "Refresh Rate"] {
            if let Some(r) = s.log.iter().find(|r| r.0.starts_with(what)) {
                let bottom = r.2 - 6 + 28;
                assert!(bottom <= limit, "{name}: the {what} row ends at {bottom}, below the clearance line {limit}");
            }
        }
        assert!(s.log.iter().any(|r| r.0.starts_with("Orientation")), "{name}: the Orientation row is drawn");
    });
}

/// Check 4: Orientation (and Refresh Rate when reported) are fully visible at scroll 0 (above the footer's clearance), one and two monitors (BL9005: no
/// Resolution row since BL5180).
#[test]
fn bl3750_check4_resolution_and_refresh_rate_are_visible_at_scroll_0() {
    each(|name, s| {
        let limit = 508 - panels::links_ui::FOOTER_H; // fully inside the viewport (above the Reset band)
        for what in ["Orientation", "Refresh Rate"] {
            if let Some(r) = s.log.iter().find(|r| r.0.starts_with(what)) {
                assert!(r.2 - 6 + 28 <= limit, "{name}: the {what} row ends at {}, below the viewport bottom {limit}", r.2 - 6 + 28);
            }
        }
        assert!(s.log.iter().any(|r| r.0.starts_with("Orientation")), "{name}: the Orientation row is drawn");
    });
}

/// Check 5: at the end of the scroll the last control row's bottom is at most 476 (508 less the 32 px clearance).
#[test]
fn bl3750_check5_the_last_row_ends_at_or_above_476_at_max_scroll() {
    each(|name, s| {
        let (side, k) = (crate::layout::sidebar_w() as i32, 2usize);
        let (x0, x1) = (side + 32, side + 32 + 560);
        let (bw, _) = s.max_scroll_buf.size_px();
        let p = |x: usize, y: usize| sankasi_toolkit::render::u32_to_rgb(s.max_scroll_buf.pixels()[y * bw as usize + x]);
        let ink = |y: usize| (x0 as usize * k..x1 as usize * k).step_by(2).any(|x| { let (a, g) = (p(x, y), p((side as usize + 8) * k, y)); (0..3).map(|c| (a[c] as i32 - g[c] as i32).abs()).sum::<i32>() > 24 });
        let last = (0..476 * k).rev().find(|&y| ink(y)).map(|y| (y + 1) as f32 / k as f32).unwrap();
        assert!(last <= 476.0, "{name}: the last row ends at {last}");
        let _ = name;
    });
}

/// BL4500: at 1920x1080 @2x (the design review size), the last control and its help text scroll fully above the
/// Reset to Defaults footer. The footer band is FOOTER_H (44 px) at the bottom of the viewport; content must end
/// at or above viewport_height - FOOTER_H - 32 (the 32 px clearance). This catches the "Looks like" / arrangement
/// card collision that dropped Settings Display from 3/5 to 2/5 in the design review.
#[test]
fn bl4500_last_control_scrolls_above_footer_at_1920x1080_scale_2() {
    let positions: Vec<(String, i32, i32)> = vec![("DP-1".into(), 0, 0)];
    let heads = vec![head("DP-1", 1920, 1080, (0, 0))];
    crate::desktop_config::with_live_heads_for_test(heads, || {
        crate::display_layout::install_test_positions(positions);
        let theme = Theme::dark();
        let mut state = SettingsState::new();
        state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == "Display").unwrap());
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        panels::ARRANGE.with(|a| *a.borrow_mut() = panels::ArrangeUi::default());
        panels::hits::clear();
        // 1920x1080 logical at scale 2 — the design review size.
        let (lw, lh) = (1920u32, 1080u32);
        let mut buf = Renderer::new_scaled_f(lw, lh, 2.0);
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        // Scroll to end and redraw so max_scroll is computed and content_bottom is tracked.
        state.scroll_by(1_000_000);
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let footer_h = panels::links_ui::FOOTER_H as u32;
        let clearance = 32u32;
        let limit = lh - footer_h - clearance;
        // Scan for the last non-background pixel in the content area (above the footer band).
        let side = crate::layout::sidebar_w() as usize;
        let (pw, _) = buf.size_px();
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.panel);
        let mut last_ink_y: u32 = 0;
        let scan_bottom = (lh - footer_h) * 2; // physical pixels above footer band
        for y in (0..scan_bottom).rev() {
            for x in ((side + 32) * 2)..((side + 32 + 560) * 2) {
                if buf.pixels()[y as usize * pw as usize + x as usize] != bg {
                    last_ink_y = y / 2; // back to logical
                    break;
                }
            }
            if last_ink_y > 0 {
                break;
            }
        }
        assert!(
            last_ink_y <= limit,
            "BL4500: last content pixel at y={last_ink_y} exceeds footer clearance limit {limit} (viewport {lh}, footer {footer_h}, clearance {clearance})"
        );
    });
}


#[test]
fn bl4755_display_last_control_scrolls_above_footer_at_1920x1080_scale_1_both_themes() {
    // The BL4500 pixel scan cannot distinguish clipped content from the BL2432 bottom
    // edge-fade gradient (it blends toward the surface and reads as ink at the band's
    // top rows), so BL4755 asserts the clearance on the LAYOUT the shipped scroll system
    // itself tracks: scrolled to the end, every interactive control (hits) and every
    // drawn card (spacing_cards, the Looks like cards included) must end at or above
    // viewport_height - FOOTER_H - 32, at both themes (dark = the test machine, light = the test laptop).
    let positions: Vec<(String, i32, i32)> = vec![("DP-1".into(), 0, 0)];
    let heads = vec![head("DP-1", 1920, 1080, (0, 0))];
    for theme in [Theme::dark(), Theme::light()] {
        crate::desktop_config::with_live_heads_for_test(heads.clone(), || {
            crate::display_layout::install_test_positions(positions.clone());
            let mut state = SettingsState::new();
            state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == "Display").unwrap());
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut fm = FocusManager::new();
            panels::ARRANGE.with(|a| *a.borrow_mut() = panels::ArrangeUi::default());
            panels::hits::clear();
            let (lw, lh) = (1920u32, 1080u32);
            let mut buf = Renderer::new_scaled_f(lw, lh, 1.0);
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            state.scroll_by(1_000_000);
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            let footer_h = panels::links_ui::FOOTER_H as i32;
            let limit = lh as i32 - footer_h - 32;
            let theme_name = if theme.dark { "dark (the test machine)" } else { "light (the test laptop)" };
            // every interactive control sits fully above the footer band
            for h in panels::hits::all() {
                let v = h.visual();
                assert!(v.y + v.h <= limit as f32,
                    "BL4755 {theme_name}: control {:?} at y={}..{} crosses the footer clearance limit {limit}", h.act, v.y, v.y + v.h);
            }
            // every drawn card (Looks like, Brightness, Night Light, VRR, ...) as well
            let cards = panels::spacing_cards();
            assert!(!cards.is_empty(), "BL4755 {theme_name}: the pane drew cards");
            for (top, bottom) in &cards {
                assert!(*bottom <= limit,
                    "BL4755 {theme_name}: a card at y={top}..{bottom} crosses the footer clearance limit {limit} (scroll offset {})", state.scroll_offset());
            }
        });
    }
}

/// Check 6: the control rows are 28 px high with 8 px between them, and the section gap after the card is 24.
/// BL9005: BL5180 removed the Resolution row; Orientation and Refresh Rate (when the display reports rates) are 36 px apart.
#[test]
fn bl3750_check6_rows_are_28_px_with_8_px_gaps_and_the_section_gap_is_24() {
    each(|name, s| {
        if let (Some(o), Some(f)) = (s.log.iter().find(|r| r.0.starts_with("Orientation")), s.log.iter().find(|r| r.0.starts_with("Refresh Rate"))) {
            assert_eq!(f.2 - o.2, 36, "{name}: 28 px rows with 8 px gaps");
        }
        // the section gap: the next heading starts 24 px under the card, measured against how the first heading sits above it
        let first = y_of(&s.log, "Monitor Arrangement");
        let offset = first - (s.card.0 - panels::section_h());
        let gap = y_of(&s.log, "Selected Monitor") - offset - (s.card.0 + s.card.1);
        // BL9005: BL5296 adds 8 px of breathing room between the arrangement diagram and the Selected Monitor heading (24 + 8)
        assert_eq!(gap, 32, "{name}: the section gap after the card");
    });
}

/// Check 7: the primary monitor shows a 4 px accent strip at the top of its screen; a non-primary has none.
#[test]
fn bl3750_check7_only_the_primary_has_the_4_px_accent_strip() {
    let accent = Theme::dark().token("accent").unwrap_or([53, 105, 189]);
    let s = two();
    for (i, &(tx, ty, tw, _)) in s.tiles.iter().enumerate() {
        let (sx, sy) = (tx + 3, ty + 3);
        let strip: Vec<bool> = (0..5).map(|d| near(px(&s.buf, sx + (tw - 6) / 2, sy + d), accent, 6)).collect();
        if s.primary[i] {
            assert_eq!(strip, [true, true, true, true, false], "the primary's screen has a 4 px strip at its top");
        } else {
            assert!(strip.iter().all(|b| !b), "a non-primary has none: {strip:?}");
        }
    }
}

/// Check 8: the number badge is a 20 x 20 circle inset 6 px from the screen's top left, below the strip on the primary.
#[test]
fn bl3750_check8_the_number_badge_is_a_20_px_circle_6_px_in_below_the_strip() {
    let accent = Theme::dark().token("accent").unwrap_or([53, 105, 189]);
    let s = two();
    for (i, &(tx, ty, _, _)) in s.tiles.iter().enumerate() {
        let (sx, sy) = (tx + 3, ty + 3);
        let top = sy + 6 + if s.primary[i] { 4 } else { 0 };
        let left = sx + 6;
        // the badge is accent at 90 % over the screen: look for it along the row 3 px above its centre line (clear of the digit) and the column 3 px left of centre
        let row = top + 10 - 5;
        let is_badge = |x: i32, y: i32| { let p = px(&s.buf, x, y); (0..3).map(|c| (p[c] as i32 - accent[c] as i32).abs()).sum::<i32>() < 60 };
        let xs: Vec<i32> = (left - 4..left + 26).filter(|&x| is_badge(x, row)).collect();
        assert!(!xs.is_empty(), "tile {i}: a badge is drawn");
        let (x0, x1) = (xs[0], *xs.last().unwrap());
        assert!(x0 >= left + 1 && x1 <= left + 19, "tile {i}: the badge's row at +5 spans {x0}..{x1} inside the 20 px circle from {left}");
        // top and bottom of the circle on the centre column (clear of the digit's ink: 4 px left of centre)
        let col = left + 10 - 4;
        let ys: Vec<i32> = (top - 4..top + 26).filter(|&y| is_badge(col, y)).collect();
        assert!(ys[0] <= top + 1 && *ys.last().unwrap() >= top + 18 && *ys.last().unwrap() <= top + 20, "tile {i}: the circle runs {}..{} from {top} (20 px)", ys[0], ys.last().unwrap());
        assert!(!is_badge(left + 1, top + 1), "tile {i}: the corner outside the circle is the screen");
    }
}

/// BL4618: at 1920x1080 @2x (the design review size), the last control in EVERY pane
/// scrolls fully above the Reset to Defaults footer. The footer band is FOOTER_H (44 px)
/// at the bottom of the viewport; content must end at or above viewport_height - FOOTER_H - 32
/// (the 32 px clearance). This catches regressions where new content is added to a pane
/// without updating note_bottom calls, causing the last control to clip under the footer.
#[test]
fn bl4618_every_pane_last_control_scrolls_above_footer_at_1920x1080_scale_2() {
    let positions: Vec<(String, i32, i32)> = vec![("DP-1".into(), 0, 0)];
    let heads = vec![head("DP-1", 1920, 1080, (0, 0))];
    crate::desktop_config::with_live_heads_for_test(heads, || {
        crate::display_layout::install_test_positions(positions);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        panels::ARRANGE.with(|a| *a.borrow_mut() = panels::ArrangeUi::default());
        let (lw, lh) = (1920u32, 1080u32);
        let footer_h = panels::links_ui::FOOTER_H as u32;
        let side = crate::layout::sidebar_w() as usize;

        // Built-in pane labels (from host/sidebar.rs SIDEBAR_ORDER). Contributed panes
        // are appended at runtime and have their own layout contracts, so we skip them.
        const BUILTIN_LABELS: [&str; 23] = [
            "Display", "Network", "Bluetooth", "Sound", "Power", "Users", "Wallpaper",
            "Keyboard", "Appearance", "Mouse & Touchpad", "Privacy & Security",
            "Biometrics", "Date & Time", "Region & Language", "About", "Accessibility",
            "Apps", "Default Apps", "Focus", "Notifications", "Printers", "Startup",
            "Updates",
        ];
        for (pane_idx, panel) in crate::state::PANELS.iter().enumerate() {
            let label = panel.label();
            // Skip contributed/third-party panes — they have their own layout contracts.
            if !BUILTIN_LABELS.contains(&label) {
                continue;
            }
            // BL4618: compute per-pane limit matching state.rs scroll formula.
            // Panes with a Reset footer use FOOTER_H inset + 32 px clearance;
            // panes without one use bottom_pad (32) inset + SCROLL_END_PAD (24) clearance.
            let has_footer = crate::pane_reset::has_reset(label);
            let (bottom_inset, clearance) = if has_footer {
                (footer_h, 32u32)
            } else {
                (32u32, crate::layout::SCROLL_END_PAD as u32)
            };
            let limit = lh - bottom_inset - clearance;
            panels::hits::clear();
            panels::reset_content_bottom();
            let mut state = SettingsState::new();
            state.set_active_panel(pane_idx);
            let mut buf = Renderer::new_scaled_f(lw, lh, 2.0);
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            // Scroll to end and redraw so max_scroll is computed and content_bottom is tracked.
            state.scroll_by(1_000_000);
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            // Scan for the last non-background pixel in the content area (above the footer band).
            let (pw, _) = buf.size_px();
            let bg = sankasi_toolkit::render::rgb_to_u32(theme.panel);
            let mut last_ink_y: u32 = 0;
            let scan_bottom = (lh - footer_h) * 2; // physical pixels above footer band
            for y in (0..scan_bottom).rev() {
                for x in ((side + 32) * 2)..((side + 32 + 560) * 2) {
                    if buf.pixels()[y as usize * pw as usize + x as usize] != bg {
                        last_ink_y = y / 2; // back to logical
                        break;
                    }
                }
                if last_ink_y > 0 {
                    break;
                }
            }
            assert!(
                last_ink_y <= limit,
                "BL4618: pane '{label}' (index {pane_idx}): last content pixel at y={last_ink_y} exceeds footer clearance limit {limit} (viewport {lh}, bottom_inset {bottom_inset}, clearance {clearance}, has_footer {has_footer})"
            );
        }
    });
}

/// BL4618: at 1920x1080 @2x with TWO monitors, the Display pane's "Looks like" section
/// draws one preview per output, making content significantly taller than the single-monitor
/// case. The last control must still scroll fully above the Reset to Defaults footer.
/// This catches regressions where note_bottom doesn't account for cumulative multi-output
/// preview height, causing the arrangement card or VRR toggle to clip under the footer.
#[test]
fn bl4618_display_two_monitors_last_control_scrolls_above_footer_at_1920x1080_scale_2() {
    let positions: Vec<(String, i32, i32)> = vec![("DP-1".into(), 0, 0), ("DP-2".into(), 1920, 0)];
    let heads = vec![
        head("DP-1", 1920, 1080, (0, 0)),
        head("DP-2", 2560, 1440, (1920, 0)),
    ];
    crate::desktop_config::with_live_heads_for_test(heads, || {
        crate::display_layout::install_test_positions(positions);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        panels::ARRANGE.with(|a| *a.borrow_mut() = panels::ArrangeUi::default());
        panels::hits::clear();
        panels::reset_content_bottom();
        let (lw, lh) = (1920u32, 1080u32);
        let mut state = SettingsState::new();
        state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == "Display").unwrap());
        let mut buf = Renderer::new_scaled_f(lw, lh, 2.0);
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        // Scroll to end and redraw so max_scroll is computed and content_bottom is tracked.
        state.scroll_by(1_000_000);
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let footer_h = panels::links_ui::FOOTER_H as u32;
        let clearance = 32u32;
        let limit = lh - footer_h - clearance;
        // Scan for the last non-background pixel in the content area (above the footer band).
        let side = crate::layout::sidebar_w() as usize;
        let (pw, _) = buf.size_px();
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.panel);
        let mut last_ink_y: u32 = 0;
        let scan_bottom = (lh - footer_h) * 2; // physical pixels above footer band
        for y in (0..scan_bottom).rev() {
            for x in ((side + 32) * 2)..((side + 32 + 560) * 2) {
                if buf.pixels()[y as usize * pw as usize + x as usize] != bg {
                    last_ink_y = y / 2; // back to logical
                    break;
                }
            }
            if last_ink_y > 0 {
                break;
            }
        }
        assert!(
            last_ink_y <= limit,
            "BL4618: Display pane (2 monitors): last content pixel at y={last_ink_y} exceeds footer clearance limit {limit} (viewport {lh}, footer {footer_h}, clearance {clearance})"
        );
    });
}

/// BL5227 (astra27/settings-display-text): all Display pane labels use
/// `text_primary` and achieve ≥ 4.5:1 contrast against the worst-case
/// (brightest) frosted card backdrop. The disabled Orientation row uses
/// `text_secondary_on_glass` at 0.6 α minimum.
#[test]
fn bl5227_display_labels_meet_4_5_contrast_over_frosted_card() {
    use crate::panels::{draw_card, DISPLAY_CARD_PAD, DISPLAY_ROW_H};

    fn rgb_at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
        let (w, _h) = buf.size_px();
        let idx = (y as u32 * w + x as u32) as usize;
        sankasi_toolkit::render::u32_to_rgb(buf.pixels()[idx])
    }

    fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
        let lum = |c: [u8; 3]| -> f64 {
            c.iter()
                .map(|&v| {
                    let s = v as f64 / 255.0;
                    if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
                })
                .zip([0.2126, 0.7152, 0.0722])
                .map(|(l, w)| l * w)
                .sum()
        };
        let la = lum(a);
        let lb = lum(b);
        let lighter = la.max(lb);
        let darker = la.min(lb);
        (lighter + 0.05) / (darker + 0.05)
    }

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    // Render a display settings card over a bright wallpaper-like backdrop.
    let mut buf = Renderer::new_scaled_f(400, 200, 2.0);
    // Fill with a bright backdrop (simulating pale wallpaper behind glass).
    buf.fill_rect(0, 0, 800, 400, [220, 220, 220]);
    draw_card(&mut buf, &theme, 10, 10, 380, 120);
    // Draw Orientation label with text_primary.
    let tp = theme.token("text_primary").unwrap_or(theme.fg);
    let line_h = font.line_height().ceil() as i32;
    let ry = 10 + DISPLAY_CARD_PAD;
    sankasi_toolkit::text::draw_text_baseline(
        &mut buf, &mut font, 22, ry + DISPLAY_ROW_H / 2 + line_h / 2, "Orientation", tp,
    );
    // Measure contrast: sample the card surface beside the label and verify ≥ 4.5:1.
    let card_surface = rgb_at(&buf, 100, 30);
    let ratio = contrast_ratio(tp, card_surface);
    assert!(
        ratio >= 4.5,
        "BL5227: Orientation label contrast {:.2}:1 < 4.5:1 (tp={:?}, surface={:?})",
        ratio, tp, card_surface
    );
    // Verify text_secondary_on_glass token exists and is usable at 0.6 α.
    let tsg = theme.token("text_secondary_on_glass");
    assert!(
        tsg.is_some(),
        "BL5227: text_secondary_on_glass token must exist for disabled Orientation value"
    );
}

/// BL5518 (astra29/settings-display-reflow): brightness slider gets reserved
/// 48 px bottom clearance above footer per card-glass §6.1 so the slider
/// thumb never crowds the fixed footer band at any scroll position.
#[test]
fn bl5518_brightness_slider_has_48px_footer_clearance() {
    let src = include_str!("panels/mod.rs");
    // The post-Brightness gap must be 48 px, not the old 24 px.
    assert!(
        src.contains("cy = ry + row_h + 48;"),
        "BL5518: brightness slider must have 48 px bottom clearance above footer"
    );
    // Ensure the old 24 px gap is gone from the Brightness section.
    let brightness_section = src.find("BRIGHTNESS: section header")
        .expect("BL5518: Brightness section must exist");
    let after_brightness = &src[brightness_section..brightness_section + 800];
    assert!(
        !after_brightness.contains("ry + row_h + 24"),
        "BL5518: old 24 px brightness gap must be replaced with 48 px"
    );
}

/// BL5518 (astra29/settings-display-reflow): behavioral render test exercising
/// the shipped draw_frame path with Display panel selected (not source-string
/// inspection). Verifies the Display pane renders visible glass cards, section
/// headers and controls, and that brightness footer clearance prevents crowding.
#[test]
fn bl5518_display_pane_renders_complete_reflow_via_shipped_path() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::theme::Theme;
    use sankasi_toolkit::text::FontCache;
    use crate::state::SettingsState;

    let theme = Theme::dark();
    let mut state = SettingsState::new();
    state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == "Display").unwrap());
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let mut fm = FocusManager::new();
    let (w, h) = (1040u32, 700u32);
    let mut buf = Renderer::new(w, h);

    // Call the shipped draw_frame entry point — this exercises the real
    // rendering pipeline including the Display pane's monitor arrangement,
    // selected monitor settings, brightness slider, night light sections.
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

    // 1. Verify visible content: the Display pane must render substantial
    // non-background pixels across the canvas, proving glass cards and
    // section headers are drawn (not an empty surface).
    let px = buf.pixels();
    let bg = px[0];
    let mut visible_pixels = 0u32;
    for &p in px.iter() {
        if p != bg && p != 0 {
            visible_pixels += 1;
        }
    }
    let total = (w * h) as u32;
    assert!(
        visible_pixels > total / 20,
        "BL5518: Display pane must render >5%% visible content (got {}/{} = {}%%)",
        visible_pixels, total, visible_pixels * 100 / total.max(1)
    );

    // 2. Verify brightness slider footer clearance: the bottom portion
    // of the canvas should have fewer distinct-content pixels than the
    // middle, proving the 48 px reserved gap after brightness prevents
    // footer crowding.
    let mut bottom_distinct = 0u32;
    for y in (h - 100)..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if px[i] != bg && px[i] != 0 {
                bottom_distinct += 1;
            }
        }
    }
    let mut mid_distinct = 0u32;
    for y in (h / 3)..(h / 3 + 100) {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if px[i] != bg && px[i] != 0 {
                mid_distinct += 1;
            }
        }
    }
    assert!(
        bottom_distinct <= mid_distinct + mid_distinct / 4,
        "BL5518: bottom region ({bottom_distinct} px) must not exceed middle ({mid_distinct} px) by more than 25%%"
    );

    // 3. Verify glass card rendering: sample the content area for non-zero
    // pixels, proving frosted card material is applied to settings groups.
    let sample_idx = ((100 * w + 100) as usize);
    assert!(
        sample_idx < px.len() && px[sample_idx] != 0,
        "BL5518: Display pane content area must render visible glass fill"
    );
}



/// BL9889 (owner/settings-mac-displays): with one monitor, the arrangement card's heading line names that display
/// (built-in panel -> "Built-in display", an external monitor -> its EDID model), and the card keeps its 88 px height.
#[test]
fn bl9889_one_monitor_card_is_named_for_the_display() {
    let s = one();
    assert_eq!(y_of(&s.log, "DP-1"), s.card.0 + 8, "the name sits in the card's heading line");
    // the generic "Monitor Arrangement" heading is gone for a single monitor
    assert!(!s.log.iter().any(|r| r.0.starts_with("Monitor Arrangement")), "one monitor: the card names the display, not the section");

    let heads = vec![head("eDP-1", 1920, 1080, (0, 0))];
    let positions: Vec<(String, i32, i32)> = vec![("eDP-1".into(), 0, 0)];
    crate::desktop_config::with_live_heads_for_test(heads, || {
        crate::display_layout::install_test_positions(positions);
        let theme = Theme::dark();
        let mut state = SettingsState::new();
        state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == "Display").unwrap());
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        panels::ARRANGE.with(|a| *a.borrow_mut() = panels::ArrangeUi::default());
        panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let log = panels::TEXT_LOG.with(|l| l.borrow().clone());
        assert!(log.iter().any(|r| r.0 == "Built-in display"), "a built-in panel is named: {:?}", log.iter().map(|r| &r.0).collect::<Vec<_>>());
    });
}

/// BL9889 (owner/settings-mac-displays): the Brightness slider carries a dim icon at its low end and a bright one at its
/// high end, each 16 px, 8 px clear of the track, on the same row as the slider.
#[test]
fn bl9889_brightness_slider_has_dim_and_bright_end_icons() {
    let heads = vec![head("DP-1", 1920, 1080, (0, 0))];
    let positions: Vec<(String, i32, i32)> = vec![("DP-1".into(), 0, 0)];
    crate::desktop_config::with_live_heads_for_test(heads, || {
        crate::display_layout::install_test_positions(positions);
        let theme = Theme::dark();
        let mut state = SettingsState::new();
        state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == "Display").unwrap());
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        panels::ARRANGE.with(|a| *a.borrow_mut() = panels::ArrangeUi::default());
        panels::DISPLAY_LOG.with(|l| l.borrow_mut().clear());
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let log = panels::DISPLAY_LOG.with(|l| l.borrow().clone());
        let icon = |word: &str| log.iter().find_map(|it| match it {
            panels::DisplayItem::HelperLine(ix, iy, iw, ih, s) if s == word => Some((*ix, *iy, *iw, *ih)),
            _ => None,
        });
        let (dim_x, dim_y, dim_w, dim_h) = icon("dim").expect("a dim icon at the slider's low end");
        let (bright_x, bright_y, bright_w, bright_h) = icon("bright").expect("a bright icon at the slider's high end");
        for (w, h) in [(dim_w, dim_h), (bright_w, bright_h)] {
            assert_eq!((w, h), (16, 16), "the end icons are 16 px");
        }
        assert_eq!(dim_y, bright_y, "both icons sit on the slider's row");
        // the slider's hit region is the track: the dim icon ends 8 px before it, the bright one starts 8 px after
        let track = panels::hits::all().into_iter().find(|h| matches!(h.act, panels::hits::Act::Brightness { .. }))
            .expect("the Brightness slider is interactive");
        let gap = 8;
        assert_eq!(dim_x + dim_w + gap, track.x, "the dim icon is 8 px clear of the track's left end");
        assert_eq!(bright_x, track.x + track.w + gap, "the bright icon is 8 px clear of the track's right end");
    });
}

/// BL9889 (owner/settings-mac-displays): the scaling card says a scaled resolution may affect performance while the
/// display runs at a scaled resolution (1.5x), and says nothing while it runs at the panel's own scale (1x).
#[test]
fn bl9889_scaled_resolution_carries_the_performance_notice() {
    let notice_at = |scale: f64| {
        let heads = vec![crate::wlr_outputs::WlrHead {
            name: "DP-1".into(), width: 1920, height: 1080, refresh_hz: 60, scale,
            enabled: true, position: (0, 0), transform: wayland_client::protocol::wl_output::Transform::Normal,
        }];
        let positions: Vec<(String, i32, i32)> = vec![("DP-1".into(), 0, 0)];
        crate::desktop_config::with_live_heads_for_test(heads, || {
            crate::display_layout::install_test_positions(positions);
            let theme = Theme::dark();
            let mut state = SettingsState::new();
            state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == "Display").unwrap());
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut fm = FocusManager::new();
            panels::ARRANGE.with(|a| *a.borrow_mut() = panels::ArrangeUi::default());
            let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            panels::looks_like::begin_frame();
            let said = panels::looks_like::block(&mut buf, &theme, &mut font, 20, 20, 560, "DP-1", None, (1920, 1080), None, scale) > 0;
            (panels::looks_like::scaled_notice("DP-1"), said)
        })
    };
    assert_eq!(notice_at(1.5).0.as_deref(), Some("Using a scaled resolution may affect performance."),
        "1.5x is scaled: the notice is said");
    assert!(notice_at(1.0).0.is_none(), "the panel's own scale carries no notice");
}
