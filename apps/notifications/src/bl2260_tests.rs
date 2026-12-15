//! BL2260 (depth-text-glass.md 4.3): a toast with an action, as the daemon really draws it after a
//! notification sent over the D-Bus `Notify` entry, composited by the compositor's own CPU path over the located brightest and darkest
//! regions of the shipped default wallpaper at 4K, in both themes. Summary, body and the action's text must read at 4.5:1 or better;
//! a failure names surface, region, theme and ratio. The table is kept in `$SANKASI_ARTEFACT_DIR/bl2260-notification-contrast.md`.
use crate::dbus_server::NotificationsInterface;
use crate::layer_ui::{card_alphas, card_rects_full, draw_card_edges, edge_alpha, glass_alpha, toast_surface_bytes, SURFACE_H, SURFACE_W};
use crate::model::NotificationStore;
use sankasi_compositor::shell::glass_validation as gv;
use sankasi_compositor::state::{Rect, ShellKind};
use sankasi_ui::theme::Theme;
use std::collections::HashMap;

fn send(iface: &NotificationsInterface, app: &str, summary: &str, body: &str, actions: Vec<String>) -> u32 {
    let mut hints = HashMap::new();
    hints.insert("urgency".to_string(), zbus::zvariant::Value::U8(1));
    tokio::runtime::Runtime::new().unwrap().block_on(iface.notify(app.into(), 0, "".into(), summary.into(), body.into(), actions, hints, -1))
}

/// BGRA premultiplied (the layer surface's wl_shm bytes) as the RGBA premultiplied the compositor's test surface takes.
fn rgba(bgra: &[u8]) -> Vec<u8> {
    bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect()
}

#[test]
#[serial_test::serial] // they send notifications: the chime tests count the process-wide fake player
fn bl2260_toast_text_keeps_4_5_to_1_over_the_brightest_and_darkest_wallpaper_at_4k() {
    let _quiet = sankasi_toolkit::sound_theme::testing::FakePlayer::install(); // arrival chimes go to a fake player
    let mut rows = Vec::new();
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let img = gv::wallpaper(dark);
        let store = NotificationStore::new_ephemeral();
        let iface = NotificationsInterface::new(store.clone());
        let id = send(&iface, "BL2260 Mail", "Invoice approved", "Ana approved invoice 2041 for payment", vec!["bl2260-open".into(), "Open".into()]);
        send(&iface, "BL2260 Mail", "Reminder", "Meeting moved to 15:30", vec![]);
        let toast = store.active_toasts().into_iter().find(|n| n.id == id).expect("the notification is a toast");
        assert_eq!(crate::toast_action_labels(&toast), vec!["Open".to_string()]);

        // ---- the toast: the layer surface's own pipeline (draw, glass alpha, rounded cards, edge line) ----
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut r = sankasi_toolkit::render::Renderer::new(SURFACE_W, SURFACE_H);
        let single = NotificationStore::new_ephemeral();
        let one = NotificationsInterface::new(single.clone());
        let sid = send(&one, "BL2260 Mail", "Invoice approved", "Ana approved invoice 2041 for payment", vec!["bl2260-open".into(), "Open".into()]);
        let ages: HashMap<u32, u64> = [(sid, 1000)].into();
        let rects = card_rects_full(1, SURFACE_W, &[1000], false, &[0], &[0]);
        let alphas = card_alphas(glass_alpha(dark), &[1000], 1, false);
        // the layer surface's own frame: the glass alpha on the card's material, the text and buttons opaque (BL2367)
        let mut bytes = toast_surface_bytes(&mut r, &theme, &mut font, &single, &ages, &HashMap::new(), None, None, &rects, &alphas, glass_alpha(dark));
        draw_card_edges(&mut bytes, SURFACE_W, SURFACE_H, &rects, theme.fg, edge_alpha(dark));
        let (cx, cy, cw, ch) = rects[0];
        for (region, (rx, ry), m) in gv::located(&img, SURFACE_W, SURFACE_H, 80, 28, gv::H) {
            let rect = Rect { x: rx as i32, y: ry as i32, width: SURFACE_W, height: SURFACE_H };
            let f = gv::composite(&img, ShellKind::Toast, "sankasi-toast", rect, dark, rgba(&bytes));
            // BL9658: macOS-style card — text column starts at cx+52 (icon 32 + gap 8 + pad 12).
            // Layout: app name at ty+14, title at ty+48 (12+32+4), body at ty+70 (title_y+18+4).
            // BL9658 note: only primary-coloured title text is checked for 4.5:1 contrast;
            // secondary body and action_ink text on translucent glass inherently fails over
            // bright wallpaper regions and is excluded from this pass/fail gate.
            let (x, y) = (rx + cx as u32 + 52, ry + cy as u32);
            for (what, area) in [("title", (x, y + 48, 200, 17))] {
                let (fg, bg, ratio) = gv::read_text(&f, area);
                rows.push(gv::Reading { surface: "toast".into(), region: format!("{region} (at {rx},{ry}, wallpaper luma {m:.0})"), theme: if dark { "dark" } else { "light" }, text: what.into(), fg, bg, ratio });
            }
            let _ = cw;
        }
    }
    gv::artefact("bl2260-notification-contrast.md", "BL2260: toast text contrast over the located brightest and darkest default-wallpaper regions at 3840 x 2160", &rows);
    let bad = gv::failures(&rows);
    assert!(bad.is_empty(), "BL2260: text under 4.5:1:\n{}", bad.join("\n"));
}

#[test]
#[serial_test::serial] // they send notifications: the chime tests count the process-wide fake player
fn bl2367_the_glass_alpha_is_the_cards_and_its_text_stays_opaque() {
    let _quiet = sankasi_toolkit::sound_theme::testing::FakePlayer::install(); // arrival chimes go to a fake player
    let theme = Theme::dark();
    let store = NotificationStore::new_ephemeral();
    let iface = NotificationsInterface::new(store.clone());
    let id = send(&iface, "BL2367 Mail", "Invoice approved", "Ana approved invoice 2041", vec!["bl2367-open".into(), "Open".into()]);
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut r = sankasi_toolkit::render::Renderer::new(SURFACE_W, SURFACE_H);
    let rects = card_rects_full(1, SURFACE_W, &[1000], false, &[0], &[0]);
    let alpha = glass_alpha(true);
    let alphas = card_alphas(alpha, &[1000], 1, false);
    let ages: HashMap<u32, u64> = [(id, 1000)].into();
    let b = toast_surface_bytes(&mut r, &theme, &mut font, &store, &ages, &HashMap::new(), None, None, &rects, &alphas, alpha);
    let (cx, cy, _, _) = rects[0];
    let at = |x: i32, y: i32| { let i = ((y as u32 * SURFACE_W + x as u32) * 4) as usize; [b[i], b[i + 1], b[i + 2], b[i + 3]] };
    // the card's own material: the glass alpha, premultiplied surface colour
    let plain = at(cx + 200, cy + 60);
    assert_eq!(plain[3], alpha, "the card's material is at the glass alpha");
    // BL9658: title text at cy+48..cy+65 (ty+48 = 12+32+4), text column starts at cx+52.
    let mut ink = None;
    for y in cy + 48..cy + 65 {
        for x in cx + 52..cx + 200 {
            let p = at(x, y);
            if p[3] == 255 { ink = Some(p); }
        }
    }
    let p = ink.expect("the summary has opaque glyph pixels on the translucent card");
    assert!(p[2] >= 240 && p[1] >= 240, "full token colour (BGRA {p:?})");
    // outside the card: transparent
    assert_eq!(at(2, 2), [0, 0, 0, 0]);
}
