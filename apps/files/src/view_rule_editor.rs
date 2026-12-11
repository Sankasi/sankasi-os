//! BL1673: the rule editor dialog (state and rules in `rule_editor.rs`): one labelled field per row, the dry-run
//! preview underneath and Preview / Save / Save and approve / Cancel buttons. Drawn with the dialog frame, text and
//! button bodies the other Files dialogs use.
use super::*;
use crate::controls::{add, Act};
use crate::rule_editor::{RuleEditor, ACTIONS, F_ACTION, F_TIME, F_TRIGGER, LABELS, TRIGGERS};

const ROW: i32 = 40;

pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, ed: &RuleEditor, w: u32, h: u32) {
    draw_modal_backdrop(buf, theme, w, h);
    let (dw, dh) = (700u32, 650u32);
    let (dx, dy) = draw_dialog_box(buf, theme, w, h, dw, dh);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([100, 149, 237]);
    let danger = theme.token("danger").unwrap_or(theme.danger);
    let field_fill = theme.token("hover").unwrap_or(theme.panel);
    draw_text(buf, font, if ed.original.is_some() { "Edit automation rule" } else { "New automation rule" }, dx + 20, dy + 14, fg, true);
    for i in 0..LABELS.len() {
        let y = dy + 44 + i as i32 * ROW;
        draw_text(buf, font, LABELS[i], dx + 20, y, muted, false);
        let (fx, fy, fw, fh) = (dx + 20, y + 16, dw as i32 - 40, 22);
        buf.fill_rounded_rect(fx, fy, fw as u32, fh as u32, 6, field_fill);
        let value = match i {
            F_TRIGGER => format!("\u{2039}  {}  \u{203a}", TRIGGERS[ed.trigger]),
            F_ACTION => format!("\u{2039}  {}  \u{203a}", ACTIONS[ed.action]),
            F_TIME if ed.trigger == 8 => "(not used: runs when files arrive)".to_string(),
            _ => [&ed.name, &ed.folder, &ed.time, &ed.time, &ed.types, &ed.days, &ed.target, &ed.target][i].to_string(),
        };
        let shown = fit_cell_text(font, &value, fw - 20);
        let focused = ed.field == i;
        draw_text(buf, font, &if focused && !ed.is_choice(i) { format!("{shown}_") } else { shown }, fx + 10, fy + 3, if focused { fg } else { muted }, false);
        if focused {
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, fx as f32, fy as f32, fw as f32, fh as f32, 6.0, theme);
        }
        add(fx, fy, fw as u32, fh as u32, Act::RuleEdField(i));
    }
    // dry-run preview
    let py = dy + 44 + LABELS.len() as i32 * ROW + 4;
    draw_text(buf, font, "Dry run (nothing moves until you approve the rule):", dx + 20, py, muted, true);
    match &ed.preview {
        None => draw_text(buf, font, "Press Enter or Preview to list every change this rule would make.", dx + 30, py + 20, muted, false),
        Some((_, lines)) => {
            for (i, l) in lines.iter().take(5).enumerate() {
                draw_text(buf, font, &fit_cell_text(font, l, dw as i32 - 60), dx + 30, py + 20 + i as i32 * 18, accent, false);
            }
            if lines.len() > 5 {
                draw_text(buf, font, &format!("\u{2026} and {} more", lines.len() - 5), dx + 30, py + 20 + 5 * 18, muted, false);
            }
        }
    }
    if let Some(m) = &ed.message {
        let bad = ed.preview.as_ref().map(|_| false).unwrap_or(true) && !m.contains("planned change");
        draw_text(buf, font, &fit_cell_text(font, m, dw as i32 - 40), dx + 20, dy + dh as i32 - 78, if bad { danger } else { muted }, false);
    }
    // buttons
    let by = dy + dh as i32 - 44;
    let btn_surface = theme.token("panel").unwrap_or([41, 46, 54]);
    for (i, (label, act)) in [("Preview", Act::RuleEdPreview), ("Save", Act::RuleEdSave(false)), ("Save and approve", Act::RuleEdSave(true)), ("Cancel", Act::RuleEdCancel)].into_iter().enumerate() {
        let bw = font.measure(label).ceil() as i32 + 28;
        let bx = dx + 20 + [0, 100, 190, 350][i];
        buf.fill_rect(bx, by, bw as u32, 30, sankasi_toolkit::press::fill(buf, theme, (bx, by, bw, 30), btn_surface, false));
        draw_text(buf, font, label, bx + 14, by + 7, fg, false);
        add(bx, by, bw as u32, 30, act);
    }
}
