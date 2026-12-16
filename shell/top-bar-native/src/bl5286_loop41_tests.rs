//! BL5286 loop #41 (defect/01-desktop, review 2026-12-14-0311): "the enclosing panel is a milky wash with a uniform outline rather than
//! a shaped glass edge. Selection reads as a broad purple-grey slab. Text has a dark outlined appearance that makes it look embossed.
//! Section spacing and trailing key hints need tighter alignment". The production painters (`draw_popup_chrome_for` with the launcher
//! material, `draw_launcher`) are rendered to transparent pixmaps and measured. The compositor half (no rim band over the clear corners,
//! no second uniform rim on the launcher) is tested in the compositor (glass::compositor_rim_alpha, gpu scene FS_GLASS).
use super::*;
use crate::{search_all as sa, text::TextRenderer};
use sankasi_ui::theme::Theme;

const W: f32 = 584.0;
const H: f32 = 480.0;
const PAD: f32 = crate::launcher_grid::PAD;

fn row(kind: sa::RowKind, title: &str, sub: &str, item: Option<usize>) -> sa::Row {
    sa::Row {
        kind, title: title.into(), sub: sub.into(), icon: String::new(), app_id: String::new(), item, cmd: String::new(),
        id: format!("bl5286:{title}"), matches: vec![], why: String::new(),
    }
}

fn rows(sub: &str) -> Vec<sa::Row> {
    vec![
        row(sa::RowKind::Header, "Settings", "", None),
        row(sa::RowKind::Pane, "Display", sub, Some(0)),
        row(sa::RowKind::Pane, "Sound", sub, Some(1)),
    ]
}

/// Renders the launcher's search list (no chrome) through `draw_launcher`, or through its body with the shadow flag left as given.
fn render(theme: &Theme, rows: Vec<sa::Row>, selected: i32, glass_shadow: bool, via_public: bool) -> (Pixmap, bool) {
    let mut text = TextRenderer::new(13.0);
    text.glass_shadow = glass_shadow;
    let mut icons = crate::app_icons::IconCache::default();
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: &[], query: "s", tab: 0, recents: &[], scroll: 0.0, scrolling: false, scroll_to: None,
        hover: None, press: None, selected_raw: selected, running: vec![], reduce_motion: false, fg: theme.fg, mut_: theme.mut_,
        accent: theme.accent, hover_c: theme.hover, sel: SelectionSpec::from_theme(theme), menu: None, menu_hover: None,
        menu_pinned: false, info: None, menu_edge_alpha: 0.12, panel: theme.panel, line: theme.line, rows, drag: None,
        combine: None, folders: vec![], folder: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None,
        error: None, danger: [200, 60, 60], updates_badge: None, hover_start: None,
    };
    let mut pm = Pixmap::new(W as u32, H as u32).unwrap();
    if via_public { draw_launcher(&mut ctx, &mut pm, W, H, 1.0) } else { draw_launcher_body(&mut ctx, &mut pm, W, H, 1.0) }
    let after = ctx.text.glass_shadow;
    (pm, after)
}

fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let p = pm.pixel(x, y).unwrap();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

/// Unpremultiplied luma of a pixel (0 when clear).
fn luma(p: [u8; 4]) -> f32 {
    if p[3] == 0 { return 0.0; }
    let a = p[3] as f32 / 255.0;
    (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / a
}

/// The list's row rectangles, in panel coordinates.
fn row_rect(rows: &[sa::Row], k: usize) -> (f32, f32) {
    let (y, h) = sa::row_ys(rows)[k];
    (crate::launcher_grid::GRID_Y + sa::LIST_PAD_Y + y, h)
}

/// The panel's edge is SHAPED: brighter along the top (rim light) than the faint uniform edge round the sides, and darker along the
/// lower edge (inner shadow) than along the top, in both looks; one uniform outline (BL9373) read every side the same.
#[test]
fn bl5286_launcher_panel_edge_is_top_lit_with_a_lower_shadow_not_a_uniform_outline() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut pm = Pixmap::new(W as u32, H as u32).unwrap();
        draw_popup_chrome_for(&mut pm, &theme, crate::popup::PopupKind::Launcher.radius(), 1.0, "launcher");
        let mut body = Pixmap::new(W as u32, H as u32).unwrap();
        let tint = popover_tint_colour_for(&theme, "launcher");
        fill_rounded_rect(&mut body, 0.0, 0.0, W, H, crate::popup::PopupKind::Launcher.radius(), tint, launcher_client_tint_alpha(&theme), 1.0);
        // how much light each edge pixel adds (+) or takes away (-) against the bare tinted body: premultiplied luma, so a white rim
        // over the near-white light tint still counts (it raises the coverage of white)
        let pl = |p: [u8; 4]| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
        let lift = |x: u32, y: u32| pl(px(&pm, x, y)) - pl(px(&body, x, y));
        let top = lift((W * 0.25) as u32, 0);
        let side = lift(0, (H * 0.5) as u32);
        let bottom = (0..3).map(|d| lift((W * 0.5) as u32, H as u32 - 1 - d)).fold(f32::MAX, f32::min);
        assert!(top > side + 15.0, "dark={}: the top rim ({top:.1}) must be clearly brighter than the side edge ({side:.1})", theme.dark);
        assert!(side > 0.0, "dark={}: the sides keep a faint edge definition ({side:.1})", theme.dark);
        assert!(bottom < top - 15.0, "dark={}: the lower edge ({bottom:.1}) must read darker than the top rim ({top:.1})", theme.dark);
        let spec = launcher_edge_spec(theme.dark);
        assert!(spec.top_rim > spec.base * 3.0 && spec.lower_shadow > 0.0, "dark={}: shaped edge spec {spec:?}", theme.dark);
    }
}

/// The launcher's text carries no BL9003 glass shadow (the dark outline that embossed it): `draw_launcher` paints exactly what its body
/// paints with the shadow off, even when the renderer has shadows on, the shadow WOULD change the pixels, and the setting is restored.
#[test]
fn bl5286_launcher_text_has_no_embossing_shadow_and_the_setting_is_restored() {
    for theme in [Theme::dark(), Theme::light()] {
        let (public, restored) = render(&theme, rows("Screens"), 0, true, true);
        let (plain, _) = render(&theme, rows("Screens"), 0, false, false);
        let (shadowed, _) = render(&theme, rows("Screens"), 0, true, false);
        assert!(restored, "dark={}: draw_launcher must restore the renderer's glass_shadow", theme.dark);
        assert!(public.data() == plain.data(), "dark={}: draw_launcher must paint its text without the glass shadow", theme.dark);
        assert!(shadowed.data() != plain.data(), "dark={}: the shadow must be visible when on (the test would prove nothing otherwise)", theme.dark);
    }
}

/// The selected result is ONE accent glass capsule: away from its text its lower half is the accent itself (no grey selected-token
/// layer mixed in: the old purple-grey slab), clearly lighter in coverage than the old 0.18 grey + 0.30 accent stack, and its upper half
/// carries a white sheen (brighter than the lower half).
#[test]
fn bl5286_selected_result_is_an_accent_glass_capsule_not_a_grey_slab() {
    for theme in [Theme::dark(), Theme::light()] {
        let rs = rows("");
        let (pm, _) = render(&theme, rs.clone(), 0, false, true);
        let (y, h) = row_rect(&rs, 1);
        // a column inside the pill, clear of the icon, the title and the keycap
        let x = (PAD + (W - 2.0 * PAD) * 0.6) as u32;
        let lower = px(&pm, x, (y + h * 0.78) as u32);
        let upper = px(&pm, x, (y + h * 0.22) as u32);
        let a = lower[3] as f32 / 255.0;
        assert!(a > 0.10 && a < 0.30, "dark={}: selection coverage {a:.2} must be a light glass tint (old stack ~0.43)", theme.dark);
        let un = |c: u8| c as f32 / a;
        for (c, want) in lower[..3].iter().zip(theme.accent.iter()) {
            assert!((un(*c) - *want as f32).abs() <= 8.0, "dark={}: the selection's lower half must be the accent {:?}, got {:?}", theme.dark, theme.accent, lower);
        }
        assert!(luma(upper) > luma(lower) + 4.0 || upper[3] > lower[3], "dark={}: the upper half carries the glass sheen ({upper:?} vs {lower:?})", theme.dark);
        let spec = search_selection_spec(theme.dark);
        assert!(spec.top_rim > spec.base_rim * 3.0, "dark={}: the selection's rim is top-lit, not uniform: {spec:?}", theme.dark);
    }
}

/// Section captions start on the icon column, and on the selected row the trailing caption stops 8 px before the Return keycap instead
/// of running under it.
#[test]
fn bl5286_section_captions_and_trailing_hints_are_aligned() {
    let theme = Theme::dark();
    let rs = rows("Screens");
    let (pm, _) = render(&theme, rs.clone(), 0, false, true);
    let (hy, hh) = row_rect(&rs, 0);
    let ink_left = (0..W as u32)
        .find(|&x| (hy as u32..(hy + hh) as u32).any(|y| px(&pm, x, y)[3] > 40))
        .expect("the section caption is drawn");
    let lead = search_lead_x(PAD);
    assert!((ink_left as f32 - lead).abs() <= 2.0, "the section caption's ink starts at {ink_left}, the icon column at {lead}");
    // the trailing caption of the selected row: compare with the same row without one; every column it changes lies left of the gap
    let (bare, _) = render(&theme, rows(""), 0, false, true);
    let (y, h) = row_rect(&rs, 1);
    let changed_right = (0..W as u32)
        .filter(|&x| (y as u32..(y + h) as u32).any(|yy| px(&pm, x, yy) != px(&bare, x, yy)))
        .max()
        .expect("the trailing caption is drawn");
    let w = W - 2.0 * PAD;
    let keycap_left = PAD + w - 12.0 - SEARCH_KEYCAP_W;
    assert!(changed_right as f32 <= keycap_left - 7.0, "the trailing caption reaches x {changed_right}, the keycap starts at {keycap_left}");
    assert_eq!(search_trailing_right(PAD, w, true), keycap_left - 8.0);
    assert_eq!(search_trailing_right(PAD, w, false), PAD + w - 12.0);
}

/// BL5286 loop #47 (review 2026-12-14-1006): "Saturated backdrop colour is visible,
/// but the search field becomes milky." Over a saturated backdrop the search field
/// must read as frosted glass transmitting the backdrop (panel-substrate tint), not
/// a milky pure-white veil. Rendered through the shipped draw_launcher_body.
#[test]
fn bl5286_search_field_is_frosted_not_milky_over_saturated_backdrop() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut text = TextRenderer::new(13.0);
        let mut icons = crate::app_icons::IconCache::default();
        let rs = rows("");
        let mut ctx = LauncherCtx {
            text: &mut text, icons: &mut icons, apps: &[], query: "s", tab: 0, recents: &[], scroll: 0.0, scrolling: false, scroll_to: None,
            hover: None, press: None, selected_raw: -1, running: vec![], reduce_motion: false, fg: theme.fg, mut_: theme.mut_,
            accent: theme.accent, hover_c: theme.hover, sel: SelectionSpec::from_theme(&theme), menu: None, menu_hover: None,
            menu_pinned: false, info: None, menu_edge_alpha: 0.12, panel: theme.panel, line: theme.line, rows: rs, drag: None,
            combine: None, folders: vec![], folder: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None,
            error: None, danger: [200, 60, 60], updates_badge: None, hover_start: None,
        };
        let mut pm = Pixmap::new(W as u32, H as u32).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(0, 128, 128, 255)); // saturated teal backdrop
        draw_launcher_body(&mut ctx, &mut pm, W, H, 1.0);
        let (sx, sy, sw, sh) = (PAD, PAD, W - 2.0 * PAD, crate::launcher_grid::SEARCH_H);
        // right interior of the field, clear of magnifier, typed text and caret
        let p = px(&pm, (sx + sw - 24.0) as u32, (sy + sh / 2.0) as u32);
        let l = luma(p);
        if theme.dark {
            // a pure-white veil at 0.42 over teal would sit near luma 170 with a high
            // red channel; the panel-tinted frosted field stays dark and saturated.
            assert!(l < 150.0, "dark: search field luma {l} must not be a milky white veil");
            assert!(p[1] as i32 - p[0] as i32 > 40, "dark: field keeps backdrop saturation (g-r), got {p:?}");
        } else {
            assert!(l < 250.0, "light: search field must not be pure white, luma {l}");
            assert!(p[1] as i32 - p[0] as i32 > 20, "light: field transmits backdrop hue (g-r), got {p:?}");
        }
    }
}

// BL5286 (loop #54, review 2026-12-14-1837 01-desktop 2/5: "bevelled rectangular
// trays, with doubled straight edges and diffuse glow ... no continuous capsule
// curvature, controlled rim lighting"): the bar islands are full capsules — the
// radius is half the island height — and the rim is ONE 1 px round-rect ring with
// a vertical fade (bright top, faint bottom) instead of layered straight edge rows.
#[test]
fn bl5286_loop54_islands_are_full_capsules_with_one_curved_rim() {
    let src = include_str!("draw.rs");
    let i = src.find("fn paint_bar_islands").expect("paint_bar_islands must exist");
    let body = &src[i..i + 3000];
    // Radius = half the island height: continuous semicircle ends.
    assert!(body.contains("radius = island_h / 2.0"),
        "BL5286 loop #54: island radius must be island_h/2 for capsule curvature");
    assert!(!body.contains("const RADIUS"),
        "BL5286 loop #54: no fixed 8 px corner constant may remain");
    let j = src.find("fn draw_island_glass_rim").expect("draw_island_glass_rim must exist");
    let rim = &src[j..src[j..].find("\n}").map(|e| j + e).unwrap_or(j + 4000)];
    assert!(rim.contains("ring_rounded_rect_vfade"),
        "BL5286 loop #54: the rim must be one curved ring path, not straight fill rows");
    assert!(!rim.contains("fill_rounded_rect"),
        "BL5286 loop #54: no layered straight edge highlight rows may remain");
}

#[test]
fn bl5286_loop54_rendered_island_ends_are_curved_not_square() {
    // Behavioural: render one island through paint_bar_islands and check the
    // top row's ink hugs the capsule curve — at the horizontal ends the glass
    // starts later than at the centre (a rectangle would fill from x on row 0).
    let (pw, ph, scale) = (1920u32, crate::state::BAR_HEIGHT, 2.0f32);
    let mut pm = Pixmap::new(pw, ph).unwrap();
    for p in pm.data_mut().chunks_exact_mut(4) { p.copy_from_slice(&[8, 10, 14, 255]); }
    let tint: Rgb = [40, 44, 52];
    paint_bar_islands(&mut pm, pw as f32, ph as f32, scale, 400.0, 1500.0, true, tint, 0.5, 1.0, 0.0, 0.0);
    let top = (ISLAND_INSET_Y * scale) as u32;
    let row_top = (top + (island_height(ph as f32) / 2.0 * scale) as u32).min(ph - 1);
    // First x with island glass ink (any alpha, different from the background);
    // None when the row carries none — the comparison then fails plainly
    // instead of wrapping on u32::MAX (BL5286 loop #54 guard).
    let bg = [8u8, 10, 14];
    let ink_start = |y: u32| -> Option<u32> {
        for x in 0..pw {
            let p = pm.pixels()[(y * pw + x) as usize];
            let rgba = [p.red(), p.green(), p.blue(), p.alpha()];
            if rgba[3] > 40 && (rgba[0] != bg[0] || rgba[1] != bg[1] || rgba[2] != bg[2]) { return Some(x); }
        }
        None
    };
    let mid_l = ink_start(row_top).expect("BL5286 loop #54: the island's middle row must carry glass ink");
    let top_l = ink_start(top + 1).expect("BL5286 loop #54: the island's top row must carry glass ink");
    // At the capsule's top row the glass is inset from the middle row's extent
    // by roughly the radius (semicircular end), NOT flush as a rectangle would be.
    let inset = (top_l.saturating_sub(mid_l)) as f32;
    let r = island_height(ph as f32) / 2.0 * scale;
    assert!(inset > r * 0.4, "BL5286 loop #54: top row inset {inset}px from mid row must approach the capsule radius {r}px — the island end is curved");
}
