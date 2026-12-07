use super::*;
use crate::interact::{Hit, Outcome};
use crate::network_setup::{self as network, Request, Snapshot};

fn paint(state: &InstallerState, theme: &Theme, w: u32, h: u32) -> (Renderer, serde_json::Value) {
    let mut image = Renderer::new(w, h);
    draw_frame(&mut image, theme, &mut FontCache::new(16.0), state);
    let hits = serde_json::from_str(&interact::dump_json("Network", (0., 0.))).unwrap();
    (image, hits)
}
fn click(state: &mut InstallerState, target: Hit, w: u32, h: u32) {
    let (_, hits) = paint(state, &Theme::dark(), w, h);
    let hit = hits["hits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["hit"] == format!("{target:?}"))
        .expect("painted control");
    let x = hit["x"].as_i64().unwrap() + hit["w"].as_i64().unwrap() / 2;
    let y = hit["y"].as_i64().unwrap() + hit["h"].as_i64().unwrap() / 2;
    assert_eq!(interact::hit_at(x as i32, y as i32), Some(target.clone()));
    state.apply_hit(interact::hit_at(x as i32, y as i32).unwrap());
}

#[test]
fn bl1217_actual_welcome_click_password_connect_and_continue_handoff() {
    let mut state = demo_state();
    state.step = Step::Welcome;
    state.advance(); // BL4457: the language screen is followed by the time zone
    assert_eq!(state.step, Step::Timezone);
    state.advance(); // BL4328: then the Network screen
    assert_eq!(state.step, Step::Network);
    let request = state.network.pending.take().unwrap();
    assert!(matches!(request, Request::Refresh));
    state.network.apply(network::run(request, true), true);
    click(&mut state, Hit::NetworkSelect(1), 1280, 800);
    state.type_text("private-secret");
    click(&mut state, Hit::NetworkConnect, 1280, 800);
    assert!(state.network.connecting);
    assert!(state.network.password.is_empty());
    assert!(
        !state.advance(),
        "cannot leave while activation is in progress"
    );
    assert_eq!(state.apply_hit(Hit::NetworkOffline), Outcome::None);
    state.try_back();
    assert_eq!(state.step, Step::Network);
    let request = state.network.pending.take().unwrap();
    state.network.apply(network::run(request, true), true);
    assert!(state.network.snapshot.connected());
    click(&mut state, Hit::Next, 1280, 800);
    // BL4741: the keyboard layout is asked before the account
    assert_eq!(state.step, Step::KeyboardLayout);
    assert!(!state.offline);
    let config = state.to_install_config().unwrap();
    assert_eq!(config.network_profiles.len(), 1);
    assert!(config.network_profiles[0]
        .keyfile()
        .contains("private-secret"));
}

#[test]
fn bl1217_offline_and_failed_connection_do_not_claim_success() {
    let mut state = demo_state();
    state.step = Step::Welcome; // BL4328: the language screen (the first is the Intro)
    handle_key(&mut state, 49); // N opens the optional network page.
    state.network.pending.take();
    state
        .network
        .apply(Err("Network service unavailable".into()), false);
    state.network.snapshot = Snapshot::default();
    // BL4328: Next never blocks on the network question; Skip (F6) is the offline answer and goes on to the account
    handle_key(&mut state, 64); // F6 continues offline.
    assert_eq!(state.step, Step::UserSetup);
    assert!(state.offline);
    assert!(state
        .to_install_config()
        .unwrap()
        .network_profiles
        .is_empty());
}

#[test]
fn bl1217_network_controls_fit_and_password_pixels_are_masked_in_both_themes() {
    for theme in [Theme::dark(), Theme::light()] {
        for (w, h) in [(960, 540), (900, 640), (1280, 800), (1920, 1080)] {
            let mut state = demo_state();
            state.step = Step::Network;
            state.network.password = "abcdefgh".into();
            let (a, hits) = paint(&state, &theme, w, h);
            state.network.password = "zyxwvuts".into();
            let (b, _) = paint(&state, &theme, w, h);
            assert_eq!(
                a.pixels(),
                b.pixels(),
                "equal-length secrets must paint identical bullets"
            );
            assert!(!hits.to_string().contains("abcdefgh"));
            let controls = hits["hits"].as_array().unwrap();
            for required in [
                "NetworkSelect(0)",
                "NetworkSelect(1)",
                "NetworkRefresh(false)",
                "NetworkConnect",
                "NetworkOffline",
                "Focus(0)",
                "Next",
            ] {
                let control = controls
                    .iter()
                    .find(|v| v["hit"] == required)
                    .unwrap_or_else(|| panic!("missing {required} at {w}x{h}"));
                let (x, y, cw, ch) = (
                    control["x"].as_i64().unwrap(),
                    control["y"].as_i64().unwrap(),
                    control["w"].as_i64().unwrap(),
                    control["h"].as_i64().unwrap(),
                );
                assert!(
                    x >= 0 && y >= 0 && x + cw <= w as i64 && y + ch <= h as i64,
                    "{required}: {control}"
                );
                assert_eq!(
                    interact::hit_at((x + cw / 2) as i32, (y + ch / 2) as i32)
                        .map(|hit| format!("{hit:?}")),
                    Some(required.into()),
                    "occluded {required}"
                );
            }
            state.network.password.clear();
            let (empty, _) = paint(&state, &theme, w, h);
            assert_ne!(
                a.pixels(),
                empty.pixels(),
                "password field must actually paint"
            );
        }
    }
}

#[test]
fn bl1217_fractional_network_painter_keeps_logical_control_geometry() {
    let mut state = demo_state();
    state.step = Step::Network;
    state.network.password = "masked-password".into();
    let mut reference = None;
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut image = Renderer::new_scaled_f(900, 640, scale);
        draw_frame(
            &mut image,
            &Theme::dark(),
            &mut FontCache::new(16.0),
            &state,
        );
        assert_eq!(
            image.size_px(),
            (
                (900.0 * scale).round() as u32,
                (640.0 * scale).round() as u32
            )
        );
        let hits = interact::dump_json("Network", (0., 0.));
        if let Some(ref expected) = reference {
            assert_eq!(&hits, expected);
        } else {
            reference = Some(hits);
        }
    }
}

#[test]
fn bl1217_regular_timezone_network_summary_flow_keeps_upstream_navigation() {
    let mut state = demo_state();
    state.step = Step::Timezone;
    assert!(state.advance());
    assert_eq!(state.step, Step::Network);
    assert!(state.network.early_setup, "the one Network ask");
    let request = state.network.pending.take().unwrap();
    state.network.apply(network::run(request, true), true);
    assert!(
        state.advance(),
        "regular Next retains the upstream offline skip"
    );
    assert_eq!(state.step, Step::KeyboardLayout, "BL4741: the keyboard layout is asked before the account");
    assert!(state.offline && state.network_configured);
    state.go_back();
    assert_eq!(state.step, Step::Network);
    state.go_back();
    assert_eq!(state.step, Step::Timezone, "BL4457: Network goes back to the time zone");
    state.go_back();
    assert_eq!(state.step, Step::Welcome);
}
