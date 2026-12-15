//! BL9860 (tray-popover/battery-power, P1): the battery popover after macOS Tahoe's battery menu: a 312 px glass panel with
//! 12 px padding, the percentage and power source at the top, an Energy Mode section of 24 px rows with one trailing checkmark,
//! an inset separator, the apps using significant energy (or a concise empty state) and a Battery Settings… footer. Without a
//! battery the top says "Power adapter · No battery" and the energy modes stay. It replaces the 400 px panel with a progress
//! bar, three large profile pills, an "Energy impact unavailable" line and a "Power settings…" pill.
//!
//! One layout drives the painting, the press/click and keyboard targets and the surface size.

use crate::popover_data::Row;

pub const W: u32 = crate::wifi_menu::W;
pub const PAD: f32 = crate::wifi_menu::PAD;
pub const HILITE_INSET: f32 = crate::wifi_menu::HILITE_INSET;
pub const TOP: f32 = crate::wifi_menu::TOP;
pub const BOTTOM: f32 = crate::wifi_menu::BOTTOM;
pub const HEADER_H: f32 = crate::wifi_menu::HEADER_H;
/// The power-source line under the header.
pub const SOURCE_H: f32 = 20.0;
pub const SECTION_H: f32 = crate::wifi_menu::SECTION_H;
pub const SEP_H: f32 = crate::wifi_menu::SEP_H;
/// An Energy Mode row.
pub const ROW_H: f32 = 24.0;
/// The empty state (or one app) under Apps Using Significant Energy.
pub const APP_ROW_H: f32 = 22.0;
pub const FOOTER_H: f32 = crate::wifi_menu::MENU_ROW_H;

/// The energy modes, in the order the menu lists them (power_feedback::PROFILES order).
pub const MODES: [&str; 3] = ["Performance", "Balanced", "Power Saver"]; // the names Settings > Power uses

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub header: Row,
    pub source: Row,
    pub modes_label: f32,
    pub modes: Vec<Row>,
    pub apps_label: f32,
    pub apps: Vec<Row>,
    pub seps: Vec<f32>,
    pub footer: Row,
    pub height: u32,
}

/// The layout for `apps` significant-energy apps (0: the empty-state line).
pub fn layout(apps: usize) -> Layout {
    let header = Row { top: TOP, h: HEADER_H };
    let source = Row { top: header.top + header.h, h: SOURCE_H };
    let mut y = source.top + source.h;
    let mut seps = vec![y];
    y += SEP_H;
    let modes_label = y;
    y += SECTION_H;
    let modes = (0..MODES.len()).map(|i| Row { top: y + i as f32 * ROW_H, h: ROW_H }).collect();
    y += MODES.len() as f32 * ROW_H;
    seps.push(y);
    y += SEP_H;
    let apps_label = y;
    y += SECTION_H;
    let n = apps.max(1);
    let apps: Vec<Row> = (0..n).map(|i| Row { top: y + i as f32 * APP_ROW_H, h: APP_ROW_H }).collect();
    y += n as f32 * APP_ROW_H;
    seps.push(y);
    y += SEP_H;
    let footer = Row { top: y, h: FOOTER_H };
    y += FOOTER_H + BOTTOM;
    Layout { header, source, modes_label, modes, apps_label, apps, seps, footer, height: y.ceil() as u32 }
}

/// What the top of the menu says: the title, the percentage (None without a battery) and the power-source line.
pub fn summary(available: bool, percent: u8, charging: bool, ac_online: bool, time: &str) -> (&'static str, Option<String>, String) {
    if !available {
        return ("Power", None, "Power adapter \u{b7} No battery".into());
    }
    let time = time.trim();
    let known = !time.is_empty() && time != "unknown";
    let source = if ac_online || charging {
        if percent >= 100 && !charging {
            "Power Source: Power Adapter \u{b7} Fully Charged".to_string()
        } else if charging && known {
            format!("Power Source: Power Adapter \u{b7} {time} until full")
        } else if charging {
            "Power Source: Power Adapter \u{b7} Charging".to_string()
        } else {
            "Power Source: Power Adapter \u{b7} Not Charging".to_string()
        }
    } else if known {
        format!("Power Source: Battery \u{b7} {time} remaining")
    } else {
        "Power Source: Battery".to_string()
    };
    ("Battery", Some(format!("{percent}%")), source)
}

/// The footer's label.
pub fn footer_label(available: bool) -> &'static str {
    if available { "Battery Settings\u{2026}" } else { "Energy Settings\u{2026}" }
}

/// The empty state under Apps Using Significant Energy.
pub const NO_APPS: &str = "No Apps Using Significant Energy";

/// The selectable item under popup-local (x, y): the energy modes 0..3, then the footer (3).
pub fn item_at(lay: &Layout, x: f32, y: f32) -> Option<usize> {
    if x < HILITE_INSET || x >= W as f32 - HILITE_INSET {
        return None;
    }
    lay.modes.iter().position(|r| r.contains(y)).or_else(|| lay.footer.contains(y).then_some(MODES.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl9860_layout_follows_the_tahoe_battery_menu() {
        let lay = layout(0);
        assert!((300..=320).contains(&W));
        assert_eq!(PAD, 12.0);
        assert_eq!(lay.modes.len(), 3);
        assert!(lay.modes.iter().all(|r| r.h == 24.0), "24 px Energy Mode rows");
        assert_eq!(lay.modes[1].top, lay.modes[0].top + 24.0);
        // percentage and source on top, then a separator, the Energy Mode caption and rows, a separator, the apps, a separator, the footer
        assert!(lay.header.top < lay.source.top && lay.source.top + lay.source.h <= lay.seps[0]);
        assert_eq!(lay.modes_label, lay.seps[0] + SEP_H);
        assert_eq!(lay.seps[1], lay.modes[2].top + ROW_H);
        assert_eq!(lay.apps_label, lay.seps[1] + SEP_H);
        assert_eq!(lay.apps.len(), 1, "the empty state");
        assert_eq!(lay.footer.top, lay.apps[0].top + APP_ROW_H + SEP_H);
        assert_eq!(lay.height as f32, lay.footer.top + FOOTER_H + BOTTOM);
        assert_eq!(item_at(&lay, 100.0, lay.modes[2].top + 1.0), Some(2));
        assert_eq!(item_at(&lay, 100.0, lay.footer.top + 1.0), Some(3));
        assert_eq!(item_at(&lay, 2.0, lay.footer.top + 1.0), None, "outside the contained highlight");
        assert_eq!(item_at(&lay, 100.0, lay.apps[0].top + 1.0), None, "the empty state is not an action");
    }

    #[test]
    fn bl9860_the_top_says_percentage_and_power_source() {
        // PC5 on AC at 100 %: it said "On battery"
        assert_eq!(summary(true, 100, false, true, ""), ("Battery", Some("100%".into()), "Power Source: Power Adapter \u{b7} Fully Charged".into()));
        assert_eq!(summary(true, 62, true, true, "1:05").2, "Power Source: Power Adapter \u{b7} 1:05 until full");
        assert_eq!(summary(true, 62, false, false, "3:12").2, "Power Source: Battery \u{b7} 3:12 remaining");
        assert_eq!(summary(true, 62, false, false, "unknown").2, "Power Source: Battery", "unavailable telemetry is left out");
        assert_eq!(summary(false, 0, false, true, ""), ("Power", None, "Power adapter \u{b7} No battery".into()));
        assert_eq!(footer_label(true), "Battery Settings\u{2026}");
    }

    /// The shipped painter: one checkmark, on the current mode; a contained hover highlight.
    #[test]
    fn bl9860_the_painter_checks_the_current_mode_only() {
        let theme = sankasi_ui::theme::Theme::dark();
        let scale = 2.0f32;
        let lay = layout(0);
        let bg = [24u8, 26, 34];
        let frames: Vec<crate::power_feedback::RowFrame> = (0..3).map(|_| crate::power_feedback::RowFrame { pressed: false, text: None, previous: None, alpha: 1.0 }).collect();
        let (title, percent, source) = summary(true, 100, false, true, "");
        let render = |pointer: Option<(f32, f32)>| {
            let mut pm = tiny_skia::Pixmap::new((W as f32 * scale) as u32, (lay.height as f32 * scale) as u32).unwrap();
            pm.fill(tiny_skia::Color::from_rgba8(bg[0], bg[1], bg[2], 255));
            let mut text = crate::text::TextRenderer::new(13.0);
            let p = crate::draw::BatteryMenuPaint { lay: &lay, title, percent: percent.clone(), source: source.clone(), available: true, checks: [0.0, 0.0, 1.0], frames: &frames, temp: None, pointer, pressed: false, selected: None };
            crate::draw::paint_battery_menu(&mut pm, &mut text, &theme, &p, scale);
            pm
        };
        let ink = |pm: &tiny_skia::Pixmap, r: Row| (0..16).flat_map(|dx| (4..20).map(move |dy| (dx, dy)))
            .filter(|(dx, dy)| {
                let c = pm.pixel(((W as f32 - PAD - 16.0 + *dx as f32) * scale) as u32, ((r.top + *dy as f32) * scale) as u32).unwrap().demultiply();
                [c.red(), c.green(), c.blue()] != bg
            }).count();
        let rest = render(None);
        assert!(ink(&rest, lay.modes[2]) > 10, "the current mode carries the checkmark");
        assert_eq!(ink(&rest, lay.modes[0]), 0, "the others carry none");
        assert_eq!(ink(&rest, lay.modes[1]), 0);
        let hovered = render(Some((W as f32 / 2.0, lay.modes[0].top + 12.0)));
        let px = |pm: &tiny_skia::Pixmap, x: f32, y: f32| { let c = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap().demultiply(); [c.red(), c.green(), c.blue()] };
        assert_ne!(px(&hovered, 200.0, lay.modes[0].top + 3.0), bg, "the hovered mode is highlighted");
        assert_eq!(px(&hovered, 2.0, lay.modes[0].top + 12.0), bg, "inside the inset only");
    }
}
