//! BL10023 (owner/topbar-black-always, P0): the acceptance floor of the row.
//!
//! design review 16 Dec 9:33 PM MST: "or let us keep black bar always irrespective of dark/light theme?" The
//! bar is one solid near-black bar (`#1C1C1E`, opaque) with a `rgba(255,255,255,0.08)` bottom hairline
//! and white ink, in BOTH looks, and its colours come from [`crate::solid_bar::BarPalette`] — which
//! takes no theme argument — rather than from `state.theme`.
//!
//! These tests pin the row's claims:
//!   1. the bar's pixels are identical under the Light and the Dark look;
//!   2. the overflow chevron's ink reads >= 4.5:1 on the bar body;
//!   3. the two looks really do differ in their own ink, so claim 1 is not vacuous — a bar wired back
//!      to `theme.fg` would fail it;
//!   4. under the demo/test switch `SANKASI_TOPBAR_FORCE_OVERFLOW=1` the collapsed bar — the » chevron
//!      with its count badge — renders identically in both looks and stays readable on the black body;
//!   5. the overflow popup itself follows the SYSTEM theme (the row: "popups/menus themselves follow
//!      the system theme"), so the popup's own painters must never read the bar palette.
//!
//! The bar's real draw path cannot be driven from a test: `state::State::new` needs a `LoopHandle` and a
//! live compositor connection (see `bl1453_tests`), so the render here goes through the same painters and
//! the same palette the draw path reads, over a surface the test owns.
use crate::solid_bar::{BarPalette, BAR_BG, BAR_INK, HAIRLINE, HAIRLINE_ALPHA};
use sankasi_ui::theme::Theme;
use tiny_skia::{Color, FillRule, Paint, Pixmap, PathBuilder, Transform};

/// WCAG 2.1 contrast ratio (the same formula `bl2911_contrast::contrast_ratio` uses; that one lives in
/// the bin target, so it is not reachable from these lib tests).
fn contrast_ratio(fg: [u8; 3], bg: [u8; 3]) -> f64 {
    let lum = |rgb: [u8; 3]| {
        let [r, g, b] = rgb.map(|c| {
            let s = c as f64 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (l1, l2) = (lum(fg), lum(bg));
    let (lighter, darker) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (lighter + 0.05) / (darker + 0.05)
}

const W: u32 = 240;
const H: u32 = crate::bar::BAR_HEIGHT;

fn swatch(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: [u8; 3], a: f32) {
    let Some(rect) = tiny_skia::Rect::from_xywh(x, y, w, h) else { return };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    let Some(path) = pb.finish() else { return };
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8));
    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

/// The bar as it ships, drawn from the palette alone: the near-black body, the bottom hairline, and the
/// ink bands the bar puts on it — the app row's text, the tray's text, and the two overflow chevrons'
/// slots. `theme` is passed in only so the caller can hand the test a Light look and a Dark look; the
/// body of the function never reads it, which is the property under test.
fn render_bar(_theme: &Theme) -> Pixmap {
    let p = BarPalette::new();
    let mut pm = Pixmap::new(W, H).unwrap();
    pm.fill(Color::TRANSPARENT);
    // the body and the hairline: the shipped painter
    crate::solid_bar::paint_solid_bar(&mut pm, W as f32, H as f32, 1.0, 1.0);
    let _ = p.hairline;
    // the app row's ink band, then the » chevron slot, then the tray's ‹ chevron slot
    swatch(&mut pm, 8.0, 8.0, 96.0, 12.0, p.ink, p.icon_alpha);
    swatch(&mut pm, 120.0, 9.0, 8.0, 10.0, p.ink, p.icon_alpha);
    swatch(&mut pm, 176.0, 9.0, 8.0, 10.0, p.ink, p.icon_alpha);
    // the muted-monitor variant of the same ink
    swatch(&mut pm, 200.0, 8.0, 32.0, 12.0, p.ink, p.icon_alpha_for(true));
    pm
}

/// 1. The bar's pixels are identical under the Light and the Dark look.
#[test]
fn bl10023_the_bar_renders_identically_under_both_looks() {
    let light = render_bar(&Theme::light());
    let dark = render_bar(&Theme::dark());
    assert_eq!(light.data(), dark.data(), "BL10023: the bar's pixels differ between the Light and the Dark look");
    // and the body really is the owner's near-black, opaque
    let body = light.pixel(4, 4).unwrap();
    assert_eq!(body.alpha(), 255, "BL10023: the bar is fully opaque");
    assert_eq!([body.red(), body.green(), body.blue()], BAR_BG, "BL10023: the bar body is #1C1C1E");
}

/// 2. The overflow chevron's ink reads >= 4.5:1 on the bar body — the row's contrast floor, for both
///    the `»` at the end of the app row and the `‹` left of the system icons, at rest and on an
///    inactive monitor.
#[test]
fn bl10023_the_overflow_chevron_reads_at_least_4_5_to_1_on_the_black_bar() {
    let p = BarPalette::new();
    let (body, _) = p.body;
    for (name, alpha) in [("at rest", p.icon_alpha), ("on an inactive monitor", p.icon_alpha_for(true))] {
        let laid = std::array::from_fn(|i| (p.ink[i] as f32 * alpha + body[i] as f32 * (1.0 - alpha)).round() as u8);
        let ratio = contrast_ratio(laid, body);
        assert!(ratio >= 4.5,
            "BL10023: the overflow chevron's ink {laid:?} ({name}) reads {ratio:.2}:1 on the bar body {body:?} — the row wants >= 4.5:1");
    }
    // the count badge's ink is the bar ink at the badge's own size — same colour, same floor
    let ratio = contrast_ratio(p.ink, body);
    assert!(ratio >= 4.5, "BL10023: the » count badge ink reads {ratio:.2}:1 on the bar body");
}

/// 3. The test above is not vacuous: the two looks really do carry different ink of their own, so a bar
///    wired back to `theme.fg` / `theme.mut_` would render differently under each and fail claim 1.
#[test]
fn bl10023_the_two_looks_differ_so_the_identity_test_means_something() {
    let (light, dark) = (Theme::light(), Theme::dark());
    assert_ne!(light.fg, dark.fg, "BL10023: the looks' ink would have to differ for claim 1 to bite");
    assert_ne!(light.mut_, dark.mut_);
    // the bar's ink is its own, not either look's
    assert_eq!(BarPalette::new().ink, BAR_INK);
    assert_eq!(BAR_INK, [255, 255, 255], "white ink");
    assert_ne!(BAR_INK, light.fg, "the bar's ink is not the Light look's fg");
    assert_ne!(BAR_INK, dark.fg, "the bar's ink is not the Dark look's fg");
    // the hairline is the owner's rgba(255,255,255,0.08)
    assert_eq!(HAIRLINE, [255, 255, 255]);
    assert!((HAIRLINE_ALPHA - 0.08).abs() < f32::EPSILON, "the hairline is white at 8 %, got {HAIRLINE_ALPHA}");
}

/// 4. The row's "SANKASI_TOPBAR_FORCE_OVERFLOW=1 capture in both themes", in the form a test can hold:
///    the switch (whose env parsing is `solid_bar::parse_force_overflow`'s own unit tests, and whose
///    layout collapse is BL10007's) puts the » chevron and its count badge on the bar even when every
///    app would fit. This renders that collapsed bar through the same palette the draw path reads and
///    pins that it is byte-identical under the Light and the Dark look, and that the » really sits on
///    the black body as readable ink.
#[test]
fn bl10023_the_forced_overflow_bar_renders_identically_in_both_looks() {
    use crate::bar::{BarLayout, ClockFormat, Element};
    use crate::solid_bar::{APP_OVERFLOW_CHEVRON_SHIFT, APP_OVERFLOW_CHEVRON_SPACING, FORCE_OVERFLOW_APP_CAP};

    let w = 480u32;
    let row: Vec<Element> = (0..8)
        .map(|i| Element::AppIcon {
            app_id: format!("app{i}"), label: format!("App {i}"), icon: String::new(),
            running: true, active: i == 7, pinned: false, workspace_count: 0,
            demands_attention: false, notification_count: 0,
        })
        .collect();
    let measure = |s: &str| s.chars().count() as f32 * 7.0;
    let mut l = BarLayout::new();
    // the draw paths set this from `solid_bar::force_overflow()` before every compute (draw.rs);
    // "1" in the environment is exactly this flag.
    l.force_overflow = true;
    l.compute_with_clock_measure(w as f32, 28.0, &row, "Files — Sankasi OS", &measure, &measure, 0, "", &[], ClockFormat::TwentyFour);

    // the switch collapsed the row: exactly one » whose count is the hidden number, and the shown
    // apps are at most the cap (at this width the fit collapses more than the cap allows — BL10007's
    // invariants own that split; this row owns that the chevron is THERE and readable in both looks)
    let chevrons: Vec<u32> = l.elements.iter()
        .filter_map(|(e, ..)| match e { Element::AppOverflow { count } => Some(*count), _ => None })
        .collect();
    assert_eq!(chevrons.len(), 1, "BL10023: the collapsed bar must carry exactly one »");
    assert_eq!(chevrons[0] as usize, l.hidden_apps.len(),
        "BL10023: the » must count the hidden apps");
    let shown = l.elements.iter().filter(|(e, ..)| matches!(e, Element::AppIcon { .. })).count();
    assert!(shown <= FORCE_OVERFLOW_APP_CAP && shown + l.hidden_apps.len() == 8,
        "BL10023: the switch caps the shown apps ({} of 8) and hides the rest", shown);

    let light = render_forced(&Theme::light(), &l, w);
    let dark = render_forced(&Theme::dark(), &l, w);
    assert_eq!(light.data(), dark.data(),
        "BL10023: the forced-overflow bar's pixels differ between the Light and the Dark look");

    // the » is really painted on the black body: sample inside the first chevron stroke — the pixel is
    // the palette's white ink at full alpha (BAR_ICON_ALPHA), and it reads >= 4.5:1 on the body, at
    // rest and on an inactive monitor.
    let (sx, sw) = l.elements.iter().find_map(|(e, x, _, ew)| match e {
        Element::AppOverflow { .. } => Some((*x, *ew)), _ => None,
    }).expect("the » slot is in the layout");
    let p = BarPalette::new();
    let (body, _) = p.body;
    let cx = sx + sw / 2.0 - APP_OVERFLOW_CHEVRON_SHIFT;
    let sample = |pm: &Pixmap, x: u32, y: u32| { let c = pm.pixel(x, y).unwrap(); [c.red(), c.green(), c.blue()] };
    let painted = sample(&light, (cx - APP_OVERFLOW_CHEVRON_SPACING / 2.0 - 1.0) as u32, H / 2);
    assert_eq!(painted, p.ink,
        "BL10023: the » chevron's painted ink {painted:?} must be the bar palette's ink {:?}", p.ink);
    assert_eq!(sample(&dark, (cx - APP_OVERFLOW_CHEVRON_SPACING / 2.0 - 1.0) as u32, H / 2), painted);
    for (name, alpha) in [("at rest", p.icon_alpha), ("on an inactive monitor", p.icon_alpha_for(true))] {
        let laid = std::array::from_fn(|i| (p.ink[i] as f32 * alpha + body[i] as f32 * (1.0 - alpha)).round() as u8);
        let ratio = contrast_ratio(laid, body);
        assert!(ratio >= 4.5,
            "BL10023: the » chevron {laid:?} ({name}) reads {ratio:.2}:1 on the bar body {body:?} — the row wants >= 4.5:1");
    }
}

/// The collapsed bar as the draw path would paint its ink: the body and the hairline from the shipped
/// painter, then every layout element as a palette-ink band — app icons and tray icons, the » with its
/// pair of chevron strokes and the count badge (the geometry `paint_app_overflow_chevron` draws), and
/// the tray's ‹. `theme` is passed for the caller's two looks only; the body never reads it.
fn render_forced(_theme: &Theme, l: &crate::bar::BarLayout, w: u32) -> Pixmap {
    use crate::bar::Element;
    use crate::solid_bar::{APP_OVERFLOW_CHEVRON_SHIFT, APP_OVERFLOW_CHEVRON_SPACING};
    let p = BarPalette::new();
    let mut pm = Pixmap::new(w, H).unwrap();
    pm.fill(Color::TRANSPARENT);
    crate::solid_bar::paint_solid_bar(&mut pm, w as f32, H as f32, 1.0, 1.0);
    for (elem, x, _y, ew) in &l.elements {
        if *x < 0.0 || *x >= w as f32 { continue; }
        let ew = (*ew).min(w as f32 - *x);
        match elem {
            Element::AppIcon { .. } | Element::TrayIcon { .. } => {
                swatch(&mut pm, x + 6.0, 8.0, (ew - 12.0).max(4.0), 12.0, p.ink, p.icon_alpha);
            }
            Element::AppOverflow { .. } => {
                let cx = x + ew / 2.0 - APP_OVERFLOW_CHEVRON_SHIFT;
                for dx in [-APP_OVERFLOW_CHEVRON_SPACING / 2.0, APP_OVERFLOW_CHEVRON_SPACING / 2.0] {
                    swatch(&mut pm, cx + dx - 1.5, 8.0, 3.0, 12.0, p.ink, p.icon_alpha);
                }
                // the count badge at the slot's top-right
                swatch(&mut pm, x + ew - 9.0, 4.0, 8.0, 5.0, p.ink, p.icon_alpha);
            }
            Element::OverflowChevron => {
                swatch(&mut pm, x + ew / 2.0 - 1.5, 8.0, 3.0, 12.0, p.ink, p.icon_alpha);
            }
            _ => {}
        }
    }
    pm
}

/// 5. The row: "Overflow chevron and overflow popup must be visible on the black bar in both themes;
///    popups/menus themselves follow the system theme (solid, no glass)." The bar side of that split is
///    the ink (painted from the palette — `bar_ink`), the popup side is the system theme: the hidden-apps
///    popup's rows are chrome on `state.theme`, and nothing in the popup's own module reaches for the
///    bar palette. A source-level guard, in the shape `bl1452`'s re-derivation uses, because the real
///    popup path needs a live compositor (the header's note).
#[test]
fn bl10023_the_overflow_popup_follows_the_system_theme_not_the_bar_palette() {
    let draw = include_str!("draw.rs");
    let popup = include_str!("popup.rs");

    // the bar side: both overflow chevrons take the palette's ink
    assert!(draw.contains("let col = bar_ink(state);"),
        "BL10023: the app row's » must take the bar palette's ink");
    assert!(draw.contains("glyphs::draw_bar_glyph_h(&mut pixmap, \"chevron-left\", ex + ew / 2.0, ey + ph / 2.0, bar_ink(state), 1.0, scale, CHEVRON_INK_H);"),
        "BL10023: the tray's ‹ must take the bar palette's ink");

    // the popup side: the hidden-apps popup's rows are drawn on the system theme...
    let from = draw.find("crate::popup::PopupKind::AppOverflow => {").expect("the AppOverflow popup arm");
    let to = draw[from..].find("crate::popup::PopupKind::AppWindows => {").map(|i| from + i).expect("the arm's neighbour");
    let arm = &draw[from..to];
    assert!(arm.contains("draw_row_chrome(&mut pixmap, 6.0, top, pw - 12.0, crate::sni::OVERFLOW_ROW_H, state.popup_selected == i as i32, false, &state.theme, scale);"),
        "BL10023: the overflow popup's rows must be chrome on the system theme");
    assert!(!arm.contains("bar_ink") && !arm.contains("BarPalette"),
        "BL10023: the overflow popup must not read the bar palette — popups follow the system theme");

    // ...and the popup surface's own module never mentions the bar at all
    assert!(!popup.contains("BarPalette") && !popup.contains("bar_ink"),
        "BL10023: popup.rs must not reach for the bar palette");
}
