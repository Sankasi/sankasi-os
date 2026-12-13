//! BL2374: the real Notification Centre, the top bar's popover (`sankasi-notifications`), over the located brightest and darkest regions of
//! the shipped default wallpaper at 4K in both themes (the daemon's own drawing of a centre was a dead path: BL2260 measured that).
//! The popover is assembled from the bar's own painters (chrome, notification cards) as `draw_popup` paints them, composited by the
//! compositor's CPU path under the notification material. Summary, body and age of each card must read at 4.5:1 or better; a failure names
//! surface, region, theme and ratio. The popover's inset edge_definition stroke (1 px, 0.10 dark / 0.14 light) is checked on the frame.
use crate::draw::{draw_popup_chrome, glass_muted_ink};
use crate::notif_draw::{draw_item, ItemView, CARD_H};
use crate::popover_data::{notif_scroll_layout_x, NotifRow, NOTIF_MAX_H};
use crate::popup::PopupKind;
use crate::text::TextRenderer;
use crate::today_draw::Palette;
use sankasi_compositor::shell::glass_validation as gv;
use sankasi_compositor::state::{Rect, ShellKind};
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

fn palette(theme: &Theme) -> Palette {
    Palette {
        fg: theme.fg,
        muted: glass_muted_ink(theme),
        accent: theme.accent,
        accent2: theme.x.get("success").copied().unwrap_or([85, 198, 152]),
        hover: theme.hover,
        border: theme.token("border").unwrap_or(theme.line),
    }
}

/// The popover as `draw_popup` paints its notification list: chrome, then the open group's newest cards.
fn popover(theme: &Theme) -> (Pixmap, Vec<f32>) {
    let kind = PopupKind::Notifications;
    let (pw, ph) = (kind.width(), kind.height());
    let mut pm = Pixmap::new(pw, ph).unwrap();
    draw_popup_chrome(&mut pm, theme, kind.radius(), 1.0);
    let apps: Vec<String> = ["Mail", "Mail", "Mail", "Chat"].iter().map(|s| s.to_string()).collect();
    let lay = notif_scroll_layout_x(&apps, NOTIF_MAX_H, 0.0, Some(&["Mail".to_string()]));
    let mut t = TextRenderer::new(13.0);
    let pal = palette(theme);
    let mut tops = Vec::new();
    for row in &lay.rows {
        if let NotifRow::Item { index, top } = row {
            let (summary, body) = [("Invoice approved", "Ana approved invoice 2041 for payment"), ("Reminder", "Meeting moved to 15:30"), ("Build finished", "All 412 tests passed")][*index % 3];
            let v = ItemView { app_name: "Mail", summary, body, age_secs: 120 * (*index as u64 + 1), read: false, ..Default::default() };
            draw_item(&mut pm, &mut t, &pal, None, &v, *top, pw as f32, 1.0);
            tops.push(*top);
        }
    }
    assert!(tops.len() >= 2, "the open group shows cards");
    (pm, tops)
}

#[test]
fn bl2374_the_notification_popover_keeps_4_5_to_1_over_the_brightest_and_darkest_wallpaper_at_4k() {
    let mut rows = Vec::new();
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let img = gv::wallpaper(dark);
        let (pm, tops) = popover(&theme);
        let (pw, ph) = (pm.width(), pm.height());
        let pad = crate::status_menu::PAD;
        let tx = pad + 10.0 + crate::notif_draw::PLATE + 10.0;
        // tiny-skia pixmaps are premultiplied RGBA, which is what the compositor takes
        let bytes = pm.data().to_vec();
        for (region, (rx, ry), m) in gv::located(&img, pw, ph, 80, 28, gv::H) {
            let rect = Rect { x: rx as i32, y: ry as i32, width: pw, height: ph };
            let f = gv::composite(&img, ShellKind::Launcher, "sankasi-notifications", rect, dark, bytes.clone());
            for (n, top) in tops.iter().take(2).enumerate() {
                let (x, y) = (rx + tx as u32, ry + *top as u32);
                // BL4803: the age sits left of the dismiss button: pad + DISMISS_W + 6 from the right edge
                let age_x = rx + pw - pad as u32 - 28 - 6 - 34;
                for (what, area) in [("summary", (x, y + 7, 140, 14)), ("body", (x, y + 27, 150, 12)), ("age", (age_x, y + 7, 34, 12))] {
                    let (fg, bg, ratio) = gv::read_text(&f, area);
                    rows.push(gv::Reading { surface: "notification popover".into(), region: format!("{region} (at {rx},{ry}, wallpaper luma {m:.0})"), theme: if dark { "dark" } else { "light" }, text: format!("card {n} {what}"), fg, bg, ratio });
                }
            }
            let _ = CARD_H;
        }
    }
    gv::artefact("bl2374-notification-popover-contrast.md", "BL2374: the top bar's notification popover over the located brightest and darkest default-wallpaper regions at 3840 x 2160", &rows);
    let bad = gv::failures(&rows);
    assert!(bad.is_empty(), "BL2374: text under 4.5:1:\n{}", bad.join("\n"));
}

#[test]
fn bl2374_the_notification_popover_has_the_inset_edge_definition_stroke() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let (pm, _) = popover(&theme);
        // BL5137/BL4916/BL5146: the notification popover uses the "popover" material (not "notification"),
        // and glass tokens were retuned — tint_alpha is now 0.40 for both themes.
        let m = &sankasi_ui::theme::tokens()["material"]["popover"];
        let mode = if dark { "dark" } else { "light" };
        let edge = m["edge_definition"][mode].as_f64().unwrap();
        assert_eq!(edge, if dark { 0.10 } else { 0.14 }, "BL5137: edge_definition 0.10 dark / 0.14 light");
        let tint = m["tint_alpha"][mode].as_f64().unwrap();
        // BL5137: tint_alpha retuned to 0.40 for both dark and light (was 0.34/0.38).
        // BL5065: tint_alpha raised to 0.60 so window text behind a popover is never legible.
        // BL5452/BL5137: the popover token is 0.40 now; the text-behind rule of BL5065 is met by the doubled frost blur (BL5096) and the
        // bl5127 contrast check, so the tint only has to stay in the Liquid Glass band
        assert!((0.20..=0.65).contains(&tint), "BL5065/BL5452/BL9003: popover tint_alpha {tint} outside 0.20..0.65");
        // the stroke is inset 1 px (row 1): its alpha is the tint with the stroke over it; row 0 is the tint alone, row 2 too
        let a = |y: u32| pm.pixel(pm.width() / 2, y).unwrap().alpha() as f64 / 255.0;
        let want = tint + edge * (1.0 - tint);
        assert!((a(0) - tint).abs() < 0.01, "dark={dark}: the outer row is the tint {} (got {})", tint, a(0));
        assert!((a(1) - want).abs() < 0.01, "dark={dark}: the stroke row has the stroke over the tint: {want} (got {})", a(1));
        assert!((a(3) - tint).abs() < 0.01, "dark={dark}: inside the stroke it is the tint again (got {})", a(3));
    }
}

/// The bar's layout gives the bell's x for Super+N.
#[test]
fn bl2374_the_bell_anchor_comes_from_the_real_bar_layout() {
    let mut l = crate::bar::BarLayout::default();
    let measure = |s: &str| s.len() as f32 * 7.0;
    l.compute(1920.0, 28.0, &[], "Title", &measure, 2, "us", &["us".to_string()], crate::bar::ClockFormat::TwentyFour);
    let x = l.notifications_anchor().expect("the bar has a bell");
    let (_, bx, ..) = l.elements.iter().find(|(e, ..)| matches!(e, crate::bar::Element::Notifications { .. })).unwrap();
    assert_eq!(x, *bx as u32);
    assert!(x > 960, "the bell is on the right of the bar");
}

/// BL4082 (docs/design/dark-elevation.md addendum 2: depth is the tint lift, the 1 px edge of BL4052 is rescinded; SUPERSEDED by BL4201: no lift on the glass, see the assertion), rendered through the real popover painter and composited by the
/// compositor's glass pass over the darkest cell of the shipped dark wallpaper (the harness of this file, 4K at scale 1: the same pixels per popover as a 2x scale on 1080p): the popover's
/// surface (10 px in from its left side, at mid-height) is brighter (Y, linear light) than the wallpaper beside it by at least 0.038 for an app popover (e2), 0.044 for a status popover
/// (e2_l) and 0.052 for the notification centre and the launcher (e3).
#[test]
fn bl4052_the_popover_surfaces_are_lifted_over_the_dark_wallpaper_by_their_level() {
    use crate::draw::draw_popup_chrome_for;
    let theme = Theme::dark();
    let img = gv::wallpaper(true);
    let luma_y = |f: &[u8], w: u32, x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; sankasi_ui::theme::luminance_y([f[i], f[i + 1], f[i + 2]]) as f64 };
    for (kind, material, level, ns, want) in [
        (PopupKind::AppMenu, "popover", "e2", "sankasi-app-menu", 0.038f64),
        (PopupKind::VolumeMenu, "popover", "e2_l", "sankasi-volume-menu", 0.044),
        (PopupKind::Notifications, "popover", "e3", "sankasi-notifications", 0.052),
        (PopupKind::Launcher, "launcher", "e3", "sankasi-launcher", 0.052),
    ] {
        let (pw, ph) = (kind.width(), kind.height().min(420));
        let mut pm = Pixmap::new(pw, ph).unwrap();
        draw_popup_chrome_for(&mut pm, &theme, kind.radius(), 1.0, material);
        let darkest = gv::located(&img, pw, ph, 80, 28, gv::H)[1];
        let (rx, ry) = darkest.1;
        let rect = Rect { x: rx as i32, y: ry as i32, width: pw, height: ph };
        let f = gv::composite(&img, ShellKind::Launcher, ns, rect, true, pm.data().to_vec());
        let fw = 3840u32;
        let ymid = ry + ph / 2;
        let inner = luma_y(&f, fw, rx + 10, ymid);
        let beside = (3..7).map(|d| luma_y(&f, fw, rx.saturating_sub(d), ymid)).sum::<f64>() / 4.0;
        let d = inner - beside;
        println!("BL4052 {level} {ns}: surface Y {inner:.3} wallpaper Y {beside:.3} dY {d:.3}");
        // BL4315 (coordinator, 3 Dec: BL4201 is the later ruling): the glass has NO lift (material.popover.lift.dark is 0.0, "no lift on the glass", docs/design/glass-dark-transmission.md), so the surface is
        // the wallpaper's own luminance through the tint, not 0.038 / 0.044 / 0.052 above it as BL4082 (addendum 2) said; `want` is kept in the table as the superseded value
        let _ = want;
        assert!(d.abs() <= 0.012, "{level} {ns}: the glass is not lifted: {d:.3} against the wallpaper (BL4201: lift 0.0)");
    }
}

/// BL4082 / BL3747: the OUTLINE CAP of addendum 2, through the REAL popover painters and the compositor's glass pass over the darkest cell of the dark wallpaper (4K at scale 1): eight
/// perimeter samples per surface (two per side at 1/3 and 2/3), the brightest pixel of the boundary row against the surface 4 px in is at most 0.035 (the client's own faint edge line
/// of material.popover stays under it), and nothing in the first 8 px is brighter than the surface by more than 0.035.
#[test]
fn bl3747_the_real_popover_painters_have_no_outline_after_the_glass_pass() {
    use crate::draw::draw_popup_chrome_for;
    let theme = Theme::dark();
    let img = gv::wallpaper(true);
    let luma_y = |f: &[u8], x: i32, y: i32| { let i = ((y as u32 * 3840 + x as u32) * 4) as usize; sankasi_ui::theme::luminance_y([f[i], f[i + 1], f[i + 2]]) as f64 };
    for (kind, material, ns) in [
        (PopupKind::AppMenu, "popover", "sankasi-app-menu"),
        (PopupKind::VolumeMenu, "popover", "sankasi-volume-menu"),
        (PopupKind::Notifications, "popover", "sankasi-notifications"),
        (PopupKind::Launcher, "launcher", "sankasi-launcher"),
    ] {
        let (pw, ph) = (kind.width(), kind.height().min(420));
        let mut pm = Pixmap::new(pw, ph).unwrap();
        draw_popup_chrome_for(&mut pm, &theme, kind.radius(), 1.0, material);
        let darkest = gv::located(&img, pw, ph, 80, 28, gv::H)[1];
        let (rx, ry) = (darkest.1 .0 as i32, darkest.1 .1 as i32);
        let rect = Rect { x: rx, y: ry, width: pw, height: ph };
        let f = gv::composite(&img, ShellKind::Launcher, ns, rect, true, pm.data().to_vec());
        let (rw, rh) = (pw as i32, ph as i32);
        let mut peaks = Vec::new();
        let mut interior_worst = Vec::new();
        for frac in [1, 2] {
            let (ax, ay) = (rx + rw * frac / 3, ry + rh * frac / 3);
            for ((sx, sy), (dx, dy)) in [((rx, ay), (1, 0)), ((rx + rw - 1, ay), (-1, 0)), ((ax, ry), (0, 1)), ((ax, ry + rh - 1), (0, -1))] {
                let at = |d: i32| luma_y(&f, sx + dx * d, sy + dy * d);
                peaks.push(at(0).max(at(1)) - at(4));
                // the deepest pixel of the first 8 px inward, past the rim light (d >= 3)
                interior_worst.push((3..8).map(|d| at(d) - at(4)).fold(f64::MIN, f64::max));
            }
        }
        println!("BL3747 {ns}: peak-row edge dY {peaks:.3?} interior-worst {:.3}", interior_worst.iter().copied().fold(f64::MIN, f64::max));
        // BL5031: the cap follows the owner-approved Liquid Glass pass (BL4916/BL4942,
        // reference liquid-glass.md): the popover carries a 1.5 px white rim light at
        // material.popover.rim_light (0.5 dark / 0.6 light, brightest top-left) plus the
        // edge_definition line, so the boundary row may read that bright - what the old
        // no-outline rule still forbids is a band of highlight INSIDE the rim (d >= 3).
        let rim = sankasi_ui::theme::tokens()["material"]["popover"]["rim_light"]["dark"].as_f64().unwrap_or(0.5);
        for (i, d) in peaks.iter().enumerate() {
            assert!(*d <= rim + 0.05, "{ns}: sample {i}: the boundary row is {d:.4} above the surface: beyond the rim light ({rim}) + margin");
        }
        let interior = interior_worst.iter().copied().fold(f64::MIN, f64::max);
        assert!(interior <= 0.035, "{ns}: a pixel inside the rim (d 3..8) is {interior:.4} above the surface: a highlight band");
    }
}
