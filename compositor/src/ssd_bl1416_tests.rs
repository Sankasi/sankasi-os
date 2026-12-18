/// BL1416: Traffic-light colours must be fixed identity tokens regardless of
/// theme. Headless tests sample SsdLook::for_windows in both dark and light
/// modes and assert identical RGB values for all three buttons.
/// BL5292 (loop #99, review 2026-12-17-0226): the identity colours are the
/// macOS ones the maintainers chose in BL9984 (16 Dec) and look-and-feel.md §3.1
/// now documents: close #FF5F57, minimize #FEBC2E, maximize #28C840 — they
/// replaced the first coral #E8645A / amber #E8B44A / teal #5ABAA8 set.
use crate::shell::SsdLook;
use crate::theme::Theme;

/// Expected fixed identity colours per spec §3.1 (BL9984 macOS set).
const CORAL: [u8; 3] = [0xFF, 0x5F, 0x57]; // close
const AMBER: [u8; 3] = [0xFE, 0xBC, 0x2E]; // minimize
const TEAL: [u8; 3] = [0x28, 0xC8, 0x40]; // maximize

/// BL1416 §1: close button is #FF5F57 in both dark and light themes.
#[test]
fn bl1416_close_button_is_coral_in_both_themes() {
    let theme = Theme::default();
    for dark in [true, false] {
        let look = SsdLook::for_windows(&theme, dark);
        // ctl order: [minimize, maximize, close]
        assert_eq!(look.ctl[2], CORAL,
            "BL1416: close button must be #FF5F57 in {} theme, got #{:02X}{:02X}{:02X}",
            if dark { "dark" } else { "light" },
            look.ctl[2][0], look.ctl[2][1], look.ctl[2][2]);
    }
}

/// BL1416 §2: minimize button is #FEBC2E in both dark and light themes.
#[test]
fn bl1416_minimize_button_is_amber_in_both_themes() {
    let theme = Theme::default();
    for dark in [true, false] {
        let look = SsdLook::for_windows(&theme, dark);
        assert_eq!(look.ctl[0], AMBER,
            "BL1416: minimize button must be #FEBC2E in {} theme, got #{:02X}{:02X}{:02X}",
            if dark { "dark" } else { "light" },
            look.ctl[0][0], look.ctl[0][1], look.ctl[0][2]);
    }
}

/// BL1416 §3: maximize button is #28C840 in both dark and light themes.
#[test]
fn bl1416_maximize_button_is_teal_in_both_themes() {
    let theme = Theme::default();
    for dark in [true, false] {
        let look = SsdLook::for_windows(&theme, dark);
        assert_eq!(look.ctl[1], TEAL,
            "BL1416: maximize button must be #28C840 in {} theme, got #{:02X}{:02X}{:02X}",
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