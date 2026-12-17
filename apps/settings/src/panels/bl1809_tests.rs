//! BL1809 / BL1810 / BL1811 (review 2026-11-27-2252): the Network pane keeps each fact once with values at primary contrast, the
//! Keyboard layout chip rows use the group's full inner width with a spoken name on every chip, and the Appearance pane's mode
//! and palette groups have distinct names that search lands on. Drawn through the real panes.
use super::*;
use crate::network::{NetworkStatus, Snapshot};

fn log_of(f: impl FnOnce()) -> Vec<(String, [u8; 3], i32)> {
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    f();
    TEXT_LOG.with(|l| l.borrow().clone())
}

fn wired(speed: Option<u32>) -> Snapshot {
    Snapshot {
        status: NetworkStatus {
            wired_connected: true,
            wired_interface: Some("enp3s0".into()),
            wired_ip: Some("10.10.1.5".into()),
            wired_speed: speed,
            wifi_enabled: true,
            ..Default::default()
        },
        adapter: true,
        available: true,
        ..Default::default()
    }
}

#[test]
fn bl1809_each_wired_fact_appears_once_and_values_are_primary_text_over_muted_labels() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 800);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    let log = log_of(|| draw_network_snapshot(&mut buf, &theme, &mut font, 272, 16, 596, wired(Some(1000))));
    let count = |needle: &str| log.iter().filter(|(t, _, _)| t.contains(needle)).count();
    assert_eq!(count("enp3s0"), 1, "the interface name once: {log:?}");
    assert_eq!(count("10.10.1.5"), 1, "the IPv4 address once");
    assert_eq!(count("1 Gb/s") + count("1000 Mb/s"), 1, "the speed once");
    // the summary holds the state and the speed; the details hold the interface and the address
    assert!(log.iter().any(|(t, _, _)| t == "Connected by cable") && log.iter().any(|(t, _, _)| t == "1 Gb/s"), "summary: state and speed");
    // values at primary text contrast against the card, labels muted
    let card = sankasi_toolkit::controls::raised(&theme);
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    for value in ["enp3s0", "10.10.1.5"] {
        let (_, ink, _) = log.iter().find(|(t, _, _)| t == value).unwrap();
        assert_eq!(*ink, theme.fg, "{value} is primary text");
        assert!(sankasi_ui::theme::contrast(*ink, card) >= 4.5, "{value} meets 4.5:1 against the card");
    }
    for label in ["Interface", "IP address"] {
        let (_, ink, _) = log.iter().find(|(t, _, _)| t == label).unwrap();
        assert_eq!(*ink, muted, "{label} is the muted label");
    }
    // an unknown speed is said once too, in the summary only
    let log = log_of(|| draw_network_snapshot(&mut buf, &theme, &mut font, 272, 16, 596, wired(None)));
    assert_eq!(log.iter().filter(|(t, _, _)| t.contains("peed")).count(), 1, "unknown speed appears once: {log:?}");
}

fn keyboard_at(width: u32) -> (Vec<(i32, i32, u32, u32, String, bool, String)>, keyboard::KeyboardLayout) {
    let mut s = crate::state::SettingsState::new();
    s.jump_to_panel(crate::state::SettingsState::panel_from_env(Some("Keyboard")).unwrap());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(width + 300, 700);
    buf.clear(theme.bg);
    // BL9899: the layout chips are the Input Sources sheet's rows; the state opens it for the draw.
    s.set_keyboard_sheet(2);
    s.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, width);
    (keyboard_chips_named(), keyboard::KEYBOARD_LAYOUT.with(|l| l.borrow().clone()))
}

/// BL3752: pills flow-wrap by label size (BL4056); each pill stays within the card's
/// inner width and no fixed column tracks apply. Every chip still has a spoken name.
#[test]
fn bl1810_pills_flow_within_card_at_two_widths_and_every_chip_has_a_spoken_name() {
    for width in [700u32, 460] {
        let (chips, layout) = keyboard_at(width);
        let group = layout.chips.expect("the chips group is drawn");
        assert_eq!(group.2, width, "the group is the pane's inner width at {width}");
        assert!(!chips.is_empty());
        let right = group.0 + group.2 as i32;
        // BL3752: every pill stays within the card (flow layout, not fixed grid).
        for c in &chips {
            assert!(c.0 + c.2 as i32 <= right, "pill at x={} w={} exceeds card right edge {} at width {width}", c.0, c.2, right);
            assert!(c.0 >= group.0, "pill at x={} starts before card left edge {}", c.0, group.0);
        }
        for g in &layout.groups {
            assert_eq!(g.0 + g.2 as i32, right, "the shortcut groups end at the same edge");
        }
        for c in &chips {
            assert!(c.6.contains("enabled"), "the chip {} has a spoken name that says its state: {:?}", c.4, c.6);
        }
    }
    // the same names reach the accessibility tree, with the active layout said in words
    let mut s = crate::state::SettingsState::new();
    s.jump_to_panel(crate::state::SettingsState::panel_from_env(Some("Keyboard")).unwrap());
    let theme = Theme::dark();
    let mut buf = Renderer::new(1000, 700);
    buf.clear(theme.bg);
    // BL9899: the chips are the Input Sources sheet, opened on the state.
    s.set_keyboard_sheet(2);
    s.draw_active_panel(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 700);
    let tree = crate::a11y_tree::tree(&s, &sankasi_toolkit::focus::FocusManager::new());
    let named: Vec<_> = tree.nodes.iter().filter(|n| n.key.starts_with("layout-chip-")).collect();
    assert_eq!(named.len(), keyboard_chips_named().len(), "every chip is a node");
    assert!(named.iter().all(|n| n.name.contains("enabled") || n.name.contains("not enabled")));
    assert!(named.iter().any(|n| n.name.contains("active")), "the active layout says so in words");
}

#[test]
fn bl1811_mode_and_palette_are_distinct_names_and_search_lands_on_each() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 900);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    let log = log_of(|| draw_appearance(&mut buf, &theme, &mut font, 272, 16, 596));
    let texts: Vec<&str> = log.iter().map(|(t, _, _)| t.as_str()).collect();
    // BL9881: the group names are the macOS ones; "Palette" is gone.
    assert!(texts.contains(&"APPEARANCE"), "the first group is the appearance group: {texts:?}");
    assert!(texts.contains(&"LIQUID GLASS"), "the second group is the glass intensity: {texts:?}");
    assert!(!texts.iter().any(|t| t.eq_ignore_ascii_case("palette")), "nothing is still called Palette: {texts:?}");
    let lands = |q: &str, option: &str| {
        let r = crate::state::SettingsState::search_panels(q);
        r.iter().any(|x| x.label == "Appearance" && x.option_match == Some(option_static(option)))
            && !r.iter().any(|x| x.label == "Appearance" && x.option_match.is_some_and(|o| o != option))
    };
    fn option_static(o: &str) -> &'static str {
        crate::state::options_of(&Panel::Appearance).into_iter().find(|n| *n == o).expect("a declared section")
    }
    assert!(lands("Mode", "Appearance"), "searching Mode lands on the appearance group");
    assert!(lands("Liquid glass", "Liquid Glass"), "searching the glass word lands on that section");
    assert!(lands("Windows", "Windows"), "the Windows section is searchable");
    assert!(lands("Sidebar", "Windows"), "searching the sidebar word lands on the Windows section");
}
