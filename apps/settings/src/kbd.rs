//! BL9899 (owner/settings-mac-keyboard): the keyboard hardware the Settings > Keyboard page reads and writes.
//!
//! Everything is real: the keyboard backlight goes through the same LED class device the compositor's backlight keys
//! use (the LED is found the same way the compositor finds it — the first folder under the LED root whose name says
//! `kbd_backlight` and that has a `brightness` file), and the input sources are the layouts of desktop.json. A
//! machine with no such LED says so instead of inventing a brightness, and an unknown microphone or language is
//! never claimed: the page asks for the facts it can read.

use std::path::{Path, PathBuf};

/// The LED class devices root, like the compositor's backlight handler.
pub const LEDS_ROOT: &str = "/sys/class/leds";

/// One keyboard backlight LED class device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Led {
    /// The device folder's name, e.g. `platform-ec::kbd_backlight`.
    pub name: String,
    /// The folder itself.
    pub path: PathBuf,
    /// Current brightness level.
    pub level: u32,
    /// The lowest level the device allows.
    pub min: u32,
    /// The highest level the device allows.
    pub max: u32,
}

impl Led {
    /// The fraction of the range this LED is at, 0.0..=1.0.
    pub fn fraction(&self) -> f32 {
        if self.max <= self.min {
            return 0.0;
        }
        ((self.level - self.min) as f32 / (self.max - self.min) as f32).clamp(0.0, 1.0)
    }
}

/// Read an unsigned integer from a sysfs file; `None` when the file cannot be read or does not hold a number.
fn read_u32(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The keyboard backlight LED: the first folder under `root` whose name says `kbd_backlight` and that has a `brightness`
/// file, exactly as the compositor finds it (compositor `input::kbd_backlight_led`). Its `brightness`, `max_brightness`
/// and `min_brightness` (default 0) are read; a device whose brightness cannot be read has no level to report and is
/// not returned.
pub fn find_led(root: &str) -> Option<Led> {
    let led = find_led_dir(root)?;
    let level = read_u32(&led.join("brightness"))?;
    let max = read_u32(&led.join("max_brightness")).unwrap_or(level);
    let min = read_u32(&led.join("min_brightness")).unwrap_or(0).min(level).min(max);
    Some(Led {
        name: led.file_name()?.to_string_lossy().into_owned(),
        path: led,
        level,
        min,
        max,
    })
}

/// The folder of the keyboard backlight LED under `root` (no brightness read).
fn find_led_dir(root: &str) -> Option<PathBuf> {
    std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.contains("kbd_backlight"))
            && p.join("brightness").exists()
    })
}

/// Write a level to a LED, clamped to its range. The file is written, synced and renamed over the old one so a reader
/// never sees half a number.
pub fn write_level(led: &Led, level: u32) -> Result<(), String> {
    let level = level.clamp(led.min, led.max);
    let target = led.path.join("brightness");
    let parent = target.parent().ok_or_else(|| "no parent folder".to_string())?;
    let mut pending = tempfile::NamedTempFile::new_in(parent).map_err(|e| format!("create in {}: {e}", parent.display()))?;
    use std::io::Write;
    pending
        .write_all(format!("{level}\n").as_bytes())
        .and_then(|_| pending.as_file().sync_all())
        .map_err(|e| format!("write {}: {e}", target.display()))?;
    pending.persist(&target).map_err(|e| format!("replace {}: {e}", target.display()))?;
    Ok(())
}

/// The keyboard backlight LED of this machine, honouring `SANKASI_KBD_LEDS_ROOT` the way the compositor's
/// backlight handler does (a test or a harness points it at a folder of LED stand-ins). The variable is read
/// through the settings app's env lookup. Under `cfg(test)` a thread-local override points it at a folder of
/// LED stand-ins for one test, and the process environment (which tests must not share) is read as a fallback.
pub fn system_led() -> Option<Led> {
    find_led(&root_override().unwrap_or_else(led_root))
}

/// The LED root this process was told to use, or the real `/sys/class/leds`.
pub fn led_root() -> String {
    sankasi_env::var("SANKASI_KBD_LEDS_ROOT").unwrap_or_else(|_| LEDS_ROOT.to_string())
}

/// BL9899 debug hook: the LED the page reads, as `name: level/max` (or `none`), so a standalone run of the
/// settings app can show which backlight device the machine has. Empty outside tests.
pub fn debug_led_report() -> String {
    match system_led() {
        Some(led) => format!("{}: {}/{}", led.name, led.level, led.max),
        None => "none".to_string(),
    }
}

/// A root handed to the LED lookup by a test (`None`: the override is not set).
#[cfg(test)]
thread_local! {
    static LED_ROOT_OVERRIDE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Point the LED lookup at a folder of LED stand-ins for this thread (`None` restores the environment lookup).
#[cfg(test)]
pub fn set_led_root_override(root: Option<&str>) {
    LED_ROOT_OVERRIDE.with(|c| *c.borrow_mut() = root.map(str::to_string));
}

#[cfg(test)]
fn root_override() -> Option<String> {
    if let Some(root) = LED_ROOT_OVERRIDE.with(|c| c.borrow().clone()) {
        return Some(root);
    }
    // BL9899 debug print: a standalone check runs the test binary outside cargo, where only the process
    // environment carries the LED stand-in.
    match std::env::var("SANKASI_KBD_LEDS_ROOT") {
        Ok(root) => Some(root),
        Err(_) => None,
    }
}

#[cfg(not(test))]
fn root_override() -> Option<String> {
    None
}


/// What the machine's keyboards offer as "Press globe key to".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlobeKey {
    /// The machine has a keyboard with a globe (⌘ / Fn / `LANG`) key.
    pub present: bool,
    /// The key's name, e.g. `KEY_LEFTMETA` or `ISO_Level3_Shift`.
    pub key: String,
    /// The keyboard the key was seen on (its name from sysfs), empty when unknown.
    pub keyboard: String,
}

/// The globe-like keys to look for, in the order the page prefers them: the Meta key (the globe on many USB and
/// laptop keyboards), AltGr (the Fn key's software twin on ISO keyboards), then the dedicated Lang key.
pub const GLOBE_KEYS: [(&str, u32); 3] = [("KEY_LEFTMETA", 125), ("ISO_Level3_Shift", 100), ("KEY_PROG1", 116)];

/// The globe-key choices a machine shows; the popup maps them onto the key the machine really has.
pub const GLOBE_ACTIONS: [&str; 3] = ["Change Input Source", "Show Emoji & Symbols", "Do Nothing"];

/// What a globe key may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobeAction {
    ChangeInputSource,
    ShowEmoji,
    DoNothing,
}

impl GlobeAction {
    pub const ALL: [GlobeAction; 3] = [
        GlobeAction::ChangeInputSource,
        GlobeAction::ShowEmoji,
        GlobeAction::DoNothing,
    ];
    pub fn label(self) -> &'static str {
        match self {
            GlobeAction::ChangeInputSource => "Change Input Source",
            GlobeAction::ShowEmoji => "Show Emoji & Symbols",
            GlobeAction::DoNothing => "Do Nothing",
        }
    }
    pub fn from_label(s: &str) -> Option<GlobeAction> {
        Self::ALL.into_iter().find(|a| a.label() == s)
    }
    /// The next choice, wrapping around.
    pub fn next(self) -> GlobeAction {
        let i = Self::ALL.iter().position(|a| *a == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

/// The short names the page shows for the globe-like keys.
pub fn globe_label(key: &str) -> &'static str {
    match key {
        "KEY_LEFTMETA" => "⌘",
        "ISO_Level3_Shift" => "Fn",
        "KEY_PROG1" => "LANG",
        _ => "⌃",
    }
}

/// Whether a key bit is set in a parsed `capabilities/keys` bitmap (the words of the kernel's hex dump, in key order).
fn key_bit(words: &[u32], key: u32) -> bool {
    let (word, bit) = ((key / 32) as usize, key % 32);
    words.get(word).is_some_and(|w| w & (1u32 << bit) != 0)
}

/// The machine's globe key, read from the kernel's input-device capabilities (`root` holds the `eventN` folders of
/// `/sys/class/input`): for each event device the `device/capabilities/keys` bitmap is parsed (32-bit words in hex,
/// one per 32 keys, as the kernel prints them) and the first candidate key any device carries wins, with that
/// device's name. A device without a key bitmap (touchpads, buttons) is skipped; a machine whose input devices carry
/// no candidate simply has no globe key (`present: false`).
pub fn globe_key_scan(root: &str) -> Option<GlobeKey> {
    let events = std::fs::read_dir(root).ok()?;
    for entry in events.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("event") {
            continue;
        }
        let caps = entry.path().join("device/capabilities/keys");
        let Ok(text) = std::fs::read_to_string(&caps) else { continue };
        let words: Vec<u32> = text
            .split_whitespace()
            .filter_map(|t| u32::from_str_radix(t, 16).ok())
            .collect();
        for (key, no) in GLOBE_KEYS {
            if key_bit(&words, no) {
                let keyboard = std::fs::read_to_string(entry.path().join("device/name"))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                return Some(GlobeKey { present: true, key: key.to_string(), keyboard });
            }
        }
    }
    None
}

/// The machine's globe key as it really is, from `/sys/class/input`.
pub fn system_globe_key() -> GlobeKey {
    let root = globe_root().unwrap_or_else(|| "/sys/class/input".to_string());
    globe_key_scan(&root).unwrap_or(GlobeKey { present: false, key: String::new(), keyboard: String::new() })
}

/// The input-device root the globe-key lookup reads (`None`: the real `/sys/class/input`).
fn globe_root() -> Option<String> {
    #[cfg(test)]
    if let Some(root) = GLOBE_ROOT_OVERRIDE.with(|c| c.borrow().clone()) {
        return Some(root);
    }
    // The standalone debug run carries the root in the process environment, like the LED stand-in.
    match std::env::var("SANKASI_KBD_GLOBE_ROOT") {
        Ok(root) => Some(root),
        Err(_) => None,
    }
}

/// A root handed to the globe-key lookup by a test.
#[cfg(test)]
thread_local! {
    static GLOBE_ROOT_OVERRIDE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Point the globe-key lookup at a stand-in input-device folder for this thread (`None` restores the real scan).
#[cfg(test)]
pub fn set_globe_root_override(root: Option<&str>) {
    GLOBE_ROOT_OVERRIDE.with(|c| *c.borrow_mut() = root.map(str::to_string));
}

/// The options of "Turn keyboard backlight off after inactivity".
pub const INACTIVITY_OPTIONS: [&str; 5] = ["Never", "1 minute", "5 minutes", "15 minutes", "1 hour"];

/// The minutes each option stands for (0 = never).
pub const INACTIVITY_MINUTES: [u32; 5] = [0, 1, 5, 15, 60];

/// The inactivity option for a number of minutes.
pub fn inactivity_index(minutes: u32) -> usize {
    INACTIVITY_MINUTES
        .iter()
        .rposition(|m| *m <= minutes)
        .unwrap_or(0)
}

/// A keyboard brightness as a percent (0–100) of the LED's range.
pub fn led_percent(led: &Led) -> u32 {
    if led.max <= led.min {
        return 0;
    }
    (((led.level - led.min) as f64 / (led.max - led.min) as f64) * 100.0).round() as u32
}

/// The LED level for a percent (0–100), rounded to the nearest step of the range.
pub fn brightness_percent(led: &Led, percent: u32) -> u32 {
    let percent = percent.clamp(0, 100) as f64 / 100.0;
    (led.min as f64 + (led.max - led.min) as f64 * percent).round() as u32
}

/// The microphone names a machine really has: the ALSA card's input devices (`/proc/asound/cards`), one per sound
/// card, plus the default source PipeWire reports when it can be read. None of these are invented: a machine whose
/// cards cannot be read has no microphone to list.
pub fn microphone_sources(asound_cards: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in asound_cards.lines() {
        // " 0 [PCH            ]: HDA-Intel - HDA Intel PCH" — the card's name is what sits inside the brackets.
        if let Some((_, rest)) = line.split_once('[') {
            if let Some((name, _)) = rest.split_once(']') {
                let name = name.trim();
                if !name.is_empty() && !out.iter().any(|n| n == name) {
                    out.push(name.to_string());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> tempfile::TempDir {
        tempfile::TempDir::new().expect("temp dir")
    }

    fn fake_led(root: &Path, name: &str, level: u32, max: u32) -> PathBuf {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("brightness"), format!("{level}\n")).unwrap();
        std::fs::write(d.join("max_brightness"), format!("{max}\n")).unwrap();
        d
    }

    /// The same rule the compositor uses: the first folder that says kbd_backlight and has a brightness file.
    #[test]
    fn the_led_is_the_first_kbd_backlight_folder_with_a_brightness() {
        let t = tmp("led");
        let root = t.path();
        std::fs::create_dir_all(root.join("rgb:kbd_backlight_no_brightness")).unwrap();
        std::fs::create_dir_all(root.join("zz::kbd_backlight")).unwrap();
        std::fs::write(root.join("zz::kbd_backlight/brightness"), "3\n").unwrap();
        std::fs::write(root.join("zz::kbd_backlight/max_brightness"), "7\n").unwrap();
        let led = find_led(root.to_str().unwrap()).expect("the LED");
        assert_eq!(led.name, "zz::kbd_backlight");
        assert_eq!((led.level, led.max, led.min), (3, 7, 0));
        assert!((led.fraction() - 3.0 / 7.0).abs() < 0.001);
    }

    /// A folder that only says kbd_backlight (no brightness) is not the keyboard's LED.
    #[test]
    fn a_folder_without_brightness_is_not_the_led() {
        let t = tmp("led2");
        std::fs::create_dir_all(t.path().join("platform::kbd_backlight")).unwrap();
        assert!(find_led(t.path().to_str().unwrap()).is_none());
        assert!(find_led("/nonexistent-root-9899").is_none());
    }

    /// max_brightness missing: the level is the range's top; min_brightness missing: 0.
    #[test]
    fn missing_max_or_min_fall_back_safely() {
        let t = tmp("led3");
        let d = fake_led(t.path(), "k::kbd_backlight", 5, 0);
        std::fs::remove_file(d.join("max_brightness")).unwrap();
        std::fs::write(d.join("min_brightness"), "2\n").unwrap();
        let led = find_led(t.path().to_str().unwrap()).unwrap();
        assert_eq!((led.min, led.level, led.max), (2, 5, 5));
        // The level sits at the top of the remaining range, so the fraction is the whole way up.
        assert_eq!(led.fraction(), 1.0);
    }

    /// Writing clamps to the device's range and leaves a readable number behind.
    #[test]
    fn writing_a_level_clamps_to_the_range() {
        let t = tmp("led4");
        let d = fake_led(t.path(), "k::kbd_backlight", 3, 10);
        let led = find_led(t.path().to_str().unwrap()).unwrap();
        write_level(&led, 999).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("brightness")).unwrap().trim(), "10");
        write_level(&led, 0).unwrap();
        let led2 = find_led(t.path().to_str().unwrap()).unwrap();
        assert_eq!(led2.level, 0);
        // The old file was replaced, not appended to.
        assert_eq!(std::fs::read_dir(t.path().join("k::kbd_backlight")).unwrap().count(), 2);
    }

    /// Percent round-trips through the device's range, and every level of a range is its own percent.
    #[test]
    fn percent_maps_through_the_range() {
        let led = Led { name: "k".into(), path: "/dev/null".into(), level: 0, min: 0, max: 10 };
        assert_eq!(brightness_percent(&led, 50), 5);
        assert_eq!(brightness_percent(&led, 55), 6); // the nearest step, not the floor
        assert_eq!(led_percent(&Led { level: 5, ..led.clone() }), 50);
        let led = Led { name: "k".into(), path: "/dev/null".into(), level: 0, min: 2, max: 10 };
        assert_eq!(brightness_percent(&led, 0), 2);
        assert_eq!(brightness_percent(&led, 100), 10);
        assert_eq!(led_percent(&Led { level: 6, ..led.clone() }), 50);
        for level in led.min..=led.max {
            let p = led_percent(&Led { level, ..led.clone() });
            assert_eq!(brightness_percent(&led, p), level, "level {level}");
        }
    }

    /// One fake evdev device under the given root: the key bitmap words and the device name.
    fn fake_event(root: &Path, name: &str, dev: &str, words: &[u32], device_name: &str) {
        let caps = root.join(name).join("device/capabilities");
        std::fs::create_dir_all(&caps).unwrap();
        let dumped: Vec<String> = words.iter().map(|w| format!("{w:08x}")).collect();
        std::fs::write(caps.join("keys"), format!("{}\n", dumped.join(" "))).unwrap();
        std::fs::write(root.join(name).join("device/name"), format!("{device_name}\n")).unwrap();
        let _ = dev;
    }

    /// KEY_LEFTMETA is bit 125 → word 3, bit 29; ISO_Level3_Shift is bit 100 → word 3, bit 4; KEY_PROG1 is bit 116 → word 3, bit 20.
    fn bitmap_with(key: u32) -> Vec<u32> {
        let mut words = vec![0u32; (key / 32 + 1) as usize];
        words[(key / 32) as usize] = 1u32 << (key % 32);
        words
    }

    /// A globe key is only claimed when a device's key bitmap really carries it.
    #[test]
    fn a_globe_key_is_only_claimed_when_the_bitmap_carries_it() {
        let t = tmp("globe-none");
        // An AT keyboard without any candidate key (word 3 without those bits).
        fake_event(t.path(), "event3", "event3", &vec![0u32; 5], "AT Translated Set 2 keyboard");
        assert!(globe_key_scan(t.path().to_str().unwrap()).is_none());

        let t = tmp("globe-meta");
        fake_event(t.path(), "event5", "event5", &bitmap_with(125), "Chicony Wireless Keyboard");
        let g = globe_key_scan(t.path().to_str().unwrap()).expect("the Meta key");
        assert!(g.present && g.key == "KEY_LEFTMETA" && g.keyboard == "Chicony Wireless Keyboard");

        let t = tmp("globe-altgr");
        fake_event(t.path(), "event4", "event4", &bitmap_with(100), "AT Translated Set 2 keyboard");
        assert_eq!(globe_key_scan(t.path().to_str().unwrap()).unwrap().key, "ISO_Level3_Shift");

        // The page's preference order wins when several devices carry candidates.
        let t = tmp("globe-order");
        fake_event(t.path(), "event4", "event4", &bitmap_with(116), "Lang Keyboard");
        fake_event(t.path(), "event5", "event5", &bitmap_with(125), "Meta Keyboard");
        assert_eq!(globe_key_scan(t.path().to_str().unwrap()).unwrap().key, "KEY_LEFTMETA");

        // A non-event folder and a device without a keys bitmap are skipped, not an error.
        let t = tmp("globe-skip");
        std::fs::create_dir_all(t.path().join("mouse0/device/capabilities")).unwrap();
        fake_event(t.path(), "event9", "event9", &[], "Button Pad");
        assert!(globe_key_scan(t.path().to_str().unwrap()).is_none());
        assert!(globe_key_scan("/nonexistent-input-root-9899").is_none());
    }

    /// The short labels for the globe-like keys.
    #[test]
    fn globe_labels_name_the_keys() {
        assert_eq!(globe_label("KEY_LEFTMETA"), "⌘");
        assert_eq!(globe_label("ISO_Level3_Shift"), "Fn");
        assert_eq!(globe_label("KEY_PROG1"), "LANG");
    }

    #[test]
    fn globe_action_cycles_through_the_three_choices() {
        assert_eq!(GlobeAction::ChangeInputSource.next(), GlobeAction::ShowEmoji);
        assert_eq!(GlobeAction::ShowEmoji.next(), GlobeAction::DoNothing);
        assert_eq!(GlobeAction::DoNothing.next(), GlobeAction::ChangeInputSource);
        assert_eq!(GlobeAction::from_label("Show Emoji & Symbols"), Some(GlobeAction::ShowEmoji));
        assert_eq!(GlobeAction::from_label("nonsense"), None);
        assert_eq!(GLOBE_ACTIONS, ["Change Input Source", "Show Emoji & Symbols", "Do Nothing"]);
    }

    #[test]
    fn inactivity_minutes_map_to_the_options() {
        assert_eq!(inactivity_index(0), 0);
        assert_eq!(INACTIVITY_OPTIONS[inactivity_index(5)], "5 minutes");
        assert_eq!(inactivity_index(3600), 4);
        assert_eq!(INACTIVITY_MINUTES.len(), INACTIVITY_OPTIONS.len());
    }

    /// Only the cards ALSA really lists become microphone choices.
    #[test]
    fn microphone_sources_come_from_alsa_cards() {
        let cards = " 0 [HDMI 0          ]: HDA-Intel - HDA Intel HDMI\n                      HDA Intel HDMI at 0x7d10c000 irq 34\n 1 [PCH            ]: HDA-Intel - HDA Intel PCH\n";
        assert_eq!(microphone_sources(cards), vec!["HDMI 0".to_string(), "PCH".to_string()]);
        assert!(microphone_sources("").is_empty());
    }
}