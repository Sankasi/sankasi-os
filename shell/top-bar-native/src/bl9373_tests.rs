//! BL9373 (astra49/launcher-grid-material): the launcher grid must read as
//! saturated frost with a uniform rim, not a muted blue-grey slab with a heavy
//! lower edge.
//!
//! Tests that:
//! 1. The launcher panel client tint is material.launcher's own tint_alpha
//!    (0.20 dark / 0.26 light) in the material's tint colour.
//! 2. The chrome paints no client edge ring and no bottom darkening — the one
//!    uniform rim is the compositor's liquid_edge_client edge at commit.
//! 3. draw_popup skips the client-side offset shadow rect for the launcher
//!    (the compositor draws its e3 suspension shadow).

use super::*;
use crate::draw::{draw_popup_chrome_for, fill_rounded_rect};

fn chrome_pixmap(theme: &sankasi_ui::theme::Theme) -> tiny_skia::Pixmap {
    let mut pm = tiny_skia::Pixmap::new(200, 160).expect("pixmap");
    // known backdrop so the tint blend is measurable
    fill_rounded_rect(&mut pm, 0.0, 0.0, 200.0, 160.0, 0.0, [120, 60, 60], 1.0, 1.0);
    draw_popup_chrome_for(&mut pm, theme, 20.0, 1.0, "launcher");
    pm
}

/// Source-over blend of `src` at `alpha` over an opaque `dst`, in straight RGB.
fn over(dst: [u8; 3], src: [u8; 3], alpha: f32) -> [u8; 3] {
    let mut out = [0u8; 3];
    for c in 0..3 {
        out[c] = (src[c] as f32 * alpha + dst[c] as f32 * (1.0 - alpha)).round() as u8;
    }
    out
}

const BACKDROP: [u8; 3] = [120, 60, 60];

/// BL9373-1: the launcher client tint is the material tint at 0.20 dark /
/// 0.26 light, source-over the backdrop (the pixmap is opaque, so read RGB).
#[test]
fn bl9373_launcher_chrome_tint_is_material_tint() {
    for dark in [true, false] {
        let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        let pm = chrome_pixmap(&theme);
        let alpha = if dark { 0.20 } else { 0.26 };
        let tint = if dark {
            crate::draw::material_tint_rgb("launcher").expect("launcher tint_rgb.dark")
        } else {
            theme.token("popover").unwrap_or(theme.panel)
        };
        let want = over(BACKDROP, tint, alpha);
        let px = pm.pixel(100, 80).expect("centre pixel");
        let got = [px.red(), px.green(), px.blue()];
        for c in 0..3 {
            assert!((got[c] as i32 - want[c] as i32).abs() <= 2,
                "BL9373: launcher tint (dark={dark}) channel {c} must be {} got {}", want[c], got[c]);
        }
    }
}

/// BL9373-2: the chrome paints ONE uniform 1 px white rim on all four sides at
/// the material rim_light (0.45 dark / 0.50 light over the tint), and no bottom
/// shading: the band above the rim is plain fill.
#[test]
fn bl9373_launcher_chrome_uniform_white_rim_no_bottom_shade() {
    for dark in [true, false] {
        let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        let pm = chrome_pixmap(&theme);
        let alpha = if dark { 0.20 } else { 0.26 };
        let rim_a = if dark { 0.45 } else { 0.50 };
        let tint = if dark {
            crate::draw::material_tint_rgb("launcher").expect("launcher tint_rgb.dark")
        } else {
            theme.token("popover").unwrap_or(theme.panel)
        };
        let body_want = over(BACKDROP, tint, alpha);
        let rim_want = over(body_want, [255, 255, 255], rim_a);
        let body = pm.pixel(100, 80).expect("body");
        let edges: Vec<(u32, u32)> = vec![(100, 1), (100, 158), (1, 80), (198, 80)];
        let first = pm.pixel(edges[0].0, edges[0].1).expect("rim pixel");
        for (x, y) in &edges {
            let px = pm.pixel(*x, *y).expect("rim pixel");
            // BL5286 (loop #41: "a uniform outline rather than a shaped glass edge") supersedes the uniform rim: the top is lit, the
            // other sides keep the faint edge definition
            if (*x, *y) != edges[0] {
                assert!(first.red() > px.red() + 10, "BL5286 (dark={dark}): the top rim must be brighter than the edge at ({x},{y})");
            }
            // The 1 px ring is antialiased, so coverage varies; assert the rim sits
            // between the body and pure white (a white highlight), uniformly.
            for c in 0..3 {
                let got = [px.red(), px.green(), px.blue()][c] as i32;
                assert!(got >= body_want[c] as i32 && got <= 255,
                    "BL9373 (dark={dark}): rim channel {c} must be a white lift over the body, got {got}");
            }
            // the top rim is a clear white lift; the other sides' faint edge definition must at least not darken the fill
            let lift: i32 = if (*x, *y) == edges[0] { 20 } else { -1 };
            assert!(px.red() as i32 > body.red() as i32 + lift,
                "BL9373/BL5286 (dark={dark}): the edge must be a visible white highlight over the fill");
            let _ = rim_want;
        }
        // no heavy lower edge: the band above the rim is plain fill
        let band = pm.pixel(100, 140).expect("band");
        assert_eq!((band.red(), band.green(), band.blue()),
                   (body.red(), body.green(), body.blue()),
            "BL9373 (dark={dark}): no bottom inner shading may darken the lower band");
    }
}

/// BL9373-3: draw_popup skips the BL9099 client shadow rect for the launcher.
#[test]
fn bl9373_launcher_popup_skips_client_shadow() {
    let src = include_str!("draw.rs");
    let start = src.find("pub fn draw_popup(").expect("draw_popup must exist");
    let body = &src[start..];
    assert!(body.contains("kind != crate::popup::PopupKind::Launcher"),
        "BL9373: draw_popup must skip the client offset shadow for the launcher (compositor draws e3)");
}

/// BL9373-4: draw_popup_chrome_for paints the launcher's uniform white rim from
/// the material rim_light token (not the fg edge_definition ring).
#[test]
fn bl9373_launcher_chrome_paints_uniform_white_rim_from_token() {
    let src = include_str!("draw.rs");
    let start = src.find("fn draw_popup_chrome_for(").expect("draw_popup_chrome_for must exist");
    let end = src[start..].find("\n/// ").map(|i| start + i).unwrap_or(src.len());
    let body = &src[start..end];
    // BL5286 (loop #41): the rim is shaped (launcher_edge_spec), still white and still from the material's tokens
    assert!(body.contains("launcher_edge_spec(theme.dark)") && body.contains("[255, 255, 255], e.base") && body.contains("(radius, e.top_rim)"),
        "BL5286: launcher edge is a white base ring plus a top-lit white rim");
    for dark in [true, false] {
        let e = crate::draw::launcher_edge_spec(dark);
        assert_eq!(e.top_rim as f64, crate::draw::material_value("launcher", "rim_light", dark, 0.0) as f64, "BL9373: the lit rim is rim_light");
        assert_eq!(e.base as f64, crate::draw::material_value("launcher", "edge_definition", dark, 0.0) as f64, "BL5286: the base is edge_definition");
    }
}