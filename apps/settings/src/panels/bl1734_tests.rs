//! BL1734: the Sound pane's device rows lead with a role name and carry the raw description second, and a name the
//! user set is never replaced. Drawn through the real pane (`draw_sound_state`).
use super::*;
use crate::sound::{AppVolume, SoundDevice, SoundDirection, SoundState};

fn dev(id: &str, name: &str, dir: SoundDirection, default: bool) -> SoundDevice {
    SoundDevice { id: id.into(), name: name.into(), is_default: default, direction: dir , latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown}
}

fn state() -> SoundState {
    SoundState {
        volume_percent: 55,
        muted: false,
        default_output: Some("46".into()),
        default_input: Some("51".into()),
        outputs: vec![
            dev("46", "Built-in Audio Analog Stereo", SoundDirection::Output, true),
            dev("47", "TU106 High Definition Audio Controller Digital Stereo (HDMI)", SoundDirection::Output, false),
            dev("48", "G435 Wireless Gaming Headset Analog Stereo", SoundDirection::Output, false),
        ],
        inputs: vec![dev("51", "G435 Wireless Gaming Headset Mono", SoundDirection::Input, true)],
        input_level: 70,
        app_volumes: Vec::<AppVolume>::new(),
    discovering: false,
    }
}

fn labels() -> Vec<(String, String, Option<String>)> {
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    crate::sound_details::reset();
    // BL4964: the raw description lives behind the row's details chevron, so the
    // fixture expands every device row before drawing (the BL1734 contract is
    // measured on the expanded stack, the shipped fold state unchanged).
    for id in ["46", "47", "48", "51"] {
        crate::sound_details::toggle(id);
    }
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(900, 1500);
    frame.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut frame, &theme, &mut font, 272, 60, 596, &state());
    SOUND_LAYOUT.with(|l| l.borrow().clone()).into_iter().filter_map(|i| match i { SoundItem::Label(id, p, s) => Some((id, p, s)), _ => None }).collect()
}

#[test]
fn bl1734_the_sound_pane_shows_role_names_first_and_the_raw_description_second() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
    crate::tenv::set_var("SANKASI_TEST_SERVICE_WPCTL", "false");
    let l = labels();
    let get = |id: &str| l.iter().find(|x| x.0 == id).unwrap().clone();
    assert_eq!((get("46").1.as_str(), get("46").2.as_deref()), ("Speakers", Some("Built-in Audio Analog Stereo")));
    assert_eq!(get("47").1, "HDMI display");
    assert_eq!(get("48").1, "Headphones");
    assert_eq!(get("51").1, "Microphone");
    assert_eq!(get("51").2.as_deref(), Some("G435 Wireless Gaming Headset Mono"));
}

#[test]
fn bl1734_a_user_rename_survives_a_refresh_of_the_pane() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
    crate::tenv::set_var("SANKASI_TEST_SERVICE_WPCTL", "false");
    // the user names the headset (keyed like the pane keys it: no node name from wpctl in this fixture, so the description)
    crate::sound_names::UserNames::set("G435 Wireless Gaming Headset Analog Stereo", "Desk headset").unwrap();
    for _ in 0..3 {
        let l = labels();
        let h = l.iter().find(|x| x.0 == "48").unwrap();
        assert_eq!(h.1, "Desk headset", "the user's name stays");
        assert_eq!(h.2.as_deref(), Some("G435 Wireless Gaming Headset Analog Stereo"), "the raw description stays second");
        assert_eq!(l.iter().find(|x| x.0 == "46").unwrap().1, "Speakers");
    }
}
