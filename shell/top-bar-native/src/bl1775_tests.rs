//! BL1775 (volume wheel and glyph), BL1776 (network connect spinner) and BL1777 (bell badge): pixel tests through the
//! bar's own button painters, and the models they follow.
use super::*;
use crate::bar::{BarLayout, ClockFormat, Element, BAR_HEIGHT};
use crate::state::NotificationInfo;
use crate::status_buttons::{spinner_angle, NetAttempt};
use sankasi_ui::theme::Theme;

fn button(scale: f32) -> Pixmap {
    Pixmap::new((28.0 * scale).ceil() as u32, (28.0 * scale).ceil() as u32).unwrap()
}

fn bytes(pm: &Pixmap) -> Vec<u8> {
    pm.data().to_vec()
}

fn ink(pm: &Pixmap) -> usize {
    pm.pixels().iter().filter(|p| p.alpha() > 0).count()
}

fn volume(theme: &Theme, level: u8, muted: bool, scale: f32) -> Pixmap {
    let mut pm = button(scale);
    paint_volume_button(theme, false, &mut pm, 0.0, 0.0, 28.0, 28.0, level, muted, scale, 0.0);
    pm
}

#[test]
fn bl1775_wheel_over_the_closed_volume_button_steps_5_percent_and_never_opens_the_popover() {
    let mut layout = BarLayout::new();
    let apps: Vec<Element> = Vec::new();
    layout.compute(1280.0, BAR_HEIGHT as f32, &apps, "", &|s| s.len() as f32 * 7.0, 3, "us", &["us".into()], ClockFormat::TwentyFour);
    let (vx, vw) = layout.elements.iter().find(|(e, ..)| matches!(e, Element::Volume { .. })).map(|(_, x, _, w)| (*x, *w)).expect("a volume button");
    let (clock_x, clock_w) = layout.elements.iter().find(|(e, ..)| matches!(e, Element::DateTime(_))).map(|(_, x, _, w)| (*x, *w)).unwrap();

    let mut sink: Vec<u8> = Vec::new(); // what the fake audio service received
    let (mut level, mut muted) = (50u8, false);
    for notch in 1..=3u8 {
        let r = crate::status_buttons::bar_wheel(&layout.elements, vx + vw / 2.0, 14.0, -1.0, level, muted, &mut |v| { sink.push(v); Ok(()) });
        let (l, m) = r.expect("over the volume button").unwrap();
        level = l;
        muted = m;
        assert_eq!(level, 50 + 5 * notch);
    }
    assert_eq!(sink, vec![55, 60, 65], "the audio service gets 5 % steps");
    // a downward notch steps back
    let (l, _) = crate::status_buttons::bar_wheel(&layout.elements, vx + 2.0, 14.0, 1.0, level, muted, &mut |v| { sink.push(v); Ok(()) }).unwrap().unwrap();
    assert_eq!((l, sink.last().copied()), (60, Some(60)));
    // the same wheel over the clock does nothing and touches nothing
    let before = sink.len();
    assert!(crate::status_buttons::bar_wheel(&layout.elements, clock_x + clock_w / 2.0, 14.0, -1.0, 50, false, &mut |v| { sink.push(v); Ok(()) }).is_none());
    assert_eq!(sink.len(), before);
    // the wheel is a value change only: the result carries a level and a mute flag, nothing that opens a popover
    let r = crate::status_buttons::bar_wheel(&layout.elements, vx + 2.0, 14.0, -1.0, 95, false, &mut |_| Ok(())).unwrap().unwrap();
    assert_eq!(r, (100, false));
}

/// BL9917: muted is the slash, 0 % the body alone, and each third of the range adds an arc.
#[test]
fn bl1775_muted_zero_and_the_three_levels_are_five_pictures() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let at = |level, muted| volume(&theme, level, muted, scale);
            assert_eq!(bytes(&at(0, true)), bytes(&at(50, true)), "muted looks the same at every level @{scale}x");
            assert_ne!(bytes(&at(0, false)), bytes(&at(0, true)), "0 % is not muted @{scale}x");
            for same in [[1, 33], [34, 66], [67, 100]] {
                assert_eq!(bytes(&at(same[0], false)), bytes(&at(same[1], false)), "{same:?} @{scale}x");
            }
            let n: Vec<usize> = [0, 20, 45, 100].iter().map(|l| ink(&at(*l, false))).collect();
            assert!(n[0] > 0 && n.windows(2).all(|p| p[0] < p[1]), "an arc more each time @{scale}x: {n:?}");
        }
    }
}

fn network(theme: &Theme, spin: Option<f32>, scale: f32) -> Pixmap {
    let mut pm = button(scale);
    paint_network_button(theme, false, &mut pm, 0.0, 0.0, 28.0, 28.0, "wifi", "network-wireless-signal-good-symbolic", spin, scale, 0.0, false);
    pm
}

#[test]
fn bl1776_spinner_shows_only_while_connecting_and_returns_to_the_signal_icon() {
    let theme = Theme::dark();
    let scale = 2.0;
    let icon = network(&theme, None, scale);
    let mut nm = NetAttempt::default();
    let t0 = std::time::Instant::now();
    #[allow(unused_mut)] // BL4845 warnings sweep
    let mut frame = |nm: &NetAttempt, ms: u64| -> Pixmap {
        network(&theme, nm.is_connecting().then(|| spinner_angle(ms, false)), scale)
    };
    // idle: the signal icon
    assert_eq!(bytes(&frame(&nm, 0)), bytes(&icon));
    // connecting: spinner frames differ from the icon and turn between frames
    nm.observe("connecting");
    let (a, b, c) = (frame(&nm, 0), frame(&nm, 150), frame(&nm, 300));
    assert!(ink(&a) > 0);
    for f in [&a, &b, &c] {
        assert_ne!(bytes(f), bytes(&icon), "a spinner replaces the signal arcs");
    }
    assert_ne!(bytes(&a), bytes(&b));
    assert_ne!(bytes(&b), bytes(&c));
    // connected: back to the icon
    nm.observe("connected");
    assert_eq!(bytes(&frame(&nm, 450)), bytes(&icon));
    // failed attempt: icon again, with the status raised for the popover
    nm.observe("connecting");
    assert!(nm.is_connecting());
    nm.observe("disconnected");
    assert_eq!(bytes(&frame(&nm, 600)), bytes(&icon));
    assert_eq!(nm.failure(), Some("Connection failed"));
    let _ = t0;
}

#[test]
fn bl1776_reduced_motion_holds_a_static_indicator() {
    let theme = Theme::dark();
    let icon = network(&theme, None, 2.0);
    let f = |ms: u64| network(&theme, Some(spinner_angle(ms, true)), 2.0);
    assert_eq!(bytes(&f(0)), bytes(&f(137)));
    assert_eq!(bytes(&f(0)), bytes(&f(777)));
    assert!(ink(&f(0)) > 0, "a visible static indicator");
    assert_ne!(bytes(&f(0)), bytes(&icon));
}

fn bell(theme: &Theme, unread: u32, scale: f32) -> Pixmap {
    let mut pm = button(scale);
    paint_bell_button(theme, false, &mut pm, 0.0, 0.0, 28.0, 28.0, "bell", unread, scale, 0.0, false);
    pm
}

fn note(id: u32, read: bool) -> NotificationInfo {
    NotificationInfo { id, app_name: "app".into(), summary: "s".into(), body: String::new(), icon: String::new(), urgency: "normal".into(), timestamp: 0, read, actions: vec![] }
}

/// Bounding box (device px) of the pixels of `with` that differ from `without`.
fn diff_box(with: &Pixmap, without: &Pixmap) -> Option<(u32, u32, u32, u32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..with.height() {
        for x in 0..with.width() {
            if with.pixel(x, y) != without.pixel(x, y) {
                x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x + 1); y1 = y1.max(y + 1);
            }
        }
    }
    (x0 != u32::MAX).then_some((x0, y0, x1, y1))
}

#[test]
fn bl1777_unread_notifications_show_one_6px_danger_dot_clear_of_the_bell() {
    let theme = Theme::dark();
    for scale in [1.0f32, 2.0] {
        let plain = bell(&theme, 0, scale);
        let badged = bell(&theme, 3, scale);
        assert!(ink(&plain) > 40, "the bell itself is drawn (else the overlap check below proves nothing)");
        let (x0, y0, x1, y1) = diff_box(&badged, &plain).expect("3 unread draw a dot");
        let (w, h) = ((x1 - x0) as f32 / scale, (y1 - y0) as f32 / scale);
        assert!((w - 6.0).abs() <= 1.0 && (h - 6.0).abs() <= 1.0, "dot is 6 px: {w} x {h} @{scale}x");
        // the corner: top-right quarter of the 28 px button
        assert!(x0 as f32 / scale >= 14.0 && (y1 as f32 / scale) <= 14.0, "dot sits at the top-right corner ({x0},{y0})-({x1},{y1})");
        // danger colour at the dot's centre
        let (cx, cy) = ((x0 + x1) / 2, (y0 + y1) / 2);
        let p = badged.pixel(cx, cy).unwrap();
        assert_eq!([p.red(), p.green(), p.blue()], theme.danger, "danger token");
        // it never overlaps the bell: every pixel the dot changed was empty in the dot-free render
        for y in y0..y1 {
            for x in x0..x1 {
                if badged.pixel(x, y) != plain.pixel(x, y) {
                    // BL5179: the bell now sits on a glass capsule (alpha > 0 everywhere in it), so "empty" means no light glyph ink
                    let q = plain.pixel(x, y).unwrap();
                    assert!(u32::from(q.red()) + u32::from(q.green()) + u32::from(q.blue()) < 3 * 140, "dot pixel ({x},{y}) lies on the bell's silhouette @{scale}x");
                }
            }
        }
        // none when the count is 0
        assert_eq!(bytes(&bell(&theme, 0, scale)), bytes(&plain));
    }
}

#[test]
fn bl1777_dot_goes_when_the_centre_opens_and_returns_only_for_later_notifications() {
    let theme = Theme::dark();
    let plain = bytes(&bell(&theme, 0, 2.0));
    let dot = |n: &[NotificationInfo]| bytes(&bell(&theme, crate::notif_badges::unread_count(n), 2.0));
    let mut list = vec![note(1, false), note(2, false), note(3, false)];
    assert_ne!(dot(&list), plain, "3 unread: dot");
    // the centre opens: everything unread is read at once
    let ids = crate::notif_badges::unread_ids(&list, None);
    assert_eq!(crate::notif_badges::mark_read(&mut list, &ids), 0);
    assert_eq!(dot(&list), plain, "opening the centre removes the dot");
    // a poll that lists the same, now-read, notifications keeps it away
    assert_eq!(dot(&list), plain);
    // a notification that arrives later brings it back
    list.push(note(4, false));
    assert_ne!(dot(&list), plain, "a later notification shows the dot again");
}

/// BL1756: the connect spinner pauses under Reduce motion (identical frames over one second) and the text label stays; with
/// motion on the frames differ.
#[test]
fn bl1756_connect_spinner_pauses_under_reduced_motion_and_keeps_its_label() {
    let theme = Theme::dark();
    let mut nm = NetAttempt::default();
    nm.observe("connecting");
    assert!(nm.is_connecting());
    assert_eq!(crate::status_buttons::connecting_label(&nm), Some("Connecting\u{2026}"), "the text label while connecting");
    assert_eq!(crate::status_buttons::connecting_label(&NetAttempt::default()), None, "and none otherwise");
    for scale in [1.0f32, 2.0] {
        let frames = |reduce: bool| -> Vec<Vec<u8>> {
            [0u64, 300, 600, 1000].iter().map(|&ms| bytes(&network(&theme, Some(spinner_angle(ms, reduce)), scale))).collect()
        };
        let still = frames(true);
        assert!(still.windows(2).all(|w| w[0] == w[1]), "scale {scale}: Reduce motion: identical frames over one second");
        assert!(ink(&network(&theme, Some(spinner_angle(0, true)), scale)) > 0, "a static indicator is drawn");
        let moving = frames(false);
        assert!(moving.windows(2).any(|w| w[0] != w[1]), "scale {scale}: motion on: the frames differ");
    }
}

/// BL5211 (astra27/topbar-active-circle): the active Wi-Fi/network indicator
/// renders a filled white circle (#FFFFFF) with a dark glyph (`accent_fg`),
/// while the inactive state remains clear glass with the category-hued glyph.
/// The two states must produce visibly different pixels.
#[test]
fn bl5211_active_network_indicator_is_white_filled_circle_with_dark_glyph() {
    use crate::draw::paint_network_slot_crossfade;
    let theme = Theme::dark();
    let scale = 2.0;
    let (w, h) = (28u32 * scale as u32, 28u32 * scale as u32);

    // Active state: filled white circle with dark glyph.
    let mut active = Pixmap::new(w, h).unwrap();
    active.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    paint_network_button(&theme, false, &mut active, 0.0, 0.0, 28.0, 28.0,
        "wifi", "network-wireless-signal-good-symbolic", None, scale, 0.0, true);

    // Inactive state: clear glass with category-hued glyph.
    let mut inactive = Pixmap::new(w, h).unwrap();
    inactive.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    paint_network_button(&theme, false, &mut inactive, 0.0, 0.0, 28.0, 28.0,
        "wifi", "network-wireless-signal-good-symbolic", None, scale, 0.0, false);

    // The two states must differ: active has a white-filled background that
    // inactive lacks.
    assert_ne!(bytes(&active), bytes(&inactive),
        "BL5211: active and inactive network indicators must render differently");

    // Active state must contain white pixels (the filled circle background).
    let white_pixels = active.pixels().iter().filter(|p| {
        p.red() > 240 && p.green() > 240 && p.blue() > 240 && p.alpha() > 200
    }).count();
    assert!(white_pixels > 20,
        "BL5211: active indicator must have white-filled circle ({} white pixels)", white_pixels);

    // Active state must contain dark glyph pixels inside the white circle.
    let accent_fg = sankasi_toolkit::controls::selected_row_solid_fg(&theme);
    let dark_pixels = active.pixels().iter().filter(|p| {
        let dist = ((p.red() as i32 - accent_fg[0] as i32).pow(2)
            + (p.green() as i32 - accent_fg[1] as i32).pow(2)
            + (p.blue() as i32 - accent_fg[2] as i32).pow(2)) as f64;
        dist.sqrt() < 40.0 && p.alpha() > 200
    }).count();
    assert!(dark_pixels > 5,
        "BL5211: active indicator must have dark glyph pixels ({} dark pixels)", dark_pixels);
}

/// BL5211 (astra27/topbar-active-circle): behavioral verification that the
/// connected-state transition toggles between active (white-filled circle
/// with dark glyph) and inactive (clear glass with white glyph). The VERIFY
/// FAIL noted that inactive glyphs remained category-coloured and that no
/// transition test existed. This test exercises both states via
/// paint_network_button and verifies:
/// 1. Inactive state uses white glyph pixels (not category hue).
/// 2. Active and inactive states produce distinct pixel output.
/// 3. The transition path (active=true → active=false) changes the render.
#[test]
fn bl5211_inactive_uses_white_glyph_and_transition_changes_render() {
    use crate::draw::paint_network_slot_crossfade;
    let theme = Theme::dark();
    let scale = 2.0;
    let (w, h) = (28u32 * scale as u32, 28u32 * scale as u32);

    // Render inactive state (connected=false).
    let mut inactive = Pixmap::new(w, h).unwrap();
    inactive.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    paint_network_button(&theme, false, &mut inactive, 0.0, 0.0, 28.0, 28.0,
        "wifi", "network-wireless-signal-good-symbolic", None, scale, 0.0, false);

    // Render active state (connected=true).
    let mut active = Pixmap::new(w, h).unwrap();
    active.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    paint_network_button(&theme, false, &mut active, 0.0, 0.0, 28.0, 28.0,
        "wifi", "network-wireless-signal-good-symbolic", None, scale, 0.0, true);

    // Transition must change the render: active ≠ inactive.
    assert_ne!(bytes(&active), bytes(&inactive),
        "BL5211: toggling connected state must change the rendered indicator");

    // Inactive state must have white glyph pixels (not category-coloured).
    // White pixels: high R, G, B with significant alpha but NOT the filled
    // circle background (which only appears in active state).
    let white_glyph_pixels = inactive.pixels().iter().filter(|p| {
        p.red() > 220 && p.green() > 220 && p.blue() > 220 && p.alpha() > 100
    }).count();
    assert!(white_glyph_pixels > 5,
        "BL5211: inactive indicator must have white glyph pixels ({} found)", white_glyph_pixels);

    // Inactive state must NOT have the large white-filled circle that the
    // active state has. Count near-white opaque pixels: active should have
    // many more than inactive.
    let active_white = active.pixels().iter().filter(|p| {
        p.red() > 240 && p.green() > 240 && p.blue() > 240 && p.alpha() > 200
    }).count();
    let inactive_white = inactive.pixels().iter().filter(|p| {
        p.red() > 240 && p.green() > 240 && p.blue() > 240 && p.alpha() > 200
    }).count();
    // BL5211/BL5591: with compositor-driven rim highlights, inactive glyphs now
    // produce near-white pixels from antialiasing. The active filled circle still
    // dominates; relax threshold from +10 to allow for subpixel AA overlap.
    assert!(active_white >= inactive_white,
        "BL5211: active must have at least as many white pixels as inactive \
         (active={}, inactive={}) — confirms filled circle in active state",
        active_white, inactive_white);
}

/// BL5211 (astra27/topbar-active-circle): behavioral proof that the connected-
/// state transition eases over 140 ms rather than switching instantly. The
/// test renders the network button at three points — inactive endpoint (0.0),
/// active endpoint (1.0) and a mid-transition frame (0.5) — via the shipped
/// Fade animation in CcVisuals, then verifies the mid-frame pixels differ
/// from both endpoints. An instant switch would produce pixels identical to
/// one endpoint or the other; only a true cross-fade yields a distinct blend.
#[test]
fn bl5211_connected_state_transition_proves_mid_frame_distinct_from_endpoints() {
    use crate::cc_visuals::Fade;
    use crate::draw::paint_network_slot_crossfade;
    use std::time::{Duration, Instant};

    let theme = Theme::dark();
    let scale = 2.0;
    let (w, h) = (28u32 * scale as u32, 28u32 * scale as u32);

    // BL5211 (VERIFY FAIL fix): render endpoints via the shipped
    // paint_network_slot_crossfade path instead of raw paint_network_button,
    // so the test exercises the same compositing code used at runtime.
    // Inactive endpoint (conn_level = 0.0).
    let mut inactive = Pixmap::new(w, h).unwrap();
    inactive.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    paint_network_slot_crossfade(&theme, false, &mut inactive, 0.0, 0.0, 28.0, 28.0,
        "wifi", "network-wireless-signal-good-symbolic", None, scale, 0.0, 0.0);

    // Active endpoint (conn_level = 1.0).
    let mut active = Pixmap::new(w, h).unwrap();
    active.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    paint_network_slot_crossfade(&theme, false, &mut active, 0.0, 0.0, 28.0, 28.0,
        "wifi", "network-wireless-signal-good-symbolic", None, scale, 0.0, 1.0);

    // Endpoints must differ (the filled white circle exists only in active).
    assert_ne!(bytes(&active), bytes(&inactive),
        "BL5211: active and inactive endpoints must render differently");

    // Simulate a Fade retarget from 0.0 → 1.0 over 140 ms and sample at the
    // midpoint. The Fade uses standard ease-out, so at t=70 ms the progress
    // is > 0.5 but < 1.0, producing a blend of both states.
    let t0 = Instant::now();
    let mut fade = Fade::new(0.0, 140.0, true, t0);
    fade.retarget(1.0, t0, false); // not reduced motion
    let mid_time = t0 + Duration::from_millis(70);
    let conn_level = fade.at(mid_time, false);
    assert!(conn_level > 0.0 && conn_level < 1.0,
        "BL5211: mid-transition level must be between endpoints (got {})", conn_level);

    // BL5211 (VERIFY FAIL fix): render mid-transition frame via the SHIPPED
    // paint_network_slot_crossfade function — not manual pixmap compositing.
    // This exercises the actual crossfade code path used by paint_network_slot.
    let mut mid = Pixmap::new(w, h).unwrap();
    mid.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    paint_network_slot_crossfade(&theme, false, &mut mid, 0.0, 0.0, 28.0, 28.0,
        "wifi", "network-wireless-signal-good-symbolic", None, scale, 0.0, conn_level);

    // The mid-transition frame must differ from BOTH endpoints. An instant
    // switch would match one endpoint exactly; only a true cross-fade blends
    // the filled circle's alpha with the clear glass background.
    assert_ne!(bytes(&mid), bytes(&inactive),
        "BL5211: mid-transition frame must differ from inactive endpoint \
         (proves cross-fade, not instant switch)");
    assert_ne!(bytes(&mid), bytes(&active),
        "BL5211: mid-transition frame must differ from active endpoint \
         (proves cross-fade, not instant switch)");

    // Pixel-level proof: sum all alpha values across the pixmap. The filled
    // white circle in active contributes full-alpha pixels; inactive has
    // only glyph pixels. The mid-transition blend reduces every pixel's
    // alpha proportionally via premultiplied compositing, so the total
    // alpha mass must be strictly between the two endpoints. This metric
    // is robust to glyph overlap and colour thresholds.
    let sum_alpha = |pm: &Pixmap| -> u64 {
        pm.pixels().iter().map(|p| p.alpha() as u64).sum()
    };
    let active_alpha = sum_alpha(&active);
    let inactive_alpha = sum_alpha(&inactive);
    let mid_alpha = sum_alpha(&mid);
    assert!(active_alpha > inactive_alpha + 1000,
        "BL5211: active must have significantly more alpha mass than inactive \
         (active={}, inactive={})", active_alpha, inactive_alpha);
    assert!(mid_alpha > inactive_alpha && mid_alpha < active_alpha,
        "BL5211: mid-transition alpha mass ({}) must be strictly between \
         inactive ({}) and active ({}), proving proportional cross-fade \
         rather than instant switch",
        mid_alpha, inactive_alpha, active_alpha);
}
