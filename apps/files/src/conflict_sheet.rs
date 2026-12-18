//! BL10063 (astra1217/files-conflict-comparison, P1): the conflict sheet that opens when a copy or move finds a file
//! already there. A 560 pt-wide solid sheet (no glass) with two equal columns — the file already there on one side, the
//! incoming one on the other — each with a 48 pt icon, the filename, its size, the modified date and the parent path.
//! 13 pt labels, 8 pt gaps inside the sheet, and three actions that each do their own thing: Skip (leave this one as
//! it is), Keep Both (the incoming one arrives under a new name) and Replace (the incoming one takes its place).
//! "Apply to remaining conflicts" decides the rest on its own: ticked, the next collision is resolved the same way
//! without asking again; unticked, every remaining collision opens this sheet again.

use std::path::Path;
use std::time::SystemTime;

use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::controls::Act;
use crate::dialogs::ConflictDialog;
use crate::model::Entry;

/// The sheet's width in points, as the row specifies.
pub const SHEET_W: i32 = 560;
/// The sheet's padding and the gap between its parts (8 pt internal gaps).
pub const SHEET_PAD: i32 = 8;
/// The gap between the two columns.
pub const COLUMN_GAP: i32 = 8;
/// The icon: 48 pt.
pub const ICON_SIZE: i32 = 48;
/// The sheet's height; its parts are measured against this.
pub const SHEET_H: i32 = 368;
/// Height of the rename field row.
pub const FIELD_ROW: i32 = 28;
/// Button row height.
pub const BTN_H: i32 = 32;
/// The checkbox row height.
pub const APPLY_ROW: i32 = 24;

/// One column: a file, its label and what to say about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// "Existing" (the file already there) or "Incoming" (the one being copied or moved).
    pub label: &'static str,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: SystemTime,
    pub parent: String,
}

/// Build the two columns from a conflict dialog and what is on disk.
pub fn columns(cd: &ConflictDialog) -> (Column, Column) {
    let existing_path = Path::new(&cd.existing_parent).join(&cd.existing_name);
    let src_path = Path::new(&cd.new_source).join(&cd.new_name);
    let col = |label: &'static str, name: &str, path: &Path, parent: &str| Column {
        label,
        name: name.to_string(),
        is_dir: path.is_dir(),
        size: std::fs::metadata(path).map(|m| m.len()).unwrap_or_default(),
        modified: std::fs::metadata(path).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH),
        parent: parent.to_string(),
    };
    (
        col("Existing", &cd.existing_name, &existing_path, &cd.existing_parent),
        col("Incoming", &cd.new_name, &src_path, &cd.new_source),
    )
}

/// What each part of the sheet is: where the title, the columns, the rename field, the buttons and the checkbox row
/// sit inside the window. The drawing and the tests both read this.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetLayout {
    pub sx: i32,
    pub sy: i32,
    pub w: i32,
    pub h: i32,
    pub title_y: i32,
    pub col_y: i32,
    pub col_w: i32,
    pub col_h: i32,
    pub icon_y: i32,
    pub field_y: i32,
    pub btn_y: i32,
    pub apply_y: i32,
}

pub fn layout(w: u32, h: u32) -> SheetLayout {
    let pad = SHEET_PAD;
    let sx = ((w as i32 - SHEET_W) / 2).max(0);
    let sy = ((h as i32 - SHEET_H) / 2).max(0);
    let title_y = sy + pad;
    let col_y = title_y + 24 + pad;
    let col_w = (SHEET_W - 2 * pad - COLUMN_GAP) / 2;
    let col_h = 176;
    let icon_y = col_y + 32;
    let field_y = col_y + col_h + pad;
    let btn_y = field_y + FIELD_ROW + pad;
    let apply_y = btn_y + BTN_H + pad;
    SheetLayout { sx, sy, w: SHEET_W, h: SHEET_H, title_y, col_y, col_w, col_h, icon_y, field_y, btn_y, apply_y }
}

/// The ellipsised `text` that fits `max_w`, as the list columns shorten names.
pub fn fit(font: &FontCache, text: &str, max_w: i32) -> String {
    if font.measure(text).ceil() as i32 <= max_w {
        return text.to_string();
    }
    let mut t: String = text.to_string();
    while !t.is_empty() && font.measure(&format!("{t}\u{2026}")).ceil() as i32 > max_w {
        t.pop();
    }
    format!("{t}\u{2026}")
}

/// Draw the sheet. `icons` is the caller's icon cache.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    icons: &mut IconCache,
    cd: &ConflictDialog,
    w: u32,
    h: u32,
) {
    crate::view::draw_modal_backdrop(buf, theme, w, h);
    let l = layout(w, h);
    let pad = SHEET_PAD;
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
    let line = theme.token("border").unwrap_or(theme.line);
    let danger = theme.token("danger").unwrap_or([217, 79, 79]);
    let sheet_bg = if theme.dark { [40, 40, 42] } else { [246, 246, 248] };
    let col_bg = if theme.dark { [52, 52, 56] } else { [255, 255, 255] };
    let field_bg = if theme.dark { [30, 30, 32] } else { [236, 236, 238] };

    // Solid sheet: a shadow under an opaque body, no glass.
    sankasi_toolkit::glass::blend_rounded(buf, l.sx, l.sy + 6, l.w as u32, l.h as u32, 12, [0, 0, 0], if theme.dark { 0.30 } else { 0.08 });
    sankasi_toolkit::glass::blend_rounded(buf, l.sx, l.sy, l.w as u32, l.h as u32, 12, sheet_bg, 1.0);
    sankasi_toolkit::focus::draw_rounded_ring_rect(buf, l.sx as f32, l.sy as f32, l.w as f32, l.h as f32, 12.0, 1.0, line);

    // Title
    let title = "File already exists";
    draw_line(buf, font, theme, l.sx + pad, l.title_y + 2, title, fg, l.w - 2 * pad);

    // The two columns
    let (existing, incoming) = columns(cd);
    let newer = cd.new_modified > cd.existing_modified;
    let older = cd.existing_modified > cd.new_modified;
    for (col, x, is_newer) in [(&existing, l.sx + pad, older), (&incoming, l.sx + pad + l.col_w + COLUMN_GAP, newer)] {
        let ring = if is_newer { accent } else { line };
        draw_line(buf, font, theme, x, l.col_y + 6, col.label, muted, l.col_w);
        // The column's box: a 1 px ring and a flat fill, the newer side ringed in the accent
        sankasi_toolkit::glass::blend_rounded(buf, x, l.col_y + 24, l.col_w as u32, l.col_h as u32, 8, col_bg, 1.0);
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, x as f32, (l.col_y + 24) as f32, l.col_w as f32, l.col_h as f32, 8.0, if is_newer { 1.5 } else { 1.0 }, ring);
        // 48 pt icon, horizontally centred in the column
        let ix = x + (l.col_w - ICON_SIZE) / 2;
        let iy = l.icon_y;
        let drew = if col.is_dir {
            crate::icon::draw_entry_icon(buf, theme, icons, &col.name, true, ix, iy, ICON_SIZE, false)
        } else {
            crate::icon::draw_file_icon(buf, theme, icons, &col.name, ix, iy, ICON_SIZE, false)
        };
        if !drew {
            // A fallback square when the icon theme has nothing for it
            buf.fill_rounded_rect(ix, iy, ICON_SIZE as u32, ICON_SIZE as u32, 8, muted);
        }
        let mut ty = iy + ICON_SIZE + SHEET_PAD;
        // Filename (the foreground colour, the label above is muted)
        draw_line(buf, font, theme, x + SHEET_PAD, ty, &col.name, fg, l.col_w - 2 * SHEET_PAD);
        ty += 18 + SHEET_PAD;
        draw_line(buf, font, theme, x + SHEET_PAD, ty, "Size", muted, l.col_w - 2 * SHEET_PAD);
        draw_line(buf, font, theme, x + SHEET_PAD + 44, ty, &crate::view::format_size(col.size), fg, l.col_w - 2 * SHEET_PAD - 44);
        ty += 18 + SHEET_PAD;
        draw_line(buf, font, theme, x + SHEET_PAD, ty, "Modified", muted, l.col_w - 2 * SHEET_PAD);
        draw_line(buf, font, theme, x + SHEET_PAD + 64, ty, &crate::view::format_conflict_timestamp(col.modified), fg, l.col_w - 2 * SHEET_PAD - 64);
        ty += 18 + SHEET_PAD;
        draw_line(buf, font, theme, x + SHEET_PAD, ty, "Where", muted, l.col_w - 2 * SHEET_PAD);
        draw_line(buf, font, theme, x + SHEET_PAD + 44, ty, &col.parent, fg, l.col_w - 2 * SHEET_PAD - 44);
    }

    // Rename field, as before (BL3449): the incoming file can be saved under another name
    let field_x = l.sx + pad;
    let field_w = l.w - 2 * pad - 96;
    let field_y = l.field_y;
    draw_line(buf, font, theme, field_x, field_y + 6, "Rename to", muted, 80);
    sankasi_toolkit::glass::blend_rounded(buf, field_x + 84, field_y, field_w as u32, FIELD_ROW as u32, 6, field_bg, 1.0);
    sankasi_toolkit::focus::draw_rounded_ring_rect(buf, (field_x + 84) as f32, field_y as f32, field_w as f32, FIELD_ROW as f32, 6.0, 1.0, line);
    let taken = !cd.rename_text.trim().is_empty() && !cd.rename_valid(&cd.rename_text);
    let text_c = if taken { [255, 116, 121] } else if cd.rename_edited { fg } else { muted };
    let shown = fit(font, &cd.rename_text, field_w - 20);
    draw_line(buf, font, theme, field_x + 94, field_y + 6, &shown, text_c, field_w - 20);
    if cd.rename_focus {
        let caret_x = field_x + 94 + font.measure(&shown).ceil() as i32 + 1;
        buf.fill_rect(caret_x, field_y + 5, 1, (FIELD_ROW - 10) as u32, fg);
    }
    if taken {
        draw_line(buf, font, theme, field_x + 84 + field_w + 8, field_y + 6, "Name taken", [255, 116, 121], 80);
    }
    crate::controls::add(field_x + 84, field_y, field_w as u32, FIELD_ROW as u32, Act::ConflictRenameField);

    // Buttons: Skip, Keep Both, Replace — each a distinct action; Replace is the destructive one
    let btn_y = l.btn_y;
    let labels: [(&str, crate::dialogs::ConflictAction, Act, bool); 3] = [
        ("Skip", crate::dialogs::ConflictAction::Skip, Act::ConflictSkip, false),
        ("Keep Both", crate::dialogs::ConflictAction::KeepBoth, Act::ConflictKeepBoth, false),
        ("Replace", crate::dialogs::ConflictAction::Replace, Act::ConflictReplace, true),
    ];
    let widths: Vec<i32> = labels.iter().map(|b| (font.measure(b.0).ceil() as i32 + 28).max(80)).collect();
    let total: i32 = widths.iter().sum::<i32>() + COLUMN_GAP * (labels.len() as i32 - 1);
    let mut bx = l.sx + l.w - pad - total;
    for ((label, action, act, destructive), bw) in labels.iter().zip(widths.iter()) {
        let selected = cd.selected_action == *action;
        let primary = !*destructive && *action == crate::dialogs::ConflictAction::KeepBoth;
        let face = if primary { accent } else { col_bg };
        sankasi_toolkit::glass::blend_rounded(buf, bx, btn_y, *bw as u32, BTN_H as u32, 8, face, 1.0);
        if !primary {
            let ring = if selected { accent } else { line };
            sankasi_toolkit::focus::draw_rounded_ring_rect(buf, bx as f32, btn_y as f32, *bw as f32, BTN_H as f32, 8.0, if selected { 1.5 } else { 1.0 }, ring);
        }
        let ink = if primary { accent_fg } else if *destructive { danger } else { fg };
        draw_line(buf, font, theme, bx + (*bw - font.measure(label).ceil() as i32) / 2, btn_y + 7, label, ink, *bw);
        crate::controls::add(bx, btn_y, *bw as u32, BTN_H as u32, act.clone());
        bx += bw + COLUMN_GAP;
    }

    // Apply to remaining conflicts: a checkbox and its label; what it reaches
    let apply_y = l.apply_y + 2;
    let cbx = l.sx + pad;
    let cby = apply_y + 4;
    crate::controls::add(cbx, apply_y, 360, (APPLY_ROW - 4) as u32, Act::ConflictApplyAll);
    if cd.apply_to_all {
        buf.fill_rounded_rect(cbx, cby, 16, 16, 4, accent);
        for i in 0..3 {
            buf.fill_rect(cbx + 3 + i, cby + 8 + i, 2, 2, accent_fg);
        }
        for i in 0..6 {
            buf.fill_rect(cbx + 6 + i, cby + 10 - i, 2, 2, accent_fg);
        }
    } else {
        buf.fill_rounded_rect(cbx, cby, 16, 16, 4, line);
        buf.fill_rounded_rect(cbx + 1, cby + 1, 14, 14, 3, sheet_bg);
    }
    let apply_label = "Apply to remaining conflicts";
    draw_line(buf, font, theme, cbx + 24, apply_y + 4, apply_label, fg, 280);
    if cd.remaining_conflicts > 0 {
        let scope = format!("{} more", cd.remaining_conflicts);
        let scope_x = cbx + 24 + font.measure(apply_label).ceil() as i32 + 8;
        draw_line(buf, font, theme, scope_x, apply_y + 4, &scope, muted, l.w - (scope_x - l.sx) - pad);
    }
}

/// Draw one line of `text` at (x, y) — the baseline at y + ascent, as the other dialogs draw.
fn draw_line(buf: &mut Renderer, font: &mut FontCache, _theme: &Theme, x: i32, y: i32, text: &str, colour: [u8; 3], max_w: i32) {
    let shown = if max_w > 0 && font.measure(text).ceil() as i32 > max_w { fit(font, text, max_w) } else { text.to_string() };
    let baseline = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline, &shown, colour);
}

/// The entry of a path, for building a [`ConflictDialog`] from files on disk.
pub fn entry_of(path: &Path) -> Entry {
    let meta = std::fs::metadata(path).ok();
    Entry {
        name: path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        path: path.to_path_buf(),
        is_dir: path.is_dir(),
        size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
        modified: meta.as_ref().and_then(|m| m.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH),
        mime: mime_guess::from_path(path).first().map(|m| m.to_string()).unwrap_or_else(|| "application/octet-stream".into()),
    }
}
