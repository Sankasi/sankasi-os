//! BL9914 (owner/settings-mac-general-about): the General hub — the page macOS keeps About behind, and the
//! sub-page About opens from.
//!
//! Per the reference (/srv/sankasi/design-review/mac-settings-1215/mac/general.png): an introductory
//! card carrying the mark, the title and one line of description, then the General destinations as list rows
//! (icon, label, right chevron) grouped into cards separated by gaps.
//!
//! The rows are the panes macOS keeps inside General, in the capture's order: About, Software Update, Storage,
//! AirDrop & Continuity, then AutoFill & Passwords, Date & Time, Language & Region, Login Items & Extensions and
//! Sharing. AppleCare & Warranty has no row: Sankasi has no such page and a row that opened nothing would be a
//! dead control. A row is drawn only for a pane this machine actually has.
//!
//! Each row opens that pane — the same drill-down the About pane's update badge already uses
//! (panels/hits.rs `Act::OpenUpdatesPane`). The row's label is the pane's own label, so the row and the page it
//! opens always agree; BL9914's row does not prescribe new labels for these destinations.
//!
//! No macOS General > About capture was supplied (BL9914 says so), so the About *sub-page* is not re-specified
//! here: the page the About row opens is the About pane as it stands, reading the running machine's own device
//! and release information (system_info: /etc/os-release, the installed package, /proc, uname, statvfs).

use super::hits::{self, Act};
use super::{divider_ink, draw_text, fit_row_text_middle, text_lines_wrapped};
use crate::panels::Panel;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The card's inner padding.
const PAD: i32 = 16;
/// The intro card's mark: the sidebar's own glyph for the pane, at the sidebar tile's size.
const MARK: i32 = crate::tile_icons::TILE_PX as i32;
/// A row's height.
const ROW_H: i32 = 44;
/// The row's icon inset from the card's left edge.
const ROW_INSET: i32 = 14;
/// The gap between two cards of the hub (the capture separates its groups with a gap).
const GROUP_GAP: i32 = 12;

const GROUP_A: [Panel; 3] = [Panel::About, Panel::Updates, Panel::Storage];
const GROUP_B: [Panel; 1] = [Panel::AirDropHandoff];
const GROUP_C: [Panel; 5] = [
    Panel::AutofillPasswords,
    Panel::DateTime,
    Panel::RegionLanguage,
    Panel::Startup,
    Panel::Sharing,
];

/// The hub's cards in the capture's order: one card per group, the groups separated by a gap.
pub fn groups() -> [&'static [Panel]; 3] {
    [&GROUP_A, &GROUP_B, &GROUP_C]
}

/// Whether `panel` is a pane this window has (on its sidebar), so a row for it can be drawn — asked of the host's
/// sidebar order through `panel_index_of`, never by reading the list here (BL1589: a pane does not re-derive the sidebar).
fn installed(panel: Panel) -> bool {
    crate::state::panel_index_of(panel).is_some()
}

/// Every row the hub draws, in order: the capture's rows, minus the ones whose pane this machine does not have.
pub fn rows() -> Vec<Panel> {
    groups().into_iter().flatten().copied().filter(|p| installed(*p)).collect()
}

/// The pane the row at `index` opens (None when there is no such row).
pub fn row_panel(index: usize) -> Option<Panel> {
    rows().get(index).copied()
}

/// The row's accessible name and the page it opens.
pub fn row_name(index: usize) -> Option<String> {
    row_panel(index).map(|p| format!("Open {}", p.label()))
}

/// The description under the intro card's title: the capture's line, with the destinations Sankasi has.
pub const DESCRIPTION: &str = "Manage your overall setup and preferences: software updates, device language, sharing and more.";

/// BL9956 (owner, 15 Dec: no glass): one solid card — the one central card material (`sankasi_ui::material`).
fn solid_card(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) {
    let dark = theme.dark && !theme.hc;
    let card = sankasi_ui::material::Material::card(dark);
    assert!(!card.is_glass(), "a Settings card is never glass (BL9956)");
    let k = buf.scale_f().max(1.0);
    let r = (sankasi_toolkit::controls::spec::radius("card") * k).round() as u32;
    let (w, h) = (w.max(1), h.max(1));
    if card.shadow {
        let sh = [0u8, 0, 0];
        for i in (1..=5).rev() {
            let grow = ((i * 2) as f32 * k).round() as u32;
            let a = (0.05 * (6 - i) as f32 / 5.0 * 255.0).round() as u8;
            buf.fill_rect_alpha(x - grow as i32, y - grow as i32 / 2 + grow as i32, w + grow * 2, h + grow, sh, a);
        }
    }
    buf.fill_rounded_rect(x, y, w, h, r, card.body);
    super::note_bottom(y + h as i32);
    super::note_content_in_fade(y, y + h as i32);
}

/// The pane's mark at (`x`, `y`): the sidebar's tile when this machine ships one, else the glyph itself.
fn draw_mark(buf: &mut Renderer, theme: &Theme, name: &str, x: i32, y: i32) {
    if crate::tile_icons::draw(buf, name, x, y) {
        return;
    }
    let colour = theme.token("text_primary").unwrap_or(theme.fg);
    if let Some(bmp) = sankasi_toolkit::icon_theme::render_scaled(name, MARK as u32, buf.scale(), colour) {
        sankasi_toolkit::icons::blit_icon(buf, &bmp, x, y);
    }
}

/// Draw the General hub at (`x`, `y`, `w`).
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) {
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    let strong = theme.token("fg_strong").unwrap_or(theme.fg);
    let inner = w.saturating_sub(2 * PAD as u32) as i32;
    let mut cy = y;

    // 1. The introductory card: the mark, the title and the description, centred as the capture has them.
    let lines = text_lines_wrapped(font, DESCRIPTION, inner, 3);
    let line_h = font.line_height().ceil() as i32;
    let title_lh = sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Title1, |f| {
        f.line_height().ceil() as i32
    });
    let intro_h = PAD + MARK + 10 + title_lh + 6 + lines.len() as i32 * line_h + PAD;
    solid_card(buf, theme, x, cy, w, intro_h as u32);
    draw_mark(buf, theme, Panel::General.icon_name(), x + (w as i32 - MARK) / 2, cy + PAD);
    let title_y = cy + PAD + MARK + 10;
    sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Title1, |f| {
        let tw = f.measure("General").ceil() as i32;
        draw_text(buf, f, x + (w as i32 - tw) / 2, title_y, "General", strong);
    });
    for (i, line) in lines.iter().enumerate() {
        let lw = font.measure(line).ceil() as i32;
        draw_text(buf, font, x + (w as i32 - lw) / 2, title_y + title_lh + 6 + i as i32 * line_h, line, muted);
    }
    cy += intro_h + super::section_h();

    // 2. The rows: one card per group, the group's rows separated by the one separator ink. The counter is the row's
    // index in `rows()` — the same order and the same filter — so a click opens the page the row names.
    let mut here = 0usize;
    for group in groups() {
        let live: Vec<Panel> = group.iter().copied().filter(|p| installed(*p)).collect();
        if live.is_empty() {
            continue;
        }
        let h = live.len() as i32 * ROW_H;
        solid_card(buf, theme, x, cy, w, h as u32);
        for (r, panel) in live.iter().enumerate() {
            let ry = cy + r as i32 * ROW_H;
            draw_mark(buf, theme, panel.icon_name(), x + ROW_INSET, ry + (ROW_H - MARK) / 2);
            // A row's label is the pane's own, fitted so a long label (Region & Language at a narrow width)
            // is never cut; the accessible name (row_name) keeps the full label.
            let full = panel.label();
            let chevron = "›";
            let cw = font.measure(chevron).ceil() as i32;
            let label = fit_row_text_middle(font, full, (inner - ROW_INSET - MARK - 12 - cw - 12).max(1) as u32);
            let ly = ry + (ROW_H - line_h) / 2;
            draw_text(buf, font, x + ROW_INSET + MARK + 12, ly, &label, strong);
            draw_text(buf, font, x + w as i32 - PAD - cw, ly, chevron, muted);
            if r + 1 < live.len() {
                let k = buf.scale_f().max(1.0);
                let ink_w = w.saturating_sub(2 * PAD as u32) as i32;
                buf.fill_rect(x + PAD, ry + ROW_H - 1, ink_w as u32, (1.0 * k).round().max(1.0) as u32, divider_ink(theme));
            }
            hits::add_keyed(x, ry, w, ROW_H as u32, Act::GeneralOpen(here), format!("general:{}", full.to_lowercase()));
            here += 1;
        }
        cy += h + GROUP_GAP;
    }
}