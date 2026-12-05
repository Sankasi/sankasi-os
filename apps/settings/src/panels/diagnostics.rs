//! BL3299 (docs/design/crash-dialog.md 6): the Diagnostics queue list in Privacy & Security: the `title3` header, 12 px, then 48 px rows with the
//! app's 32 px icon, name over a timestamp, a status badge (never colour alone: it carries its word), retry for a failed or paused report and
//! delete always. Rows change at instant; deleting shows an undo line for five seconds.

use super::*;
use crate::diagnostics::{self, Status};

const ROW_H: i32 = 48;
const ICON: i32 = 32;
const BTN: i32 = 28;

fn status_colour(theme: &Theme, s: Status) -> [u8; 3] {
    match s {
        Status::Queued => theme.token("text_secondary").unwrap_or(theme.mut_),
        Status::Uploading => theme.token("accent").unwrap_or(theme.accent),
        Status::Sent => theme.token("success").unwrap_or(theme.ok),
        Status::Failed => theme.token("danger").unwrap_or(theme.danger),
        Status::Paused => theme.token("warning").unwrap_or(theme.warn),
    }
}

fn draw_refresh_glyph(buf: &mut Renderer, cx: i32, cy: i32, c: [u8; 3], track: [u8; 3]) {
    sankasi_appui::ring(buf, cx as f32, cy as f32, 14.0, 1.6, 0.78, c, track);
    // the arrowhead at the open end
    sankasi_appui::line(buf, cx as f32 + 3.0, cy as f32 - 7.0, cx as f32 + 7.0, cy as f32 - 6.0, 1.6, c);
    sankasi_appui::line(buf, cx as f32 + 7.0, cy as f32 - 6.0, cx as f32 + 5.0, cy as f32 - 2.0, 1.6, c);
}

fn draw_trash_glyph(buf: &mut Renderer, cx: i32, cy: i32, c: [u8; 3]) {
    buf.fill_rect(cx - 6, cy - 5, 12, 1, c);
    buf.fill_rect(cx - 2, cy - 7, 4, 2, c);
    buf.fill_rect(cx - 5, cy - 4, 1, 10, c);
    buf.fill_rect(cx + 4, cy - 4, 1, 10, c);
    buf.fill_rect(cx - 5, cy + 5, 10, 1, c);
    buf.fill_rect(cx - 2, cy - 2, 1, 6, c);
    buf.fill_rect(cx + 1, cy - 2, 1, 6, c);
}

/// Returns the y below the section.
pub(crate) fn draw_diagnostics(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) -> i32 {
    let rows = diagnostics::rows();
    let card_x = x + 4;
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    let secondary = theme.token("text_secondary").unwrap_or(muted);
    let border = theme.token("border").unwrap_or(theme.line);
    let divider = theme.token("divider").unwrap_or(border);
    let mut cy = y;
    SECTION_TOPS.with(|t| t.borrow_mut().push(("Diagnostics".to_string(), cy)));
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Title3, font.role_scale(), |f| draw_text(buf, f, x, cy, "Diagnostics", theme.fg));
    cy += 24 + 12;
    let n = rows.len().max(1) as i32;
    draw_card(buf, theme, card_x, cy, w, (n * ROW_H) as u32);
    if rows.is_empty() {
        let label = "No crash reports queued";
        let lw = font.measure(label) as i32;
        draw_text(buf, font, card_x + (w as i32 - lw) / 2, cy + (ROW_H - 18) / 2, label, muted);
    }
    let card_bg = theme.token("surface").unwrap_or(theme.panel);
    for (i, row) in rows.iter().enumerate() {
        let ry = cy + i as i32 * ROW_H;
        // the icon: a 32 px tile with the app's initial
        let ix = card_x + 12;
        let iy = ry + (ROW_H - ICON) / 2;
        buf.fill_rounded_rect(ix, iy, ICON as u32, ICON as u32, 6, theme.token("selected").unwrap_or(card_bg));
        let initial: String = row.app_name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        let iw = font.measure(&initial) as i32;
        draw_text(buf, font, ix + (ICON - iw) / 2, iy + (ICON - 18) / 2, &initial, theme.fg);
        let tx = ix + ICON + 12;
        draw_text(buf, font, tx, ry + 7, &row.app_name, theme.fg);
        let when = diagnostics::format_when(row.created);
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, font.role_scale(), |f| draw_text(buf, f, tx, ry + 25, &when, secondary));
        // trailing: delete, retry (failed or paused only), then the status badge
        let mut right = card_x + w as i32 - 12;
        let by = ry + (ROW_H - BTN) / 2;
        let del = (right - BTN, by);
        draw_trash_glyph(buf, del.0 + BTN / 2, by + BTN / 2, theme.token("danger").unwrap_or(theme.danger));
        hits::add(del.0, del.1, BTN as u32, BTN as u32, Act::DiagDelete(i));
        right = del.0 - 8;
        if row.status.can_retry() {
            let rx = right - BTN;
            draw_refresh_glyph(buf, rx + BTN / 2, by + BTN / 2, theme.token("text_action").unwrap_or(theme.accent), card_bg);
            hits::add(rx, by, BTN as u32, BTN as u32, Act::DiagRetry(i));
            right = rx - 8;
        }
        let col = status_colour(theme, row.status);
        let label = row.status.label();
        let (mut bw, bh) = (0, 20);
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, font.role_scale(), |f| bw = f.measure(label).ceil() as i32 + 16);
        let bx = right - bw;
        let byy = ry + (ROW_H - bh) / 2;
        sankasi_toolkit::controls::aa_round_rect_a(buf, bx as f32, byy as f32, bw as f32, bh as f32, bh as f32 / 2.0, col, 0.12);
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, font.role_scale(), |f| draw_text(buf, f, bx + 8, byy + 2, label, col));
        hits::add(bx, byy, bw as u32, bh as u32, Act::DiagPause(i));
        if i + 1 < rows.len() {
            buf.fill_rect(ix + ICON + 12, ry + ROW_H - 1, w.saturating_sub(24 + ICON as u32 + 12), 1, divider);
        }
    }
    cy += n * ROW_H + 6;
    if let Some(app) = diagnostics::undo_available() {
        let msg = format!("The {app} report was deleted.");
        draw_text(buf, font, card_x + 12, cy, &msg, secondary);
        let uw = font.measure("Undo") as i32;
        let ux = card_x + w as i32 - uw - 12;
        // BL4235: never fall back to accent for small text; use secondary.
        draw_text(buf, font, ux, cy, "Undo", theme.token("text_action").unwrap_or(secondary));
        hits::add(ux - 8, cy - 4, uw as u32 + 16, 26, Act::DiagUndo);
        cy += 18;
    }
    cy + 24
}
