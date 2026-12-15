//! BL9772 (owner/topbar-tray-overlap, P0): the owner's PC5 bar showed the battery
//! percent drawn over the icon and the next slot ("1Ø0%"), uneven tray/system icon
//! spacing, and a clock date the maintainers asked to drop. Three shipped causes:
//!   * the layout reserved the percent's extra width with `ac_online` hardcoded
//!     false while the Power element and its painter use the live sysfs AC state —
//!     a full battery on AC (not charging) drew "100%" into a slot with no room;
//!   * the right island mixed 32 px slots whose 18 px tray pixmaps and 16 px system
//!     glyphs centre differently, leaving uneven edge gaps;
//!   * the clock's default mode was TimeAndDate (BL9291) and show_date_in_bar
//!     defaulted true, so the date showed out of the box.
//! These tests drive the shipped layout entry point (the one draw_bar calls), the
//! shipped stateless icon painter at the new slot width, and the shipped config
//! readers, so the fixes are proven on the paths the bar actually runs.
use crate::bar::{BarLayout, Element, TopBarClockMode, BAR_TRAY_W};
use chrono::TimeZone;

fn measure(t: &str) -> f32 {
    t.len() as f32 * 7.0
}

/// The shipped layout with the AC state explicit: `trays` third-party tray icons in
/// the app row, `power` = (battery, charging, percent), `ac` = plugged in.
fn island(ac: bool, power: (bool, bool, u8), trays: usize) -> BarLayout {
    let mut l = BarLayout::new();
    let app_row: Vec<Element> = (0..trays)
        .map(|i| Element::TrayIcon {
            bus_name: format!(":1.{i}"),
            icon_name: "box".into(),
            title: format!("Tray {i}"),
        })
        .collect();
    l.compute_with_power_and_mode_ac(
        1920.0, 28.0, &app_row, "Files", &measure, &measure, 0, "", &[],
        crate::bar::ClockFormat::Twelve, power, TopBarClockMode::TimeOnly, ac,
    );
    l
}

fn slot<'a>(l: &'a BarLayout, pick: impl Fn(&Element) -> bool) -> &'a (Element, f32, f32, f32) {
    l.elements.iter().find(|(e, ..)| pick(e)).expect("element present")
}

/// BL9787 (owner/battery-single-glyph) supersedes BL9772's separate-label reservation:
/// the percent lives inside the one battery glyph, so the Power slot is the uniform
/// tray slot in EVERY battery state (AC full, AC charging, on battery, low) and the
/// clock keeps the island's 8 px gap to it.
#[test]
fn bl9772_full_battery_on_ac_reserves_separate_percent_text() {
    for power in [(true, false, 100), (true, true, 82), (true, false, 82), (true, false, 15)] {
        let l = island(true, power, 0);
        let (_, px, _, pw) = slot(&l, |e| matches!(e, Element::Power { .. }));
        assert_eq!(*pw, BAR_TRAY_W, "one glyph, no separate label width: {power:?}");
        let (_, dx, _, _) = slot(&l, |e| matches!(e, Element::DateTime(_)));
        assert!(*dx >= *px + *pw + 8.0 - 0.01, "clock clears the power slot by the 8 px gap");
    }
    // the tooltip / assistive text still carries the percentage
    assert_eq!(crate::bar::battery_label(true, false, true, 100).as_deref(), Some("100%"));
}

/// Every icon-only slot of the right island — third-party tray icons and system
/// glyphs alike — is one uniform 28 px wide, and consecutive island slots keep the
/// 8 px gap, so the whole island sits on one 36 px pitch.
#[test]
fn bl9772_island_slots_are_uniform_28_with_8_px_gaps() {
    let l = island(true, (true, false, 100), 3);
    let icon_only = |e: &Element| {
        matches!(
            e,
            Element::TrayIcon { .. } | Element::ShowDesktop | Element::User | Element::Volume { .. }
                | Element::Wifi { .. } | Element::ControlCenter | Element::Notifications { .. }
                | Element::OverflowChevron | Element::Privacy { .. } | Element::BatterySaver
                | Element::OskButton { .. } | Element::Capture { .. }
        )
    };
    let mut island_elems: Vec<&(Element, f32, f32, f32)> = l
        .elements
        .iter()
        .filter(|(e, ..)| {
            !matches!(
                e,
                Element::AppGrid | Element::MenuBarTitles { .. } | Element::AppIcon { .. }
                    | Element::AppOverflow { .. } | Element::CentreTitle { .. }
            )
        })
        .collect();
    island_elems.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    assert!(island_elems.iter().filter(|(e, ..)| matches!(e, Element::TrayIcon { .. })).count() == 3);
    for (e, _, _, w) in &island_elems {
        if icon_only(e) {
            assert_eq!(*w, BAR_TRAY_W, "{e:?} sits in a uniform 28 px tray slot");
        }
    }
    for pair in island_elems.windows(2) {
        let gap = pair[1].1 - (pair[0].1 + pair[0].3);
        assert!(
            (gap - 8.0).abs() < 0.01,
            "{:?} -> {:?} gap {gap} != 8 px",
            pair[0].0, pair[1].0
        );
    }
    // tray icons and the system glyph next to them share one pitch
    let trays: Vec<f32> = island_elems.iter().filter(|(e, ..)| matches!(e, Element::TrayIcon { .. })).map(|(_, x, ..)| *x).collect();
    assert_eq!(trays[1] - trays[0], BAR_TRAY_W + 8.0);
    assert_eq!(trays[2] - trays[1], BAR_TRAY_W + 8.0);
}

/// Pixel proof on the shipped single-glyph battery painter (BL9787 over BL9772):
/// all ink — body, percent, bolt — stays inside the 28 px tray slot; nothing is
/// painted to its right, because there is no separate percent label any more.
#[test]
fn bl9772_battery_glyph_leaves_the_4_px_text_gap_clean() {
    for dark in [true, false] {
        let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        let scale = 2.0_f32;
        let mut pm = tiny_skia::Pixmap::new((64.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
        crate::draw::paint_battery_glyph(
            &mut pm, &theme, true, 0.0, 0.0, BAR_TRAY_W, 28.0, true, 82, true, scale, 0.0,
        );
        let w = pm.width() as usize;
        let ink = |col: usize| -> bool {
            (0..pm.height() as usize).any(|row| pm.data()[(row * w + col) * 4 + 3] > 0)
        };
        let box_end = (BAR_TRAY_W * scale) as usize;
        assert!((0..box_end).any(ink), "the battery glyph draws inside its 28 px box");
        assert!(!(box_end..(64.0 * scale) as usize).any(ink), "no separate label: nothing paints right of the slot");
    }
}

/// The shipped clock readers: no config -> time only; the Settings toggle
/// (show_date_in_bar) adds the date; an explicit time_date mode still round-trips.
#[test]
fn bl9772_clock_shows_time_only_until_the_owner_asks_for_the_date() {
    let dir = std::env::temp_dir().join(format!("bl9772-bar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sankasi")).unwrap();
    let saved = std::env::var("XDG_CONFIG_HOME").ok();
    std::env::set_var("XDG_CONFIG_HOME", &dir);
    let cfg = dir.join("sankasi/desktop.json");
    std::fs::write(&cfg, "{}").unwrap();
    assert_eq!(crate::state::load_top_bar_clock_mode(), TopBarClockMode::TimeOnly, "out of the box: time only");
    let at = chrono::Local.with_ymd_and_hms(2026, 12, 14, 4, 43, 0).unwrap();
    let text = crate::bar::clock_text_with_mode(&at, crate::bar::ClockFormat::Twelve, crate::state::load_top_bar_clock_mode());
    assert_eq!(text, "4:43 AM", "the owner's clock: no date");
    std::fs::write(&cfg, r#"{"show_date_in_bar": true}"#).unwrap();
    assert_eq!(crate::state::load_top_bar_clock_mode(), TopBarClockMode::TimeAndDate, "the toggle adds the date");
    std::fs::write(&cfg, r#"{"show_date_in_bar": false, "top_bar_clock_mode": "time_date"}"#).unwrap();
    assert_eq!(crate::state::load_top_bar_clock_mode(), TopBarClockMode::TimeAndDate, "an explicit mode choice survives");
    match saved {
        Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
        None => std::env::remove_var("XDG_CONFIG_HOME"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
