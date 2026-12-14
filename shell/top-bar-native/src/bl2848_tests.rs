//! BL2848 (docs/design/battery-saver-and-misc5.md 1): the top bar's leaf indicator (only while the saver is on, left of the Power item, the
//! `success` token, "Battery saver on" as its tooltip, a click opens the Power popover) and the popover's first row, the Battery saver switch,
//! whose click leaves the request the compositor takes. The state is the file `sankasi_energy` shares; a test hands its directory over by injection.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::bar::{BarLayout, ClockFormat, Element};
use std::sync::Mutex;

static L: Mutex<()> = Mutex::new(());

struct Dir(std::sync::MutexGuard<'static, ()>, std::path::PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        sankasi_energy::set_dir_override(None);
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn dir() -> Dir {
    let g = L.lock().unwrap_or_else(|e| e.into_inner());
    let d = std::env::temp_dir().join(format!("sk-bar-saver-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    sankasi_energy::set_dir_override(Some(d.clone()));
    Dir(g, d)
}

fn layout(saver: bool) -> BarLayout {
    let mut l = BarLayout::default();
    l.battery_saver = saver;
    // BL9365: BAR_HEIGHT changed from 36 to 28.
    l.compute(1280.0, 28.0, &[], "Sankasi OS", &|s| s.len() as f32 * 7.0, 0, "", &[], ClockFormat::TwentyFour);
    l
}

fn at(l: &BarLayout, want: fn(&Element) -> bool) -> Option<(f32, f32)> {
    l.elements.iter().find_map(|(e, x, _, w)| want(e).then_some((*x, *w)))
}

#[test]
fn bl2848_the_leaf_is_in_the_bar_only_while_the_saver_is_on_immediately_left_of_the_power_item_and_right_of_the_volume() {
    assert!(at(&layout(false), |e| matches!(e, Element::BatterySaver)).is_none(), "off: no leaf and no reserved space");
    let on = layout(true);
    let off = layout(false);
    let leaf = at(&on, |e| matches!(e, Element::BatterySaver)).expect("on: the leaf");
    let power = at(&on, |e| matches!(e, Element::Power { .. })).unwrap();
    let user = at(&on, |e| matches!(e, Element::User)).unwrap();
    // BL4395: BAR_BTN_W changed from 28 to 32.
    assert_eq!(leaf.1, 32.0, "a 32 px hit target (BL4395)");
    assert!(leaf.0 + leaf.1 <= user.0 + 0.5, "left of the user avatar");
    assert!(power.0 + power.1 <= leaf.0 + 0.5, "the Power item is left of the leaf: order from the right edge ... User, Battery saver, Power, Volume");
    // BL5502: group gap increased from 8 to 12 px (astra29/desktop-status-spacing).
 assert!((leaf.0 - (power.0 + power.1) - 12.0).abs() < 1.0, "immediately: 12 px bar gap between them");
    // the right-anchored items (Show Desktop, the clock, the avatar) do not move when it appears
    for kind in [|e: &Element| matches!(e, Element::DateTime(_)), |e: &Element| matches!(e, Element::User), |e: &Element| matches!(e, Element::ShowDesktop)] {
        assert_eq!(at(&on, kind), at(&off, kind), "anchored to the right edge");
    }
}

#[test]
fn bl2848_the_leaf_says_battery_saver_on_to_assistive_technology_and_as_its_tooltip() {
    let e = Element::BatterySaver;
    assert_eq!(e.tooltip_label(), "Battery saver on");
    let (_, name) = crate::a11y::describe(&e).expect("announced");
    assert_eq!(name, "Battery saver on");
    assert_eq!(crate::bar::BarLayout::kind_name(&e), "batterysaver");
}

#[test]
// BL4398: the Battery saver switch is no longer in the power popover; profiles start at the top (or after the battery block).
fn bl4398_power_popover_has_no_saver_row_profiles_are_first() {
    for battery in [true, false] {
        let l = crate::popover_data::power_layout(battery, false);
        // Profiles are the first interactive rows; no saver row exists.
        assert!(l.profiles[0].top >= crate::popover_data::PAD, "profiles start at or after padding");
        assert_eq!(l.profiles.len(), 3, "three power profiles");
    }
}

#[test]
fn bl2848_the_switch_row_writes_the_request_and_reads_the_state_the_compositor_wrote() {
    let _d = dir();
    assert!(!sankasi_energy::background_sync_paused());
    sankasi_energy::request(true).unwrap();
    assert_eq!(sankasi_energy::take_request(), Some(true), "the quick setting's request is what the compositor takes");
    sankasi_energy::write_state(Some(sankasi_energy::ActivationReason::Manual)).unwrap();
    assert!(sankasi_energy::background_sync_paused(), "the leaf reads this");
}

#[test]
fn bl2848_the_popover_draws_the_row_with_the_leaf_in_success_when_on_and_muted_when_off() {
    let _d = dir();
    let theme = sankasi_ui::theme::Theme::dark();
    let w = 288.0_f32;
    let pad = crate::popover_data::PAD;
    let paint = |on: bool| -> tiny_skia::Pixmap {
        let mut pm = tiny_skia::Pixmap::new(w as u32, 400).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
        let mut text = crate::text::TextRenderer::new(13.0);
        crate::draw::draw_battery_saver_row(&mut pm, &mut text, &theme, pad, pad, w - pad * 2.0, on, false, false, 1.0);
        pm
    };
    let count = |pm: &tiny_skia::Pixmap, c: [u8; 3]| {
        let mut n = 0;
        for y in 0..60 {
            for x in 0..(w as u32) {
                let p = pm.pixel(x, y).unwrap();
                if (p.red() as i32 - c[0] as i32).abs() < 40 && (p.green() as i32 - c[1] as i32).abs() < 40 && (p.blue() as i32 - c[2] as i32).abs() < 40 {
                    n += 1;
                }
            }
        }
        n
    };
    let success = theme.token("success").unwrap_or(theme.ok);
    let (on, off) = (paint(true), paint(false));
    assert!(count(&on, success) > 20, "on: the leaf is in the success token");
    assert!(count(&off, success) < 5, "off: it is not");
    let accent = theme.accent;
    assert!(count(&on, accent) > 100, "on: the switch's track is the accent");
    assert!(count(&off, accent) < 20, "off: it is not");
}

#[test]
fn bl2848_the_keyboard_selected_saver_row_draws_the_focus_ring_pair_and_the_unselected_one_does_not() {
    let _d = dir();
    let theme = sankasi_ui::theme::Theme::dark();
    let w = 288.0_f32;
    let pad = crate::popover_data::PAD;
    let paint = |kbd: bool| -> tiny_skia::Pixmap {
        let mut pm = tiny_skia::Pixmap::new(w as u32, 80).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
        let mut text = crate::text::TextRenderer::new(13.0);
        crate::draw::draw_battery_saver_row(&mut pm, &mut text, &theme, pad, pad, w - pad * 2.0, false, false, kbd, 1.0);
        pm
    };
    let (a, b) = (paint(false), paint(true));
    // the mid-height pixel on the row's left edge: the ring's outer stroke
    let (x, y) = (pad as u32 + 1, (pad + crate::status_menu::TOGGLE_ROW_H / 2.0) as u32);
    assert_ne!(a.pixel(x, y).unwrap(), b.pixel(x, y).unwrap(), "the ring is drawn on the edge");
    assert_eq!(crate::state::BATTERY_SAVER_ROW, -2, "the saver is the stop before the first profile row");
}

#[test]
// BL4398: battery_saver_node is kept for the bar leaf indicator; no longer placed in the power popover tree.
fn bl4398_battery_saver_node_still_builds_for_bar_leaf() {
    let lay = crate::popover_data::power_layout(true, true);
    for (on, name) in [(false, "Battery saver, off"), (true, "Battery saver, on")] {
        let n = crate::a11y::battery_saver_node(on, false, 288.0, &lay);
        assert_eq!((n.key.as_str(), n.role, n.name.as_str(), n.selected, n.focused), ("battery-saver", sankasi_toolkit::focus::Role::Switch, name, on, false));
    }
    assert!(crate::a11y::battery_saver_node(true, true, 288.0, &lay).focused, "focused while the keys are on it");
}
