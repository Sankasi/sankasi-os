//! The dialog's controls with their rectangles, roles and accessible names (docs/design/print-dialog.md), in logical pixels from the
//! dialog's top-left corner. `paint` draws exactly these; the tests read them.
use crate::view::{DialogView, Focus, MarginPreset, Screen};
use sankasi_print::dialog::PrinterStatus;

pub const WIDTH: i32 = 560;
pub const MIN_H: i32 = 480;
pub const MAX_H: i32 = 640;
pub const PAD: i32 = 20;
pub const HEADER_H: i32 = 44;
pub const ROW_H: i32 = 44;
pub const FOOTER_H: i32 = 52;
pub const CONTROL_ROW_H: i32 = 36;

pub type Rect = (i32, i32, i32, i32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Title,
    Button,
    /// A printer row (radio): index into the model's printers.
    Printer(usize),
    Stepper,
    Combo,
    Segment,
    Field,
    Preview,
    Icon(&'static str),
    Text,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub kind: Kind,
    pub focus: Option<Focus>,
    /// Accessible role (the spec's ARIA roles).
    pub role: &'static str,
    /// Accessible name, or the text drawn.
    pub label: String,
    pub rect: Rect,
    pub enabled: bool,
    pub checked: Option<bool>,
}

fn item(kind: Kind, focus: Option<Focus>, role: &'static str, label: &str, rect: Rect, enabled: bool) -> Item {
    Item { kind, focus, role, label: label.into(), rect, enabled, checked: None }
}

pub struct Frame {
    pub w: i32,
    pub h: i32,
    pub items: Vec<Item>,
}

impl Frame {
    pub fn find(&self, focus: Focus) -> Option<&Item> {
        self.items.iter().find(|i| i.focus == Some(focus))
    }
    pub fn texts(&self) -> Vec<&str> {
        self.items.iter().filter(|i| matches!(i.kind, Kind::Text | Kind::Title)).map(|i| i.label.as_str()).collect()
    }
}

fn status_word(s: PrinterStatus) -> &'static str {
    match s {
        PrinterStatus::Idle => "idle",
        PrinterStatus::Processing => "printing",
        PrinterStatus::Stopped => "stopped",
    }
}

/// The status icon of a row (spec 3.3).
pub fn status_icon(s: PrinterStatus) -> &'static str {
    match s {
        PrinterStatus::Idle => "printer-idle",
        PrinterStatus::Processing => "printer-active",
        PrinterStatus::Stopped => "printer-stopped",
    }
}

pub fn layout(v: &DialogView) -> Frame {
    let mut items = vec![];
    let screen = v.screen();
    let n = v.model.printers.len() as i32;
    let list_h = (n * ROW_H).clamp(88, 220);
    // BL2997: margins row adds one CONTROL_ROW_H + 8; custom spinners add another when active.
            let extra_rows = if v.margin_preset == MarginPreset::Custom { 2 } else { 1 };
            let normal_h = HEADER_H + list_h + 12 + (4 + extra_rows) * CONTROL_ROW_H + (3 + extra_rows) * 8 + 12 + FOOTER_H;
    let h = if screen == Screen::Normal { normal_h.clamp(MIN_H, MAX_H) } else { MIN_H };
    let inner = WIDTH - 2 * PAD;

    // header
    items.push(item(Kind::Title, None, "heading", "Print", (PAD, 10, 200, 24), true));
    items.push(item(Kind::Button, Some(Focus::Close), "button", "Close", (WIDTH - PAD - 28 + 4, 8, 28, 28), true));

    // footer
    let fy = h - FOOTER_H + 10;
    let print_w = 100;
    let cancel_w = 80;
    let px = WIDTH - PAD - print_w;
    let cx = px - 8 - cancel_w;
    items.push(item(Kind::Button, Some(Focus::Cancel), "button", "Cancel", (cx, fy, cancel_w, 32), true));
    items.push(item(Kind::Button, Some(Focus::Print), "button", "Print", (px, fy, print_w, 32), v.print_enabled()));

    match screen {
        Screen::Normal => {
            // printer list
            let mut y = HEADER_H;
            for (i, p) in v.model.printers.iter().enumerate() {
                let row_y = y + i as i32 * ROW_H;
                if row_y + ROW_H > HEADER_H + list_h {
                    break;
                }
                let name = format!("{}, {}, {}", p.name, p.location, status_word(p.status));
                let mut it = item(Kind::Printer(i), None, "radio", &name, (PAD, row_y, inner, ROW_H), v.selectable(i));
                it.checked = Some(v.model.selected == Some(i));
                items.push(it);
                items.push(item(Kind::Icon(status_icon(p.status)), None, "img", status_word(p.status), (PAD + 12, row_y + 14, 16, 16), true));
            }
            // BL2999: inline offline warning below printer list when selected printer is stopped.
            if v.selected_printer_offline() {
                let wy = HEADER_H + list_h + 2;
                items.push(item(Kind::Icon("printer-stopped"), None, "img", "warning", (PAD + 4, wy + 2, crate::view::OFFLINE_WARNING_ICON_SIZE, crate::view::OFFLINE_WARNING_ICON_SIZE), true));
                items.push(item(Kind::Text, None, "text", "Printer offline", (PAD + 4 + crate::view::OFFLINE_WARNING_ICON_SIZE + 6, wy + 3, 120, 18), true));
                items.push(item(Kind::Button, Some(Focus::Retry), "button", "Retry", (PAD + 4 + crate::view::OFFLINE_WARNING_ICON_SIZE + 6 + 124, wy, 60, 24), true));
            }
            // settings grid
            let sy = HEADER_H + list_h + 12;
            let on = v.settings_enabled();
            let lx = PAD;
            let cx = PAD + 100 + 12;
            // BL2997: margins row added after page range; custom spinners appear below when Custom is selected.
            let rows = ["Copies", "Paper size", "Orientation", "Page range", "Margins"];
            for (r, label) in rows.iter().enumerate() {
                let ry = sy + r as i32 * (CONTROL_ROW_H + 8);
                items.push(item(Kind::Text, None, "label", label, (lx, ry + 9, 100, 18), on));
                match r {
                    0 => {
                        items.push(item(Kind::Stepper, Some(Focus::CopiesMinus), "button", "Decrease copies", (cx, ry + 4, 28, 28), on));
                        let mut f = item(Kind::Field, Some(Focus::CopiesField), "spinbutton", "Copies", (cx + 32, ry + 4, 48, 28), on);
                        f.label = format!("Copies: {}", v.copies);
                        items.push(f);
                        items.push(item(Kind::Stepper, Some(Focus::CopiesPlus), "button", "Increase copies", (cx + 84, ry + 4, 28, 28), on));
                    }
                    1 => items.push(item(Kind::Combo, Some(Focus::Paper), "combobox", &format!("Paper size: {}", v.paper), (cx, ry + 4, 160, 28), on)),
                    2 => {
                        let mut a = item(Kind::Segment, Some(Focus::Portrait), "radio", "Portrait", (cx, ry + 4, 80, 28), on);
                        a.checked = Some(v.orientation == sankasi_print::ppd::PORTRAIT);
                        let mut b = item(Kind::Segment, Some(Focus::Landscape), "radio", "Landscape", (cx + 80, ry + 4, 80, 28), on);
                        b.checked = Some(v.orientation != sankasi_print::ppd::PORTRAIT);
                        items.push(a);
                        items.push(b);
                    }
                    3 => {
                        let mut a = item(Kind::Segment, Some(Focus::RangeAll), "radio", "All", (cx, ry + 4, 80, 28), on);
                        a.checked = Some(v.range_all);
                        let mut b = item(Kind::Segment, Some(Focus::RangeRange), "radio", "Range", (cx + 80, ry + 4, 80, 28), on);
                        b.checked = Some(!v.range_all);
                        items.push(a);
                        items.push(b);
                        if !v.range_all {
                            items.push(item(Kind::Field, Some(Focus::RangeField), "textbox", "Page range values", (cx + 168, ry + 4, 120, 28), on));
                        }
                    }
                    // BL2997: margins preset segment buttons.
                    4 => {
                        let presets = [
                            (Focus::MarginNormal, MarginPreset::Normal),
                            (Focus::MarginNarrow, MarginPreset::Narrow),
                            (Focus::MarginWide, MarginPreset::Wide),
                            (Focus::MarginCustom, MarginPreset::Custom),
                        ];
                        let seg_w = 60;
                        for (si, (focus, preset)) in presets.iter().enumerate() {
                            let mut s = item(Kind::Segment, Some(*focus), "radio", preset.label(), (cx + si as i32 * seg_w, ry + 4, seg_w, 28), on);
                            s.checked = Some(v.margin_preset == *preset);
                            items.push(s);
                        }
                    }
                    _ => {}
                }
            }
            // BL2997: custom margin spinners (top/bottom/left/right) appear below the margins row when Custom is selected.
            if v.margin_preset == MarginPreset::Custom && on {
                let mry = sy + 5 * (CONTROL_ROW_H + 8);
                let labels = ["Top", "Bottom", "Left", "Right"];
                let focuses = [Focus::MarginTop, Focus::MarginBottom, Focus::MarginLeft, Focus::MarginRight];
                let sw = 60;
                for (mi, (lbl, foc)) in labels.iter().zip(focuses.iter()).enumerate() {
                    let mx = cx + mi as i32 * (sw + 8);
                    items.push(item(Kind::Text, None, "label", lbl, (mx, mry + 9, sw, 18), on));
                    let mut f = item(Kind::Field, Some(*foc), "spinbutton", &format!("{}: {} mm", lbl, v.custom_margins[mi]), (mx, mry + 22, sw, 28), on);
                    f.label = format!("{} mm", v.custom_margins[mi]);
                    items.push(f);
                }
            }
            // BL2996 on print-dialog.md 5: the preview is a 120 x 160 thumbnail at the right of the settings column, vertically centred against
            // the four control rows (copies, paper, orientation, page range), clear of the margins row and the footer. Its page arrows sit
            // under it, side by side, and the "Page X of Y" indicator centred below them.
            if on {
                let pv_x = WIDTH - PAD - crate::view::PREVIEW_W;
                let rows_h = 4 * (CONTROL_ROW_H + 8) - 8;
                let pv_y = sy + (rows_h - crate::view::PREVIEW_H) / 2;
                let orient = if v.orientation == sankasi_print::ppd::PORTRAIT { "portrait" } else { "landscape" };
                items.push(item(Kind::Preview, None, "img", &format!("Print preview: {} {}, page {} of {}", v.paper, orient, v.preview_page + 1, v.preview_total_pages), (pv_x, pv_y, crate::view::PREVIEW_W, crate::view::PREVIEW_H), true));
                let nav_y = pv_y + crate::view::PREVIEW_H + 4;
                let (btn_w, gap) = (28, 4);
                let nav_x = pv_x + (crate::view::PREVIEW_W - (2 * btn_w + gap)) / 2;
                items.push(item(Kind::Button, Some(Focus::PreviewPrev), "button", "\u{25c0}", (nav_x, nav_y, btn_w, 28), v.preview_page > 0));
                items.push(item(Kind::Button, Some(Focus::PreviewNext), "button", "\u{25b6}", (nav_x + btn_w + gap, nav_y, btn_w, 28), v.preview_page + 1 < v.preview_total_pages));
                items.push(item(Kind::Text, None, "text", &v.preview_indicator(), (pv_x, nav_y + 32, crate::view::PREVIEW_W, 18), true));
            }
        }
        Screen::Empty => {
            // BL2999: empty state with the heading of print-dialog.md 7.1 ("No printers added") + "Add Printer" button.
            let top = HEADER_H;
            let area = h - FOOTER_H - top;
            let stack = 48 + 16 + 24 + 8 + 18 + 20 + 32;
            let y0 = top + (area - stack) / 2;
            items.push(item(Kind::Icon("printer-add"), None, "img", "printer", ((WIDTH - 48) / 2, y0, 48, 48), true));
            items.push(item(Kind::Text, None, "heading", "No printers added", (PAD, y0 + 64, inner, 24), true));
            items.push(item(Kind::Text, None, "text", "Add a printer to start printing.", (PAD, y0 + 96, inner, 18), true));
            items.push(item(Kind::Button, Some(Focus::AddPrinter), "button", "Add Printer", ((WIDTH - 120) / 2, y0 + 134, 120, 32), true));
        }
        Screen::Unavailable => {
            let top = HEADER_H;
            let area = h - FOOTER_H - top;
            let stack = 48 + 16 + 24 + 8 + 36 + 20 + 32;
            let y0 = top + (area - stack) / 2;
            items.push(item(Kind::Icon("service-unavailable"), None, "img", "print service unavailable", ((WIDTH - 48) / 2, y0, 48, 48), true));
            items.push(item(Kind::Text, None, "heading", "Print service unavailable", (PAD, y0 + 64, inner, 24), true));
            items.push(item(Kind::Text, None, "text", "Could not reach the print service. Check that CUPS is running and try again.", (PAD, y0 + 96, inner, 36), true));
            let label = if v.retrying { "Connecting\u{2026}" } else { "Retry" };
            items.push(item(Kind::Button, Some(Focus::Retry), "button", label, ((WIDTH - 100) / 2, y0 + 152, 100, 32), true));
        }
    }
    Frame { w: WIDTH, h, items }
}
