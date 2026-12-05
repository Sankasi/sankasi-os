//! Standalone top bar review renderer. Replicates the layout logic from
//! shell/top-bar-native/src/bar.rs and draw.rs using only sankasi-ui (theme)
//! and tiny-skia (rasterisation). Does NOT depend on the broken top-bar-native
//! crate. Generates before/after PNGs for visual comparison against mockups.
//!
//! Usage: cargo run --example render_topbar_review

use sankasi_ui::theme::Theme;
use std::collections::HashMap;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

type Rgb = [u8; 3];

/// Bar element types matching shell/top-bar-native/src/bar.rs Element enum.
#[derive(Clone, Debug)]
enum Element {
    HubLogo,
    AppGrid,
    AppMenu,
    AppIcon { label: String, running: bool, active: bool },
    CentreTitle(String),
    Notifications { unread: u32 },
    Wifi,
    Volume,
    Power,
    User,
    DateTime(String),
    ShowDesktop,
}

/// Layout constants from look-and-feel.md §1 and bar.rs.
const BAR_HEIGHT: f32 = 28.0;
const EDGE_PAD: f32 = 8.0;
const GAP: f32 = 4.0;
const BTN_W: f32 = 28.0;
const ICON_SIZE: f32 = 16.0; // §1.3: icon glyphs are 16px centred within 28×28 hit target
const DT_CHAR_W: f32 = 7.5;
const DT_PAD: f32 = 8.0;

fn skia_color(c: Rgb, a: f32) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn fill_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Rgb, alpha: f32) {
    let Some(rect) = tiny_skia::Rect::from_xywh(x, y, w, h) else { return; };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(skia_color(color, alpha));
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn fill_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, color: Rgb, alpha: f32) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(skia_color(color, alpha));
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// Compute element positions matching bar.rs BarLayout::compute().
fn compute_layout(width: f32, _height: f32) -> Vec<(Element, f32, f32)> {
    let mut elements = Vec::new();
    let mut x = EDGE_PAD;

    // Left cluster: HubLogo, AppGrid, AppMenu (§1.1)
    elements.push((Element::HubLogo, x, 0.0));
    x += BTN_W + GAP;
    elements.push((Element::AppGrid, x, 0.0));
    x += BTN_W + GAP;
    elements.push((Element::AppMenu, x, 0.0));
    x += BTN_W + GAP * 2.0; // 8px left margin from app-menu to app icons per §1.1

    // App icons row (§1.1: 22×22 icons, 6px gap between centres — but bar.rs uses 28×28 hit targets with 4px gap)
    let apps = vec![
        ("Files", true, false),
        ("Browser", true, true),
        ("Mail", false, false),
    ];
    for (label, running, active) in apps {
        elements.push((Element::AppIcon { label: label.into(), running, active }, x, 0.0));
        x += BTN_W + GAP;
    }

    // Right cluster from right edge (§1.3: 8px from screen edge, 4px gap)
    let mut rx = width - EDGE_PAD;
    rx -= BTN_W;
    elements.push((Element::ShowDesktop, rx, 0.0));
    rx -= GAP;

    let dt_text = "Mon 14:32";
    let dt_w = dt_text.len() as f32 * DT_CHAR_W + DT_PAD * 2.0;
    rx -= dt_w;
    elements.push((Element::DateTime(dt_text.into()), rx, 0.0));
    rx -= GAP;

    rx -= BTN_W;
    elements.push((Element::User, rx, 0.0));
    rx -= GAP;

    rx -= BTN_W;
    elements.push((Element::Power, rx, 0.0));
    rx -= GAP;

    rx -= BTN_W;
    elements.push((Element::Volume, rx, 0.0));
    rx -= GAP;

    rx -= BTN_W;
    elements.push((Element::Wifi, rx, 0.0));
    rx -= GAP;

    rx -= BTN_W;
    elements.push((Element::Notifications { unread: 0 }, rx, 0.0));

    // Centre title (§1.2)
    let centre_title = "Browser — Sankasi OS";
    let tw = centre_title.len() as f32 * DT_CHAR_W;
    let left_end = x;
    let right_start = rx;
    let centre_x = (left_end + right_start) / 2.0;
    elements.push((Element::CentreTitle(centre_title.into()), centre_x - tw / 2.0, 0.0));

    elements
}

fn render_bar(theme: &Theme, width: u32) -> Pixmap {
    let height = BAR_HEIGHT as u32;
    let pw = width as f32;
    let ph = BAR_HEIGHT;

    let mut pixmap = Pixmap::new(width, height).expect("pixmap alloc");

    // Background: title_bar token with glass tint (§1)
    let title_bar = theme.x.get("title_bar").copied().unwrap_or(theme.panel);
    let tint_alpha = if theme.dark { 0.88 } else { 0.90 };
    fill_rect(&mut pixmap, 0.0, 0.0, pw, ph, title_bar, tint_alpha);

    // Bottom hairline: border token at 40% opacity (§1)
    let border = theme.x.get("border").copied().unwrap_or(theme.line);
    fill_rect(&mut pixmap, 0.0, ph - 1.0, pw, 1.0, border, 0.4);

    let elements = compute_layout(pw, ph);

    for (elem, ex, ey) in &elements {
        let ew = match elem {
            Element::CentreTitle(t) => t.len() as f32 * DT_CHAR_W,
            Element::DateTime(t) => t.len() as f32 * DT_CHAR_W + DT_PAD * 2.0,
            _ => BTN_W,
        };

        // Draw indicator rectangle for each element (icons require font system)
        let color = match elem {
            Element::HubLogo => theme.accent,
            Element::AppGrid | Element::AppMenu | Element::ShowDesktop => theme.fg,
            Element::AppIcon { active, running, .. } => {
                if *active { theme.accent } else if *running { theme.fg } else { theme.mut_ }
            }
            Element::CentreTitle(_) => theme.fg,
            Element::Notifications { .. } => theme.fg,
            Element::Wifi | Element::Volume | Element::Power | Element::User => theme.fg,
            Element::DateTime(_) => theme.mut_,
        };

        // Active app icon: hover fill behind (§1.1) — accent at 15% opacity, 6px radius
        if let Element::AppIcon { active: true, .. } = elem {
            let radius: f32 = 6.0;
            let alpha: f32 = 0.15;
            let pw = pixmap.width() as f32;
            let pheight = pixmap.height() as f32;
            let pixels = pixmap.data_mut();
            for py in (*ey as u32)..(((*ey + ph) as u32).min(pheight as u32)) {
                for px in (*ex as u32)..(((*ex + ew) as u32).min(pw as u32)) {
                    let dx = if (px as f32) < *ex + radius { *ex + radius - px as f32 }
                             else if (px as f32) >= *ex + ew - radius { px as f32 - (*ex + ew - radius - 1.0) }
                             else { 0.0 };
                    let dy = if (py as f32) < *ey + radius { *ey + radius - py as f32 }
                             else if (py as f32) >= *ey + ph - radius { py as f32 - (*ey + ph - radius - 1.0) }
                             else { 0.0 };
                    if dx * dx + dy * dy > radius * radius { continue; }
                    let idx = (py * pw as u32 + px) as usize * 4;
                    let dr = pixels[idx] as f32;
                    let dg = pixels[idx + 1] as f32;
                    let db = pixels[idx + 2] as f32;
                    pixels[idx]     = ((theme.accent[0] as f32 * alpha) + (dr * (1.0 - alpha))).round() as u8;
                    pixels[idx + 1] = ((theme.accent[1] as f32 * alpha) + (dg * (1.0 - alpha))).round() as u8;
                    pixels[idx + 2] = ((theme.accent[2] as f32 * alpha) + (db * (1.0 - alpha))).round() as u8;
                }
            }
        }

        // Indicator rect centred vertically — sized per element type per §1
        let (ind_w, ind_h) = match elem {
            Element::HubLogo | Element::AppGrid | Element::AppMenu => (18.0_f32, 18.0_f32),
            Element::AppIcon { .. } => (22.0_f32, 22.0_f32),
            _ => (16.0_f32, 16.0_f32),
        };
        let ind_x = *ex + (ew - ind_w) / 2.0;
        let ind_y = *ey + (ph - ind_h) / 2.0;
        fill_rect(&mut pixmap, ind_x, ind_y, ind_w, ind_h, color, 1.0);

        // Running dot indicator (§1.1: 2px accent dot centred below icon)
        if let Element::AppIcon { running: true, .. } = elem {
            let dot_r = 2.0;
            let cx = *ex + ew / 2.0;
            let cy = ph - 3.0;
            fill_circle(&mut pixmap, cx, cy, dot_r, theme.accent, 1.0);
        }

        // Notification badge (§1.3: 6px danger dot)
        if let Element::Notifications { unread } = elem {
            if *unread > 0 {
                fill_circle(&mut pixmap, *ex + ew - 4.0, 4.0, 3.0, theme.danger, 1.0);
            }
        }
    }

    pixmap
}

fn main() {
    let out_dir = std::env::var("SANKASI_REVIEW_PNG_DIR")
        .unwrap_or_else(|_| "design/reviews/topbar".into());
    std::fs::create_dir_all(&out_dir).unwrap();

    let width = 1920u32;

    // Dark theme (Obsidian Black, factory default)
    let dark = Theme::named("dark");
    let dark_pixmap = render_bar(&dark, width);
    let dark_png = dark_pixmap.encode_png().unwrap();
    let dark_path = format!("{}/topbar-dark.png", out_dir);
    std::fs::write(&dark_path, &dark_png).unwrap();
    eprintln!("Wrote {}", dark_path);

    // Light theme (Sankasi Silver)
    let light = Theme::named("light");
    let light_pixmap = render_bar(&light, width);
    let light_png = light_pixmap.encode_png().unwrap();
    let light_path = format!("{}/topbar-light.png", out_dir);
    std::fs::write(&light_path, &light_png).unwrap();
    eprintln!("Wrote {}", light_path);
}