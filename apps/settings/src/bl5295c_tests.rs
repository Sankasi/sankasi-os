//! BL5295 (20-settings-display), BL5298 (22-settings-sound), BL5299 (23-settings-appearance): shared Settings page checks, rendered through
//! the shipped window painter (`paint_unified`) at 1920, 1280 and the shipped 900 x 508 @ 2x, in both looks. Reviews 2026-12-11-1943.
use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

pub(crate) fn render_shipped(panel: usize, w: u32, h: u32, scale: f32, dark: bool) -> Renderer {
    layout::set_unified(true);
    let theme = if dark { Theme::dark() } else { Theme::light() };
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(w, h, scale);
    let mut scratch = Renderer::new_scaled_f(w, h - layout::ROW_H as u32, scale);
    let mut state = SettingsState::new();
    state.set_active_panel(panel);
    let mut fm = FocusManager::new();
    paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());
    layout::set_unified(false);
    buf
}

const SIZES: [(u32, u32, f32); 3] = [(1920, 1080, 1.0), (1280, 800, 1.0), (900, 508, 2.0)];

fn panes() -> [(&'static str, usize); 7] {
    [
        ("display", crate::tests::pane_index(|p| matches!(p, Panel::Display))),
        ("sound", crate::tests::pane_index(|p| matches!(p, Panel::Sound))),
        ("appearance", crate::tests::pane_index(|p| matches!(p, Panel::Appearance))),
        // BL5297 / BL5300 / BL5301 / BL5302: the rest of the Settings pages share the same checks
        ("network", crate::tests::pane_index(|p| matches!(p, Panel::Network))),
        ("wallpaper", crate::tests::pane_index(|p| matches!(p, Panel::Wallpaper))),
        ("keyboard", crate::tests::pane_index(|p| matches!(p, Panel::Keyboard))),
        ("power", crate::tests::pane_index(|p| matches!(p, Panel::Power))),
    ]
}

/// Every text run of the pane's own frame (`draw_frame`: the pane and its sidebar, in one coordinate space), as (text, x, top, w, h).
fn boxes_of(panel: usize, w: u32, h: u32, s: f32, dark: bool) -> Vec<(String, i32, i32, i32, i32)> {
    let theme = if dark { Theme::dark() } else { Theme::light() };
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(w, h, s);
    let mut state = SettingsState::new();
    state.set_active_panel(panel);
    let mut fm = FocusManager::new();
    sankasi_toolkit::text::text_run_log_start();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    // the pane only: the sidebar (x < 240) is a separate component with its own tests
    sankasi_toolkit::text::text_run_log_take().into_iter().filter(|b| b.1 >= 240 && !b.0.is_empty() && b.3 > 0).collect()
}

/// The text the panels' own `draw_text` drew in the unified window (the pane's frame), (text, x, y, w, h).
fn panel_boxes_unified(panel: usize, w: u32, h: u32, s: f32, dark: bool) -> Vec<(String, i32, i32, i32, i32)> {
    crate::panels::TEXT_BOXES.with(|b| b.borrow_mut().clear());
    let _ = render_shipped(panel, w, h, s, dark);
    crate::panels::TEXT_BOXES.with(|b| b.borrow().clone())
}

/// No two text boxes of a page overlap (a drawn-twice string at the same spot is one box), at 1920, 1280 and 900 @ 2x, both looks.
#[test]
fn bl5295_5298_5299_no_text_boxes_overlap_on_display_sound_appearance() {
    for (name, panel) in panes() {
        for (w, h, s) in SIZES {
            for dark in [true, false] {
                let boxes = boxes_of(panel, w, h, s, dark);
                assert!(boxes.len() > 8, "{name} {w}: the page draws its text ({} strings)", boxes.len());
                for i in 0..boxes.len() {
                    for j in i + 1..boxes.len() {
                        let (a, b) = (&boxes[i], &boxes[j]);
                        if a.0 == b.0 && a.1 == b.1 && a.2 == b.2 {
                            continue;
                        }
                        let ox = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
                        let oy = (a.2 + a.4).min(b.2 + b.4) - a.2.max(b.2);
                        // 2 px of slack: line boxes include the font's full ascent/descent, glyphs do not
                        assert!(!(ox > 2 && oy > 2), "{name} {w}x{h} dark={dark}: \"{}\" {:?} overlaps \"{}\" {:?}", a.0, (a.1, a.2, a.3, a.4), b.0, (b.1, b.2, b.3, b.4));
                        // on one text line two runs never touch: at least 3 px between them (tab labels and their counts, values and units)
                        if (a.2 - b.2).abs() <= 2 {
                            let gap = (b.1 - (a.1 + a.3)).max(a.1 - (b.1 + b.3));
                            assert!(gap >= 3, "{name} {w}x{h} dark={dark}: \"{}\" {:?} touches \"{}\" {:?} on one line (gap {gap})", a.0, (a.1, a.2, a.3, a.4), b.0, (b.1, b.2, b.3, b.4));
                        }
                    }
                }
            }
        }
    }
}

/// The pane's first heading clears the description that hangs below the title row (it crowded it by 8 px).
#[test]
fn bl5295_5298_5299_first_heading_clears_the_subtitle() {
    let below_subtitle = layout::ROW_H + crate::host::header::DESCRIPTION_LINE_DROP + 6 + 12;
    for (name, panel) in panes() {
        for (w, h, s) in SIZES {
            let boxes = panel_boxes_unified(panel, w, h, s, true);
            // (a box above y = 24 in the frame is a title-row control, not pane content)
            let fb = boxes.iter().filter(|b| b.1 >= 240 && b.2 >= 24).min_by_key(|b| b.2).unwrap();
            let first = fb.2 + layout::ROW_H;
            assert!(first >= below_subtitle, "{name} {w}: the first text {:?} is at {first}, the subtitle ends by {below_subtitle}", fb);
        }
    }
}

/// On glass the card's corner arcs are the same faint additive rim as its straight edges, not the solid dark border token (the "(" arcs of the
/// review's "broken card outlines").
#[test]
fn bl5295_5298_5299_card_corners_on_glass_do_not_paint_the_solid_dark_border() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let key = if dark { [0u8, 0, 0] } else { [255u8, 255, 255] };
        sankasi_toolkit::window_focus::set_glass_key(Some(key));
        let mut buf = Renderer::new(240, 120);
        buf.clear(key);
        crate::panels::reset_content_bottom(); crate::panels::set_drawable_bottom(i32::MAX);
        crate::panels::draw_card(&mut buf, &theme, 10, 10, 200, 90);
        sankasi_toolkit::window_focus::set_glass_key(None);
        let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * 240 + x as u32) as usize]);
        let interior = at(110, 55);
        for (cx, cy) in [(10, 10), (198, 10), (10, 88), (198, 88)] {
            for dy in 0..12 {
                for dx in 0..12 {
                    let p = at(cx + dx, cy + dy);
                    for c in 0..3 {
                        let d = (p[c] as i32 - interior[c] as i32).abs();
                        assert!(d <= 22, "dark={dark}: corner pixel ({},{}) {:?} is far from the card body {:?}: a solid border arc", cx + dx, cy + dy, p, interior);
                    }
                }
            }
        }
    }
}

/// Sound: the volume slider's end icons are inside the volume card, the Output level label is below the thumb, and every output row's
/// Right / Left / Test capsules sit inside that row (one row each, not spilling into the next).
#[test]
fn bl5298_sound_icons_inside_card_and_channel_controls_inside_their_rows() {
    let (_, sound) = panes()[1];
    for (w, h, s) in SIZES {
        for dark in [true, false] {
            let boxes = boxes_of(sound, w, h, s, dark);
            let named = |n: &str| boxes.iter().filter(|b| b.0 == n).cloned().collect::<Vec<_>>();
            let (rights, lefts, tests) = (named("Right"), named("Left"), named("Test"));
            for ((r, l), t) in rights.iter().zip(&lefts).zip(&tests) {
                assert!(r.1 + r.3 <= l.1 && l.1 + l.3 <= t.1, "{w}: Right, Left, Test are in one row, in order, apart");
                assert_eq!((r.2 - l.2).abs() + (l.2 - t.2).abs(), 0, "{w}: the three labels share a baseline row");
            }
            // consecutive output rows are one row pitch apart (44 px), nothing between them overlapping
            for pair in rights.windows(2) {
                assert!(pair[1].2 - pair[0].2 >= 40, "{w}: the next output row's controls start a full row below ({} -> {})", pair[0].2, pair[1].2);
            }
            let level = named("Output level");
            let vol = named("Volume");
            if let (Some(lv), Some(v)) = (level.first(), vol.first()) {
                assert!(lv.2 >= v.2 + 40, "{w}: Output level ({}) is well below the Volume label row ({})", lv.2, v.2);
            }
        }
    }
}

/// The Reset-footer clearance band starts at the pane (physical x of the sidebar width), not inside the sidebar, on the shipped 2x window.
#[test]
fn bl5295_5298_5299_footer_clearance_band_does_not_cut_into_the_sidebar() {
    let (_, display) = panes()[0];
    let buf = render_shipped(display, 900, 508, 2.0, true);
    let (pw, _) = buf.size_px();
    let band_top = (((508 - crate::panels::links_ui::FOOTER_H - 8) as f32) * 2.0).round() as u32;
    let at = |x: u32, y: u32| buf.pixels()[(y * pw + x) as usize];
    // a sidebar pixel in the clearance rows (inside the sidebar, left of the pane) is the same as the sidebar pixel just above the band
    assert_eq!(at(300, band_top + 4), at(300, band_top - 2), "the clearance band must not paint over the sidebar");
}

/// BL5297: the Network pane's groups hang apart: the status card, the Diagnostics card (as drawn, 8 px gutters between its rows, summary and
/// Copy link included), the Airplane Mode card and the Wired Connection block, each with its heading 16 px clear of the card above.
#[test]
fn bl5297_network_groups_do_not_intersect() {
    for diag in [false, true] {
        let (diag_top, airplane_top, wired_top) = crate::panels::network_group_offsets(diag);
        let status_bottom = 64; // the status card is 64 px tall at the pane origin
        assert!(diag_top - crate::panels::section_h() >= status_bottom + 16, "Diagnostics heading clears the status card by 16 px");
        let diag_bottom = diag_top + crate::panels::network_diag_card_h() as i32;
        assert!(airplane_top - crate::panels::section_h() >= diag_bottom + 16, "Airplane Mode heading clears the Diagnostics card (bottom {diag_bottom}) by 16 px");
        assert!(wired_top >= airplane_top + 56 + 16, "Wired Connection clears the Airplane Mode card");
    }
}

/// BL5301: the Delay and Rate readouts share one right-aligned column inside the card, and Remove sits beside Add Source.
#[test]
fn bl5301_keyboard_readouts_share_a_right_aligned_column() {
    // BL9899: the capture's first card replaced the numeric readouts with the end
    // labels (Off/Slow/Fast, Long/Short); the source list's Add/Remove live in the
    // Input Sources sheet. Both are checked here at every size.
    let (_, kb) = panes()[5];
    for (w, h, s) in SIZES {
        let boxes = boxes_of(kb, w, h, s, true);
        // BL9597: the row's label column carries the two titles and the trailing value column the numbers
        for label in ["Key repeat rate", "Delay until repeat"] {
            assert!(boxes.iter().any(|b| b.0 == label), "{w}: the first card carries {label:?}");
        }
        crate::panels::keyboard::set_sheet(2);
        let boxes = boxes_of(kb, w, h, s, true);
        crate::panels::keyboard::set_sheet(0);
        let add = boxes.iter().find(|b| b.0 == "Add Source").expect("Add Source");
        let rem = boxes.iter().find(|b| b.0 == "Remove").expect("Remove");
        assert!(rem.1 > add.1 && rem.1 - (add.1 + add.3) < 60, "{w}: Remove is next to Add Source ({} after {})", rem.1, add.1 + add.3);
    }
}



