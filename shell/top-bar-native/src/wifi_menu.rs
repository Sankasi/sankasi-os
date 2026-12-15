//! BL9858 (tray-popover/network, P1): the Wi-Fi popover after macOS Tahoe's Wi-Fi menu: a 312 px glass panel with 12 px
//! padding, a 28 px "Wi-Fi" header with the trailing radio switch, "Known Networks" and "Other Networks" sections of 26 px
//! rows (16 px signal glyph, name, a lock for secured networks, a checkmark on the joined one), thin inset separators and a
//! "Wi-Fi Settings…" footer. With no adapter: one concise "No Wi-Fi adapter" line and a separate Ethernet status row; no
//! Wi-Fi actions. It replaces the 440 px panel with Link/Local/Internet capsules, diagnostics and an Airplane Mode row.
//!
//! One layout drives the painting, the click and keyboard targets and the surface size, so what is drawn is what is hit.

use crate::popover_data::{Row, WifiDisplayRow, WifiState};

/// Panel width (logical px), inside Tahoe's 300–320.
pub const W: u32 = 312;
/// Outer padding: content starts 12 px in.
pub const PAD: f32 = 12.0;
/// Hover highlights are inset 6 px from the panel edge (contained in the glass, not edge to edge).
pub const HILITE_INSET: f32 = 6.0;
/// Top and bottom inset of the content.
pub const TOP: f32 = 6.0;
pub const BOTTOM: f32 = 6.0;
pub const HEADER_H: f32 = 28.0;
/// A network row.
pub const ROW_H: f32 = 26.0;
/// A plain menu row (recovery actions, the footer).
pub const MENU_ROW_H: f32 = 24.0;
/// The grey 11 pt semibold section caption.
pub const SECTION_H: f32 = 22.0;
/// A separator: a 1 px inset hairline centred in 9 px.
pub const SEP_H: f32 = 9.0;
/// The concise message line (no adapter, radio off, nothing found).
pub const MESSAGE_H: f32 = 24.0;
/// The Ethernet status row.
pub const ETHERNET_H: f32 = 26.0;
/// The joined network's second line ("No Internet Connection") makes its row this much taller.
pub const SUBTITLE_EXTRA: f32 = 12.0;
/// The most network rows the panel lists.
pub const MAX_ROWS: usize = crate::popover_data::WIFI_MAX_ROWS;
/// The signal glyph's size.
pub const GLYPH: f32 = 16.0;
/// The radio switch (Tahoe's small menu switch).
pub const SWITCH_W: f32 = 32.0;
pub const SWITCH_H: f32 = 18.0;

/// What the layout depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Input {
    pub st: WifiState,
    /// Rows in the Known Networks section (the joined network and saved ones in range), then `other` rows.
    pub known: usize,
    pub other: usize,
    /// The joined network has no internet: its row carries "No Internet Connection" and the recovery rows show.
    pub no_internet: bool,
    /// A wired link is up (or there is no adapter): the Ethernet status row shows.
    pub ethernet: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub header: Row,
    pub known_label: Option<f32>,
    pub other_label: Option<f32>,
    /// Row tops and heights in display order (known first).
    pub rows: Vec<Row>,
    pub message: Option<Row>,
    pub recovery: Vec<Row>,
    pub ethernet: Option<Row>,
    /// Separator tops (each SEP_H tall).
    pub seps: Vec<f32>,
    pub link: Row,
    pub height: u32,
}

pub fn recovery_labels() -> [&'static str; 2] {
    ["Reconnect", "Open Sign-In Page"]
}

pub fn layout(i: Input) -> Layout {
    let header = Row { top: TOP, h: HEADER_H };
    let mut y = header.top + header.h;
    let mut seps = Vec::new();
    let mut sep = |y: &mut f32| {
        seps.push(*y);
        *y += SEP_H;
    };
    let (mut known_label, mut other_label, mut rows, mut message, mut recovery, mut ethernet) = (None, None, Vec::new(), None, Vec::new(), None);
    match i.st {
        WifiState::List => {
            let k = i.known.min(MAX_ROWS);
            let o = i.other.min(MAX_ROWS - k);
            sep(&mut y);
            if k > 0 {
                known_label = Some(y);
                y += SECTION_H;
                for n in 0..k {
                    let h = if n == 0 && i.no_internet { ROW_H + SUBTITLE_EXTRA } else { ROW_H };
                    rows.push(Row { top: y, h });
                    y += h;
                }
            }
            if o > 0 {
                other_label = Some(y);
                y += SECTION_H;
                for _ in 0..o {
                    rows.push(Row { top: y, h: ROW_H });
                    y += ROW_H;
                }
            }
            if i.no_internet && k > 0 {
                sep(&mut y);
                for _ in recovery_labels() {
                    recovery.push(Row { top: y, h: MENU_ROW_H });
                    y += MENU_ROW_H;
                }
            }
        }
        // Tahoe shows nothing under a switched-off radio: the header's switch says it
        WifiState::RadioOff => {}
        _ => {
            sep(&mut y);
            message = Some(Row { top: y, h: MESSAGE_H });
            y += MESSAGE_H;
        }
    }
    if i.ethernet {
        sep(&mut y);
        ethernet = Some(Row { top: y, h: ETHERNET_H });
        y += ETHERNET_H;
    }
    sep(&mut y);
    let link = Row { top: y, h: MENU_ROW_H };
    y += MENU_ROW_H + BOTTOM;
    Layout { header, known_label, other_label, rows, message, recovery, ethernet, seps, link, height: y.ceil() as u32 }
}

/// The radio switch (x, y, w, h), popup-local, trailing in the header.
pub fn switch_rect() -> (f32, f32, f32, f32) {
    (W as f32 - PAD - SWITCH_W, TOP + (HEADER_H - SWITCH_H) / 2.0, SWITCH_W, SWITCH_H)
}

/// The footer's label: Wi-Fi Settings… with an adapter, Network Settings… without one.
pub fn link_label(st: WifiState) -> &'static str {
    match st {
        WifiState::NoAdapterWired | WifiState::NoAdapterOffline => "Network Settings\u{2026}",
        _ => "Wi-Fi Settings\u{2026}",
    }
}

/// The concise message of a state without a list.
pub fn message(st: WifiState) -> &'static str {
    match st {
        WifiState::NoAdapterWired | WifiState::NoAdapterOffline => "No Wi-Fi adapter",
        WifiState::RadioOff => "",
        _ => "No networks found",
    }
}

/// The display rows in panel order: the joined network, then saved networks in range (Known Networks), then the rest
/// (Other Networks), each keeping scan order; returns the rows and how many are known.
pub fn ordered_rows(networks: &[(String, u8, String, bool)], saved: &[String]) -> (Vec<WifiDisplayRow>, usize) {
    let rows = crate::popover_data::wifi_display_rows(networks);
    let is_saved = |r: &WifiDisplayRow| saved.iter().any(|s| s == &r.ssid);
    let mut out: Vec<WifiDisplayRow> = rows.iter().filter(|r| r.connected).cloned().collect();
    out.extend(rows.iter().filter(|r| !r.connected && is_saved(r)).cloned());
    let known = out.len();
    out.extend(rows.iter().filter(|r| !r.connected && !is_saved(r)).cloned());
    (out, known)
}

/// The signal glyph of a strength in percent: Tahoe fills one to three arcs.
pub fn signal_glyph(signal: u8) -> &'static str {
    match signal {
        0..=33 => "wifi-0",
        34..=66 => "wifi-1",
        _ => "wifi",
    }
}

/// Which row a popup-local `y` lands on.
pub fn row_at(lay: &Layout, y: f32) -> Option<usize> {
    lay.rows.iter().position(|r| r.contains(y))
}

/// The layout input for the panel's current data.
pub fn input(adapter: bool, wifi_on: bool, wired: bool, rows: &[WifiDisplayRow], known: usize, no_internet: bool) -> Input {
    let st = crate::popover_data::wifi_state(adapter, wifi_on, wired, rows.len());
    let connected = rows.iter().any(|r| r.connected);
    Input {
        st,
        known: if st == WifiState::List { known } else { 0 },
        other: if st == WifiState::List { rows.len() - known } else { 0 },
        no_internet: no_internet && connected && st == WifiState::List,
        ethernet: wired || !adapter,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(ssid: &str, signal: u8, sec: &str, joined: bool) -> (String, u8, String, bool) {
        (ssid.into(), signal, sec.into(), joined)
    }

    #[test]
    fn bl9858_list_layout_follows_the_tahoe_menu() {
        let lay = layout(Input { st: WifiState::List, known: 2, other: 3, no_internet: false, ethernet: false });
        assert_eq!(lay.header, Row { top: TOP, h: 28.0 });
        assert_eq!(lay.rows.len(), 5);
        assert!(lay.rows.iter().all(|r| r.h == ROW_H), "26 px network rows");
        // rows are contiguous inside each section; the Other Networks caption sits between the sections
        assert_eq!(lay.rows[1].top, lay.rows[0].top + ROW_H);
        assert_eq!(lay.other_label, Some(lay.rows[1].top + ROW_H));
        assert_eq!(lay.rows[2].top, lay.other_label.unwrap() + SECTION_H);
        // no capsules, no Airplane Mode: header, separator, captions, rows, separator, the footer
        assert_eq!(lay.known_label, Some(TOP + HEADER_H + SEP_H));
        assert_eq!(lay.seps.len(), 2);
        assert_eq!(lay.link.top, lay.rows[4].top + ROW_H + SEP_H);
        assert_eq!(lay.height as f32, lay.link.top + MENU_ROW_H + BOTTOM);
        assert!((300..=320).contains(&W));
    }

    #[test]
    fn bl9858_no_adapter_is_one_message_and_an_ethernet_row() {
        let lay = layout(input(false, false, true, &[], 0, false));
        assert!(lay.rows.is_empty() && lay.recovery.is_empty());
        let m = lay.message.expect("the concise unavailable message");
        let e = lay.ethernet.expect("the separate Ethernet status row");
        assert!(e.top > m.top + m.h);
        assert_eq!(message(WifiState::NoAdapterWired), "No Wi-Fi adapter");
        assert_eq!(link_label(WifiState::NoAdapterWired), "Network Settings\u{2026}");
        // a radio that is off shows nothing under the header but the footer
        let off = layout(input(true, false, false, &[], 0, false));
        assert!(off.message.is_none() && off.rows.is_empty() && off.ethernet.is_none());
        assert_eq!(off.link.top, TOP + HEADER_H + SEP_H);
    }

    #[test]
    fn bl9858_known_networks_come_first_and_the_joined_row_carries_no_internet() {
        let nets = vec![net("Cafe", 40, "", false), net("Home", 80, "WPA2", true), net("Office", 60, "WPA2", false), net("Home", 30, "WPA2", false)];
        let (rows, known) = ordered_rows(&nets, &["Office".to_string()]);
        assert_eq!(rows.iter().map(|r| r.ssid.as_str()).collect::<Vec<_>>(), ["Home", "Office", "Cafe"]);
        assert_eq!(known, 2);
        let lay = layout(input(true, true, false, &rows, known, true));
        assert_eq!(lay.rows[0].h, ROW_H + SUBTITLE_EXTRA);
        assert_eq!(lay.recovery.len(), 2);
        assert_eq!(row_at(&lay, lay.rows[2].top + 1.0), Some(2));
        assert_eq!(row_at(&lay, lay.link.top + 1.0), None);
        assert_eq!(signal_glyph(80), "wifi");
        assert_eq!(signal_glyph(20), "wifi-0");
    }

    /// The shipped painter on a dark panel: the switch, the separators, a contained hover highlight, the checkmark.
    #[test]
    fn bl9858_the_painter_draws_the_tahoe_menu() {
        let theme = sankasi_ui::theme::Theme::dark();
        let scale = 2.0f32;
        let nets = vec![net("Home", 80, "WPA2", true), net("Cafe", 40, "", false), net("Office", 60, "WPA2", false)];
        let (rows, known) = ordered_rows(&nets, &[]);
        let system = crate::dbus::SystemStatus { wifi_adapter: true, wifi_on: true, ..Default::default() };
        let input = input(true, true, false, &rows, known, false);
        let lay = layout(input);
        let bg = [24u8, 26, 34];
        let render = |pointer: Option<(f32, f32)>| {
            let mut pm = tiny_skia::Pixmap::new((W as f32 * scale) as u32, (lay.height as f32 * scale) as u32).unwrap();
            pm.fill(tiny_skia::Color::from_rgba8(bg[0], bg[1], bg[2], 255));
            let mut text = crate::text::TextRenderer::new(13.0);
            let p = crate::draw::WifiMenuPaint { rows: &rows, known, lay: &lay, st: input.st, system: &system, no_internet_sub: false, pointer, selected: None };
            crate::draw::paint_wifi_menu(&mut pm, &mut text, &theme, &p, scale);
            pm
        };
        let px = |pm: &tiny_skia::Pixmap, x: f32, y: f32| {
            let c = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap().demultiply();
            [c.red(), c.green(), c.blue()]
        };
        let rest = render(None);
        // the switch is on: the accent track at its right end
        let (sx, sy, sw, sh) = switch_rect();
        let track = px(&rest, sx + 5.0, sy + sh / 2.0); // the knob sits at the right end
        assert!(track.iter().zip(theme.accent.iter()).all(|(a, b)| (*a as i32 - *b as i32).abs() < 40), "the switch is on: {track:?}");
        // the separators are thin inset hairlines: visible in the middle, not at the panel edge
        let s0 = lay.seps[0] + (SEP_H / 2.0).floor() + 0.25;
        assert_ne!(px(&rest, W as f32 / 2.0, s0), bg, "a separator hairline");
        assert_eq!(px(&rest, PAD / 2.0, s0), bg, "inset from the edge");
        // the joined network carries the checkmark at the trailing edge
        let r0 = lay.rows[0];
        let check_ink = (0..14).flat_map(|dx| (0..14).map(move |dy| (dx, dy)))
            .filter(|(dx, dy)| px(&rest, W as f32 - PAD - 16.0 + *dx as f32, r0.top + 6.0 + *dy as f32) != bg).count();
        assert!(check_ink > 10, "the checkmark ({check_ink} px)");
        // hovering the second row lights it inside the inset only
        let r1 = lay.rows[1];
        let hovered = render(Some((W as f32 / 2.0, r1.top + r1.h / 2.0)));
        let probe = (W as f32 - PAD - 60.0, r1.top + 3.0);
        assert_ne!(px(&hovered, probe.0, probe.1), px(&rest, probe.0, probe.1), "the hovered row is highlighted");
        assert_eq!(px(&hovered, 2.0, r1.top + r1.h / 2.0), bg, "the highlight is contained (inset from the panel edge)");
        assert_eq!(px(&hovered, probe.0, lay.rows[2].top + 3.0), px(&rest, probe.0, lay.rows[2].top + 3.0), "one row at a time");
    }
}
