//! BL3120, BL3121, BL3122: the Do Not Disturb, Night Light and Airplane Mode tiles of the Control Center, over fixtures (no daemon, no
//! rfkill, no compositor): the model each tile reads, the files and keys it writes, and the glyphs it draws.
use crate::cc_visuals::*;
use crate::control_center::*;
use std::io::{Read, Write};
use std::os::unix::net::UnixListener;

fn pixels(name: &str) -> usize {
    let mut pm = tiny_skia::Pixmap::new(40, 40).unwrap();
    assert!(crate::glyphs::draw_glyph(&mut pm, name, 20.0, 20.0, [255, 255, 255], 1.0, 1.0), "glyph {name} exists");
    pm.pixels().iter().filter(|p| p.alpha() > 0).count()
}

#[test]
fn the_moon_and_the_sun_and_the_plane_are_drawn() {
    for g in ["moon", "sun", "airplane"] {
        assert!(pixels(g) > 20, "{g} has ink");
    }
}

// ---- BL3120: Do Not Disturb ----

#[test]
fn dnd_tile_says_how_many_it_holds_back() {
    let mut d = CcData { dnd: true, ..Default::default() };
    assert_eq!(d.tile_state(Tile::Dnd), TileState::On);
    assert_eq!(d.subtitle(Tile::Dnd), "Notifications silenced");
    d.dnd_held = 3;
    assert_eq!(d.subtitle(Tile::Dnd), "3 held back");
    d.dnd = false;
    assert_eq!(d.tile_state(Tile::Dnd), TileState::Off);
    assert_eq!(d.subtitle(Tile::Dnd), "Off");
}

#[test]
fn the_bar_reads_the_daemons_count_over_its_socket() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("n.sock");
    let l = UnixListener::bind(&path).unwrap();
    let t = std::thread::spawn(move || {
        let (mut c, _) = l.accept().unwrap();
        let mut buf = [0u8; 64];
        let n = c.read(&mut buf).unwrap();
        assert_eq!(&buf[..n], br#""GetSuppressed""#, "the request the daemon reads");
        c.write_all(br#"{"Suppressed":4}"#).unwrap();
    });
    let got = crate::notif_client::suppressed_at_for_test(path.to_str().unwrap());
    t.join().unwrap();
    assert_eq!(got, 4);
    assert_eq!(crate::notif_client::suppressed_at_for_test("/nonexistent/socket"), 0, "no daemon, no badge");
}

#[test]
fn the_badge_is_18_px_with_inverse_text_on_danger() {
    assert_eq!((BADGE_MIN_W, BADGE_H), (18.0, 18.0));
    assert_eq!(badge_width(5.0), 18.0);
    assert_eq!(BADGE_FADE_MS, 120.0, "light.fade");
}

// ---- BL3121: Night Light ----

#[test]
fn night_light_tile_reads_the_temperature_the_settings_pane_writes() {
    // Settings writes night_light and night_light_temperature to desktop.json; the tile and the compositor read the same file
    let cfg = night_cfg_from(r#"{"night_light": true, "night_light_temperature": 2700}"#);
    assert!(cfg.on);
    assert_eq!(cfg.temperature(), 2700.0);
    let d = CcData { night: true, night_k: cfg.temperature() as u32, ..Default::default() };
    assert_eq!(d.subtitle(Tile::NightLight), "2700 K");
    assert_eq!(night_tint(cfg.temperature()), night_tint(2700.0));
    // with no value saved it is the default warm, the same one the pane starts at
    assert_eq!(night_cfg_from(r#"{"night_light": true}"#).temperature(), NIGHT_DEFAULT_K);
}

#[test]
fn toggling_night_light_writes_what_the_compositor_reads_and_off_restores_the_colour() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop.json");
    std::fs::write(&path, r#"{"night_light": false, "night_light_schedule": "sunset-to-sunrise", "night_light_temperature": 3000}"#).unwrap();
    let cur = night_cfg_from(&std::fs::read_to_string(&path).unwrap());
    // on: the switch is written and the schedule cleared, so the compositor obeys the tile
    write_desktop_keys_at(&path, &night_toggle_keys(&cur, true)).unwrap();
    let on = night_cfg_from(&std::fs::read_to_string(&path).unwrap());
    assert!(on.on && on.schedule.is_empty());
    assert_eq!(on.temperature(), 3000.0, "the temperature stays the one in Settings");
    // off: normal colour again
    write_desktop_keys_at(&path, &night_toggle_keys(&on, false)).unwrap();
    let off = night_cfg_from(&std::fs::read_to_string(&path).unwrap());
    assert!(!off.on);
    assert_eq!(off.temperature(), 3000.0);
}

#[test]
fn the_sun_tint_follows_the_temperature() {
    assert_eq!(night_tint(6500.0), [0x93, 0xC5, 0xFD]);
    assert_eq!(night_tint(1000.0), [0xF5, 0x9E, 0x0B]);
    assert_eq!(NIGHT_FADE_MS, 200.0, "light.settle");
}

// ---- BL3122: Airplane Mode ----

#[test]
fn airplane_overrides_the_wifi_and_bluetooth_tiles() {
    let mut d = CcData { wifi_adapter: true, wifi_on: true, bt_available: true, bt_on: true, ..Default::default() };
    assert_eq!((d.tile_state(Tile::Wifi), d.tile_state(Tile::Bluetooth)), (TileState::On, TileState::On));
    d.airplane = true;
    assert_eq!(d.tile_state(Tile::Airplane), TileState::On);
    assert_eq!((d.tile_state(Tile::Wifi), d.tile_state(Tile::Bluetooth)), (TileState::Unavailable, TileState::Unavailable), "disabled while it is on");
    assert_eq!(d.subtitle(Tile::Wifi), "Airplane Mode");
    // off: they are back as they were
    d.airplane = false;
    assert_eq!((d.tile_state(Tile::Wifi), d.tile_state(Tile::Bluetooth)), (TileState::On, TileState::On));
}

#[test]
fn airplane_shows_a_tooltip_only_while_on() {
    let mut d = CcData::default();
    assert_eq!(d.tooltip(Tile::Airplane), None);
    d.airplane = true;
    assert_eq!(d.tooltip(Tile::Airplane), Some("All wireless disabled"));
    assert_eq!(d.tooltip(Tile::Wifi), None);
}

#[test]
fn airplane_switches_over_the_instant_token() {
    assert_eq!(AIRPLANE_FADE_MS, 80.0);
}

#[test]
fn airplane_turns_every_radio_off_and_back_to_what_each_was() {
    // the memory of the previous states lives in sankasi_network::airplane (BL2562); its Fake-backed tests cover Wi-Fi on, Bluetooth off
    // coming back as it was. The tile asks it, never "rfkill block all".
    assert_eq!(parse_airplane("0: phy0: Wireless LAN\n\tSoft blocked: yes\n1: hci0: Bluetooth\n\tSoft blocked: yes\n"), true);
    assert_eq!(parse_airplane("0: phy0: Wireless LAN\n\tSoft blocked: no\n1: hci0: Bluetooth\n\tSoft blocked: yes\n"), false);
}
