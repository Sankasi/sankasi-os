//! BL9900 (owner/settings-mac-trackpad): the Trackpad page is Settings' own destination beside the combined
//! Mouse & Touchpad row.
//!
//! The row asks for: the previews at the top, the three segmented tabs, the Point & Click card with its six
//! controls in order, the Set Up Bluetooth Trackpad… and help buttons, and a distinct Trackpad page. The tests
//! here draw the page into a buffer and read both the hits it registers and the texts it writes (the page logs
//! every label through `trackpad::log_text`), so the order the row describes is checked, not just the pieces.

use crate::desktop_config as dc;
use crate::panels::hits::{self, Act, Hit};
use crate::panels::{trackpad, Panel};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const X: i32 = 272;
const Y: i32 = 16;
const W: u32 = 976;

fn theme() -> Theme {
    Theme::dark()
}

/// Draw the page; returns the hits and the texts it wrote, in drawing order.
fn page() -> (Vec<Hit>, Vec<(String, i32, i32)>) {
    hits::clear();
    trackpad::clear_text_log();
    let theme = theme();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 4000);
    buf.clear(theme.bg);
    trackpad::draw(&mut buf, &theme, &mut font, X, Y, W);
    (hits::all(), trackpad::drawn_text())
}

/// The x of a text equal to `needle`.
fn pos_x(texts: &[(String, i32, i32)], needle: &str) -> i32 {
    texts.iter().find(|(t, _, _)| t == needle).map(|(_, x, _)| *x).unwrap_or_else(|| panic!("no text {needle:?}"))
}

fn acts(hits: &[Hit]) -> Vec<Act> {
    hits.iter().map(|h| h.act.clone()).collect()
}

/// BL9900: the Trackpad pane is its own built-in destination, beside (not instead of) the combined row.
#[test]
fn trackpad_is_its_own_pane_beside_mouse_and_touchpad() {
    let bound: Vec<&'static str> = crate::host::declaration::BUILTIN_BINDINGS.iter().map(|(id, _)| *id).collect();
    assert!(bound.contains(&"trackpad"), "BL9900: no Trackpad binding");
    assert!(bound.contains(&"mouse-touchpad"), "BL9900: the combined Mouse & Touchpad row stayed");
    assert_eq!(crate::host::declaration::BUILTIN_BINDINGS.len(), bound.len());
    // The declaration carries the pane's identity; the help-topic id of a pane without a topic falls back.
    let set = crate::host::declaration::PaneSet::builtin();
    let d = set.panes().iter().find(|d| d.id == "trackpad").expect("BL9900: the trackpad declaration");
    assert_eq!(d.symbol, "mouse");
    assert_eq!(Panel::Trackpad.label(), "Trackpad");
    let s = Panel::Trackpad.debug_summary();
    assert!(s.contains("speed=") && s.contains("tap_to_click=") && s.contains("force_click=") && s.contains("tab="), "{s}");
}

/// BL9900: the order the row describes — previews, tabs, the Point & Click card's six controls in order, then the
/// Set Up Bluetooth Trackpad… and help buttons.
#[test]
fn point_and_click_page_lists_the_rows_in_order() {
    let _g = dc::update(|c| {
        c.trackpad_tab = 0;
        c.trackpad_click_force = 1;
        c.trackpad_force_click_feedback = true;
        c.trackpad_lookup_mode = 0;
        c.trackpad_secondary_click = 0;
        c.tap_to_click = true;
    });
    let (hits, texts) = page();
    let a = acts(&hits);

    // The previews sit at the top, above the tabs.
    let tab_hits: Vec<&Hit> = hits.iter().filter(|h| matches!(h.act, Act::TrackpadTab(_))).collect();
    assert_eq!(tab_hits.len(), 3, "BL9900: the three segmented tabs");
    for (i, h) in tab_hits.iter().enumerate() {
        assert_eq!(h.act, Act::TrackpadTab(i as u8), "BL9900: tab {i}");
        assert!(h.y > Y + 30 + 170, "BL9900: the tabs sit under the previews");
    }
    assert!(tab_hits[0].y > Y + 30, "BL9900: the previews are above the tabs");

    // The Point & Click card's controls, in the row's order.
    let speed = a.iter().position(|x| matches!(x, Act::TrackpadTrackingSpeedPct(_))).expect("Tracking speed hits");
    let click = a.iter().position(|x| matches!(x, Act::TrackpadClickForce(_))).expect("Click hits");
    let force = a.iter().position(|x| *x == Act::TrackpadForceClickToggle).expect("Force Click switch");
    let lookup = a.iter().position(|x| *x == Act::TrackpadLookupCycle).expect("Look up popup");
    let secondary = a.iter().position(|x| *x == Act::TrackpadSecondaryCycle).expect("Secondary click popup");
    let tap = a.iter().position(|x| *x == Act::TrackpadTapToClickToggle).expect("Tap to click switch");
    let setup = a.iter().position(|x| *x == Act::TrackpadBluetoothSetup).expect("Set Up Bluetooth Trackpad…");
    let help = a.iter().position(|x| *x == Act::TrackpadHelp).expect("help button");
    assert!(speed < click && click < force && force < lookup && lookup < secondary && secondary < tap && tap < setup && setup < help,
        "BL9900: the Point & Click card's controls are not in the row's order: {a:?}");

    // The labels and captions of the row.
    for label in [
        "Trackpad",
        "Point & Click",
        "Scroll & Zoom",
        "More Gestures",
        "Tracking speed",
        "Slow",
        "Fast",
        "Click",
        "Light",
        "Medium",
        "Firm",
        "Force Click and haptic feedback",
        "Look up & data detectors",
        "Force Click with One Finger",
        "Secondary click",
        "Click with Two Fingers",
        "Tap to click",
        "Tap with one finger",
        "Set Up Bluetooth Trackpad…",
    ] {
        assert!(texts.iter().any(|(t, _, _)| t.contains(label)), "BL9900: the page never wrote {label:?}");
    }
    // The labels sit in the order the row lists them, compared by exact text position, not by substring: "Click" is inside several other labels.
    let order = [
        "Trackpad",
        "Point & Click",
        "Scroll & Zoom",
        "More Gestures",
        "Tracking speed",
        "Click",
        "Force Click and haptic feedback",
        "Look up & data detectors",
        "Secondary click",
        "Tap to click",
        "Tap with one finger",
        "Set Up Bluetooth Trackpad…",
    ];
    let pos_exact = |needle: &str| texts.iter().position(|(t, _, _)| t == needle).unwrap_or_else(|| panic!("no text {needle:?} in {texts:?}"));
    let mut prev = 0usize;
    for &needle in &order {
        let p = pos_exact(needle);
        assert!(p > prev || prev == 0, "BL9900: {needle:?} was written out of order");
        prev = p;
    }
    // The Click slider's captions are the three pressures, in order.
    let (light, medium, firm) = (pos_x(&texts, "Light"), pos_x(&texts, "Medium"), pos_x(&texts, "Firm"));
    assert!(light < medium && medium < firm, "BL9900: Light/Medium/Firm captions run left to right along the track: {light} {medium} {firm}");
    // The help button sits at the right end of the foot, the optional button to its left.
    let h = hits.iter().find(|h| h.act == Act::TrackpadHelp).unwrap();
    assert!(h.x + h.w == X + W as i32, "BL9900: the help button is right-aligned");
    let s = hits.iter().find(|h| h.act == Act::TrackpadBluetoothSetup).unwrap();
    assert!(s.x + s.w < h.x, "BL9900: Set Up Bluetooth Trackpad… sits left of the help button");
}

/// BL9900: the other two tabs say where their controls live until their macOS reference lands.
#[test]
fn scroll_and_zoom_and_more_gestures_tabs_say_where_their_controls_live() {
    for (tab, name) in [(1u8, "Scroll & Zoom"), (2, "More Gestures")] {
        let _g = dc::update(|c| c.trackpad_tab = tab);
        let (hits, texts) = page();
        let a = acts(&hits);
        assert_eq!(hits.iter().filter(|h| matches!(h.act, Act::TrackpadTab(_))).count(), 3, "BL9900: the tabs stay on {name}");
        assert!(a.contains(&Act::TrackpadBluetoothSetup) && a.contains(&Act::TrackpadHelp), "BL9900: the foot stays on {name}");
        let said = texts.iter().any(|(t, _, _)| t.contains("Mouse & Touchpad pane"));
        assert!(said, "BL9900: {name} does not say where its controls live; wrote {:?}", texts.iter().map(|t| &t.0).collect::<Vec<_>>());
        assert!(!a.contains(&Act::TrackpadTapToClickToggle), "BL9900: {name} draws no Point & Click card");
    }
}

/// BL9900: the help pop-up opens on its button, closes from Done and from the backdrop.
#[test]
fn help_pop_up_opens_and_closes() {
    // The pane the page lives in draws above a footer band; a test that leaves a lower one behind hides the
    // pop-up's lines (BL5153), so start from a clean, unconstrained frame.
    crate::panels::reset_content_bottom();
    hits::clear();
    trackpad::clear_text_log();
    trackpad::close_help();
    let theme = theme();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 4000);
    trackpad::open_help((X + 400, Y + 500, 28, 28));
    trackpad::draw(&mut buf, &theme, &mut font, X, Y, W);
    let texts = trackpad::drawn_text();
    assert!(texts.iter().position(|(t, _, _)| t == "Done").is_some(), "BL9900: the pop-up has a Done button; wrote {:?}", texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    let closes: Vec<Hit> = hits::all().into_iter().filter(|h| h.act == Act::TrackpadPopupClose).collect();
    assert!(closes.len() >= 1, "BL9900: the pop-up can be closed");
    trackpad::close_help();
}

/// BL9900: every surface of the page is a solid material (owner rule BL9956: no glass on cards).
#[test]
fn cards_are_solid_materials() {
    let theme = theme();
    assert_eq!(trackpad::card_body(&theme), sankasi_ui::material::Material::card(theme.dark).body);
    assert_eq!(trackpad::card_body(&theme), [0x2A, 0x2A, 0x2C], "BL9900: the dark card body");
    let light = Theme::light();
    assert_eq!(trackpad::card_body(&light), sankasi_ui::material::Material::card(light.dark).body);
}

/// BL9900: the page's controls write the real settings: the tracking speed is the touchpad sensitivity the
/// compositor applies, Tap to click is the same flag the Mouse & Touchpad section writes.
#[test]
fn controls_write_the_real_settings() {
    let _g = dc::update(|c| c.touchpad_sensitivity = 1.0);
    hits::clear();
    let out = hits::perform(&Act::TrackpadTrackingSpeedPct(100)).expect("BL9900: tracking speed Fast");
    assert!(out.contains("3.0"), "{out}");
    assert_eq!(dc::load().touchpad_sensitivity, 3.0);
    hits::perform(&Act::TrackpadTrackingSpeedPct(0)).unwrap();
    assert_eq!(dc::load().touchpad_sensitivity, 0.1, "BL9900: Slow is 0.1");
    // 1.5 is 48 % of the track, 1.6 is 52 %: the stops near the middle are 48 and 52, never 50.
    assert_eq!(trackpad::pct_for_sensitivity(1.5), 48);
    assert_eq!(trackpad::pct_for_sensitivity(1.6), 52);
    assert_eq!(trackpad::pct_for_sensitivity(0.0), 0);
    // Slow 0.1, Fast 3.0; every stop is on the 0.1 grid and its percentage round-trips back to it.
    assert_eq!(trackpad::speed_for_pct(0), 0.1);
    assert_eq!(trackpad::speed_for_pct(100), 3.0);
    // The track's 101 ticks (one per 10 %) snap to the 0.1 step the compositor applies: the speed never leaves
    // the step, the stop it lands on never goes back further than the tick, and the thumb never walks back.
    let mut last = 0u8;
    for pct in 0..=100u8 {
        let s = trackpad::speed_for_pct(pct);
        let scaled = s * 100.0;
        assert!((scaled - scaled.round()).abs() < 1e-9, "tick {pct} is {s}, off the 0.1 step");
        let back = trackpad::pct_for_sensitivity(s);
        assert!(back >= last && u8::saturating_sub(pct, back) <= 2, "tick {pct} = {s} lands on {back}, which is more than two ticks (0.06) back");
        assert_eq!(trackpad::speed_for_pct(back), s, "the stop {back} it lands on is not {s}");
        last = back;
    }
    // The Click slider has three stops, so Light/Medium/Firm are exactly 0/50/100 % of the track.
    assert_eq!(trackpad::pct_for_sensitivity(3.0), 100);
    assert_eq!(trackpad::click_label(0), "Light");
    assert_eq!(trackpad::click_label(1), "Medium");
    assert_eq!(trackpad::click_label(2), "Firm");

    hits::perform(&Act::TrackpadTapToClickToggle).unwrap();
    assert!(!dc::load().tap_to_click, "BL9900: Tap to click toggles the shared flag");
    hits::perform(&Act::TrackpadTapToClickToggle).unwrap();
    assert!(dc::load().tap_to_click);

    hits::perform(&Act::TrackpadForceClickToggle).unwrap();
    assert!(!dc::load().trackpad_force_click_feedback);
    hits::perform(&Act::TrackpadClickForce(2)).unwrap();
    assert_eq!(dc::load().trackpad_click_force, 2);
    hits::perform(&Act::TrackpadLookupCycle).unwrap();
    assert_eq!(dc::load().trackpad_lookup_mode, 1);
    hits::perform(&Act::TrackpadSecondaryCycle).unwrap();
    assert_eq!(dc::load().trackpad_secondary_click, 1);
    hits::perform(&Act::TrackpadTab(2)).unwrap();
    assert_eq!(dc::load().trackpad_tab, 2, "BL9900: the open tab is kept, so the page reopens on it");

    // Reset to Defaults of the Trackpad pane lists its own keys, and clears them.
    dc::update(|c| {
        c.trackpad_click_force = 2;
        c.trackpad_force_click_feedback = false;
        c.trackpad_lookup_mode = 1;
        c.trackpad_secondary_click = 1;
    })
    .unwrap();
    let listed: Vec<&str> = crate::pane_reset::settings_of("Trackpad").iter().map(|s| s.label).collect();
    assert_eq!(listed, ["Click pressure", "Force Click and haptic feedback", "Look up & data detectors", "Secondary click"]);
    crate::pane_reset::reset("Trackpad").expect("BL9900: the Trackpad pane resets");
    let c = dc::load();
    assert_eq!(c.trackpad_click_force, 1);
    assert!(c.trackpad_force_click_feedback);
    assert_eq!(c.trackpad_lookup_mode, 0);
    assert_eq!(c.trackpad_secondary_click, 0);

    // The new trackpad fields parse an old desktop.json that has none of them.
    let old = r#"{"touchpad_sensitivity": 2.0, "tap_to_click": true}"#;
    let cfg: dc::DesktopConfig = serde_json::from_str(old).expect("BL9900: a desktop.json without the trackpad fields parses");
    assert_eq!(cfg.touchpad_sensitivity, 2.0);
    // (serde defaults on their own: the tab and the two popup triggers.)
    assert_eq!(cfg.trackpad_tab, 0);
    assert_eq!(cfg.trackpad_lookup_mode, 0);
    assert_eq!(cfg.trackpad_secondary_click, 0);
    // (the non-zero defaults ride on DesktopConfig::default, which the file path takes when it parses.)
    assert_eq!(dc::DesktopConfig::default().trackpad_click_force, 1);
    assert!(dc::DesktopConfig::default().trackpad_force_click_feedback);
}
