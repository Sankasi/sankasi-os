//! BL9869 (owner/fn-keys-wrong-laptop): what the top row of a laptop's own keyboard does when it sends plain F1-F12.
//!
//! The icons printed on the row differ per laptop, so the table is picked by the machine's DMI names and a machine that is not known
//! keeps its F-keys. A key that arrives as its media code already (the firmware's Fn lock) never comes here. An F-key of another
//! keyboard, or of one that has brightness keys of its own, stays an F-key: the laptop's icons are not printed on it.
//! Codes are evdev's (linux/input-event-codes.h): F1-F10 are 59-68, F11 and F12 are 87 and 88.

pub const MUTE: u32 = 113;
pub const VOLUME_DOWN: u32 = 114;
pub const VOLUME_UP: u32 = 115;
pub const SLEEP: u32 = 142;
pub const DISPLAY: u32 = 227;
pub const KBD_LIGHT_TOGGLE: u32 = 228;
pub const KBD_LIGHT_DOWN: u32 = 229;
pub const KBD_LIGHT_UP: u32 = 230;
pub const BRIGHTNESS_DOWN: u32 = 224;
pub const BRIGHTNESS_UP: u32 = 225;
pub const AIRPLANE: u32 = 247;
pub const MIC_MUTE: u32 = 248;
pub const TOUCHPAD: u32 = 530;
pub const SCREENSHOT: u32 = crate::capture::KEY_PRINT;
/// BL9642: the code the owner's keyboard sends for Fn+Esc (KEY_FN_ESC), which flips the function keys switch.
pub const FN_ESC: u32 = 465;
/// The fan profile key: the code the kernel's ASUS drivers send for it (KEY_PROG4).
pub const FAN_PROFILE: u32 = 203;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Row {
    /// ASUS ROG Flow Z13 (GZ302): as printed on the owner's keyboard (photo, 15 Dec 2026).
    Z13,
    /// Dell Latitude 7300 (Dell's keyboard function guide, article 000142550).
    Latitude7300,
    /// Not known: F1-F12 are F1-F12.
    #[default]
    Plain,
}

impl Row {
    pub fn of_machine() -> Row {
        let read = |f: &str| std::fs::read_to_string(format!("/sys/class/dmi/id/{f}")).unwrap_or_default();
        Row::of(read("sys_vendor").trim(), read("product_name").trim())
    }

    pub fn of(vendor: &str, product: &str) -> Row {
        if vendor.starts_with("ASUS") && product.contains("GZ302") {
            Row::Z13
        } else if vendor.starts_with("Dell") && product == "Latitude 7300" {
            Row::Latitude7300
        } else {
            Row::Plain
        }
    }

    /// The media code printed on this F-key, `None` when it is only an F-key.
    pub fn action(self, keycode: u32) -> Option<u32> {
        let f = match keycode {
            59..=68 => keycode - 58,
            87 | 88 => keycode - 76,
            _ => return None,
        };
        match (self, f) {
            (Row::Z13 | Row::Latitude7300, 1) => Some(MUTE),
            (Row::Z13 | Row::Latitude7300, 2) => Some(VOLUME_DOWN),
            (Row::Z13 | Row::Latitude7300, 3) => Some(VOLUME_UP),
            (Row::Z13 | Row::Latitude7300, 4) => Some(MIC_MUTE),
            (Row::Z13, 5) => Some(FAN_PROFILE),
            (Row::Z13, 6) => Some(SCREENSHOT),
            (Row::Z13, 7) => Some(BRIGHTNESS_DOWN),
            (Row::Z13, 8) => Some(BRIGHTNESS_UP),
            (Row::Z13, 9) => Some(DISPLAY),
            (Row::Z13, 10) => Some(TOUCHPAD),
            (Row::Z13, 11) => Some(SLEEP),
            (Row::Z13, 12) => Some(AIRPLANE),
            (Row::Latitude7300, 5) => Some(KBD_LIGHT_TOGGLE),
            (Row::Latitude7300, 6) => Some(BRIGHTNESS_DOWN),
            (Row::Latitude7300, 7) => Some(BRIGHTNESS_UP),
            (Row::Latitude7300, 8) => Some(DISPLAY),
            (Row::Latitude7300, 10) => Some(SCREENSHOT),
            _ => None,
        }
    }

    /// Whether a keyboard is the laptop's own and needs the table. The machine's own DMI names say which laptop it is; the
    /// device name only tells the laptop's own keyboard from a USB or Bluetooth one. A machine with brightness keys on the
    /// top row has them here too (the ROG Flow Z13's second "N-KEY Device" and its "Asus WMI hotkeys" advertise
    /// KEY_BRIGHTNESSUP while the firmware sends the plain F1-F12 from them), so the keys are not a reason to refuse: on
    /// such a keyboard the plain F-keys still get the printed media action (BL9642, PC5).
    pub fn covers(self, device: &str) -> bool {
        match self {
            Row::Z13 => device.contains("GZ302") || device.contains("N-KEY") || device.contains("Asus WMI"),
            Row::Latitude7300 => device.starts_with("AT Translated Set 2"),
            Row::Plain => false,
        }
    }
}

pub fn is_f_key(keycode: u32) -> bool {
    matches!(keycode, 59..=68 | 87 | 88)
}

/// The next power profile after the platform's one now, in powerprofilesctl's words, and the pill's.
pub fn next_profile(platform: &str) -> (&'static str, &'static str) {
    match platform.trim() {
        "quiet" | "low-power" | "cool" => ("balanced", "Fan: Balanced"),
        "balanced" => ("performance", "Fan: Performance"),
        _ => ("power-saver", "Fan: Quiet"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: [u32; 12] = [59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88];

    #[test]
    fn bl9869_the_row_is_picked_by_the_machines_dmi_names() {
        assert_eq!(Row::of("ASUSTeK COMPUTER INC.", "ROG Flow Z13 GZ302EA_GZ302EA"), Row::Z13);
        assert_eq!(Row::of("Dell Inc.", "Latitude 7300"), Row::Latitude7300);
        assert_eq!(Row::of("Dell Inc.", "Latitude 7400"), Row::Plain);
        assert_eq!(Row::of("ASUSTeK COMPUTER INC.", "Zenbook"), Row::Plain);
        assert_eq!(Row::of("", ""), Row::Plain);
    }

    #[test]
    fn bl9869_each_table_is_what_its_keyboard_prints() {
        let row = |r: Row| F.map(|k| r.action(k).unwrap_or(0));
        assert_eq!(row(Row::Z13), [113, 114, 115, 248, 203, 99, 224, 225, 227, 530, 142, 247]);
        assert_eq!(row(Row::Latitude7300), [113, 114, 115, 248, 228, 224, 225, 227, 0, 99, 0, 0]);
        assert_eq!(row(Row::Plain), [0; 12], "an unknown laptop keeps its F-keys");
        for r in [Row::Z13, Row::Latitude7300, Row::Plain] {
            for k in (0..600).filter(|k| !F.contains(k)) {
                assert_eq!(r.action(k), None, "{k}: Caps Lock (58) was taken for F1");
            }
        }
    }

    /// The row in the owner's photo of the Z13 keyboard. Change it only for another photo.
    #[test]
    fn bl9869_the_z13_table_is_the_row_in_the_owners_photo() {
        let photo = [
            (59, MUTE, "F1 mute"),
            (60, VOLUME_DOWN, "F2 volume down"),
            (61, VOLUME_UP, "F3 volume up"),
            (62, MIC_MUTE, "F4 microphone mute"),
            (63, FAN_PROFILE, "F5 fan profile"),
            (64, SCREENSHOT, "F6 screenshot"),
            (65, BRIGHTNESS_DOWN, "F7 brightness down"),
            (66, BRIGHTNESS_UP, "F8 brightness up"),
            (67, DISPLAY, "F9 display switch"),
            (68, TOUCHPAD, "F10 touchpad"),
            (87, SLEEP, "F11 sleep"),
            (88, AIRPLANE, "F12 airplane mode"),
        ];
        assert_eq!(photo.map(|(k, ..)| k), F);
        let row = Row::of("ASUSTeK COMPUTER INC.", "ROG Flow Z13 GZ302EA_GZ302EA");
        for (key, action, printed) in photo {
            assert_eq!(row.action(key), Some(action), "{printed}");
        }
    }

    /// BL9869, BL9642: the laptop's own keyboard gets the row; another keyboard's does not. The ROG's second keyboard
    /// (the "N-KEY Device" the firmware sends the plain F-keys from) has brightness keys of its own and still gets it.
    #[test]
    fn bl9642_only_the_laptops_own_keyboard_has_the_row() {
        assert!(Row::Z13.covers("ASUSTeK Computer Inc. GZ302EA-Keyboard"));
        assert!(Row::Z13.covers("N-KEY Device"), "the firmware's own keyboard, which has the brightness keys");
        assert!(Row::Z13.covers("Asus WMI hotkeys"));
        assert!(!Row::Z13.covers("Logitech USB Keyboard"), "another keyboard's F-keys stay F-keys");
        assert!(Row::Latitude7300.covers("AT Translated Set 2 keyboard"));
        assert!(!Row::Latitude7300.covers("Logitech USB Keyboard"));
        assert!(!Row::Plain.covers("AT Translated Set 2 keyboard"), "an unknown laptop keeps its F-keys");
    }

    #[test]
    fn bl9869_the_fan_key_goes_round_the_profiles() {
        assert_eq!(["quiet\n", "balanced", "performance"].map(|p| next_profile(p).0), ["balanced", "performance", "power-saver"]);
    }
}
