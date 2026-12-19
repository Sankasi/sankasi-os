//! BL9883 (owner/settings-mac-wifi, P0): the Wi-Fi pane — Wi-Fi with its own pane (macOS System Settings;
//! design-review/mac-settings-1215/mac/wifi.png).
//!
//! The top card holds the Wi-Fi icon, the title, the setup description with its "Learn More" link, the master
//! switch on the right, and, under a divider, the connected SSID, its "Connected" status with the applicable
//! security warning, the lock and signal icons, and the "Details…" button. Below it: Personal Hotspots (the
//! tethering devices), Known Network (the saved SSIDs, each with the selected checkmark) and Other Networks (the
//! scan's remaining networks, under a scanning indicator). Every rule it shows comes from
//! `crate::network::wifi_data`; NetworkManager is read on the worker only. With no wireless adapter the pane shows
//! the appropriate unavailable state instead.
//!
//! Sections are named by [`section`] so the deep links `sankasi-settings://wifi/<section>` and the search
//! vocabulary land on them (BL2068: a link puts its heading in the first viewport).

use super::hits::{self, Act};
use super::{draw_button, draw_section_header, draw_text, draw_toggle, fit_row_text, toggle_slot};
use crate::network::wifi_data::{self as wd, Hotspot, Net, NetSection, SecLevel, MASTER_DESCRIPTION};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;

/// The pane's sections in order; the headings are drawn exactly as written here.
pub const SECTIONS: [&str; 4] = ["Wi-Fi", "Personal Hotspots", "Known Network", "Other Networks"];
/// The master card's own heading is the pane's title, drawn by the host, so it is not a drawn section.
const DRAWN_SECTIONS: [&str; 3] = ["Personal Hotspots", "Known Network", "Other Networks"];

/// Geometry: the master card's height and the divider under its description; a row's pitch; the icon column's gap.
const MASTER_CARD_H: u32 = 136;
const DIVIDER_Y: i32 = 84;
const ROW_H: i32 = 44;
const COL_GAP: i32 = 12;
const ICON: i32 = 16;
/// The heading's own line (16 px) and the space from the heading to its card (`space.heading_to_card`, 24 px).
const HEADING_H: i32 = 16;
const HEADING_TO_CARD: i32 = 24;
const MARGIN: i32 = 20;

/// Draw the Wi-Fi pane's body (below the host's title) at (x, y), width w.
pub fn draw(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache, x: i32, y: i32, w: u32) {
    let x = x + MARGIN;
    let card_w = (w as i32 - 2 * MARGIN).max(120) as u32;
    let info = crate::network::wifi_data();
    let snap = &info.snap;
    // BL1785: the sidebar row's state word is the Wi-Fi pane's own.
    let word = if !snap.adapter {
        "No adapter"
    } else if snap.pending {
        "Checking…"
    } else if !snap.status.wifi_enabled {
        "Off"
    } else if snap.status.connected_ssid.is_some() {
        "Connected"
    } else {
        "Not connected"
    };
    #[cfg(test)]
    super::NETWORK_PANE_WORD.with(|w| *w.borrow_mut() = Some(word.to_string()));
    let _ = word;
    if !snap.adapter {
        unavailable(buf, theme, font, x, y, card_w, snap.status.wired_connected);
        return;
    }
    if snap.stopped {
        let f = crate::host::failure::PaneFailure { pane: "Wi-Fi".into(), message: snap.message.clone().unwrap_or_default() };
        let lines = crate::host::failure::draw_failure(buf, theme, font, x, y, &f);
        let by = y + lines.len() as i32 * (font.line_height().round() as i32 + 6) + 12;
        draw_button(buf, font, x, by, 120, "Retry", theme);
        hits::add_keyed(x, by, 120, 36, Act::NetworkRetry, "WifiRetry".into());
        return;
    }
    // A join failure is told in its network's row (BL1971), not on the master card.
    let failed = snap.failed.clone();
    let row_failed = failed.as_ref().and_then(|(s, why)| Some((s.clone(), why.clone())));
    // The tethering devices are computed once per paint, not once per section.
    let spots = info.hotspots();
    let mut cy = master_card(buf, theme, font, x, y, card_w, &info);
    // BL9883: the connected network's Details card sits right under the master card while it is open.
    if let Some(open) = snap.status.connected_ssid.as_deref().filter(|s| crate::panels::wifi_details_is_open(s)) {
        let open = open.to_string();
        cy += 8 + details_card(buf, theme, font, x, cy, card_w, &info, &open);
    }
    cy += HEADING_TO_CARD;
    cy = hotspots(buf, theme, font, x, cy, card_w, &spots);
    cy += HEADING_TO_CARD;
    cy = known(buf, theme, font, x, cy, card_w, &info, &snap.connecting, &row_failed);
    cy += HEADING_TO_CARD;
    other(buf, theme, font, x, cy, card_w, &info, &snap.connecting, &row_failed);
}

// ---------------------------------------------------------------------------
// The master card (wifi.png: icon, title, description, Learn More, switch; divider; the connected network).
// ---------------------------------------------------------------------------

fn master_card(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache, x: i32, y: i32, w: u32, info: &wd::WifiInfo) -> i32 {
    let snap = &info.snap;
    let on = snap.status.wifi_enabled;
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    section_card(buf, theme, x, y, w, MASTER_CARD_H);
    // The icon chip: the crisp Wi-Fi glyph while on, the offline glyph while off.
    let (chip_x, chip_y) = (x + 16, y + 14);
    let chip = if on { theme.token("accent").unwrap_or(theme.accent) } else { sankasi_toolkit::anim::mix(theme.token("surface").unwrap_or(theme.panel), muted, 0.25) };
    buf.fill_rounded_rect(chip_x, chip_y, 36, 36, 9, chip);
    crate::ui_glyphs::draw_glyph(buf, if on { crate::ui_glyphs::Glyph::Wifi } else { crate::ui_glyphs::Glyph::WifiOffline }, 24, chip_x + 6, chip_y + 6, if on { theme.token("accent_fg").unwrap_or([255, 255, 255]) } else { muted }, 1.0);
    let tx = chip_x + 36 + 14;
    let room = (w as i32 - (tx - x) - 12 - 40 - 12 - 12).max(40); // up to the switch (40 px, 12 px right padding)
    // The title (Headline role, as every pane's heading).
    let title_y = y + 10;
    let line_h = font.line_height().ceil() as i32;
    let title_h = line_h + 4;
    let mut headline = FontCache::for_role(sankasi_toolkit::typography::Role::Headline);
    let title = fit_row_text(&mut headline, "Wi-Fi", room as u32);
    draw_text(buf, &mut headline, tx, title_y, &title, theme.fg);
    let head_h = headline.line_height().ceil() as i32;
    // The description with the Learn More link right after its last word.
    let desc_y = title_y + head_h + 2;
    let link = "Learn More";
    let link_w = font.measure(link).ceil() as i32;
    let desc = wrap_lines(font, MASTER_DESCRIPTION, (room - link_w - 6).max(60) as u32);
    let mut ly = desc_y;
    for (i, line) in desc.iter().enumerate() {
        let last = i + 1 == desc.len();
        let shown = if last { fit_row_text(font, line, (room - link_w - 6).max(20) as u32) } else { line.clone() };
        draw_text(buf, font, tx, ly, &shown, muted);
        if last {
            let lx = tx + font.measure(&shown).ceil() as i32 + 6;
            draw_text(buf, font, lx, ly, link, theme.token("text_action").unwrap_or(theme.text_link()));
            hits::add_keyed(lx - 2, ly - 2, (link_w + 4) as u32, (line_h + 4) as u32, Act::LearnMore("wifi".into()), "WifiLearnMore".into());
        } else {
            ly += line_h;
        }
    }
    // The master switch, right of the card: the whole header band of the card toggles it.
    let (swx, swy) = toggle_slot(x, w, y, 40);
    draw_toggle(buf, swx, swy, on, theme);
    if !snap.pending {
        hits::add(x, y, w, 40, Act::WifiToggle);
    }
    // The divider under the description.
    buf.fill_rect(x + 16, y + DIVIDER_Y, (w as i32 - 32).max(0) as u32, 1, theme.token("border").unwrap_or([41, 46, 54]));
    let bottom = connected(buf, theme, font, x, y + DIVIDER_Y, w, info);
    bottom.max(y + MASTER_CARD_H as i32)
}

/// Under the divider: the connected SSID, "Connected" with the applicable security warning, the lock and signal
/// icons, and the "Details…" button.
fn connected(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache, x: i32, y: i32, w: u32, info: &wd::WifiInfo) -> i32 {
    let snap = &info.snap;
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let row_y = y + 2;
    if snap.pending {
        draw_text(buf, font, x + 16, row_y + 14, if snap.status.wifi_enabled { "Scanning…" } else { "Wi-Fi is off" }, muted);
        return row_y + 28;
    }
    let net = info.connected();
    let ssid = match net.as_ref().map(|n| n.ssid.clone()).or(snap.status.connected_ssid.clone()) {
        Some(s) => s,
        None => {
            let (word, why) = if snap.status.wifi_enabled { ("Not Connected", "Pick a network below.") } else { ("Wi-Fi is off", "Turn it on to join a network.") };
            draw_text(buf, font, x + 16, row_y + 6, word, theme.fg);
            draw_text(buf, font, x + 16, row_y + 24, why, muted);
            return row_y + 44;
        }
    };
    let level = net.as_ref().map(|n| n.level).unwrap_or(SecLevel::from_bits(info.key_mgmt.get(&ssid).copied().unwrap_or(0)));
    let fg = theme.fg;
    // Right edge inwards: Details…, signal, lock.
    let btn = "Details…";
    let bw = font.measure(btn).ceil() as i32 + 24;
    let bx = x + w as i32 - 16 - bw;
    draw_button(buf, font, bx, row_y + 10, bw as u32, btn, theme);
    hits::add_keyed(bx, row_y + 10, bw as u32, 32, Act::WifiRowDetails(ssid.clone()), "WifiDetails".into());
    let mut rx = bx - COL_GAP;
    rx -= ICON;
    signal_icon(buf, rx, row_y + 14, ICON, net.map(|n| n.bars).unwrap_or(1), fg);
    rx -= COL_GAP;
    if level != SecLevel::Open {
        rx -= 14;
        lock_icon(buf, rx, row_y + 15, 14, fg);
    }
    let name_room = (rx - 8 - (x + 16)).max(40) as u32;
    let name = fit_row_text(font, &ssid, name_room);
    draw_text(buf, font, x + 16, row_y + 4, &name, fg);
    // Status, and the warning where the protection calls for one.
    let warn = level.warning();
    buf.aa_fill_circle(x + 20, row_y + 33, 4, theme.token("success").unwrap_or([0x5A, 0xBA, 0xA8]));
    draw_text(buf, font, x + 32, row_y + 26, "Connected", muted);
    if let Some(w) = warn {
        let wy = row_y + 26 + font.line_height().ceil() as i32;
        let ink = theme.token("warning").unwrap_or([237, 170, 56]);
        crate::ui_glyphs::draw_glyph(buf, crate::ui_glyphs::Glyph::Alert, 14, x + 32, wy + 2, ink, 1.0);
        draw_text(buf, font, x + 50, wy, w, fg);
    }
    // The whole card's connected row is the connection's Details; the row joins nothing.
    let _ = (row_y, w);
    row_y + 44
}

/// BL9883: the connected network's Details card under the master card while its "Details…" is open (one network
/// at a time): the access point's signal, the security, and the address. Its height is added to the pane's flow.
fn details_card(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache, x: i32, y: i32, w: u32, info: &wd::WifiInfo, open: &str) -> i32 {
    let snap = &info.snap;
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let net = info.rows().into_iter().find(|r| r.ssid == open);
    let rows: [(&str, String); 3] = [
        ("Signal", net.as_ref().map(|r| format!("{} of 4 bars", r.bars)).unwrap_or_else(|| "—".into())),
        ("Security", net.map(|r| r.level.label().to_string()).unwrap_or_else(|| "—".into())),
        ("IP address", snap.status.ip_address.clone().unwrap_or_else(|| "No address".into())),
    ];
    let h = 12 + 32 + rows.len() as i32 * 20 + 12;
    let card_y = y;
    section_card(buf, theme, x, card_y, w, h as u32);
    draw_text(buf, font, x + 16, card_y + 10, &format!("Details · {open}"), theme.fg);
    for (i, (k, v)) in rows.iter().enumerate() {
        let ry = card_y + 32 + i as i32 * 20;
        draw_text(buf, font, x + 16, ry, k, muted);
        draw_text(buf, font, x + 156, ry, v, theme.fg);
    }
    y + h as i32
}

// ---------------------------------------------------------------------------
// Personal Hotspots.
// ---------------------------------------------------------------------------

fn hotspots(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache, x: i32, y: i32, w: u32, spots: &[Hotspot]) -> i32 {
    heading(buf, font, x, y, SECTIONS[1], theme);
    let card_y = y + HEADING_H + HEADING_TO_CARD;
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    if spots.is_empty() {
        let h = 40u32;
        section_card(buf, theme, x, card_y, w, h);
        draw_text(buf, font, x + 16, card_y + 12, "No devices available to share a connection.", muted);
        return card_y + h as i32;
    }
    let h = spots.len() as u32 * ROW_H as u32;
    section_card(buf, theme, x, card_y, w, h);
    for (i, s) in spots.iter().enumerate() {
        let ry = card_y + i as i32 * ROW_H;
        let room = (w as i32 - 32 - 2 * (ICON + COL_GAP)).max(40) as u32;
        let name = fit_row_text(font, &s.name, room);
        draw_text(buf, font, x + 16, ry + 14, &name, theme.fg);
        let mut rx = x + w as i32 - 16;
        rx -= ICON;
        crate::ui_glyphs::draw_glyph(buf, crate::ui_glyphs::Glyph::Link, ICON as u32, rx, ry + 14, theme.fg, 1.0);
        rx -= COL_GAP + 14;
        lock_icon(buf, rx, ry + 15, 14, theme.fg);
        hits::add_tooltip(x, ry, w as i32, ROW_H, &format!("{} — {}", s.name, s.via));
    }
    card_y + h as i32
}

// ---------------------------------------------------------------------------
// Known Network and Other Networks.
// ---------------------------------------------------------------------------

/// What the scan holds, so an empty card can say which of its lists came up empty.
#[derive(Clone, Copy)]
struct Empty {
    is_known: bool,
    is_other: bool,
}

fn known(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache, x: i32, y: i32, w: u32, info: &wd::WifiInfo, connecting: &Option<String>, failed: &Option<(String, String)>) -> i32 {
    heading(buf, font, x, y, SECTIONS[2], theme);
    let card_y = y + HEADING_H + HEADING_TO_CARD;
    let rows: Vec<Net> = info.rows().into_iter().filter(|r| r.section == NetSection::Known).collect();
    let rows: Vec<&Net> = rows.iter().collect();
    network_card(buf, theme, font, x, card_y, w, &rows, info, Empty { is_known: true, is_other: false }, connecting, failed)
}

fn other(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache, x: i32, y: i32, w: u32, info: &wd::WifiInfo, connecting: &Option<String>, failed: &Option<(String, String)>) {
    let snap = &info.snap;
    heading(buf, font, x, y, SECTIONS[3], theme);
    if snap.status.wifi_enabled && !snap.pending {
        // The scanning indicator at the heading's right (wifi.png).
        let angle = sankasi_motion::micro::spinner_angle_deg(std::time::Instant::now().elapsed().as_millis() as f64, theme.reduce_motion) as f32;
        let cx = x + w as i32 - 20;
        let cy = y + HEADING_H / 2;
        sankasi_toolkit::controls::draw_arc_spinner(buf, cx as f32, cy as f32, 7.0, theme.token("text_secondary").unwrap_or([146, 156, 168]), angle);
        hits::add_tooltip(cx - 8, cy - 8, 16, 16, "Scanning for networks…");
    }
    let card_y = y + HEADING_H + HEADING_TO_CARD;
    let rows: Vec<Net> = info.rows().into_iter().filter(|r| r.section == NetSection::Other).collect();
    let rows: Vec<&Net> = rows.iter().collect();
    network_card(buf, theme, font, x, card_y, w, &rows, info, Empty { is_known: false, is_other: true }, connecting, failed);
}

/// One section's card of network rows: the checkmark column, the SSID, lock, signal and the overflow button.
fn network_card(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache, x: i32, card_y: i32, w: u32, rows: &[&Net], info: &wd::WifiInfo, empty: Empty, connecting: &Option<String>, failed: &Option<(String, String)>) -> i32 {
    let snap = &info.snap;
    let live = !snap.pending;
    let h = rows.len().max(1) as u32 * ROW_H as u32;
    section_card(buf, theme, x, card_y, w, h);
    if rows.is_empty() {
        let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
        // Which list is empty decides what is said: the radio off, no saved networks, or a scan that found nothing.
        let word = if !snap.status.wifi_enabled {
            "Wi-Fi is off. Turn it on to see networks."
        } else if empty.is_known {
            "No saved networks."
        } else {
            "No networks found. The scan may be stale."
        };
        draw_text(buf, font, x + 16, card_y + 12, word, muted);
        if empty.is_other && snap.status.wifi_enabled {
            let label = "Scan again";
            let bw = font.measure(label).ceil() as i32 + 24;
            let bx = x + w as i32 - 16 - bw;
            draw_button(buf, font, bx, card_y + 4, bw as u32, label, theme);
            hits::add_keyed(bx, card_y + 4, bw as u32, 28, Act::WifiRefresh, "WifiScanAgain".into());
        }
    }
    for (i, r) in rows.iter().enumerate() {
        let ry = card_y + i as i32 * ROW_H;
        let fg = theme.fg;
        let mut lx = x + 16;
        if r.known {
            // The selected checkmark (macOS's leading tick).
            crate::ui_glyphs::draw_glyph(buf, crate::ui_glyphs::Glyph::Check, 14, lx, ry + 15, theme.token("success").unwrap_or([0x5A, 0xBA, 0xA8]), 1.0);
            lx += 14 + COL_GAP;
        }
        let mut rx = x + w as i32 - 16;
        rx -= ICON;
        signal_icon(buf, rx, ry + 14, ICON, r.bars, fg);
        rx -= COL_GAP;
        if r.level != SecLevel::Open {
            rx -= 14;
            lock_icon(buf, rx, ry + 15, 14, fg);
        }
        rx -= COL_GAP;
        rx -= ICON;
        overflow_icon(buf, rx, ry + 14, ICON, theme);
        if live {
            hits::add_keyed(rx - 4, ry + 6, (ICON + 8) as u32, 32, Act::WifiRowDetails(r.ssid.clone()), format!("WifiRowDetails-{}", r.ssid));
        }
        let line_h = font.line_height().ceil() as i32;
        let why = failed.as_ref().filter(|(s, _)| s == &r.ssid).map(|(_, w)| w.clone());
        let is_why = why.is_some();
        let second = why.or_else(|| (connecting.as_deref() == Some(r.ssid.as_str())).then(|| "Connecting…".to_string()));
        let name_room = (rx - 8 - lx).max(40) as u32;
        let name = fit_row_text(font, &r.ssid, name_room);
        let ny = if second.is_some() { ry + 4 } else { ry + 14 };
        draw_text(buf, font, lx, ny, &name, if r.connected { theme.token("accent").unwrap_or(theme.fg) } else { fg });
        if let Some(text) = second {
            let ink = if is_why { theme.token("danger").unwrap_or([255, 116, 121]) } else { theme.token("text_secondary").unwrap_or([146, 156, 168]) };
            let shown = fit_row_text(font, &text, name_room);
            draw_text(buf, font, lx, ny + line_h, &shown, ink);
        } else {
            let tip = match r.level {
                SecLevel::Open => "Open network".to_string(),
                SecLevel::Legacy => format!("Weak security ({})", r.level.label()),
                SecLevel::Standard | SecLevel::Enterprise => r.level.label().to_string(),
            };
            hits::add_tooltip(x, ry, w as i32, ROW_H, &format!("{} · {}", r.ssid, tip));
        }
        if live {
            let act = if r.connected {
                Act::WifiDisconnect
            } else if r.known || r.level == SecLevel::Open {
                Act::WifiConnect(r.ssid.clone())
            } else {
                Act::WifiJoin(r.ssid.clone())
            };
            hits::add(x, ry, w, ROW_H as u32, act);
        }
    }
    card_y + h as i32
}

// ---------------------------------------------------------------------------
// The unavailable state.
// ---------------------------------------------------------------------------

/// BL5296 (review 2026-12-18-0434, defect/20-settings-focus-ring: "The empty-state card's border is stronger than
/// needed"): the no-adapter card wears the section card's fill at a quarter of its rim strength — the explanation is
/// the content, the card's edge is only a hint.
fn card_quiet(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, x: i32, y: i32, w: u32, h: u32) {
    super::note_bottom(y + h as i32);
    super::note_content_in_fade(y, y + h as i32);
    let tint = if theme.dark { [40, 42, 52] } else { [220, 222, 228] };
    let alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
    sankasi_toolkit::glass::blend_rounded(buf, x, y, w, h, 12, tint, alpha);
    // BL5296: the quiet edge — dark: a faint white lift; light: the card fill is already near the
    // page background, so a white rim would vanish; a faint dark tint is the same quiet lift there.
    let (rim_rgb, rim_alpha): ([u8; 3], f32) = if theme.dark { ([255, 255, 255], 0.11) } else { ([24, 26, 32], 0.10) };
    sankasi_toolkit::glass::uniform_rim(buf, x, y, w, h, 12, rim_rgb, rim_alpha);
}

/// The no-adapter Wi-Fi state: the explanation, and — per the 2026-12-18 review's "make the empty state actionable
/// with adapter detection refresh and a direct route to the working Ethernet connection" — the two actions that turn
/// it into a next step. The single card is centred in the drawable band so a no-adapter pane does not leave the rest
/// of the window empty ("Extensive empty space makes the window feel oversized").
fn unavailable(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache, x: i32, y: i32, w: u32, wired: bool) -> i32 {
    let (title, body) = wd::unavailable(wired);
    let lines = wrap_lines(font, body, (w as i32 - 140).max(60) as u32);
    const ACTION_H: i32 = 28;
    const ACTION_GAP: i32 = 12;
    let h = ((40 + lines.len() as u32 * 18 + ACTION_GAP as u32 + ACTION_H as u32).max(96)) as u32;
    // BL5296: centre the one card between the content top and the drawable bottom (the footer band's top minus its
    // 16 px inset); with no footer band (`i32::MAX`) the card stays at the content top as before.
    let bottom = super::drawable_bottom();
    let y = if bottom != i32::MAX && bottom > y + h as i32 {
        y + ((bottom - y) as u32 - h) as i32 / 2
    } else {
        y
    };
    card_quiet(buf, theme, x, y, w, h);
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let (cx, cy) = (x + 48, y + h as i32 / 2);
    buf.fill_circle(cx, cy, 24, sankasi_toolkit::anim::mix(sankasi_toolkit::controls::raised(theme), muted, 0.18));
    crate::ui_glyphs::draw_glyph(buf, crate::ui_glyphs::Glyph::WifiOffline, 28, cx - 14, cy - 14, muted, 1.0);
    let tx = x + 24 + 48 + 20;
    sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Headline, |f| draw_text(buf, f, tx, y + 16, title, theme.fg));
    for (i, line) in lines.iter().enumerate() {
        draw_text(buf, font, tx, y + 44 + i as i32 * 18, line, muted);
    }
    // BL5296: the two actions, right-aligned in the card's own bottom row.
    let wired_label = "Use wired connection";
    let re_label = "Re-detect adapters";
    let bw2 = font.measure(re_label).ceil() as i32 + 24;
    let bw1 = font.measure(wired_label).ceil() as i32 + 24;
    let by = y + h as i32 - 12 - ACTION_H;
    let x2 = x + w as i32 - 16 - bw2;
    let x1 = (x2 - 8 - bw1).max(x + 16);
    draw_button(buf, font, x1, by, bw1 as u32, wired_label, theme);
    hits::add_keyed(x1, by, bw1 as u32, ACTION_H as u32, Act::OpenNetworkPane, "WifiUseWired".into());
    draw_button(buf, font, x2, by, bw2 as u32, re_label, theme);
    hits::add_keyed(x2, by, bw2 as u32, ACTION_H as u32, Act::WifiRedetect, "WifiRedetect".into());
    y + h as i32
}

// ---------------------------------------------------------------------------
// Shared drawing helpers.
// ---------------------------------------------------------------------------

/// A section's card: the Network pane's frosted glass (card-glass §1.1), shared so the pane keeps one rhythm.
fn section_card(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, x: i32, y: i32, w: u32, h: u32) {
    let tint = if theme.dark { [40, 42, 52] } else { [220, 222, 228] };
    let alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
    super::network_motion::card(buf, theme, x, y, w, h, tint, alpha);
}

/// A section heading, drawn as written (the heading's own 16 px line is registered as the section's anchor).
fn heading(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, label: &str, theme: &sankasi_ui::theme::Theme) {
    draw_section_header(buf, font, x, y, label, theme);
}

/// `text` wrapped into lines no wider than `width`; a single word longer than it is kept whole (and cut by the caller).
fn wrap_lines(font: &mut FontCache, text: &str, width: u32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if font.measure(&candidate) <= width as f32 || line.is_empty() {
            line = candidate;
        } else {
            lines.push(line);
            line = word.to_string();
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// A 14 px padlock (the Network pane's vector lock, which needs no icon font).
fn lock_icon(buf: &mut Renderer, x: i32, y: i32, s: i32, c: [u8; 3]) {
    let k = s as f32 / 14.0;
    let px = |v: i32| ((v as f32 * k).round() as i32).max(1);
    buf.fill_rounded_rect(x + px(3), y, px(s - 6) as u32, px(6) as u32, px(3) as u32, c);
    buf.fill_rect(x + px(4), y + px(4), px(s - 8) as u32, px(3) as u32, c);
    buf.fill_rounded_rect(x, y + px(6), s as u32, px(s - 6) as u32, 2, c);
}

/// The 1–4 bar signal glyph: `bars` filled, the rest muted.
fn signal_icon(buf: &mut Renderer, x: i32, y: i32, s: i32, bars: u8, c: [u8; 3]) {
    let muted = [c[0] / 3, c[1] / 3, c[2] / 3];
    let gap = (s / 8).max(1);
    let bw = ((s - 3 * gap) / 4).max(1);
    let heights = [4, 7, 10, 13];
    for i in 0..4u8 {
        let h = heights[i as usize].min(s - 2).max(1);
        let bx = x + i as i32 * (bw + gap);
        buf.fill_rounded_rect(bx, y + s - h, bw as u32, h as u32, 1, if i < bars { c } else { muted });
    }
}

/// The overflow control: a circle with three dots.
fn overflow_icon(buf: &mut Renderer, x: i32, y: i32, s: i32, theme: &sankasi_ui::theme::Theme) {
    buf.fill_circle(x + s / 2, y + s / 2, (s / 2) as u32, theme.token("border").unwrap_or([41, 46, 54]));
    let ink = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    for dx in [-4, 0, 4] {
        buf.fill_rect(x + s / 2 + dx - 1, y + s / 2 - 1, 2, 2, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_keeps_every_word_and_respects_the_width() {
        let mut font = FontCache::new(13.0);
        let text = "Set up Wi-Fi to wirelessly connect this computer to the internet.";
        let lines = wrap_lines(&mut font, text, 160);
        assert!(lines.len() > 1, "a long sentence wraps: {lines:?}");
        assert_eq!(lines.join(" ").split_whitespace().collect::<Vec<_>>(), text.split_whitespace().collect::<Vec<_>>());
    }

    #[test]
    fn wrapping_never_looses_a_line_beyond_the_width() {
        let mut font = FontCache::new(13.0);
        for width in [60u32, 120, 400] {
            for line in wrap_lines(&mut font, "one two three four five six seven", width) {
                assert!(font.measure(&line) <= width as f32 || line.split_whitespace().count() == 1, "{line:?} at {width}");
            }
        }
    }

    #[test]
    fn the_sections_are_the_ones_the_headings_draw() {
        let src = include_str!("wifi_pane.rs");
        assert_eq!(SECTIONS, ["Wi-Fi", "Personal Hotspots", "Known Network", "Other Networks"], "the headings are named");
        for (i, s) in SECTIONS.iter().enumerate() {
            let by_index = src.contains(&format!("SECTIONS[{}]", i));
            assert_eq!(DRAWN_SECTIONS.contains(s), by_index, "{s} is drawn through its own index");
        }
    }
}