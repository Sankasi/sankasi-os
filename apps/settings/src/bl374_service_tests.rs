//! BL374 runs the production subprocess/parsers and actual pane controls against
//! stateful CLI service doubles, without touching a host audio or power service.
use crate::{
    panels::hits::{self, Act},
    power::{self, PowerProfile},
    sound,
};
use serde_json::{json, Value};
use std::{fs, os::unix::fs::PermissionsExt};

const WP_STATUS: &str = "PipeWire 'pipewire-0'\nAudio\n ├─ Devices:\n │  9. Audio Controller\n ├─ Sinks:\n │  *   42. Speakers [vol: 0.37]\n │      43. USB Speakers [vol: 0.81]\n ├─ Sources:\n │  *   50. USB Microphone [vol: 0.64]\n ├─ Filters:\n │      99. Filter node\n └─ Streams:\nVideo\n ├─ Sources:\n │     120. Camera\nSettings\n └─ Default Configured Devices:\n         0. Audio/Sink speakers\n";
const BATTERY: &str = "  native-path: DisplayDevice\n  power supply: yes\n  battery\n    present: yes\n    state: discharging\n    percentage: 72.5%\n    time to empty: 2.4 hours\n";

struct Services(tempfile::TempDir);
impl Services {
    fn new() -> Self {
        let this = Self(tempfile::tempdir().unwrap());
        let program = r#"#!/usr/bin/python3 -I
import json, os, pathlib, sys
root=pathlib.Path(sys.argv[0]).parent
path=root/'state.json'
s=json.loads(path.read_text())
tool=pathlib.Path(sys.argv[0]).name
a=sys.argv[1:]
s['calls'].append({'tool':tool,'args':a,'locale':os.environ.get('LC_ALL')})
def save(): path.write_text(json.dumps(s))
if tool+' '+a[0] in s['fail']:
    save(); print(s.get('failure_message','service rejected request'),file=sys.stderr); sys.exit(s.get('failure_code',1))
if tool=='wpctl':
    if a[0]=='status': print(s['status'])
    elif a[0]=='--version': print('wpctl mock')
    elif a[0]=='get-volume':
        # BL9615: the pane's Input Volume control targets the acknowledged source's id (50), not the placeholder
        key='source' if a[1] in ('@DEFAULT_AUDIO_SOURCE@','50') else 'sink'
        if s[key] is None: save(); sys.exit(3)
        print(s[key])
    elif a[0]=='set-volume':
        key='source' if a[1] in ('@DEFAULT_AUDIO_SOURCE@','50') else 'sink'
        s[key]='Volume: %.2f' % (float(a[2].rstrip('%'))/100 if a[2].endswith('%') else float(a[2]))
    elif a[0]=='set-default':
        if a[1]=='43': s['status']=s['status'].replace('*   42.','    42.').replace('    43.','*   43.')
    elif a[0]=='set-mute':
        s['sink']=s['sink'].replace(' [MUTED]','') if '[MUTED]' in s['sink'] else s['sink']+' [MUTED]'
elif tool=='powerprofilesctl':
    if a[0]=='get': print(s['profile'])
    elif a[0]=='list':
        for profile in s['profiles']: print((' * ' if profile==s['profile'] else '   ')+profile+':\n    Driver: placeholder')
    elif a[0]=='set' and not s['ignore_profile']: s['profile']=a[1]
elif tool=='upower': print(s['battery'])
save()
"#;
        for tool in ["wpctl", "powerprofilesctl", "upower"] {
            let path = this.0.path().join(tool);
            fs::write(&path, program).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            crate::tenv::set_var(
                &format!("SANKASI_TEST_SERVICE_{}", tool.to_ascii_uppercase()),
                &path,
            );
        }
        this.write(json!({"status":WP_STATUS,"sink":"Volume: 0.37","source":"Volume: 0.64","profile":"balanced","profiles":["balanced","power-saver"],"battery":BATTERY,"calls":[],"fail":[],"ignore_profile":false}));
        sound::remove_fake();
        power::remove_fake_power();
        this
    }
    fn read(&self) -> Value {
        serde_json::from_slice(&fs::read(self.0.path().join("state.json")).unwrap()).unwrap()
    }
    fn write(&self, state: Value) {
        fs::write(
            self.0.path().join("state.json"),
            serde_json::to_vec(&state).unwrap(),
        )
        .unwrap();
    }
    fn change(&self, key: &str, value: Value) {
        let mut state = self.read();
        state[key] = value;
        self.write(state);
    }
    fn called(&self, tool: &str, args: &[&str]) -> bool {
        self.read()["calls"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["tool"] == tool && c["args"] == json!(args))
    }
}
impl Drop for Services {
    fn drop(&mut self) {
        for tool in ["WPCTL", "POWERPROFILESCTL", "UPOWER"] {
            crate::tenv::remove_var(&format!("SANKASI_TEST_SERVICE_{tool}"));
        }
        sound::remove_fake();
        power::remove_fake_power();
        power::remove_fake_battery_history();
    }
}

#[test]
fn bl374_sound_real_boundary_lists_audio_only_and_actual_controls_set_volume_and_devices() {
    let services = Services::new();
    let mut pane = crate::pane_clicks::open("Sound");
    let state = sound::get_state();
    assert_eq!(
        state
            .outputs
            .iter()
            .map(|d| d.id.as_str())
            .collect::<Vec<_>>(),
        vec!["42", "43"]
    );
    assert_eq!(
        state
            .inputs
            .iter()
            .map(|d| d.id.as_str())
            .collect::<Vec<_>>(),
        vec!["50"]
    );
    assert_eq!((state.volume_percent, state.input_level), (37, 64));
    assert!(crate::pane_clicks::click(
        &mut pane,
        &Act::SoundDevice("43".into())
    ));
    assert!(services.called("wpctl", &["set-default", "43"]));
    assert_eq!(sound::get_state().default_output.as_deref(), Some("43"));
    crate::pane_clicks::redraw(&pane);
    let hit = hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::Volume { .. }))
        .unwrap();
    let Act::Volume { track_x, track_w } = hit.act else {
        unreachable!()
    };
    pane.handle_click(track_x + track_w * 3 / 4, hit.y + hit.h / 2);
    assert!(services.called("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", "75%"]));
    assert_eq!(sound::get_state().volume_percent, 75);
    crate::pane_clicks::redraw(&pane);
    let hit = hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::InputVolume { .. }))
        .unwrap();
    let Act::InputVolume { track_x, track_w } = hit.act else {
        unreachable!()
    };
    pane.handle_click(track_x + track_w / 2, hit.y + hit.h / 2);
    // BL9615: the Input Volume write is bound to the acknowledged default source's id (50),
    // so it lands on the device the selection marker shows
    assert!(services.called("wpctl", &["set-volume", "50", "50%"]));
    assert_eq!(sound::get_state().input_level, 50);
    assert!(crate::pane_clicks::click(&mut pane, &Act::Mute));
    assert!(sound::get_state().muted);
    assert!(services.read()["calls"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["locale"] == "C"));
}

#[test]
fn bl374_microphone_only_system_is_not_hidden_by_missing_default_sink() {
    let services = Services::new();
    services.change(
        "status",
        json!("Audio\n ├─ Sinks:\n └─ Sources:\n     * 50. Microphone [vol: 0.64]\n"),
    );
    services.change("sink", Value::Null);
    let state = sound::get_state();
    assert!(state.outputs.is_empty());
    assert_eq!(state.inputs.len(), 1);
    assert_eq!(state.default_input.as_deref(), Some("50"));
    assert_eq!(state.input_level, 64);
    let _pane = crate::pane_clicks::open("Sound");
    assert!(hits::all()
        .iter()
        .any(|h| matches!(h.act, Act::InputVolume { .. })));
    assert!(!hits::all()
        .iter()
        .any(|h| matches!(h.act, Act::Volume { .. } | Act::Mute)));
    assert!(!services.called("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]));
}

#[test]
fn bl374_failed_audio_mutations_and_status_are_not_reported_as_success() {
    let services = Services::new();
    services.change(
        "fail",
        json!(["wpctl set-volume", "wpctl set-mute", "wpctl set-default"]),
    );
    assert!(sound::set_volume(80).is_err());
    assert!(sound::set_input_volume(80).is_err());
    assert!(sound::toggle_mute().is_err());
    assert!(sound::set_default_device("43").is_err());
    assert_eq!(sound::get_state().volume_percent, 37);
    services.change("fail", json!(["wpctl status"]));
    let state = sound::get_state();
    assert!(state.outputs.is_empty() && state.inputs.is_empty());
}

#[test]
fn bl374_power_pane_click_cycles_only_available_profiles_and_reads_upower() {
    let services = Services::new();
    let mut pane = crate::pane_clicks::open("Power");
    assert_eq!(
        power::get_battery_state(),
        power::BatteryState {
            present: true,
            percent: 73,
            charging: false,
            time_remaining: Some("2.4 hours".into())
        }
    );
    assert!(services.called(
        "upower",
        &[
            "--show-info",
            "/org/freedesktop/UPower/devices/DisplayDevice"
        ]
    ));
    assert!(hits::centre_of(&Act::LidBatOpen).is_some(), "BL3027: the lid close row is a dropdown");
    // BL2564: radio-style profile selection replaces cycling
    assert!(crate::pane_clicks::click(
        &mut pane,
        &Act::PowerProfileSelect("power-saver".to_string())
    ));
    assert_eq!(power::real_power_profile(), Some(PowerProfile::PowerSaver));
    assert_eq!(power::get_power_profile(), PowerProfile::PowerSaver);
    crate::pane_clicks::redraw(&pane);
    assert!(crate::pane_clicks::click(
        &mut pane,
        &Act::PowerProfileSelect("balanced".to_string())
    ));
    assert_eq!(power::real_power_profile(), Some(PowerProfile::Balanced));
    assert!(!services.called("powerprofilesctl", &["set", "performance"]));
}

#[test]
fn bl374_failed_or_ignored_profile_change_preserves_saved_choice() {
    let services = Services::new();
    let before = power::load_power_settings().profile;
    services.change("fail", json!(["powerprofilesctl set"]));
    assert!(power::set_power_profile(PowerProfile::PowerSaver)
        .unwrap_err()
        .contains("rejected"));
    assert_eq!(power::load_power_settings().profile, before);
    services.change("fail", json!([]));
    services.change("ignore_profile", json!(true));
    assert!(power::set_power_profile(PowerProfile::PowerSaver)
        .unwrap_err()
        .contains("did not apply"));
    assert_eq!(power::load_power_settings().profile, before);
}

#[test]
fn bl374_absent_battery_and_service_hide_battery_controls_and_profile_action() {
    let services = Services::new();
    services.change(
        "battery",
        json!("  battery\n    present: no\n    state: unknown\n    percentage: 0%\n"),
    );
    services.change("fail", json!(["powerprofilesctl get"]));
    let pane = crate::pane_clicks::open("Power");
    assert!(!power::get_battery_state().present);
    for action in [Act::LidBatCycle, Act::LowBatteryToggle, Act::PowerProfileCycle] {
        assert!(hits::centre_of(&action).is_none());
    }
    assert!(hits::centre_of(&Act::SuspendCycle).is_some());
    crate::pane_clicks::redraw(&pane);
    assert!(hits::perform(&Act::PowerProfileCycle).is_err());
}

#[test]
fn bl374_charging_and_full_batteries_do_not_show_a_discharge_estimate() {
    let services = Services::new();
    for state in ["charging", "pending-charge", "fully-charged"] {
        services.change("battery",json!(format!("battery\n present: yes\n state: {state}\n percentage: 100%\n time to empty: 9 hours\n")));
        let battery = power::get_battery_state();
        assert!(battery.present);
        assert_eq!(battery.percent, 100);
        assert_eq!(battery.charging, state != "fully-charged");
        assert!(battery.time_remaining.is_none());
    }
}

#[test]
fn bl374_absent_battery_never_draws_stale_battery_history() {
    use sankasi_toolkit::{render::Renderer, text::FontCache};
    let services = Services::new();
    services.change("battery", json!("battery\n present: no\n"));
    let pane = crate::pane_clicks::open("Power");
    let mut font = FontCache::new(13.0);
    let render = |font: &mut FontCache| {
        let mut pixels = Renderer::new(1280, 1600);
        pane.draw_active_panel(
            &mut pixels,
            &sankasi_ui::theme::Theme::dark(),
            font,
            272,
            16,
            976,
        );
        pixels.pixels().to_vec()
    };
    power::remove_fake_battery_history();
    let without = render(&mut font);
    power::install_fake_battery_history(power::BatteryHistory::synthetic(90, 30, 20, 86400));
    assert!(
        without == render(&mut font),
        "No battery graph or battery space when UPower reports absence"
    );
}

#[test]
fn bl374_pipewire_connection_failures_remain_errors_with_unavailable_service_type() {
    let services = Services::new();
    services.change(
        "fail",
        json!(["wpctl set-volume", "wpctl set-mute", "wpctl set-default"]),
    );
    for (code, message) in [
        (2, "service unavailable"),
        (1, "Could not connect to PipeWire"),
    ] {
        services.change("failure_code", json!(code));
        services.change("failure_message", json!(message));
        assert!(matches!(
            sound::toggle_mute(),
            Err(sound::SoundError::WpctlUnavailable(_))
        ));
        assert!(matches!(
            sound::set_volume(80),
            Err(sound::SoundError::WpctlUnavailable(_))
        ));
        assert!(matches!(
            sound::set_input_volume(80),
            Err(sound::SoundError::WpctlUnavailable(_))
        ));
        assert!(matches!(
            sound::set_default_device("43"),
            Err(sound::SoundError::WpctlUnavailable(_))
        ));
    }
    assert_eq!(sound::get_state().volume_percent, 37);
    assert!(!sound::get_state().muted);
}

// ---- BL1836: Power Saver on low battery ----------------------------------------------------------------------------

fn battery_text(state: &str, percent: u32) -> String {
    format!("  native-path: DisplayDevice\n  power supply: yes\n  battery\n    present: yes\n    state: {state}\n    percentage: {percent}%\n")
}

#[test]
fn bl1836_power_saver_switches_at_the_threshold_restores_on_ac_and_the_absent_daemon_shows_the_explanation() {
    let services = Services::new();
    let home = tempfile::tempdir().unwrap();
    crate::tenv::set_var("HOME", home.path());
    let profile = |services: &Services| services.read()["profile"].as_str().unwrap().to_string();
    assert_eq!(power::load_power_settings().auto_saver_percent, 20, "the default threshold is 20 %");
    assert!(!power::load_power_settings().auto_saver, "off until the person turns it on");

    // off: a flat battery changes nothing
    services.change("battery", json!(battery_text("discharging", 5)));
    assert_eq!(power::run_profile_automation().unwrap(), power::AutoStep::Nothing);
    assert_eq!(profile(&services), "balanced");

    // on, above the threshold: nothing; at the threshold exactly: nothing; under it: Power Saver
    services.change("battery", json!(battery_text("discharging", 21)));
    power::set_auto_saver(true).unwrap(); // turning it on applies at once: 21 % is above the threshold
    assert_eq!(power::run_profile_automation().unwrap(), power::AutoStep::Nothing);
    services.change("battery", json!(battery_text("discharging", 20)));
    assert_eq!(power::run_profile_automation().unwrap(), power::AutoStep::Nothing, "the threshold itself is not under it");
    assert_eq!(profile(&services), "balanced");
    services.change("battery", json!(battery_text("discharging", 19)));
    assert_eq!(power::run_profile_automation().unwrap(), power::AutoStep::Switch { restore: PowerProfile::Balanced });
    assert_eq!(profile(&services), "power-saver", "the daemon is now in Power Saver");
    assert_eq!(power::load_power_settings().auto_saver_restore, Some(PowerProfile::Balanced));
    assert_eq!(power::load_power_settings().profile, PowerProfile::Balanced, "the person's own choice is untouched");
    let sets = |services: &Services| services.read()["calls"].as_array().unwrap().iter().filter(|c| c["tool"] == "powerprofilesctl" && c["args"][0] == "set").count();
    let before = sets(&services);
    assert_eq!(power::run_profile_automation().unwrap(), power::AutoStep::Nothing, "already in Power Saver: no second switch");
    assert_eq!(sets(&services), before);

    // plugged in: the previous profile comes back, and is forgotten
    services.change("battery", json!(battery_text("charging", 19)));
    assert_eq!(power::run_profile_automation().unwrap(), power::AutoStep::Restore(PowerProfile::Balanced));
    assert_eq!(profile(&services), "balanced");
    assert_eq!(power::load_power_settings().auto_saver_restore, None);

    // a profile changed by hand while saving is not overwritten when plugged in
    services.change("battery", json!(battery_text("discharging", 10)));
    power::run_profile_automation().unwrap();
    assert_eq!(profile(&services), "power-saver");
    services.change("profile", json!("performance"));
    services.change("battery", json!(battery_text("charging", 10)));
    assert_eq!(power::run_profile_automation().unwrap(), power::AutoStep::Forget);
    assert_eq!(profile(&services), "performance", "the person's own change stands");
    assert_eq!(power::load_power_settings().auto_saver_restore, None);
    services.change("profile", json!("balanced"));

    // the pane: the switch and the threshold are controls while the daemon runs
    services.change("battery", json!(battery_text("discharging", 60)));
    let mut pane = crate::pane_clicks::open("Power");
    assert!(hits::centre_of(&Act::AutoSaverToggle).is_some());
    assert!(hits::centre_of(&Act::AutoSaverCycle).is_some(), "the threshold is live while the switch is on");
    assert!(crate::pane_clicks::click(&mut pane, &Act::AutoSaverCycle));
    assert_eq!(power::load_power_settings().auto_saver_percent, 25, "20 cycles to 25");
    assert!(crate::pane_clicks::click(&mut pane, &Act::AutoSaverToggle));
    assert!(!power::load_power_settings().auto_saver, "the switch turns it off");

    // without power-profiles-daemon the control is hidden and the pane says why
    services.change("fail", json!(["powerprofilesctl get"]));
    let _pane = crate::pane_clicks::open("Power");
    assert!(hits::centre_of(&Act::AutoSaverToggle).is_none() && hits::centre_of(&Act::AutoSaverCycle).is_none(), "no control without the daemon");
    assert!(power::AUTO_SAVER_ABSENT_NOTE.contains("power-profiles-daemon"));
    assert_eq!(power::run_profile_automation().unwrap(), power::AutoStep::Nothing, "and the automation does nothing");
}
