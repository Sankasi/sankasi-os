//! BL5303 (27-settings-users), BL5304 (28-settings-about), BL5296 (20-settings-focus-ring): page checks rendered through the shipped painters at
//! 1920, 1280 and the shipped 900 x 508 @ 2x, in both looks, with and without the glass key. Review 2026-12-11-2143.
use super::*;
use crate::bl5295c_tests::render_shipped;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

const SIZES: [(u32, u32, f32); 3] = [(1920, 1080, 1.0), (1280, 800, 1.0), (900, 508, 2.0)];

fn pane(f: fn(&Panel) -> bool) -> usize {
    crate::tests::pane_index(f)
}

fn boxes_of(panel: usize, w: u32, h: u32, s: f32, dark: bool) -> Vec<(String, i32, i32, i32, i32)> {
    crate::panels::TEXT_BOXES.with(|b| b.borrow_mut().clear());
    let _ = render_shipped(panel, w, h, s, dark);
    crate::panels::TEXT_BOXES.with(|b| b.borrow().clone())
}

/// About, Users and Display: no two text boxes overlap at any shipped size, in both looks.
#[test]
fn bl5303_5304_5296_no_text_boxes_overlap_on_users_about_display() {
    for (name, panel) in [
        ("users", pane(|p| matches!(p, Panel::Users))),
        ("about", pane(|p| matches!(p, Panel::About))),
        ("display", pane(|p| matches!(p, Panel::Display))),
    ] {
        for (w, h, s) in SIZES {
            for dark in [true, false] {
                let boxes = boxes_of(panel, w, h, s, dark);
                assert!(boxes.len() > 6, "{name} {w}: the page draws its text ({} strings)", boxes.len());
                for i in 0..boxes.len() {
                    for j in i + 1..boxes.len() {
                        let (a, b) = (&boxes[i], &boxes[j]);
                        if a.0 == b.0 && a.1 == b.1 && a.2 == b.2 {
                            continue;
                        }
                        let ox = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
                        let oy = (a.2 + a.4).min(b.2 + b.4) - a.2.max(b.2);
                        assert!(!(ox > 2 && oy > 2), "{name} {w}x{h} dark={dark}: \"{}\" {:?} overlaps \"{}\" {:?}", a.0, (a.1, a.2, a.3, a.4), b.0, (b.1, b.2, b.3, b.4));
                    }
                }
            }
        }
    }
}

/// About: nothing is painted outside the About content column. The flat card shadow took physical pixels as logical ones, so at 2x it painted
/// translucent rectangles at half the card's position over the upper content and the sidebar (review 2026-12-11-2143). Every pixel left of the
/// pane (the sidebar's width) and right of it past the card column is the background, with and without glass, at 1x and 2x, in both looks.
#[test]
fn bl5304_about_paints_nothing_over_the_sidebar_or_outside_its_column() {
    for scale in [1.0f32, 2.0] {
        for dark in [true, false] {
            for glass in [false, true] {
                let theme = if dark { Theme::dark() } else { Theme::light() };
                let key = if dark { [0u8, 0, 0] } else { [255u8, 255, 255] };
                let mut font = FontCache::new(13.0);
                let mut buf = Renderer::new_scaled_f(1000, 900, scale);
                let bg = [20u8, 40, 60];
                buf.clear(bg);
                sankasi_toolkit::window_focus::set_glass_key(if glass { Some(key) } else { None });
                crate::panels::reset_content_bottom();
                crate::panels::set_drawable_bottom(i32::MAX);
                let (px, pw) = (272, 560);
                crate::panels::draw_about(&mut buf, &theme, &mut font, px, 20, pw);
                sankasi_toolkit::window_focus::set_glass_key(None);
                let (bw, bh) = buf.size_px();
                let bgp = sankasi_toolkit::render::rgb_to_u32(bg);
                let left = ((px as f32 * scale) as u32).saturating_sub(2);
                let right = (((px + pw as i32) as f32 * scale) as u32) + 2;
                for y in 0..bh {
                    for x in (0..left).chain(right..bw) {
                        let got = buf.pixels()[(y * bw + x) as usize];
                        assert_eq!(got, bgp, "scale {scale} dark={dark} glass={glass}: stray paint {got:x} (bg {bgp:x}) at ({x},{y}) outside the About column {left}..{right}");
                    }
                }
            }
        }
    }
}

/// About: the build line is secondary ink and is written once with balanced brackets (it ended "))"), and the mark sits on the card's text column.
#[test]
fn bl5304_about_build_line_is_balanced_and_the_mark_is_on_the_text_column() {
    use crate::panels::{AboutItem, ABOUT_LOG};
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1000, 900);
    buf.clear(theme.bg);
    ABOUT_LOG.with(|l| l.borrow_mut().clear());
    crate::panels::draw_about(&mut buf, &theme, &mut font, 272, 20, 560);
    let summary = ABOUT_LOG.with(|l| l.borrow().iter().find_map(|i| if let AboutItem::VersionLink(t) = i { Some(t.clone()) } else { None })).expect("the version line is drawn");
    let (open, close) = (summary.matches('(').count(), summary.matches(')').count());
    assert_eq!(open, close, "the build line has balanced brackets: {summary}");
    // the mark's ink is left of the card's centre: it starts at the text column (x + 24), 48 px wide
    let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
    let mut xs: Vec<u32> = Vec::new();
    for y in 28..76u32 {
        for x in 272..832u32 {
            if buf.pixels()[(y * 1000 + x) as usize] != bg { xs.push(x); }
        }
    }
    assert!(!xs.is_empty(), "the mark is drawn above the card");
    let (lo, hi) = (*xs.iter().min().unwrap(), *xs.iter().max().unwrap());
    assert!(lo >= 272 + 24 - 2 && hi <= 272 + 24 + 48 + 2, "the mark ({lo}..{hi}) is on the text column {}..{}", 272 + 24, 272 + 24 + 48);
}

/// Users: the written name/role stack (the account type under the name), an accent-filled pill for administrators ("Admin", so "Administrator"
/// is not printed twice) and for the signed-in account ("You"), both with legible ink, in both looks.
#[test]
fn bl5303_users_rows_have_the_role_stack_and_accent_filled_pills() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut font = FontCache::with_weight(13.0, 400);
        let mut buf = Renderer::new(960, 700);
        buf.clear(theme.bg);
        crate::panels::USERS_TEXT.with(|t| t.borrow_mut().clear());
        crate::panels::draw_users(&mut buf, &theme, &mut font, 40, 40, 880);
        let log = crate::panels::USERS_TEXT.with(|t| t.borrow().clone());
        let users = crate::panels::visible_users();
        assert!(!users.is_empty());
        for u in &users {
            let role = if u.is_admin { "Administrator" } else { "Standard" };
            assert!(log.iter().any(|l| *l == format!("role:{}:{}", u.username, role)), "dark={dark}: {} has its role under the name: {log:?}", u.username);
            let pill = log.iter().any(|l| l.starts_with(&format!("acct-pill:{}:", u.username)));
            assert_eq!(pill, u.is_admin, "dark={dark}: only administrators carry the account-type pill ({})", u.username);
        }
        assert!(!log.iter().any(|l| l.starts_with("acct-pill:") && l.ends_with(":Administrator")), "the pill does not repeat the full role");
        // the pills are filled with the accent: a solid run of accent pixels exists on the pill row
        let accent = sankasi_toolkit::render::rgb_to_u32(theme.token("accent").unwrap_or(theme.accent));
        let n = buf.pixels().iter().filter(|p| **p == accent).count();
        assert!(n > 300, "dark={dark}: accent-filled pills are drawn ({n} accent pixels)");
        // white ink on that fill keeps 4.5:1
        let ink = theme.token("accent_fg").unwrap_or([255, 255, 255]);
        let accent_rgb = theme.token("accent").unwrap_or(theme.accent);
        assert!(sankasi_ui::theme::contrast(ink, accent_rgb) >= 4.5, "dark={dark}: pill ink on accent is {:.2}:1", sankasi_ui::theme::contrast(ink, accent_rgb));
    }
}

/// Users: Add user… and Add online account are the same capsule (one style, one height) at every shipped size.
#[test]
fn bl5303_users_add_actions_share_one_capsule_style() {
    let theme = Theme::dark();
    for width in [640u32, 880] {
        let mut buf = Renderer::new(1000, 900);
        crate::panels::SECONDARY_LOG.with(|l| l.borrow_mut().clear());
        crate::panels::hits::clear();
        let mut font = FontCache::new(13.0);
        crate::panels::draw_users(&mut buf, &theme, &mut font, 40, 40, width);
        let rect = |want: &dyn Fn(&crate::panels::hits::Act) -> bool| crate::panels::hits::all().into_iter().find(|h| want(&h.act)).map(|h| (h.w, h.h)).expect("hit");
        let (_, ah) = rect(&|a| matches!(a, crate::panels::hits::Act::AddUser { .. }));
        let (_, oh) = rect(&|a| matches!(a, crate::panels::hits::Act::OnlineAdd));
        assert_eq!(ah, oh, "{width}: the two add actions are one height");
        let labels: Vec<String> = crate::panels::SECONDARY_LOG.with(|l| l.borrow().iter().map(|(t, _)| t.clone()).collect());
        assert!(labels.iter().any(|t| t.starts_with("Add user")) && labels.iter().any(|t| t == "Add online account"), "both are the shared secondary capsule: {labels:?}");
    }
}

/// Display with keyboard focus on its sidebar row: the ring is the blue focus_ring family, distinct from the selected row's fill, and the pane's
/// bottom edge is not painted over (the "bottom paint obstruction"): at 2x and 1x the last rows of the content plane match the plane above.
#[test]
fn bl5296_focused_display_row_ring_is_distinct_from_selection_and_the_bottom_is_clear() {
    for (w, h, s) in SIZES {
        for dark in [true, false] {
            layout::set_unified(true);
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new_scaled_f(w, h, s);
            let mut scratch = Renderer::new_scaled_f(w, h - layout::ROW_H as u32, s);
            let mut state = SettingsState::new();
            state.set_active_panel(pane(|p| matches!(p, Panel::Display)));
            let mut fm = FocusManager::new();
            paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());
            fm.focus(1);
            paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());
            layout::set_unified(false);
            // BL5296 (owner spec 18 Dec, focus-ring-and-rulings.md §2): the keyboard ring is the
            // owner-approved two-colour inset ring (outer stroke against the surface, inner against
            // the content), drawn on the focused target's own edge.
            let (ro, ri) = sankasi_toolkit::focus::focus_ring_spec_pair(&theme, true);
            let (ring, ring2) = (sankasi_toolkit::render::rgb_to_u32(ro), sankasi_toolkit::render::rgb_to_u32(ri));
            let (pw, ph) = buf.size_px();
            let ring_n = buf.pixels().iter().filter(|p| **p == ring || **p == ring2).count();
            assert!(ring_n > 40, "{w}x{h} dark={dark}: the focus ring is drawn in the spec ring colours ({ring_n} px)");
            // the persistent selection is a fill, not a ring stroke: neither stroke equals the selection
            let sel = theme.token("selected").unwrap_or(theme.accent);
            assert_ne!(ro, sel, "dark={dark}: focus ring and selection are different colours");
            assert_ne!(ri, sel, "dark={dark}: focus ring and selection are different colours");
            // bottom: the last 6 physical rows of the pane column are one colour per pixel column as the rows 40 px above them (empty plane)
            let x = ((w as f32) * s * 0.75) as u32;
            let (a, b) = (buf.pixels()[((ph - 6) * pw + x) as usize], buf.pixels()[((ph - 6 - (40.0 * s) as u32) * pw + x) as usize]);
            let (ar, br) = (sankasi_toolkit::render::u32_to_rgb(a), sankasi_toolkit::render::u32_to_rgb(b));
            for c in 0..3 {
                assert!((ar[c] as i32 - br[c] as i32).abs() <= 24, "{w}x{h} dark={dark}: bottom of the pane {ar:?} is a different plane from {br:?} above it");
            }
        }
    }
}
