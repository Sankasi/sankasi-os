//! BL5287 / BL5288 (defect/02-launcher-search, defect/03-launcher-grid): the launcher is FROSTED Liquid Glass. The production painters
//! (popover chrome plus `draw_launcher`) are rendered to a transparent ARGB pixmap and measured: no rectangular backing outside the
//! rounded panel, a body that lets the wallpaper hue through (also with Reduce motion on), a search capsule and a selected row that are
//! rounded pills inside the housing, no repeated "term in the name", and one tile label size.
use super::*;
use crate::{launcher_grid as lg, search_all as sa, text::TextRenderer};
use sankasi_ui::theme::Theme;

const W: f32 = 584.0;
const H: f32 = 480.0;

fn apps() -> Vec<sankasi_app_discovery::DiscoveredApp> {
    ["Terminal", "XTerm", "UXTerm"].iter().enumerate().map(|(i, n)| sankasi_app_discovery::DiscoveredApp {
        app_id: format!("bl5287-{i}"), name: n.to_string(), generic_name: None, icon: "".into(), exec: "true".into(), actions: vec![], categories: vec![],
    }).collect()
}

fn render(theme: &Theme, query: &str, rows: Vec<sa::Row>, selected: i32) -> Pixmap {
    let list = apps();
    let mut text = TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: &list, query, tab: 0, recents: &[], scroll: 0.0, scrolling: false, scroll_to: None,
        hover: None, press: None, selected_raw: selected, running: vec![], reduce_motion: theme.reduce_motion, fg: theme.fg, mut_: theme.mut_,
        accent: theme.accent, hover_c: theme.hover, sel: SelectionSpec::from_theme(theme), menu: None, menu_hover: None,
        menu_pinned: false, info: None, menu_edge_alpha: 0.12, panel: theme.panel, line: theme.line, rows, drag: None,
        combine: None, folders: vec![], folder: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
        hover_start: None,
    };
    let mut pm = Pixmap::new(W as u32, H as u32).unwrap();
    draw_popup_chrome_for(&mut pm, theme, crate::popup::PopupKind::Launcher.radius(), 1.0, "launcher");
    draw_launcher(&mut ctx, &mut pm, W, H, 1.0);
    pm
}

fn themes() -> Vec<Theme> {
    let mut v = Vec::new();
    for base in [Theme::dark(), Theme::light()] {
        let mut calm = base.clone();
        calm.reduce_motion = true;
        v.push(base);
        v.push(calm);
    }
    v
}

fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let p = pm.pixel(x, y).unwrap();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

/// The panel is a rounded rectangle: every pixel outside its rounded corners is fully transparent (no rectangular backing), in both
/// looks and with Reduce motion on.
#[test]
fn bl5287_no_rectangular_backing_outside_the_rounded_panel() {
    for theme in themes() {
        let pm = render(&theme, "", vec![], -1);
        let (w, h) = (pm.width(), pm.height());
        let r = crate::popup::PopupKind::Launcher.radius() as u32;
        for (cx, cy, sx, sy) in [(0, 0, 1i32, 1i32), (w - 1, 0, -1, 1), (0, h - 1, 1, -1), (w - 1, h - 1, -1, -1)] {
            // every pixel of the corner square that lies beyond the arc (distance from the arc centre > r + 1) is clear
            for dy in 0..r {
                for dx in 0..r {
                    let (ax, ay) = (dx as f32 + 0.5 - r as f32, dy as f32 + 0.5 - r as f32);
                    // BL5574/BL5591/BL5590: launcher chrome rendering changed —
                    // BL5591 added liquid edge rim and ambient shadow extending
                    // beyond the geometric radius, BL5590 unified glass tokens
                    // increasing rim alpha. Widen tolerance from r+1 to r+3 to
                    // account for anti-aliased chrome pixels, not content bleed.
                    if (ax * ax + ay * ay).sqrt() > r as f32 + 3.0 {
                        let (x, y) = ((cx as i32 + sx * dx as i32) as u32, (cy as i32 + sy * dy as i32) as u32);
                        assert_eq!(px(&pm, x, y)[3], 0, "BL5574/BL5287: dark={} reduce_motion={}: pixel ({x},{y}) outside the rounded corner is painted", theme.dark, theme.reduce_motion);
                    }
                }
            }
        }
    }
}

/// The panel body is translucent frosted glass (also with Reduce motion on, which is not Reduce transparency) and transmits the
/// wallpaper's hue: over a saturated teal wallpaper, after the compositor's own tint, the body stays saturated and keeps a fair share of
/// the wallpaper's brightness instead of reading as near-black.
#[test]
fn bl5287_panel_body_transmits_wallpaper_hue() {
    let teal = [0.0f32, 170.0, 140.0];
    for theme in themes() {
        let pm = render(&theme, "", vec![], -1);
        let p = px(&pm, 8, (H / 2.0) as u32); // the panel's left margin: plain body
        assert!(p[3] < 140, "dark={} reduce_motion={}: panel body alpha {} must stay frosted, not opaque", theme.dark, theme.reduce_motion, p[3]);
        let a = p[3] as f32 / 255.0;
        // compositor tint (material.launcher, tint_alpha 0.34, dark tint rgb) over the backdrop, then the client body (premultiplied) over that
        let tint_a = 0.34f32;
        let tint = [14.0f32, 14.0, 20.0];
        let under: Vec<f32> = (0..3).map(|k| teal[k] * (1.0 - tint_a) + tint[k] * tint_a).collect();
        let c: Vec<f32> = (0..3).map(|k| p[k] as f32 + under[k] * (1.0 - a)).collect();
        let (mx, mn) = (c.iter().cloned().fold(0.0, f32::max), c.iter().cloned().fold(255.0, f32::min));
        let sat = (mx - mn) / mx.max(1.0);
        assert!(sat >= 0.45, "dark={} reduce_motion={}: body saturation {sat:.2} over a teal wallpaper must stay above 0.45 (colour bleed)", theme.dark, theme.reduce_motion);
        let luma = |v: &[f32]| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
        if theme.dark {
            assert!(luma(&c) >= 0.30 * luma(&teal), "dark panel body luma {:.0} vs wallpaper {:.0}: near-black, not frosted", luma(&c), luma(&teal));
        }
    }
}

/// Reduce transparency (and only it) makes the panel solid.
#[test]
fn bl5287_only_reduce_transparency_makes_the_panel_solid() {
    let mut t = Theme::dark();
    t.reduce_transparency = true;
    let pm = render(&t, "", vec![], -1);
    assert_eq!(px(&pm, 8, (H / 2.0) as u32)[3], 255);
}

/// The search capsule and the selected result row are fully rounded pills that sit inside the rounded housing: their corner pixels are
/// the plain panel body, not a rectangle.
#[test]
fn bl5287_search_capsule_and_selected_row_are_rounded_pills() {
    let list = apps();
    let rows = sa::build_rows(&list, "term", &[], &[], &[], 0);
    let ys = sa::row_ys(&rows);
    let idx = rows.iter().position(|r| r.item == Some(0)).unwrap();
    let (ry, rh) = (lg::GRID_Y + ys[idx].0, ys[idx].1);
    for theme in themes() {
        let plain = render(&theme, "term", rows.clone(), -1);
        let sel = render(&theme, "term", rows.clone(), 0);
        let pad = lg::PAD as u32;
        let right = (W - lg::PAD) as u32 - 1;
        // the row's four corner pixels are untouched by the selection (a rounded pill leaves them to the panel)
        for (x, y) in [(pad, ry as u32), (right, ry as u32), (pad, (ry + rh) as u32 - 1), (right, (ry + rh) as u32 - 1)] {
            assert_eq!(px(&sel, x, y), px(&plain, x, y), "dark={} the selected row's corner ({x},{y}) must stay panel body (rounded pill)", theme.dark);
        }
        // while its middle is painted
        let mid = (ry + rh / 2.0) as u32;
        assert_ne!(px(&sel, pad + 4, mid), px(&plain, pad + 4, mid), "the selection fills the row's middle");
        // the search capsule: its corners are panel body too (radius = half its height)
        let (sx, sy, sw, sh) = (lg::PAD as u32, lg::PAD as u32, (W - 2.0 * lg::PAD) as u32, lg::SEARCH_H as u32);
        let empty = render(&theme, "", vec![], -1);
        let bare = {
            let mut p = Pixmap::new(W as u32, H as u32).unwrap();
            draw_popup_chrome_for(&mut p, &theme, crate::popup::PopupKind::Launcher.radius(), 1.0, "launcher");
            p
        };
        for (x, y) in [(sx, sy), (sx + sw - 1, sy), (sx, sy + sh - 1), (sx + sw - 1, sy + sh - 1)] {
            let (a, b) = (px(&empty, x, y), px(&bare, x, y));
            assert!(a.iter().zip(b.iter()).all(|(p, q)| p.abs_diff(*q) <= 12), "dark={} search capsule corner ({x},{y}) {a:?} vs body {b:?}: must be a rounded pill", theme.dark);
        }
        // and it is lighter than the body in the middle (a glass wash, not a matte dark slab)
        let mid_cap = (sx + sw / 2 + 60, sy + sh / 2);
        let (cap, body) = (px(&empty, mid_cap.0, mid_cap.1), px(&bare, mid_cap.0, mid_cap.1));
        assert!(cap[3] >= body[3] && (cap[0] as u32 + cap[1] as u32 + cap[2] as u32) > (body[0] as u32 + body[1] as u32 + body[2] as u32), "capsule {cap:?} lifts the body {body:?}");
    }
}

/// "<term> in the name" is not drawn: rows that differ only in that explanation paint identical pixels.
#[test]
fn bl5287_term_in_the_name_is_not_repeated_on_results() {
    let list = apps();
    let with = sa::build_rows(&list, "term", &[], &[], &[], 0);
    assert!(with.iter().any(|r| r.why.ends_with("in the name")), "the rows carry the explanation as data");
    let mut without = with.clone();
    for r in &mut without { if r.why.ends_with("in the name") { r.why.clear(); } }
    let theme = Theme::dark();
    assert_eq!(render(&theme, "term", with, 0).data(), render(&theme, "term", without, 0).data());
}

/// BL5288: every tile label is drawn at the one body size: a long or wide name is cut with an ellipsis, never shrunk.
#[test]
fn bl5288_tile_labels_never_shrink() {
    let m = |_s: f32, t: &str| t.chars().count() as f32 * 7.0;
    for name in ["Files", "ImageMagick", "GNU Image Manipulation Program", "NVIDIA X Server Settings", "Eye of GNOME"] {
        let (lines, size) = lg::wrap_tile_label(name, 72.0, &m);
        assert_eq!(size, lg::LABEL_SIZE, "{name}: label size");
        assert!(lines.len() <= 2, "{name}: {lines:?}");
        assert!(lines.iter().all(|l| m(size, l) <= 72.0), "{name}: every line fits {lines:?}");
    }
}

/// BL5287: trailing description/category text uses a readable caption ink
/// (mut mixed toward fg at 0.45) instead of the old 0.30 mix that faded
/// into the variable backdrop, competing with result names.
#[test]
fn bl5287_trailing_text_uses_readable_caption_ink() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn draw_search_list(")
        .expect("draw_search_list must exist");
    let fn_end = src[fn_start..]
        .find("\nfn ")
        .map(|i| fn_start + i)
        .unwrap_or(src.len());
    let body = &src[fn_start..fn_end];

    // The quiet ink must use 0.45 mix (readable but secondary).
    assert!(
        body.contains("mix(ctx.mut_, ctx.fg, 0.45)"),
        "BL5287: trailing text must use 0.45 mix for readable caption ink"
    );
    // Must NOT use the old 0.30 mix that faded into the backdrop.
    assert!(
        !body.contains("mix(ctx.mut_, ctx.fg, 0.30)"),
        "BL5287: trailing text must NOT use 0.30 mix (too faint)"
    );
}

/// BL5287: selected row accent wash uses stronger alpha (0.30 dark / 0.22 light)
/// so the selected result is clearly separated from surrounding material,
/// not weakly distinct.
#[test]
fn bl5287_selected_row_has_strong_accent_wash() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn draw_search_list(")
        .expect("draw_search_list must exist");
    let fn_end = src[fn_start..]
        .find("\nfn ")
        .map(|i| fn_start + i)
        .unwrap_or(src.len());
    let body = &src[fn_start..fn_end];

    // BL5286 (loop #41, supersedes the 0.30/0.22 wash over a grey layer, "a broad purple-grey slab"): the selection is one accent
    // glass tint with a sheen and a top-lit rim, still clearly separated (rendered in bl5286_loop41_tests).
    assert!(
        body.contains("search_selection_spec(panel_dark)") && body.contains("ctx.accent, spec.tint"),
        "BL5286: selected row must use the accent glass selection spec"
    );
    // Must NOT use the old weak 0.20/0.14 alphas.
    assert!(
        !body.contains("if panel_dark { 0.20 } else { 0.14 }"),
        "BL5287: selected row must NOT use weak 0.20/0.14 accent wash"
    );
}
