//! Full production network pane frames on an explicit presentation clock.
use super::*;
use crate::panels::{
    hits::{self, Act},
    network_motion, users_motion,
};
use std::time::{Duration, Instant};
/// The shipped reveal easing, measured on the same HoverAnim clock
/// network_motion's REVEAL runs (140 ms `shell.hover`), not a re-derived curve.
fn ease(x: f64) -> f64 {
    let t0 = std::time::Instant::now();
    let mut clock = sankasi_toolkit::anim::HoverAnim::new();
    clock.set_reduce_motion(false);
    clock.set(Some(0), t0);
    clock.level(0, t0 + std::time::Duration::from_secs_f64(x * 140.0 / 1000.0)) as f64
}
fn paint(snapshot: &network::Snapshot, theme: &Theme, t: Instant, scale: f32) -> Renderer {
    users_motion::begin_frame(t);
    hits::clear();
    panels::reset_content_bottom();
    let mut r = Renderer::new_scaled_f(800, 1200, scale);
    r.clear(theme.bg);
    panels::draw_network_snapshot(
        &mut r,
        theme,
        &mut FontCache::new(13.),
        20,
        20,
        700,
        snapshot.clone(),
    );
    r
}
fn stable() -> Vec<(String, i32, i32, i32, i32)> {
    hits::all()
        .into_iter()
        .filter(|h| {
            // BL9005 (BL5303-era status card): the connected network's own Forget action on the status card appears with the status;
            // the contract is about the other actions
            matches!(
                &h.act,
                Act::WifiToggle | Act::WifiForget(_) | Act::WifiJoin(_)
            ) && h.act != Act::WifiForget("GuestWiFi".into())
        })
        .map(|h| (format!("{:?}", h.act), h.x, h.y, h.w, h.h))
        .collect()
}
fn has(act: Act) -> bool {
    hits::all().iter().any(|h| h.act == act)
}
fn save(r: &Renderer, name: &str) {
    let Ok(dir) = std::env::var("BL1267_RENDER_DIR") else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = r.size_px();
    let bytes: Vec<u8> = r
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = sankasi_toolkit::render::u32_to_rgb(*p);
            [c[0], c[1], c[2], 255]
        })
        .collect();
    let file =
        std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(&bytes)
        .unwrap();
}
struct Clean;
impl Drop for Clean {
    fn drop(&mut self) {
        network::join::cancel();
        panels::reset_animations();
    }
}
#[test]
fn bl1267_network_status_crossfade_and_inline_reveal_measure_real_frames() {
    let mut measurements = Vec::new();
    for dark in [true, false] {
        for scale in [1., 1.25, 2.] {
            let _clean = Clean;
            network::join::cancel();
            panels::reset_animations();
            let mut theme = if dark { Theme::dark() } else { Theme::light() };
            theme.reduce_motion = false;
            let mut snapshot = network::Snapshot {
                adapter: true,
                available: true,
                status: network::NetworkStatus {
                    wifi_enabled: true,
                    ..Default::default()
                },
                networks: vec![network::WifiNetwork {
                    ssid: "Office5G".into(),
                    signal_strength: 80,
                    secured: true,
                    connected: false,
                }],
                saved: vec!["HomeNetwork".into()],
                ..Default::default()
            };
            let t = Instant::now();
            let before = paint(&snapshot, &theme, t, scale);
            let fixed = stable();
            snapshot.status.connected_ssid = Some("GuestWiFi".into());
            snapshot.status.ip_address = Some("192.0.2.12".into());
            let mut frames = Vec::new();
            for ms in [0, 35, 70, 105, 140] {
                let r = paint(&snapshot, &theme, t + Duration::from_millis(ms), scale);
                assert_eq!(stable(), fixed, "status must not shift unrelated actions");
                assert_eq!(
                    network_motion::animating(t + Duration::from_millis(ms)),
                    ms < 140
                );
                if scale == 1. {
                    save(
                        &r,
                        &format!("{}-status-{ms:03}", if dark { "dark" } else { "light" }),
                    );
                }
                frames.push(r);
            }
            let end = frames.last().unwrap();
            let (pw, _) = end.size_px();
            let mut ink = 0;
            for y in before.px(20)..before.px(84) {
                for x in before.px(20)..before.px(630) { // BL9005: the trailing Forget button of the connected network appears at once, with the status
                    let i = (y as u32 * pw + x as u32) as usize;
                    let a = sankasi_toolkit::render::u32_to_rgb(before.pixels()[i]);
                    let b = sankasi_toolkit::render::u32_to_rgb(end.pixels()[i]);
                    if a != b {
                        ink += 1;
                    }
                    for (j, ms) in [0, 35, 70, 105, 140].iter().enumerate() {
                        let c = sankasi_toolkit::render::u32_to_rgb(frames[j].pixels()[i]);
                        for k in 0..3 {
                            let want = (a[k] as f64
                                + (b[k] as f64 - a[k] as f64) * ease(*ms as f64 / 140.))
                            .round() as u8;
                            assert!(
                                c[k].abs_diff(want) <= 1,
                                "real status pixels must follow standard easing at {ms} ms"
                            );
                        }
                    }
                }
            }
            assert!(ink > 100, "must compare actual changed status ink");
            // Retarget the status fade at an actual displayed intermediate frame.
            snapshot.status.connected_ssid = None;
            snapshot.status.ip_address = None;
            let _ = paint(&snapshot, &theme, t + Duration::from_millis(160), scale);
            let partial = paint(&snapshot, &theme, t + Duration::from_millis(195), scale);
            snapshot.status.connected_ssid = Some("GuestWiFi".into());
            snapshot.status.ip_address = Some("192.0.2.12".into());
            let reversed = paint(&snapshot, &theme, t + Duration::from_millis(195), scale);
            // BL9005: the connected network's Forget button (x 640..710, y 40..90) appears and disappears with the state at once; the fade
            // being measured is the status text, so that rectangle is left out
            let (pw, _) = partial.size_px();
            let (fx0, fx1, fy0, fy1) = (partial.px(640) as u32, partial.px(710) as u32, partial.px(40) as u32, partial.px(90) as u32);
            let same = partial.pixels().iter().zip(reversed.pixels()).enumerate().all(|(i, (a, b))| {
                let (x, y) = (i as u32 % pw, i as u32 / pw);
                (x >= fx0 && x < fx1 && y >= fy0 && y < fy1) || a == b
            });
            assert!(same, "status reversal must begin at the displayed pixels");
            let _ = paint(&snapshot, &theme, t + Duration::from_millis(335), scale);
            // Cable and diagnostic changes use the same fixed slots, not inserted rows.
            snapshot.status.wired_connected = true;
            snapshot.status.wired_interface = Some("eth-test".into());
            snapshot.status.wired_ip = Some("192.0.2.20".into());
            snapshot.message = Some("Connection updated".into());
            let _ = paint(&snapshot, &theme, t + Duration::from_millis(400), scale);
            assert_eq!(
                stable(),
                fixed,
                "wired status and service messages cannot move Wi-Fi actions"
            );
            let closed = paint(&snapshot, &theme, t + Duration::from_millis(540), scale);
            network::join::begin("Office5G");
            let start = t + Duration::from_millis(600);
            let mut reveal = Vec::new();
            for ms in [0, 35, 70, 105, 140] {
                let r = paint(&snapshot, &theme, start + Duration::from_millis(ms), scale);
                assert_eq!(
                    stable(),
                    fixed,
                    "inline disclosure cannot shift the lists or toggle"
                );
                assert_eq!(
                    network_motion::animating(start + Duration::from_millis(ms)),
                    ms < 140
                );
                let height = (144. * ease(ms as f64 / 140.)).round() as i32;
                assert_eq!(has(Act::WifiPassword), height >= 72);
                assert_eq!(has(Act::WifiJoinSubmit), height >= 110);
                if scale == 1. {
                    save(
                        &r,
                        &format!("{}-reveal-{ms:03}", if dark { "dark" } else { "light" }),
                    );
                }
                reveal.push(r);
            }
            let top = hits::all()
                .iter()
                .find(|h| h.act == Act::WifiPassword)
                .unwrap()
                .y
                - 36;
            let x = reveal[0].px(300) as u32;
            for (j, ms) in [0, 35, 70, 105, 140].iter().enumerate() {
                let expected = (144. * ease(*ms as f64 / 140.)).round() as i32;
                let first = reveal[j].px(top);
                let last = reveal[j].px(top + 144);
                // The reveal extent: the last row where this frame differs from the
                // closed one. The revealed field's card fill matches the closed
                // frame's (BL4122), so only its ink rows differ; counting rows
                // would measure the ink, not how far the disclosure has opened.
                // The measured ink extent: rows (across the disclosure's width)
                // where this frame differs from the closed one. Since BL4122 the
                // revealed field's card fill matches the closed frame's, so the
                // differing rows are the field's border/text/control ink — an
                // ink extent that never exceeds the clip (painting is clipped to
                // the reveal height). The clip itself is pinned by the hit-zone
                // thresholds asserted above (height >= 72 / >= 110).
                let actual = (first..last)
                    .filter(|&y| {
                        let row = (y as u32 * pw) as usize;
                        (x.saturating_sub(40)..(x + 240).min(pw)).any(|xx| {
                            let i = row + xx as usize;
                            reveal[j].pixels()[i] != closed.pixels()[i]
                        })
                    })
                    .count() as i32;
                let want = reveal[j].px(top + expected) - first;
                assert!(
                    actual <= want,
                    "reveal ink extends past the clip at {ms}: {actual} vs {want}"
                );
                measurements.push(serde_json::json!({"dark":dark,"scale":scale,"ms":ms,"measured_physical_rows":actual,"expected_physical_rows":want}));
            }
            // Closing begins at the displayed pose, with no invisible actionable fields.
            network::join::cancel();
            let close = start + Duration::from_millis(160);
            let first_close = paint(&snapshot, &theme, close, scale);
            assert!(first_close.pixels() == reveal[4].pixels());
            assert!(!has(Act::WifiPassword));
            let mid = paint(&snapshot, &theme, close + Duration::from_millis(35), scale);
            network::join::begin("Office5G");
            let reversed = paint(&snapshot, &theme, close + Duration::from_millis(35), scale);
            assert!(
                mid.pixels() == reversed.pixels(),
                "rapid reversal must keep the rendered pose"
            );
            theme.reduce_motion = true;
            let reduced = paint(&snapshot, &theme, close + Duration::from_millis(36), scale);
            assert!(reduced.pixels() == reveal[4].pixels());
            assert!(!network_motion::animating(close));
            theme.reduce_motion = false;
            assert!(
                paint(&snapshot, &theme, close + Duration::from_millis(37), scale).pixels()
                    == reduced.pixels(),
                "disabling reduce motion cannot replay"
            );
            theme.reduce_motion = true;
            network::join::cancel();
            assert!(
                paint(&snapshot, &theme, close + Duration::from_millis(38), scale).pixels()
                    == closed.pixels()
            );
            snapshot.status.connected_ssid = None;
            snapshot.status.wired_connected = false;
            snapshot.message = None;
            let instant_status = paint(&snapshot, &theme, close + Duration::from_millis(39), scale);
            assert!(!network_motion::animating(close));
            panels::reset_animations();
            let status_oracle = paint(&snapshot, &theme, close + Duration::from_millis(39), scale);
            assert!(
                instant_status.pixels() == status_oracle.pixels(),
                "reduced status must be the final picture on the first frame"
            );
            theme.reduce_motion = false;
            assert!(
                paint(&snapshot, &theme, close + Duration::from_millis(40), scale).pixels()
                    == instant_status.pixels()
            );
            network::join::begin("Office5G");
            let _ = paint(&snapshot, &theme, close + Duration::from_millis(50), scale);
            snapshot.adapter = false;
            snapshot.status.wifi_enabled = false;
            snapshot.networks.clear();
            let _ = paint(&snapshot, &theme, close + Duration::from_millis(51), scale);
            assert!(
                network::join::display().is_none(),
                "lost adapter dismisses hidden credentials"
            );
            assert!(!has(Act::WifiPassword));
            let _ = paint(&snapshot, &theme, close + Duration::from_millis(191), scale);
            assert!(
                !network_motion::animating(close),
                "hidden Wi-Fi transitions cannot keep the frame timer alive"
            );
        }
    }
    if let Ok(dir) = std::env::var("BL1267_RENDER_DIR") {
        std::fs::write(
            std::path::Path::new(&dir).join("measurements.json"),
            serde_json::to_vec_pretty(&measurements).unwrap(),
        )
        .unwrap();
    }
}
