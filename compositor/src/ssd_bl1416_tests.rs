/// BL1416: Traffic-light colours must be fixed identity tokens (coral #E8645A,
/// amber #E8B44A, teal #5ABAA8) regardless of theme. Headless tests sample
/// SsdLook::for_windows in both dark and light modes and assert identical
/// RGB values for all three buttons.
use crate::shell::SsdLook;
use crate::theme::Theme;

/// Expected fixed identity colours per spec §3.1.
const CORAL: [u8; 3] = [0xE8, 0x64, 0x5A]; // close
const AMBER: [u8; 3] = [0xE8, 0xB4, 0x4A]; // minimize
const TEAL: [u8; 3] = [0x5A, 0xBA, 0xA8]; // maximize

/// BL1416 §1: close button is coral #E8645A in both dark and light themes.
#[test]
fn bl1416_close_button_is_coral_in_both_themes() {
    let theme = Theme::default();
    for dark in [true, false] {
        let look = SsdLook::for_windows(&theme, dark);
        // ctl order: [minimize, maximize, close]
        assert_eq!(look.ctl[2], CORAL,
            "BL1416: close button must be coral #E8645A in {} theme, got #{:02X}{:02X}{:02X}",
            if dark { "dark" } else { "light" },
            look.ctl[2][0], look.ctl[2][1], look.ctl[2][2]);
    }
}

/// BL1416 §2: minimize button is amber #E8B44A in both dark and light themes.
#[test]
fn bl1416_minimize_button_is_amber_in_both_themes() {
    let theme = Theme::default();
    for dark in [true, false] {
        let look = SsdLook::for_windows(&theme, dark);
        assert_eq!(look.ctl[0], AMBER,
            "BL1416: minimize button must be amber #E8B44A in {} theme, got #{:02X}{:02X}{:02X}",
            if dark { "dark" } else { "light" },
            look.ctl[0][0], look.ctl[0][1], look.ctl[0][2]);
    }
}

/// BL1416 §3: maximize button is teal #5ABAA8 in both dark and light themes.
#[test]
fn bl1416_maximize_button_is_teal_in_both_themes() {
    let theme = Theme::default();
    for dark in [true, false] {
        let look = SsdLook::for_windows(&theme, dark);
        assert_eq!(look.ctl[1], TEAL,
            "BL1416: maximize button must be teal #5ABAA8 in {} theme, got #{:02X}{:02X}{:02X}",
            if dark { "dark" } else { "light" },
            look.ctl[1][0], look.ctl[1][1], look.ctl[1][2]);
    }
}

/// BL1416 §4: all three traffic-light colours are identical between dark
/// and light themes — they are fixed identity tokens, not theme-derived.
#[test]
fn bl1416_traffic_lights_identical_across_themes() {
    let theme = Theme::default();
    let dark_look = SsdLook::for_windows(&theme, true);
    let light_look = SsdLook::for_windows(&theme, false);

    assert_eq!(dark_look.ctl, light_look.ctl,
        "BL1416: traffic-light colours must be identical in dark and light themes \
         (dark: [{:?}, {:?}, {:?}], light: [{:?}, {:?}, {:?}])",
        dark_look.ctl[0], dark_look.ctl[1], dark_look.ctl[2],
        light_look.ctl[0], light_look.ctl[1], light_look.ctl[2]);
}