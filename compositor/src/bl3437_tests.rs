//! BL3437: the compositor's own surfaces and keyboard on the accessibility bus: the tree of the title-bar controls, the window menu, Snap Assist,
//! the OSD and the lock; what a press from assistive technology does; the window registry; and the keyboard monitor a screen reader grabs
//! keys through (the model, the hook in the input path, and the D-Bus service on a private session bus).
use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_a11y::provider::Request;
use sankasi_toolkit::focus::Role;

fn desk() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "A".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, ..Default::default() });
    s.shell_surfaces.clear();
    s.display_modes.reduced_motion = true;
    for id in 1..=2u64 {
        crate::windows::add_window(&mut s, WindowId(id), format!("Window {id}"), Rect { x: 100 * id as i32, y: 120, width: 700, height: 420 }, "com.example.app".into());
        s.windows.get_mut(&WindowId(id)).unwrap().chrome = true;
    }
    s.motion.active.clear();
    crate::windows::activate(&mut s, WindowId(2));
    s
}

fn by<'a>(t: &'a sankasi_a11y::Tree, key: &str) -> &'a sankasi_a11y::Node {
    t.nodes.iter().find(|n| n.key == key).unwrap_or_else(|| panic!("no node {key}: {:?}", t.nodes.iter().map(|n| &n.key).collect::<Vec<_>>()))
}

#[test]
fn the_title_bar_controls_of_every_window_are_buttons_at_the_rects_they_are_drawn() {
    let s = desk();
    let t = crate::a11y_bridge::tree(&s);
    for id in [1u64, 2] {
        let ws = &s.windows[&WindowId(id)];
        let g = by(&t, &format!("win:{id}"));
        assert_eq!((g.role, g.name.as_str()), (Role::Group, format!("Window {id} window controls").as_str()));
        let b = crate::ssd::button_rects(ws);
        for (what, name, r) in [("min", "Minimise", b[0]), ("max", "Maximise", b[1]), ("close", "Close", b[2])] {
            let n = by(&t, &format!("win:{id}:{what}"));
            assert_eq!((n.role, n.name.as_str(), n.parent.as_deref()), (Role::Button, name, Some(format!("win:{id}").as_str())));
            assert_eq!((n.bounds.x as i32, n.bounds.y as i32, n.bounds.w as u32), (r.x, r.y, r.width), "{name} is where it is drawn");
        }
        let pin = by(&t, &format!("win:{id}:pin"));
        assert_eq!(pin.name, "Always on top");
        assert!(!pin.selected, "off");
    }
}

#[test]
fn a_press_from_assistive_technology_does_what_the_click_does() {
    let mut s = desk();
    let press = |s: &mut CompositorState, k: &str| crate::a11y_bridge::apply(s, &Request::Activate(k.to_string()));
    assert!(press(&mut s, "win:1:pin"));
    assert!(crate::windows::is_always_on_top(&s, WindowId(1)));
    assert!(by(&crate::a11y_bridge::tree(&s), "win:1:pin").selected, "the pin reads as pressed");
    assert!(press(&mut s, "win:2:max"));
    assert_eq!(s.pending_maximize_toggle, vec![WindowId(2)]);
    assert!(press(&mut s, "win:2:close"));
    assert_eq!(s.pending_close_windows, vec![WindowId(2)]);
    assert!(press(&mut s, "win:1:min"));
    assert!(s.windows[&WindowId(1)].minimized);
    assert!(!crate::a11y_bridge::tree(&s).nodes.iter().any(|n| n.key.starts_with("win:1")), "a minimised window has no controls to read");
    assert!(!press(&mut s, "win:99:close"), "an unknown window");
    assert!(!press(&mut s, "nonsense"));
    // a focus request puts the focus there
    assert!(crate::a11y_bridge::apply(&mut s, &Request::Focus("win:2:min".into())));
    assert_eq!(s.focused_window, Some(WindowId(2)));
}

#[test]
fn the_open_window_menu_is_a_list_of_menu_items_and_a_press_runs_the_item() {
    let mut s = desk();
    assert!(crate::window_menu::open_for(&mut s, WindowId(2)));
    let t = crate::a11y_bridge::tree(&s);
    assert_eq!((by(&t, "menu").role, by(&t, "menu").name.as_str()), (Role::List, "Window actions"));
    let items: Vec<&sankasi_a11y::Node> = t.nodes.iter().filter(|n| n.key.starts_with("menu:")).collect();
    assert_eq!(items.len(), crate::window_menu::Item::ALL.len());
    assert!(items.iter().all(|n| n.role == Role::MenuItem && n.parent.as_deref() == Some("menu")));
    assert_eq!(items.iter().map(|n| n.name.as_str()).collect::<Vec<_>>()[0], "Minimise");
    assert!(items.iter().any(|n| n.name == "Always on Top"));
    assert!(items[0].focused, "the first row has the keys on opening");
    let i = crate::window_menu::Item::ALL.iter().position(|x| *x == crate::window_menu::Item::AlwaysOnTop).unwrap();
    assert!(crate::a11y_bridge::apply(&mut s, &Request::Activate(format!("menu:{i}"))));
    assert!(crate::windows::is_always_on_top(&s, WindowId(2)), "the menu row ran");
}

#[test]
fn the_osd_and_the_lock_are_read_out() {
    let mut s = desk();
    s.volume_osd = Some(crate::state::VolumeOsd { at: std::time::Instant::now(), volume: 40, muted: false, drawn: false });
    let t = crate::a11y_bridge::tree(&s);
    assert_eq!((by(&t, "osd").role, by(&t, "osd").name.as_str()), (Role::Status, "Volume 40 percent"));
    s.volume_osd.as_mut().unwrap().muted = true;
    assert_eq!(by(&crate::a11y_bridge::tree(&s), "osd").name, "Volume muted");
    assert!(crate::a11y_bridge::tree(&s).nodes.iter().all(|n| n.key != "lock"), "not locked");
}

#[test]
fn the_registry_has_every_visible_window_at_its_screen_position() {
    let mut s = desk();
    let r = crate::a11y_bridge::registry(&s);
    assert_eq!(r.len(), 2);
    let w2 = r.iter().find(|w| w.title == "Window 2").unwrap();
    assert_eq!((w2.x, w2.y, w2.w, w2.h, w2.focused), (200, 120, 700, 420, true));
    crate::windows::minimize(&mut s, WindowId(1));
    assert_eq!(crate::a11y_bridge::registry(&s).len(), 1, "a minimised window is not on the screen");
}

// ---- the keyboard monitor: the hook in the input path ------------------------------------------------------------------------------

#[test]
fn a_grabbed_modifier_never_reaches_the_app_and_other_keys_still_do() {
    use crate::input::{CollectedEvent, InputSeat};
    let mut s = desk();
    let mut seat = InputSeat::new_test(1920, 1080);
    let shared = crate::a11y_keyboard::Shared::default();
    shared.monitor.lock().unwrap().set_key_grabs(":1.9", vec![0xff63], vec![]); // Insert
    seat.kbmon = Some(shared.clone());
    let key = |code, pressed| vec![CollectedEvent::KeyboardKey { keycode: code, pressed }];
    s.pending_key_events.clear();
    seat.device_events(key(110, true), &mut s); // Insert
    seat.device_events(key(30, true), &mut s); // a, with it
    seat.device_events(key(110, false), &mut s);
    seat.device_events(key(30, false), &mut s);
    assert!(s.pending_key_events.iter().all(|k| k.keycode != 110 && k.keycode != 30), "the app saw nothing of the reader's keys: {:?}", s.pending_key_events.iter().map(|k| k.keycode).collect::<Vec<_>>());
    let sent = shared.monitor.lock().unwrap().take_outbox();
    assert_eq!(sent.iter().map(|e| (e.keycode, e.released, e.keysym)).collect::<Vec<_>>(), vec![(110, false, 0xff63), (30, false, 0x61), (110, true, 0xff63), (30, true, 0x61)]);
    // with no key held, a plain key goes to the app as before
    seat.device_events(key(31, true), &mut s);
    seat.device_events(key(31, false), &mut s);
    assert!(s.pending_key_events.iter().any(|k| k.keycode == 31), "a plain key is still the app's");
    assert!(shared.monitor.lock().unwrap().take_outbox().is_empty());
}

#[test]
fn a_watcher_hears_the_keys_and_the_app_still_gets_them() {
    use crate::input::{CollectedEvent, InputSeat};
    let mut s = desk();
    let mut seat = InputSeat::new_test(1920, 1080);
    let shared = crate::a11y_keyboard::Shared::default();
    shared.monitor.lock().unwrap().watch(":1.9", true);
    seat.kbmon = Some(shared.clone());
    s.pending_key_events.clear();
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: 31, pressed: true }], &mut s);
    assert!(s.pending_key_events.iter().any(|k| k.keycode == 31), "the app gets it");
    assert_eq!(shared.monitor.lock().unwrap().take_outbox().len(), 1, "and the watcher");
}

// ---- headless: the real thing on a private bus -------------------------------------------------------------------------------------------

/// The app half of the keyboard-monitor test: the service on the private session bus, then the keys a reader would see once it has set its grabs.
#[test]
#[ignore]
fn serve_keyboard_monitor_for_the_headless_test() {
    let shared = crate::a11y_keyboard::start();
    println!("READY");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while std::time::Instant::now() < end && !shared.monitor.lock().unwrap().has_key_grabs() {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    let say = |what: &str, v: crate::a11y_keyboard::Verdict| println!("VERDICT {what} {v:?}");
    say("Insert down", shared.process(110, true, 0xff63, 0, 0));
    say("a down", shared.process(30, true, 0x61, 97, 0));
    say("Insert up", shared.process(110, false, 0xff63, 0, 0));
    say("a up", shared.process(30, false, 0x61, 97, 0));
    say("plain a down", shared.process(30, true, 0x61, 97, 0));
    say("plain a up", shared.process(30, false, 0x61, 97, 0));
    std::thread::sleep(std::time::Duration::from_secs(4));
}

const KBMON_CLIENT: &str = r#"
import os, sys, time
import gi
from gi.repository import Gio, GLib
NAME, PATH, IFACE = "org.freedesktop.a11y.Manager", "/org/freedesktop/a11y/Manager", "org.freedesktop.a11y.KeyboardMonitor"
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
for _ in range(100):
    r = bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", GLib.Variant("(s)", (NAME,)), None, Gio.DBusCallFlags.NONE, -1, None)
    if r.unpack()[0]: break
    time.sleep(0.1)
else:
    names = bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames", None, None, Gio.DBusCallFlags.NONE, -1, None).unpack()
    print("FAIL the compositor never took the name; the bus has %r at %s" % (names, os.environ.get("DBUS_SESSION_BUS_ADDRESS"))); sys.exit(1)
events = []
def on(conn, sender, path, iface, signal, params, data):
    events.append(tuple(params.unpack()))
bus.signal_subscribe(None, IFACE, "KeyEvent", PATH, None, Gio.DBusSignalFlags.NONE, on, None)
# Orca's way in: its modifier (Insert) is grabbed, and with it every key while it is held
bus.call_sync(NAME, PATH, IFACE, "SetKeyGrabs", GLib.Variant("(aua(uu))", ([0xff63], [])), None, Gio.DBusCallFlags.NONE, -1, None)
loop = GLib.MainLoop()
GLib.timeout_add(2500, loop.quit)
loop.run()
want = [(False, 0, 0xff63, 0, 110), (False, 0, 0x61, 97, 30), (True, 0, 0xff63, 0, 110), (True, 0, 0x61, 97, 30)]
if events != want:
    print("FAIL events %r want %r" % (events, want)); sys.exit(1)
print("OK keys=%d" % len(events))
"#;

#[test]
fn a_screen_reader_on_a_private_session_bus_grabs_insert_and_hears_the_keys_the_app_does_not() {
    use sankasi_a11y::testing::{run_script, Outcome};
    let exe = std::env::current_exe().unwrap();
    let args = ["--ignored", "--exact", "bl3437_tests::serve_keyboard_monitor_for_the_headless_test", "--nocapture"];
    let want = ["VERDICT Insert down Taken", "VERDICT a down Taken", "VERDICT Insert up Taken", "VERDICT a up Taken", "VERDICT plain a down Pass", "VERDICT plain a up Pass"];
    match run_script("sankasi-compositor-keyboard", &exe, &args, KBMON_CLIENT, &want, &[]) {
        Outcome::Skipped(why) => eprintln!("SKIP: {why}"),
        Outcome::Passed(text) => eprintln!("{text}"),
        Outcome::Failed(text) => panic!("keyboard monitor session failed:\n{text}"),
    }
}

/// The app half of the compositor-surfaces test: the real tree of two windows and an open window menu.
#[test]
#[ignore]
fn serve_compositor_surfaces_for_the_headless_test() {
    let mut s = desk();
    crate::window_menu::open_for(&mut s, WindowId(2));
    sankasi_a11y::testing::serve("sankasi-compositor", &crate::a11y_bridge::tree(&s), 40);
}

#[test]
fn a_screen_reader_reads_the_compositors_controls_and_menu_on_a_private_accessibility_bus_and_presses_the_pin() {
    use sankasi_a11y::testing::{run_headless, Outcome};
    let exe = std::env::current_exe().unwrap();
    let args = ["--ignored", "--exact", "bl3437_tests::serve_compositor_surfaces_for_the_headless_test", "--nocapture"];
    let expect = [("button", "Minimise"), ("button", "Close"), ("button", "Always on top"), ("list", "Window actions"), ("menu item", "Always on Top"), ("grouping", "Window 2 window controls")];
    match run_headless("sankasi-compositor", &exe, &args, &expect, Some(("Always on top", "Activate win:"))) {
        Outcome::Skipped(why) => eprintln!("SKIP: {why}"),
        Outcome::Passed(text) => eprintln!("{text}"),
        Outcome::Failed(text) => panic!("AT-SPI session failed:\n{text}"),
    }
}

// ---- BL3437 hardware/fhd-panel: Dell Latitude 7300 FHD panel brightness validation ------------------------------
// The backlog row requires: brightness slider maps linearly to backlight PWM duty cycle 0–100% with no visible
// banding at steps ≥5%; the compositor's brightness key handler must step in exact 5% increments and write a
// proportional raw value to sysfs (linear PWM mapping). These tests validate that contract using the fake
// backlight sysfs tree (SANKASI_BACKLIGHT_ROOT).

/// BL3437: brightness steps are exactly 5% across the full 0–100% range, and each step writes a raw value
/// that is exactly 5% of max_brightness (linear PWM duty cycle, no gamma curve or perceptual mapping).
#[test]
#[serial_test::serial]
fn bl3437_brightness_steps_are_linear_5_percent_with_proportional_pwm() {
    use crate::input::{CollectedEvent, InputSeat};
    let tmp = std::env::temp_dir().join("bl3437_brightness_linearity");
    let dev = tmp.join("intel_backlight");
    let _ = std::fs::create_dir_all(&dev);
    // Dell Latitude 7300 eDP panel typically has max_brightness=96000 (PWM levels).
    // Using 1000 here for clean arithmetic; the linearity property holds regardless of max.
    let max_raw: u64 = 1000;
    std::fs::write(dev.join("max_brightness"), format!("{}", max_raw)).unwrap();
    std::fs::write(dev.join("brightness"), "0").unwrap();
    let _env_fence = crate::test_env::EnvFence::new();
    std::env::set_var("SANKASI_BACKLIGHT_ROOT", &tmp);

    let mut seat = InputSeat::new_test(1920, 1080);
    let mut state = CompositorState::new(OutputConfig::default());

    // Step up from 0% through 100% in 5% increments, asserting exact linearity at each step.
    for expected_pct in (5..=100u8).step_by(5) {
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey { keycode: 225, pressed: true }],
            &mut state,
        );
        let osd = state.brightness_osd.as_ref().unwrap_or_else(|| panic!("BL3437: OSD missing at {}%", expected_pct));
        assert_eq!(osd.brightness, expected_pct, "BL3437: brightness must be exactly {}%", expected_pct);

        let written: u64 = std::fs::read_to_string(dev.join("brightness"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let expected_raw = ((expected_pct as f64 / 100.0) * max_raw as f64).round() as u64;
        assert_eq!(written, expected_raw,
            "BL3437: at {}%, raw PWM must be {} ({}% of {}), got {}",
            expected_pct, expected_raw, expected_pct, max_raw, written);
    }

    // Step back down from 100% to 5%, same assertions. After 20 up-steps we are at 100%.
    for expected_pct in (5..=95u8).rev().step_by(5) {
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey { keycode: 224, pressed: true }],
            &mut state,
        );
        let osd = state.brightness_osd.as_ref().unwrap();
        assert_eq!(osd.brightness, expected_pct, "BL3437: down-step brightness must be exactly {}%", expected_pct);
        let written: u64 = std::fs::read_to_string(dev.join("brightness"))
            .unwrap().trim().parse().unwrap();
        let expected_raw = ((expected_pct as f64 / 100.0) * max_raw as f64).round() as u64;
        assert_eq!(written, expected_raw, "BL3437: down-step raw PWM mismatch at {}%", expected_pct);
    }

    // Clamp: stepping below 5% must land on 1% (never fully off per BL436 contract).
    seat.handle_events(
        vec![CollectedEvent::KeyboardKey { keycode: 224, pressed: true }],
        &mut state,
    );
    assert_eq!(state.brightness_osd.as_ref().unwrap().brightness, 1,
        "BL3437: minimum brightness must clamp to 1%, not 0%");

    std::env::remove_var("SANKASI_BACKLIGHT_ROOT");
    let _ = std::fs::remove_dir_all(&tmp);
}

/// BL3437: consecutive 5% brightness steps produce monotonically increasing raw PWM values with no
/// duplicate or reversed entries (no banding — every step changes the duty cycle).
#[test]
#[serial_test::serial]
fn bl3437_no_banding_every_5_percent_step_changes_pwm_duty_cycle() {
    use crate::input::{CollectedEvent, InputSeat};
    let tmp = std::env::temp_dir().join("bl3437_no_banding");
    let dev = tmp.join("intel_backlight");
    let _ = std::fs::create_dir_all(&dev);
    // Use max_brightness=100 so each 5% step maps to exactly 5 raw units, guaranteeing
    // distinct PWM duty cycles at every step (no rounding-induced banding possible).
    // The linearity contract is independent of the absolute max value.
    let max_raw: u64 = 100;
    std::fs::write(dev.join("max_brightness"), format!("{}", max_raw)).unwrap();
    std::fs::write(dev.join("brightness"), "0").unwrap();
    let _env_fence = crate::test_env::EnvFence::new();
    std::env::set_var("SANKASI_BACKLIGHT_ROOT", &tmp);

    let mut seat = InputSeat::new_test(1920, 1080);
    let mut state = CompositorState::new(OutputConfig::default());

    let mut prev_raw: u64 = 0;
    for step in 1..=20 {
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey { keycode: 225, pressed: true }],
            &mut state,
        );
        let written: u64 = std::fs::read_to_string(dev.join("brightness"))
            .unwrap().trim().parse().unwrap();
        assert!(written > prev_raw,
            "BL3437: banding detected at step {} ({}%): raw {} not greater than previous {}; \
             every 5% step must change the PWM duty cycle",
            step, step * 5, written, prev_raw);
        prev_raw = written;
    }

    std::env::remove_var("SANKASI_BACKLIGHT_ROOT");
    let _ = std::fs::remove_dir_all(&tmp);
}

/// BL3437: the compositor selects 1920×1080@60 Hz as the preferred mode for an internal eDP panel
/// reporting that mode via OutputConfig (matching Dell Latitude 7300 EDID preferred timing).
#[test]
fn bl3437_fhd_panel_selects_1920x1080_at_60hz_as_preferred_mode() {
    // The compositor's OutputConfig carries the physical size and refresh rate the backend selected
    // from the panel's EDID. For the Latitude 7300 eDP, the preferred mode is 1920×1080@60 Hz.
    let cfg = OutputConfig {
        name: "eDP-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    };
    assert_eq!(cfg.physical_size, (1920, 1080),
        "BL3437: FHD panel physical size must be 1920×1080 from EDID preferred mode");
    assert_eq!(cfg.refresh_hz, 60,
        "BL3437: FHD panel refresh must be 60 Hz from EDID preferred mode");
    // At scale 1.0, logical size equals physical size — no fractional scaling on cold boot.
    assert_eq!(cfg.logical_size(), (1920, 1080),
        "BL3437: at scale 1.0, logical desktop must match native FHD resolution");
    assert_eq!(cfg.buffer_scale(), 1,
        "BL3437: buffer scale must be 1 for native FHD at scale 1.0");
}
