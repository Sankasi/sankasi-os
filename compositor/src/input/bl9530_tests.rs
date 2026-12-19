//! BL9530 (compositor/laptop-fn-keys, P0): on PC5 (ASUS ROG Flow Z13 GZ302EA) the Fn function keys did nothing.
//! The kernel delivers the keys two ways: the N-KEY device sends the raw codes (KEY_BRIGHTNESSUP/DOWN 224/225,
//! KEY_VOLUMEUP/DOWN/MUTE 113-115, KEY_MICMUTE 248, KEY_KBDILLUM* 228-230, KEY_RFKILL 247) and the laptop's own
//! F-row sends the plain F-key codes with the media symbol on them. These tests drive the SHIPPED event path
//! (`InputSeat::handle_events` -> the key dispatch -> the handlers) on the desktop and, with the session locked,
//! on the lock screen, and assert the real effect: the sysfs write (backlight, keyboard LED), the recorded wpctl
//! call (volume, mic mute) and the OSD/pill.
use super::*;
use crate::state::{CompositorState, OutputConfig, SessionLockState, VolumeOsd};

fn seat_z13() -> InputSeat {
    let mut seat = InputSeat::new_test(1920, 1080);
    seat.fn_row = fn_row::Row::Z13;
    seat
}

fn state() -> CompositorState {
    let mut state = CompositorState::new(OutputConfig { physical_size: (1920, 1080), scale: 1.0, ..Default::default() });
    state.volume_osd = Some(VolumeOsd { at: std::time::Instant::now(), volume: 50, muted: false, drawn: false });
    state
}

/// The way a real keyboard's event reaches the seat: the device path (device=true), the same one the
/// libinput thread and an evtest-injected key use - not the injector path (handle_events, device=false),
/// whose lock-screen keys are the password field's.
fn press(seat: &mut InputSeat, state: &mut CompositorState, keycode: u32) {
    seat.device_events(
        vec![CollectedEvent::KeyboardKey { keycode, pressed: true }, CollectedEvent::KeyboardKey { keycode, pressed: false }],
        state,
    );
}

fn wpctl_calls() -> Vec<String> {
    WPCTL_CALLS.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// A fake backlight sysfs tree; brightness starts at 50 % of 1000.
fn backlight_tree(tag: &str) -> std::path::PathBuf {
    let tmp = std::env::temp_dir().join(format!("bl9530_{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    let dev = tmp.join("amdgpu_bl0");
    std::fs::create_dir_all(&dev).unwrap();
    std::fs::write(dev.join("max_brightness"), "1000").unwrap();
    std::fs::write(dev.join("brightness"), "500").unwrap();
    tmp
}

fn read_backlight(tmp: &std::path::Path) -> u64 {
    std::fs::read_to_string(tmp.join("amdgpu_bl0").join("brightness")).unwrap().trim().parse().unwrap()
}

/// A fake keyboard-backlight LED tree; `asus::kbd_backlight` with 3 levels, starting at 1.
fn kbd_led_tree(tag: &str) -> std::path::PathBuf {
    let tmp = std::env::temp_dir().join(format!("bl9530_{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    let led = tmp.join("asus::kbd_backlight");
    std::fs::create_dir_all(&led).unwrap();
    std::fs::write(led.join("max_brightness"), "2").unwrap();
    std::fs::write(led.join("brightness"), "1").unwrap();
    tmp
}

fn read_kbd_led(tmp: &std::path::Path) -> u64 {
    std::fs::read_to_string(tmp.join("asus::kbd_backlight").join("brightness")).unwrap().trim().parse().unwrap()
}

/// The raw N-KEY codes change the backlight sysfs and drive wpctl, on the desktop.
#[test]
#[serial_test::serial]
fn bl9530_raw_codes_work_on_the_desktop() {
    let bl = backlight_tree("desktop_bl");
    let leds = kbd_led_tree("desktop_leds");
    let _fence = crate::test_env::EnvFence::new();
    std::env::set_var("SANKASI_BACKLIGHT_ROOT", &bl);
    std::env::set_var("SANKASI_KBD_LEDS_ROOT", &leds);

    let mut seat = seat_z13();
    let mut st = state();
    let _ = wpctl_calls();

    // brightness up: 50 % + 5 % = 55 %, written to sysfs (BL9530: sysfs directly, not only logind)
    press(&mut seat, &mut st, 225);
    assert_eq!(read_backlight(&bl), 550, "KEY_BRIGHTNESSUP wrote 55 % of max to sysfs");
    assert_eq!(st.brightness_osd.as_ref().map(|o| o.brightness), Some(55), "the OSD shows the new level");

    // volume up and mute through wpctl (recorded in test builds, BL9770)
    press(&mut seat, &mut st, 115);
    press(&mut seat, &mut st, 113);
    let calls = wpctl_calls();
    assert!(calls.contains(&"set-volume @DEFAULT_AUDIO_SINK@ 55%".to_string()), "KEY_VOLUMEUP asked PipeWire for 55 %: {calls:?}");
    assert!(calls.contains(&"set-mute @DEFAULT_AUDIO_SINK@ toggle".to_string()), "KEY_MUTE toggled the sink: {calls:?}");
    assert!(st.volume_osd.as_ref().is_some_and(|o| o.muted), "the OSD says muted after the mute key");

    // mic mute through wpctl's source, with its pill
    press(&mut seat, &mut st, 248);
    assert!(wpctl_calls().contains(&"set-mute @DEFAULT_AUDIO_SOURCE@ toggle".to_string()), "KEY_MICMUTE toggled the source");
    assert!(matches!(st.hud_osd.as_ref().map(|o| &o.kind), Some(crate::state::HudKind::Microphone(_))), "the mic-mute pill is up");

    // keyboard backlight up: level 1 of 2 + step 1 = 2 (max), OSD at 100 %
    press(&mut seat, &mut st, 230);
    assert_eq!(read_kbd_led(&leds), 2, "KEY_KBDILLUMUP wrote the LED level");
    assert_eq!(st.brightness_osd.as_ref().filter(|o| o.keyboard).map(|o| o.brightness), Some(100), "the keyboard OSD shows 100 %");

    // the airplane key raises its pill (BL9785)
    press(&mut seat, &mut st, 247);
    assert!(matches!(st.hud_osd.as_ref().map(|o| &o.kind), Some(crate::state::HudKind::Airplane(_))), "the airplane pill is up");

    std::env::remove_var("SANKASI_BACKLIGHT_ROOT");
    std::env::remove_var("SANKASI_KBD_LEDS_ROOT");
    let _ = std::fs::remove_dir_all(&bl);
    let _ = std::fs::remove_dir_all(&leds);
}

/// The same raw codes work on the lock screen: the owner adjusts brightness and sound without unlocking.
#[test]
#[serial_test::serial]
fn bl9530_raw_codes_work_on_the_lock_screen() {
    let bl = backlight_tree("lock_bl");
    let leds = kbd_led_tree("lock_leds");
    let _fence = crate::test_env::EnvFence::new();
    std::env::set_var("SANKASI_BACKLIGHT_ROOT", &bl);
    std::env::set_var("SANKASI_KBD_LEDS_ROOT", &leds);

    let mut seat = seat_z13();
    let mut st = state();
    st.session_lock_state = SessionLockState::Locked;
    let _ = wpctl_calls();

    press(&mut seat, &mut st, 224);
    assert_eq!(read_backlight(&bl), 450, "KEY_BRIGHTNESSDOWN on the lock screen wrote 45 % to sysfs");
    press(&mut seat, &mut st, 115);
    assert!(wpctl_calls().contains(&"set-volume @DEFAULT_AUDIO_SINK@ 55%".to_string()), "the volume key works while locked");
    press(&mut seat, &mut st, 248);
    assert!(wpctl_calls().contains(&"set-mute @DEFAULT_AUDIO_SOURCE@ toggle".to_string()), "the mic-mute key works while locked");
    press(&mut seat, &mut st, 229);
    assert_eq!(read_kbd_led(&leds), 0, "the keyboard-backlight key works while locked");
    press(&mut seat, &mut st, 247);
    assert!(matches!(st.hud_osd.as_ref().map(|o| &o.kind), Some(crate::state::HudKind::Airplane(_))), "the airplane key works while locked");

    std::env::remove_var("SANKASI_BACKLIGHT_ROOT");
    std::env::remove_var("SANKASI_KBD_LEDS_ROOT");
    let _ = std::fs::remove_dir_all(&bl);
    let _ = std::fs::remove_dir_all(&leds);
}

/// The laptop's own F-row: with the Settings toggle off (the default), the plain F-key does what is printed
/// on it - on the desktop and on the lock screen.
#[test]
#[serial_test::serial]
fn bl9530_the_laptops_own_f_row_works_on_the_desktop_and_the_lock_screen() {
    let bl = backlight_tree("frow_bl");
    let _fence = crate::test_env::EnvFence::new();
    std::env::set_var("SANKASI_BACKLIGHT_ROOT", &bl);
    let _ = wpctl_calls();

    for locked in [false, true] {
        let mut seat = seat_z13();
        let mut st = state();
        if locked {
            st.session_lock_state = SessionLockState::Locked;
        }
        // back to 50 % so both iterations assert the same +5 % step
        std::fs::write(bl.join("amdgpu_bl0").join("brightness"), "500").unwrap();
        // F8 is the brightness up on the Z13 (fn_row f = 8); F1 is the sink mute (f = 1)
        press(&mut seat, &mut st, 66);
        assert_eq!(read_backlight(&bl), 550, "F8 (locked={locked}) raised the backlight through sysfs");
        press(&mut seat, &mut st, 59);
        assert!(wpctl_calls().contains(&"set-mute @DEFAULT_AUDIO_SINK@ toggle".to_string()), "F1 (locked={locked}) toggled the sink mute");
    }

    std::env::remove_var("SANKASI_BACKLIGHT_ROOT");
    let _ = std::fs::remove_dir_all(&bl);
}
/// BL9530: on the lock screen the session-level keys act whatever the event's origin (the fix in locked_event:
/// they were routed only for device events), while the password field stays the physical keyboard's alone -
/// an injected or mesh session's typing never reaches it.
#[test]
#[serial_test::serial]
fn bl9530_injected_keys_act_on_the_lock_screen_but_never_type_the_password() {
    let bl = backlight_tree("inject_bl");
    let _fence = crate::test_env::EnvFence::new();
    std::env::set_var("SANKASI_BACKLIGHT_ROOT", &bl);

    let mut seat = InputSeat::new_test(1920, 1080);
    let mut st = state();
    st.session_lock_state = SessionLockState::Locked;

    // the injector path (handle_events -> route with device=false): brightness still acts
    seat.handle_events(
        vec![CollectedEvent::KeyboardKey { keycode: 225, pressed: true }, CollectedEvent::KeyboardKey { keycode: 225, pressed: false }],
        &mut st,
    );
    assert_eq!(read_backlight(&bl), 550, "an injected brightness key works on the lock screen");

    // an injected printable key (a = evdev 30) must not type into the password field
    seat.handle_events(
        vec![CollectedEvent::KeyboardKey { keycode: 30, pressed: true }, CollectedEvent::KeyboardKey { keycode: 30, pressed: false }],
        &mut st,
    );
    assert_eq!(st.lock_prompt.dots(), 0, "an injected key never types the password");

    std::env::remove_var("SANKASI_BACKLIGHT_ROOT");
    let _ = std::fs::remove_dir_all(&bl);
}
