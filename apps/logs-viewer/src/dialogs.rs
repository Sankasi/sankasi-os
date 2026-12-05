//! BL3540: the two modal dialogs of the Logs Viewer: the Custom date-range dialog of the time-range menu (docs/design/logs-viewer.md
//! section 2) and the Export save dialog with its format picker. Both are an opaque `surface` card (radius `xl`, elevation 4) over a
//! `surface` scrim at 60 %; while one is open only its controls are reachable (the window's own hit list is replaced by the dialog's).
//! Tab walks the dialog's controls, Enter does the primary action, Escape cancels.

use crate::bl3540_leftovers::ExportDialogFormat;
use crate::ui::{LogsUi, KEY_BACKSPACE};
use sankasi_appui::{button, field, radio, rrect, text_row, tok, Fonts, Kind, Rect};
use sankasi_logs::ExportFormat;
use sankasi_toolkit::focus::{draw_focus_ring_themed, KEY_ENTER, KEY_ESC, KEY_SPACE, KEY_TAB};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

pub const DIALOG_W: i32 = 400;
pub const RANGE_H: i32 = 244;
pub const EXPORT_H: i32 = 274;
const PAD: i32 = 20;
const RADIUS: f32 = 16.0;

/// Which dialog is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modal {
    None,
    Range,
    Export,
}

/// The controls of the dialogs, in Tab order.
/// Range: 0 From, 1 To, 2 Cancel, 3 Apply. Export: 0 File name, 1 .txt, 2 .json, 3 Cancel, 4 Save.
fn stops(m: Modal) -> usize {
    match m {
        Modal::Range => 4,
        Modal::Export => 5,
        Modal::None => 0,
    }
}

impl LogsUi {
    pub fn modal(&self) -> Modal {
        if self.model.custom_range.open {
            Modal::Range
        } else if self.model.export_dialog.open {
            Modal::Export
        } else {
            Modal::None
        }
    }

    /// The dialog's rectangle: centred in the window.
    pub fn modal_rect(&self) -> Rect {
        let h = if self.modal() == Modal::Export { EXPORT_H } else { RANGE_H };
        let (w, wh) = (self.size.0 as i32, self.size.1 as i32);
        ((w - DIALOG_W) / 2, ((wh - h) / 2).max(8), DIALOG_W, h)
    }

    /// The rectangles of the dialog's controls, by id.
    pub fn modal_controls(&self) -> Vec<(&'static str, Rect)> {
        let (dx, dy, dw, dh) = self.modal_rect();
        let fx = dx + PAD;
        let fw = dw - 2 * PAD;
        let btn_y = dy + dh - PAD - 28;
        let buttons = [("dlg:cancel", (dx + dw - PAD - 80 - 8 - 88, btn_y, 80, 28)), ("dlg:ok", (dx + dw - PAD - 88, btn_y, 88, 28))];
        match self.modal() {
            Modal::Range => vec![("dlg:from", (fx, dy + 78, fw, 28)), ("dlg:to", (fx, dy + 132, fw, 28)), buttons[0], buttons[1]],
            Modal::Export => vec![("dlg:name", (fx, dy + 78, fw, 28)), ("dlg:fmt:0", (fx, dy + 132, fw, 28)), ("dlg:fmt:1", (fx, dy + 160, fw, 28)), buttons[0], buttons[1]],
            Modal::None => vec![],
        }
    }

    pub fn open_range_dialog(&mut self) {
        self.model.custom_range.open_dialog();
        self.modal_focus = 0;
        self.modal_error = None;
        self.overflow_open = false;
    }

    pub fn open_export_dialog(&mut self) {
        if self.model.view().is_empty() {
            return;
        }
        self.model.export_dialog.open_dialog();
        self.model.export_dialog.directory = self.export_dir.clone();
        self.model.export_dialog.set_format(ExportDialogFormat::Text);
        self.modal_focus = 0;
        self.modal_error = None;
        self.overflow_open = false;
    }

    fn close_modal(&mut self) {
        self.model.custom_range.cancel();
        self.model.export_dialog.cancel();
        self.modal_error = None;
        self.hits.clear();
    }

    /// Apply or Save.
    fn modal_confirm(&mut self) {
        match self.modal() {
            Modal::Range => match self.model.apply_custom_range() {
                Ok(()) => {
                    self.modal_error = None;
                    self.pane_since = None;
                }
                Err(e) => self.modal_error = Some(e),
            },
            Modal::Export => {
                let name = self.model.export_dialog.filename.trim().to_string();
                if name.is_empty() || name.contains('/') || name == "." || name == ".." {
                    self.modal_error = Some("Enter a file name without slashes".into());
                    return;
                }
                self.model.export_dialog.filename = name;
                let format = if self.model.export_dialog.format == ExportDialogFormat::Json { ExportFormat::Json } else { ExportFormat::Text };
                if let Some(path) = self.model.export_dialog.confirm() {
                    if let Err(e) = self.model.export_as(&path, format) {
                        self.model.export_dialog.open = true;
                        self.modal_error = Some(e);
                        return;
                    }
                    self.modal_error = None;
                }
            }
            Modal::None => {}
        }
    }

    /// A click on, or the activation of, a dialog control.
    pub fn modal_act(&mut self, id: &str) -> bool {
        match id {
            "dlg:cancel" => self.close_modal(),
            "dlg:ok" => self.modal_confirm(),
            "dlg:from" => self.modal_focus = 0,
            "dlg:to" => self.modal_focus = 1,
            "dlg:name" => self.modal_focus = 0,
            "dlg:fmt:0" => {
                self.modal_focus = 1;
                self.model.export_dialog.set_format(ExportDialogFormat::Text);
            }
            "dlg:fmt:1" => {
                self.modal_focus = 2;
                self.model.export_dialog.set_format(ExportDialogFormat::Json);
            }
            _ => return false,
        }
        true
    }

    /// A key while a dialog is open (it uses every key).
    pub fn modal_key(&mut self, code: u32, shift: bool) -> bool {
        let m = self.modal();
        let n = stops(m);
        self.kbd = true;
        match code {
            KEY_ESC => self.close_modal(),
            KEY_TAB => self.modal_focus = (self.modal_focus + if shift { n - 1 } else { 1 }) % n,
            KEY_ENTER => match (m, self.modal_focus) {
                (Modal::Range, 2) | (Modal::Export, 3) => self.close_modal(),
                _ => self.modal_confirm(),
            },
            KEY_SPACE if m == Modal::Export && (1..=2).contains(&self.modal_focus) => {
                self.model.export_dialog.set_format(if self.modal_focus == 1 { ExportDialogFormat::Text } else { ExportDialogFormat::Json });
            }
            KEY_SPACE if (m == Modal::Range && self.modal_focus == 2) || (m == Modal::Export && self.modal_focus == 3) => self.close_modal(),
            KEY_SPACE if (m == Modal::Range && self.modal_focus == 3) || (m == Modal::Export && self.modal_focus == 4) => self.modal_confirm(),
            KEY_BACKSPACE => {
                if let Some(f) = self.modal_field() {
                    f.pop();
                    self.modal_error = None;
                }
            }
            _ => {}
        }
        true
    }

    /// The text of the focused field, when a field has the focus.
    fn modal_field(&mut self) -> Option<&mut String> {
        match (self.modal(), self.modal_focus) {
            (Modal::Range, 0) => Some(&mut self.model.custom_range.start_date),
            (Modal::Range, 1) => Some(&mut self.model.custom_range.end_date),
            (Modal::Export, 0) => Some(&mut self.model.export_dialog.filename),
            _ => None,
        }
    }

    /// Typed text goes to the focused field (the dates take digits and "-" only).
    pub fn modal_text(&mut self, s: &str) {
        let range = self.modal() == Modal::Range;
        if let Some(f) = self.modal_field() {
            let clean: String = s.chars().filter(|c| !c.is_control() && (!range || c.is_ascii_digit() || *c == '-')).collect();
            if !clean.is_empty() {
                f.push_str(&clean);
                if f.len() > 255 {
                    f.truncate(255);
                }
                self.modal_error = None;
            }
        }
    }

    /// Paint the open dialog over the window. Replaces the window's hit list with the dialog's.
    pub fn draw_modal(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        let m = self.modal();
        if m == Modal::None {
            return;
        }
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        let surface = tok(theme, "surface");
        let (primary, muted, danger) = (tok(theme, "text_primary"), tok(theme, "text_muted"), tok(theme, "danger"));
        buf.fill_rect_alpha(0, 0, w as u32, h as u32, surface, ((if theme.dark { 0.6f32 } else { 0.5 }) * 255.0) as u8);
        self.hits.clear();
        let (dx, dy, dw, dh) = self.modal_rect();
        sankasi_toolkit::elevation::shadow(buf, theme, 4, dx, dy, dw, dh, RADIUS, 1.0);
        rrect(buf, (dx, dy, dw, dh), RADIUS, surface);
        let title = if m == Modal::Range { "Custom date range" } else { "Export logs" };
        text_row(buf, &mut fonts.headline, dx + PAD, dy + PAD, 24, title, primary);
        let controls = self.modal_controls();
        let rect_of = |id: &str| controls.iter().find(|c| c.0 == id).map(|c| c.1).unwrap();
        match m {
            Modal::Range => {
                text_row(buf, &mut fonts.caption, dx + PAD, dy + 60, 16, "From (YYYY-MM-DD)", muted);
                text_row(buf, &mut fonts.caption, dx + PAD, dy + 114, 16, "To (YYYY-MM-DD)", muted);
                field(buf, theme, fonts, rect_of("dlg:from"), &self.model.custom_range.start_date, "2026-11-01", 10.0, self.modal_focus == 0);
                field(buf, theme, fonts, rect_of("dlg:to"), &self.model.custom_range.end_date, "2026-11-30", 10.0, self.modal_focus == 1);
                text_row(buf, &mut fonts.caption, dx + PAD, dy + 168, 18, "Both days are included (UTC).", muted);
            }
            _ => {
                text_row(buf, &mut fonts.caption, dx + PAD, dy + 60, 16, "File name", muted);
                text_row(buf, &mut fonts.caption, dx + PAD, dy + 114, 16, "Format", muted);
                field(buf, theme, fonts, rect_of("dlg:name"), &self.model.export_dialog.filename, "logs.txt", 10.0, self.modal_focus == 0);
                for (i, fmt) in [ExportDialogFormat::Text, ExportDialogFormat::Json].iter().enumerate() {
                    let r = rect_of(&format!("dlg:fmt:{i}"));
                    radio(buf, theme, r.0 + 10, r.1 + r.3 / 2, self.model.export_dialog.format == *fmt);
                    text_row(buf, &mut fonts.body, r.0 + 28, r.1, r.3, fmt.label(), primary);
                }
                let dir = self.model.export_dialog.directory.display().to_string();
                let shown = sankasi_appui::fit(&fonts.caption, &format!("Saved in {dir}"), dw - 2 * PAD);
                text_row(buf, &mut fonts.caption, dx + PAD, dy + 196, 18, &shown, muted);
            }
        }
        if let Some(e) = &self.modal_error {
            let shown = sankasi_appui::fit(&fonts.caption, e, dw - 2 * PAD);
            let y = if m == Modal::Range { dy + 168 } else { dy + 196 };
            fill_clear(buf, (dx + PAD, y, dw - 2 * PAD, 18), surface);
            text_row(buf, &mut fonts.caption, dx + PAD, y, 18, &shown, danger);
        }
        let cancel = rect_of("dlg:cancel");
        let ok = rect_of("dlg:ok");
        let hov = |id: &str| self.hover.as_deref() == Some(id);
        button(buf, theme, fonts, cancel, "Cancel", Kind::Ghost, 10.0, hov("dlg:cancel"));
        button(buf, theme, fonts, ok, match m { Modal::Range => "Apply", _ => "Save" }, Kind::Primary, 10.0, hov("dlg:ok"));
        for (id, r) in &controls {
            self.hits.add(*r, *id);
        }
        // the keyboard ring on the focused control (the two-colour pair)
        if self.kbd {
            let ids: Vec<&str> = match m {
                Modal::Range => vec!["dlg:from", "dlg:to", "dlg:cancel", "dlg:ok"],
                _ => vec!["dlg:name", "dlg:fmt:0", "dlg:fmt:1", "dlg:cancel", "dlg:ok"],
            };
            let r = rect_of(ids[self.modal_focus.min(ids.len() - 1)]);
            draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 10.0, theme);
        }
    }
}

fn fill_clear(buf: &mut Renderer, r: Rect, c: [u8; 3]) {
    sankasi_appui::fill(buf, r, c);
}
