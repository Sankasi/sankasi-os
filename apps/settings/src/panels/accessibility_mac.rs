//! BL9887 (owner/settings-mac-accessibility): the macOS System Settings > Accessibility landing page of the
//! Accessibility pane. An information card (the mark, "Accessibility", the description for vision, hearing, motor,
//! speech and cognition, and "Learn more\u{2026}"), then one card of rows per group - Vision, Physical and Motor,
//! Hearing - each row a coloured icon tile, its label and a right chevron that opens the destination holding the
//! Linux-supported equivalent of that macOS row. Sankasi's own accessibility controls stay below the groups, and each
//! group's header deep-links to them.
//!
//! Design rule 15 Dec: every card here is solid (`draw_card` paints the solid card material and registers no frost);
//! no glass, frost or blur anywhere on the page.

use super::*;
use hits::Act;
use sankasi_toolkit::{icons, icon_theme};

/// One macOS row of a group: its label, the icon tile it carries, and what the chevron opens: the pane (by label) and
/// the section within it.
pub(crate) struct A11yRow {
    pub label: &'static str,
    pub icon: &'static str,
    pub tile: [u8; 3],
    pub pane: &'static str,
    /// The section within the destination the row scrolls to. Only the Accessibility pane's own headings are named
    /// (they are the ones this row's own tests draw and check); a row in another pane opens it at its top, because a
    /// section a pane never draws would leave the deep link held forever (BL5030's hold).
    pub section: Option<&'static str>,
    /// Sankasi's equivalent control in this pane (the heading the group's deep link scrolls to); None when the pane has
    /// no such section.
    pub ours: Option<&'static str>,
}

/// The row height, the icon tile and the chevron of a row.
const ROW_H: i32 = 44;
const TILE: i32 = 32;
const CHEVRON: u32 = 14;

/// Vision, in the macOS order.
pub(crate) const VISION: &[&A11yRow] = &[
    &A11yRow { label: "Screen Reader", icon: "dialog-information-symbolic", tile: [30, 144, 255], pane: "Accessibility", section: Some("Vision"), ours: Some("Screen reader") },
    &A11yRow { label: "Zoom", icon: "find-symbolic", tile: [134, 139, 145], pane: "Accessibility", section: Some("Vision"), ours: Some("Zoom") },
    &A11yRow { label: "Hover Text", icon: "object-select-symbolic", tile: [255, 149, 0], pane: "Mouse", section: None, ours: None },
    &A11yRow { label: "Display", icon: "display-symbolic", tile: [0, 122, 255], pane: "Displays", section: None, ours: None },
    &A11yRow { label: "Motion", icon: "changes-prevent-symbolic", tile: [52, 199, 89], pane: "Accessibility", section: Some("Vision"), ours: Some("Reduce motion") },
    &A11yRow { label: "Read & Speak", icon: "audio-volume-high-symbolic", tile: [88, 86, 92], pane: "Accessibility", section: Some("Vision"), ours: None },
    &A11yRow { label: "Audio Descriptions", icon: "audio-input-microphone-symbolic", tile: [0, 150, 220], pane: "Accessibility", section: Some("Hearing"), ours: None },
];

/// Physical and Motor.
pub(crate) const MOTOR: &[&A11yRow] = &[
    &A11yRow { label: "Voice Control", icon: "microphone-symbolic", tile: [0, 122, 255], pane: "Keyboard", section: None, ours: None },
    &A11yRow { label: "Keyboard", icon: "input-keyboard-symbolic", tile: [142, 142, 147], pane: "Keyboard", section: None, ours: None },
    &A11yRow { label: "Pointer Control", icon: "input-mouse-symbolic", tile: [142, 142, 147], pane: "Mouse", section: None, ours: None },
    &A11yRow { label: "Switch Control", icon: "grid-symbolic", tile: [88, 86, 92], pane: "Accessibility", section: Some("On-Screen Keyboard"), ours: None },
];

/// Hearing (below the capture: Sankasi's own hearing controls stand in for the macOS rows).
pub(crate) const HEARING: &[&A11yRow] = &[
    &A11yRow { label: "Audio Settings", icon: "audio-speakers-symbolic", tile: [255, 59, 48], pane: "Sound", section: None, ours: None },
    &A11yRow { label: "Visual alerts", icon: "alert-circle-symbolic", tile: [255, 204, 0], pane: "Accessibility", section: Some("Hearing"), ours: Some("Visual alerts") },
];

pub(crate) const INFO_DESCRIPTION: &str = "Personalize Sankasi in ways that work best for you with accessibility features for vision, hearing, motor, speech, and cognition.";

/// The group headings, in order.
pub(crate) const GROUPS: [&str; 3] = ["Vision", "Physical and Motor", "Hearing"];

pub(crate) fn rows_of(group: &str) -> &'static [&'static A11yRow] {
    if group == GROUPS[0] {
        VISION
    } else if group == GROUPS[1] {
        MOTOR
    } else {
        HEARING
    }
}

thread_local! {
    /// The landing page's cards as drawn: (top, bottom). The information card is not a control row, so the pane's
    /// roomy-row spacing check (main.rs) reads this to leave the landing page's own cards to their own geometry.
    static LANDING_CARDS: std::cell::RefCell<Vec<(i32, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The landing page's cards as drawn, (top, bottom) each (cleared and refilled by every draw of the page).
pub(crate) fn landing_card_bounds() -> Vec<(i32, i32)> {
    LANDING_CARDS.with(|c| c.borrow().clone())
}

thread_local! {
    static PENDING: std::cell::Cell<Option<(&'static str, Option<&'static str>)>> = const { std::cell::Cell::new(None) };
}

/// Open the page a row's chevron leads to: the pane (by label) and the section within it. `SettingsState` reads the
/// pane and the section after the click.
pub(crate) fn open_row(pane: &'static str, section: Option<&'static str>) {
    PENDING.with(|p| p.set(Some((pane, section))));
}

/// The pane and the section named by the last row a chevron opened, or None (the host clears it after the click).
pub(crate) fn take_pending_row() -> Option<(&'static str, Option<&'static str>)> {
    PENDING.with(|p| p.take())
}

/// The icon a row's tile carries resolves in the shipped theme (never a blank square, BL10006's lesson).
pub(crate) fn row_icons_resolve() -> Vec<(&'static str, bool)> {
    VISION.iter()
        .chain(MOTOR.iter())
        .chain(HEARING.iter())
        .map(|r| (r.icon, icon_theme::render_scaled(r.icon, 20, 1, [255, 255, 255]).is_some()))
        .collect()
}

/// The label and the width of the information card's "Learn more\u{2026}" link.
pub(crate) fn learn_more_link() -> (&'static str, i32) {
    let s = "Learn more\u{2026}";
    (s, sankasi_toolkit::text::with_semibold(settings_links::LABEL_FONT_SIZE, |f| f.measure(s).ceil() as i32))
}

/// The information card's geometry constants: the padding, the mark, the gap between mark and text and the title line.
const INFO_PAD: i32 = 16;
const INFO_ICON: i32 = 36;
const INFO_GAP: i32 = 12;
const INFO_TITLE_H: i32 = 22;
const INFO_LINE: i32 = 18;

/// The card's geometry for a description column `desc_w` wide.
fn info_card_layout(font: &mut FontCache, desc_w: i32) -> (Vec<String>, i32, i32, i32) {
    let lines = text_lines_wrapped(font, INFO_DESCRIPTION, desc_w, 3);
    let text_y = INFO_PAD + INFO_TITLE_H + 4;
    let link_y = text_y + lines.len() as i32 * INFO_LINE + 6;
    (lines, text_y, link_y, link_y + 20 + INFO_PAD)
}

/// The information card at the top of the page: the mark, the title, the description and the "Learn more\u{2026}" link.
fn draw_info_card(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) {
    let title_x = x + INFO_PAD + INFO_ICON + INFO_GAP;
    let desc_w = w as i32 - (title_x - x) - INFO_PAD;
    let (lines, text_y, link_y, h) = info_card_layout(font, desc_w);
    draw_card(buf, theme, x, y, w, h as u32);
    buf.fill_rounded_rect(x + INFO_PAD, y + INFO_PAD, INFO_ICON as u32, INFO_ICON as u32, 8, [0, 122, 255]);
    if let Some(bmp) = icon_theme::render_scaled("accessibility-symbolic", 24, buf.scale(), [255, 255, 255]) {
        icons::blit_icon(buf, &bmp, x + INFO_PAD + 6, y + INFO_PAD + 6);
    }
    sankasi_toolkit::text::with_semibold(15.0, |f| {
        draw_text(buf, f, title_x, y + INFO_PAD + (INFO_TITLE_H - f.line_height().ceil() as i32) / 2, "Accessibility", theme.fg);
    });
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    for (i, l) in lines.iter().enumerate() {
        draw_text(buf, font, title_x, y + text_y + i as i32 * INFO_LINE, l, muted);
    }
    // the link: the same help topic as the pane's header link
    let (label, lw) = learn_more_link();
    let ly = y + link_y;
    let action = theme.token("text_action").unwrap_or([53, 105, 189]);
    sankasi_toolkit::text::with_semibold(settings_links::LABEL_FONT_SIZE, |f| draw_text(buf, f, title_x, ly, label, action));
    hits::add(title_x - 2, ly - 2, (lw + 4) as u32, 20, Act::LearnMore("accessibility".into()));
}

/// One macOS row: the tile and icon are drawn by the caller's card loop; this draws the label and the chevron and
/// registers the row's target.
#[allow(clippy::too_many_arguments)]
fn draw_row(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, row: &'static A11yRow, last: bool) {
    let text_y = y + (ROW_H - font.line_height().ceil() as i32) / 2;
    draw_text(buf, font, x + 12 + TILE + 12, text_y, row.label, theme.fg);
    let tint = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    if let Some(bmp) = icon_theme::render_scaled("chevron-right-symbolic", CHEVRON, buf.scale(), tint) {
        icons::blit_icon(buf, &bmp, x + w as i32 - 16 - CHEVRON as i32, y + (ROW_H - CHEVRON as i32) / 2);
    }
    if !last {
        buf.fill_rect(x + 12 + TILE + 12, y + ROW_H - 1, (w as i32 - (12 + TILE + 12) - 40) as u32, 1, theme.token("border").unwrap_or([41, 46, 54]));
    }
    hits::add(x, y, w, ROW_H as u32, Act::A11yOpen(row.pane, row.section));
}

/// Draw the landing page: the information card, then one card of rows per group. Returns the y where the caller
/// continues with Sankasi's own controls.
pub(crate) fn draw_landing(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) -> i32 {
    LANDING_CARDS.with(|c| c.borrow_mut().clear());
    let mut cy = y;
    draw_info_card(buf, theme, font, x, cy, w);
    let desc_w = w as i32 - (INFO_PAD + INFO_ICON + INFO_GAP) - INFO_PAD;
    let info_h = info_card_layout(font, desc_w).3;
    LANDING_CARDS.with(|c| c.borrow_mut().push((y, y + info_h)));
    cy += info_h + section_h();
    for g in GROUPS {
        if drawable_bottom_guard(cy + section_h()) {
            note_bottom(cy + section_h());
            return cy;
        }
        note_bottom(cy + section_h());
        // the heading log takes the group's own name (draw_section_header_literal logs it), so a search or a row's
        // deep link finds it where it was drawn
        draw_section_header_literal(buf, font, x, cy, g, theme);
        cy += section_h();
        let rows = rows_of(g);
        let h = rows.len() as i32 * ROW_H;
        if drawable_bottom_guard(cy + h) {
            return cy;
        }
        draw_card(buf, theme, x, cy, w, h as u32);
        LANDING_CARDS.with(|c| c.borrow_mut().push((cy, cy + h)));
        for (i, r) in rows.iter().enumerate() {
            let ry = cy + i as i32 * ROW_H;
            buf.fill_rounded_rect(x + 12, ry + (ROW_H - TILE) / 2, TILE as u32, TILE as u32, 7, r.tile);
            if let Some(bmp) = icon_theme::render_scaled(r.icon, 20, buf.scale(), [255, 255, 255]) {
                icons::blit_icon(buf, &bmp, x + 12 + (TILE - 20) / 2, ry + (ROW_H - 20) / 2);
            }
            draw_row(buf, theme, font, x, ry, w, r, i + 1 == rows.len());
        }
        cy += h + SECTION_GAP;
    }
    cy
}
