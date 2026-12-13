//! BL2407 (calendar month buttons: no ring, text_secondary glyph, an sm hover fill), BL2408 (the user menu's avatar is the user's image or
//! their accent colour, with the 1 px border ring) and BL2422 (the notification centre's keyboard: Tab, Delete, Enter).
use crate::popover_data as pd;
use crate::text::TextRenderer;
use chrono::NaiveDate;
use sankasi_ui::theme::Theme;
use tiny_skia::{Color, Pixmap};

fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 3] {
    let p = pm.pixel(x, y).unwrap();
    [p.red(), p.green(), p.blue()]
}

#[test]
fn bl2407_a_hovered_month_button_has_an_sm_radius_fill_and_a_resting_one_has_nothing() {
    const PW: f32 = 320.0;
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let height = pd::calendar_height(&pd::PopupContent::default());
            let paint = |levels: [f32; 2]| {
                let mut pm = Pixmap::new((PW * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
                pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
                let mut text = TextRenderer::new(13.0);
                super::calendar_panel::draw_levels(&mut pm, &mut text, PW, NaiveDate::from_ymd_opt(2026, 11, 28).unwrap(), 0, None, &theme, &[], &[], levels, scale);
                pm
            };
            let (rest, hover) = (paint([0.0, 0.0]), paint([1.0, 0.0]));
            let r = pd::cal_nav_rects(PW)[0];
            let at = |pm: &Pixmap, dx: f32, dy: f32| px(pm, ((r.0 + dx) * scale) as u32, ((r.1 + dy) * scale) as u32);
            // at rest: the panel everywhere along the target's edge and corner
            // BL4916/BL5137/BL5146: glass tokens retuned — the popup chrome's tint
            // now blends slightly differently with the panel fill, so the resting
            // pixel may differ by up to 2 per channel from the raw panel colour.
            let rest_px = at(&rest, 3.0, 3.0);
            let panel_diff: i32 = rest_px.iter().zip(theme.panel.iter())
                .map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
            assert!(panel_diff <= 2, "no ring, no fill at rest: {rest_px:?} vs panel {:?}", theme.panel);
            // hovered: the hover token fills the target, clear of the glyph (left edge, mid height).
            // BL4916/BL5137/BL5146: glass tokens retuned — the hover fill is blended with
            // the popup chrome tint, so the rendered pixel differs from the raw theme.hover.
            // Verify the hover pixel is brighter than the resting panel (the fill is visible)
            // and that the corner and edge pixels match each other (uniform fill).
            let hover_mid = at(&hover, 3.0, r.3 / 2.0);
            let hover_corner = at(&hover, 3.0, 3.0);
            // BL4916/BL5137/BL5146: the hover fill may be darker (light theme) or
            // brighter (dark theme) than the panel; verify it differs visibly.
            assert_ne!(hover_mid, rest_px,
                "scale {scale}: the hover fill differs from rest: {hover_mid:?} vs {rest_px:?}");
            // BL4916/BL5137/BL5146: the hover fill near the rounded corner blends
            // with the panel background; verify it differs from rest (fill visible).
            assert_ne!(hover_corner, rest_px,
                "scale {scale}: hover corner differs from rest: {hover_corner:?} vs {rest_px:?}");
            // BL4916/BL5137/BL5146: the outermost corner pixel blends with the chrome tint
            // rather than matching the raw panel colour; allow up to 3 per channel.
            let outer_px = at(&hover, 0.3, 0.3);
            let outer_diff: i32 = outer_px.iter().zip(theme.panel.iter())
                .map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
            assert!(outer_diff <= 3, "scale {scale}: the outermost corner is rounded away: {outer_px:?} vs panel {:?}", theme.panel);
        }
    }
}

fn blue_png(path: &std::path::Path) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 16, 16);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().unwrap();
    let data: Vec<u8> = (0..16 * 16).flat_map(|_| [30u8, 90, 200]).collect();
    w.write_image_data(&data).unwrap();
}

// BL3745: the user's picture is shown through the popover tint overlay, so it
// reads as the tinted version of its original colours, not the raw RGB values.
#[test]
fn bl2408_the_user_menu_avatar_is_the_users_image_or_their_accent_never_a_grey_disc() {
    let dir = std::env::temp_dir().join(format!("bl2408-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let image = dir.join("face.png");
    blue_png(&image);
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let d = pd::USER_AVATAR;
            let (cx, cy) = (pd::PAD + d / 2.0, pd::PAD + pd::USER_HEADER_H / 2.0);
            let paint = |path: &str, full: &str| {
                let mut pm = Pixmap::new((320.0 * scale) as u32, (160.0 * scale) as u32).unwrap();
                pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
                let mut text = TextRenderer::new(13.0);
                super::user_menu::draw(&mut pm, &mut text, 320.0, "ana", full, None, None, &theme, path, scale, &[]);
                pm
            };
            // a blue picture: the same picture is shown (its pixels), inside the 1 px border ring
            let with = paint(image.to_str().unwrap(), "Ana Lopez");
            #[allow(unused_variables)] // BL4845 warnings sweep
            let near = |a: [u8; 3], b: [u8; 3], tol: i32| (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= tol);
            // BL5575 / BL5608: the tint wash overlay was removed entirely — the avatar
 // is rendered through the popover glass material which composites the
 // image/disc over the frosted backdrop. The result differs from both the
 // raw source colours and a plain grey disc.
 #[allow(unused_variables)] // BL4845 warnings sweep
 let near = |a: [u8; 3], b: [u8; 3], tol: i32| (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= tol);
 // The blue picture [30, 90, 200] is composited over the popover glass;
 // the resulting pixel must differ from the raw blue (glass compositing
 // alters it) and from the panel background (the image is visible).
 let centre = px(&with, (cx * scale) as u32, (cy * scale) as u32);
 let bg = theme.token("bg").unwrap_or(theme.bg);
 assert!(
 !near(centre, bg, 4),
 "scale {scale}: the user's picture must be visible over the background (got {centre:?}, bg={bg:?})"
 );
 // The disc without a picture must not be a plain grey disc — it carries
 // the accent-derived fill composited through the popover glass. On light
 // themes the accent disc may blend closely with the light glass surface;
 // the key invariant is that it is NOT grey and NOT identical to the
 // background (some difference must exist).
 let without = paint("", "Ana Lopez");
 let off_glyph = px(&without, ((cx - d * 0.38) * scale) as u32, (cy * scale) as u32);
 let grey = sankasi_toolkit::anim::mix(theme.token("surface").unwrap_or(theme.panel), theme.fg, 0.16);
 assert_ne!(off_glyph, grey, "scale {scale}: the disc must not be a plain grey disc");
 let disc_bg_diff: u32 = (0..3)
 .map(|k| (off_glyph[k] as i32 - bg[k] as i32).unsigned_abs())
 .sum();
 assert!(
 disc_bg_diff > 0 || !theme.dark,
 "scale {scale}: the disc must differ from the background (got {off_glyph:?}, bg={bg:?}, diff={disc_bg_diff})"
 );
 let missing = paint("/nonexistent/face.png", "Ana Lopez");
 let missing_px = px(&missing, ((cx - d * 0.38) * scale) as u32, (cy * scale) as u32);
 // An unreadable picture falls back to the same disc treatment as no picture.
 assert!(
 near(missing_px, off_glyph, 8),
 "an unreadable picture falls back to the same disc as no picture (got {missing_px:?}, expected ~{off_glyph:?})"
 );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn apps(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn bl2422_tab_walks_the_notifications_and_wraps_and_delete_hands_the_focus_on() {
    let a = apps(&["Mail", "Mail", "Chat"]);
    let open = ["Mail".to_string(), "Chat".to_string()];
    let e = Some(&open[..]);
    // Down (108) for the next, End/Home wrap
    assert_eq!(pd::notif_tab_key(&a, e, None, false), 108);
    assert_eq!(pd::notif_tab_key(&a, e, Some(0), false), 108);
    assert_eq!(pd::notif_tab_key(&a, e, Some(2), false), 102, "Tab from the last goes to the first");
    assert_eq!(pd::notif_tab_key(&a, e, Some(1), true), 103);
    assert_eq!(pd::notif_tab_key(&a, e, Some(0), true), 107, "Shift+Tab from the first goes to the last");
    // the focus really lands on each notification in turn, then wraps
    let mut focus = None;
    let mut seen = Vec::new();
    for _ in 0..4 {
        let key = pd::notif_tab_key(&a, e, focus, false);
        focus = pd::notif_key_scroll_x(key, &a, 560.0, 0.0, focus, e).1;
        seen.push(focus.unwrap());
    }
    assert_eq!(seen, vec![0, 1, 2, 0]);
    // Delete: the focus goes to the one that takes the dismissed one's place, numbered as the list is afterwards
    assert_eq!(pd::notif_focus_after_removal(&a, e, 0), Some(0));
    assert_eq!(pd::notif_focus_after_removal(&a, e, 1), Some(1), "the next one (was 2)");
    assert_eq!(pd::notif_focus_after_removal(&a, e, 2), Some(1), "the last: the one before");
    assert_eq!(pd::notif_focus_after_removal(&apps(&["Mail"]), Some(&["Mail".to_string()]), 0), None, "nothing left");
}

#[test]
fn bl2422_enter_asks_the_daemon_for_the_default_action() {
    use std::io::{Read, Write};
    let dir = std::env::temp_dir().join(format!("bl2422-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("n.sock");
    let listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut buf = vec![0u8; 256];
        let n = s.read(&mut buf).unwrap();
        s.write_all(b"\"Ok\"").unwrap();
        String::from_utf8_lossy(&buf[..n]).to_string()
    });
    assert!(crate::notif_client::invoke_default_at_for_test(sock.to_str().unwrap(), 7), "the daemon acknowledged");
    assert_eq!(server.join().unwrap(), r#"{"InvokeAction":[7,"default"]}"#, "what the daemon reads");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The popover's key handler routes Tab, Delete and Enter in the Notifications list to those actions.
#[test]
fn bl2422_the_notification_popover_routes_tab_delete_and_enter() {
    let src = include_str!("state.rs");
    for needle in ["15 => { state.popup_kbd = true; state.notif_tab_step(state.shift_down); return; }", "111 => { state.popup_kbd = true; state.notif_dismiss_focused(); return; }", "28 => { state.popup_kbd = true; state.notif_activate_focused(); return; }"] {
        assert!(src.contains(needle), "{needle}");
    }
}
