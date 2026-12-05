//! BL1843: the compositor writes the active layout into desktop.json when Super+Space switches it; the top bar reads that file and
//! shows a two-letter indicator (DE) whenever more than one source is configured.
use sankasi_compositor::config::platform_files::with_active_layout;
use sankasi_top_bar_native::bar::{BarLayout, ClockFormat, Element, BAR_HEIGHT};
use sankasi_top_bar_native::dbus::parse_desktop_layouts;

fn indicator(active: &str, all: &[String]) -> Option<String> {
    let mut l = BarLayout::new();
    l.compute(1280.0, BAR_HEIGHT as f32, &[], "Files", &|s| s.len() as f32 * 7.0, 0, active, all, ClockFormat::TwentyFour);
    l.elements.iter().find_map(|(e, ..)| match e {
        Element::KeyboardLayout(code) => Some(code.clone()),
        _ => None,
    })
}

#[test]
fn bl1843_the_bar_indicator_reads_de_after_the_compositor_switched_to_german() {
    let before = r#"{"keyboard_layout":"us","keyboard_layouts":["us","de"],"theme_mode":"dark"}"#;
    let (active, all) = parse_desktop_layouts(before).unwrap();
    assert_eq!(indicator(&active, &all).as_deref(), Some("US"));
    // what the compositor writes on Super+Space: the same file with only the active layout changed
    let after = with_active_layout(before, "de");
    let kept: serde_json::Value = serde_json::from_str(&after).unwrap();
    assert_eq!(kept["theme_mode"], "dark", "every other key is kept");
    let (active, all) = parse_desktop_layouts(&after).unwrap();
    assert_eq!(active, "de");
    assert_eq!(indicator(&active, &all).as_deref(), Some("DE"), "two letters, upper case");
}

#[test]
fn bl1843_one_configured_source_shows_no_indicator() {
    let (active, all) = parse_desktop_layouts(r#"{"keyboard_layout":"us"}"#).unwrap();
    assert_eq!(indicator(&active, &all), None);
}
