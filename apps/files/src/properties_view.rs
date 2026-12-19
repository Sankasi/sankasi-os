//! BL2633 (docs/design/files-ql-trash-props-archive.md section 3): the Properties dialog: 400 x 480, radius xl, elevation e4, an opaque
//! `surface`, 20 px padding. A tab bar (General, Open With; Advanced joins them when it is switched on), then the General tab: the Name
//! field, Kind, Size (a spinner while a folder is measured), Location (cut at its start, mono), the symlink target (a link), Created,
//! Modified and Accessed as ISO 8601 (mono), the data-classification and volume lines, and the 3 x 3 permission grid. The Open With tab
//! lists the apps with a Default badge, a Set Default button and "Choose another app...". All geometry lives here so the painter, the
//! screen-reader tree and the tests share it.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::controls::{self, Act};
use crate::dialogs::{PermBit, PermScope, Properties, PropertiesTab};
use sankasi_toolkit::controls::{aa_round_rect, aa_round_rect_a};
use sankasi_toolkit::icons::{blit_icon, IconCache};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

pub const W: i32 = 400;
pub const H: i32 = 480;
pub const PAD: i32 = 20;
pub const RADIUS: f32 = 20.0;
pub const TAB_H: i32 = 32;
pub const LABEL_W: i32 = 100;
pub const NAME_H: i32 = 28;
/// A text row is 18 px and the gap to the next 8 px.
pub const ROW_H: i32 = 18;
pub const ROW_GAP: i32 = 8;
pub const APP_ROW_H: i32 = 36;
/// BL3085: checkbox hit target matches the 20×20 px checkbox size.
pub const BOX: i32 = 20;
pub const BUTTON_H: i32 = 28;

/// The labels of the rows the spec lists, in order (the extras follow them).
/// BL10064: the row is labelled "Link target" (the row text of BL10064), with 13 pt selectable text and 12 px
/// padding around its value column.
pub const SPEC_ROWS: [&str; 8] = ["Name", "Kind", "Size", "Location", "Link target", "Created", "Modified", "Accessed"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    NameField,
    Plain,
    Mono,
    Link,
    Size,
    /// BL10064: the Link target's stored text: 13 pt, selectable, with an Open Original action when the target exists.
    Target,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub kind: RowKind,
}

/// The dialog's top-left corner in a `w` x `h` window.
pub fn origin(w: u32, h: u32) -> (i32, i32) {
    (((w as i32 - W) / 2).max(0), ((h as i32 - H) / 2).max(0))
}

fn kind_of(p: &Properties) -> String {
    if p.link_target.is_some() {
        "Symbolic Link".into()
    } else if p.multi_count > 1 {
        format!("{} items", p.multi_count)
    } else if p.is_dir {
        "Folder".into()
    } else {
        crate::view::mime_to_label(&p.mime)
    }
}

/// The rows of the General tab, in drawing order: the spec's, then the extras the dialog already had (classification, volume, warnings)
/// that still fit.
pub fn rows(p: &Properties) -> Vec<Row> {
    let (created, modified, accessed) = p.timestamps_iso();
    let loc = p.path.parent().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let size = if p.is_dir && !p.size_known && p.size_progress.is_none() { "-".to_string() } else { p.size_label() };
    let mut out = vec![
        Row { label: "Name".into(), value: p.name_edit.clone(), kind: RowKind::NameField },
        Row { label: "Kind".into(), value: kind_of(p), kind: RowKind::Plain },
        Row { label: "Size".into(), value: size, kind: RowKind::Size },
        Row { label: "Location".into(), value: loc, kind: RowKind::Mono },
    ];
    if let Some(t) = &p.link_target {
        out.push(Row { label: "Link target".into(), value: t.to_string_lossy().into_owned(), kind: RowKind::Target });
    }
    for (l, v) in [("Created", created), ("Modified", modified), ("Accessed", accessed)] {
        if !v.is_empty() {
            out.push(Row { label: l.into(), value: v, kind: RowKind::Mono });
        }
    }
    // what the dialog showed before and still shows when there is room: classification, volume and warning lines
    const OLD: [&str; 8] = ["TYPE", "SIZE", "PERMISSIONS", "LOCATION", "CREATED", "MODIFIED", "ACCESSED", "CONTENTS"];
    let mut extras: Vec<(u8, Row)> = crate::view::properties_general_fields(p)
        .into_iter()
        .filter(|(l, _)| !OLD.contains(l))
        .map(|(l, v)| (match l { "CLASSIFICATION" => 0, "NOTICE" | "DETECTED" | "WARNING" => 1, _ => 2 }, Row { label: title_case(l), value: v, kind: RowKind::Plain }))
        .collect();
    extras.sort_by_key(|(rank, _)| *rank); // stable: the classification line, then the warnings, then the volume lines, as space allows
    out.extend(extras.into_iter().map(|(_, r)| r));
    out
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
        None => String::new(),
    }
}

/// Where everything sits, in window coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub dialog: (i32, i32, i32, i32),
    pub tabs: Vec<(PropertiesTab, (i32, i32, i32, i32))>,
    pub content_y: i32,
    /// (label x, value x, value width)
    pub columns: (i32, i32, i32),
    /// the y of each row of `rows` (its label baseline row); rows that do not fit are None
    pub row_y: Vec<Option<i32>>,
    pub name_field: (i32, i32, i32, i32),
    pub perm_head_y: i32,
    pub perm_cols: [i32; 3],
    pub perm_row_y: [i32; 3],
    pub close: (i32, i32, i32, i32),
}

pub fn tab_list() -> Vec<(&'static str, PropertiesTab)> {
    let mut t = vec![("General", PropertiesTab::General), ("Open With", PropertiesTab::OpenWith)];
    if crate::advanced::enabled() {
        t.push(("Advanced", PropertiesTab::Advanced));
    }
    t
}

pub fn layout(p: &Properties, w: u32, h: u32, font: &mut FontCache) -> Layout {
    let (dx, dy) = origin(w, h);
    let x0 = dx + PAD;
    let mut tabs = Vec::new();
    let mut tx = x0;
    let head = FontCache::for_role(sankasi_toolkit::typography::Role::Headline);
    for (label, tab) in tab_list() {
        let tw = head.measure(label).ceil() as i32 + 24;
        tabs.push((tab, (tx, dy + PAD, tw, TAB_H)));
        tx += tw;
    }
    let content_y = dy + PAD + TAB_H + 12;
    let columns = (x0, x0 + LABEL_W + 12, W - 2 * PAD - LABEL_W - 12);
    // the permission block needs: 12 + overline 14 + 4 + header 18 + 3 rows of 24, above the footer
    let footer_y = dy + H - PAD - BUTTON_H;
    let perm_block = 12 + 14 + 4 + 18 + 3 * 24;
    let limit = footer_y - 8 - perm_block;
    let all = rows(p);
    let mut y = content_y;
    let mut row_y = Vec::new();
    for r in &all {
        let rh = if r.kind == RowKind::NameField { NAME_H } else { ROW_H };
        if y + rh <= limit {
            row_y.push(Some(y));
            y += rh + ROW_GAP;
        } else {
            row_y.push(None);
        }
    }
    let _ = font;
    let name_y = row_y.first().copied().flatten().unwrap_or(content_y);
    let perm_head_y = y + 4;
    let c0 = columns.1;
    Layout {
        dialog: (dx, dy, W, H),
        tabs,
        content_y,
        columns,
        row_y,
        name_field: (columns.1, name_y, columns.2, NAME_H),
        perm_head_y,
        perm_cols: [c0, c0 + 80, c0 + 160],
        perm_row_y: [perm_head_y + 14 + 4 + 18, perm_head_y + 14 + 4 + 18 + 24, perm_head_y + 14 + 4 + 18 + 48],
        close: (dx + W - PAD - 72, footer_y, 72, BUTTON_H),
    }
}

/// BL2633: the full path for the tooltip when the pointer rests on the Location row (window coordinates); None elsewhere or on another tab.
pub fn tooltip_at(p: &Properties, w: u32, h: u32, pointer: (i32, i32)) -> Option<String> {
    if !matches!(p.active_tab, PropertiesTab::General | PropertiesTab::Permissions) {
        return None;
    }
    let lay = layout(p, w, h, &mut FontCache::new(13.0));
    let (_, vx, vw) = lay.columns;
    let all = rows(p);
    let i = all.iter().position(|r| r.label == "Location")?;
    let y = lay.row_y.get(i).copied().flatten()?;
    contains((vx, y - 2, vw, ROW_H + 4), pointer).then(|| all[i].value.clone())
}

/// The Open With list's rows: (rect, app index) for the apps that fit.
pub fn app_rows(p: &Properties, w: u32, h: u32) -> Vec<((i32, i32, i32, i32), usize)> {
    let (dx, dy) = origin(w, h);
    let y0 = dy + PAD + TAB_H + 12;
    let max = ((set_default_rect(w, h).1 - 12 - y0) / APP_ROW_H).max(0) as usize;
    (0..p.apps.len().min(max)).map(|i| ((dx + PAD, y0 + i as i32 * APP_ROW_H, W - 2 * PAD, APP_ROW_H), i)).collect()
}

pub fn set_default_rect(w: u32, h: u32) -> (i32, i32, i32, i32) {
    let (dx, dy) = origin(w, h);
    (dx + W - PAD - 112, dy + H - PAD - BUTTON_H - 8 - 20 - 8 - BUTTON_H, 112, BUTTON_H)
}

pub fn choose_link_rect(w: u32, h: u32) -> (i32, i32, i32, i32) {
    let (dx, dy) = origin(w, h);
    (dx + PAD, dy + H - PAD - BUTTON_H - 8 - 20, 200, 20)
}

fn ink(theme: &Theme, name: &str) -> [u8; 3] {
    theme.token(name).unwrap_or(match name {
        "text_secondary" | "text_muted" => theme.token("mut").unwrap_or(theme.mut_),
        "text_action" => theme.token("accent").unwrap_or(theme.accent),
        _ => theme.fg,
    })
}

fn text_at(buf: &mut Renderer, font: &mut FontCache, s: &str, x: i32, y: i32, h: i32, c: [u8; 3]) {
    let base = sankasi_toolkit::text::baseline_for_row(font, y, h as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, base, s, c);
}

/// A value on a text row: its top is the row's top, so a screen reader's bounds and the pixels agree.
fn text_top(buf: &mut Renderer, font: &mut FontCache, s: &str, x: i32, y: i32, c: [u8; 3]) {
    let base = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, base, s, c);
}

/// BL10064: the Link target row's padding around its 13 pt text (12 px on each side of the value column).
pub const LINK_PAD: i32 = 12;

/// BL10064: the Link target text's selection as an ordered (start, end) range of characters.
pub fn link_selection(p: &Properties) -> (usize, usize) {
    let n = p.link_target.as_ref().map(|t| t.to_string_lossy().chars().count()).unwrap_or(0);
    let (a, c) = (p.link_sel.0.min(n), p.link_sel.1.min(n));
    (a.min(c), a.max(c))
}

/// BL10064: the Link target text's caret position.
pub fn link_caret(p: &Properties) -> usize {
    p.link_target.as_ref().map(|t| t.to_string_lossy().chars().count()).unwrap_or(0).min(p.link_sel.1)
}

fn contains(r: (i32, i32, i32, i32), p: (i32, i32)) -> bool {
    p.0 >= r.0 && p.0 < r.0 + r.2 && p.1 >= r.1 && p.1 < r.1 + r.3
}

thread_local! {
    static ICONS: std::cell::RefCell<IconCache> = std::cell::RefCell::new(IconCache::new());
}

fn spinner_angle() -> f32 {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    (ms % 900) as f32 * 0.4
}

#[allow(clippy::too_many_arguments)]
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, p: &Properties, w: u32, h: u32, pointer: (i32, i32)) {
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let divider = theme.token("divider").unwrap_or(border);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let primary = ink(theme, "text_primary");
    let secondary = ink(theme, "text_secondary");
    let muted = ink(theme, "text_muted");
    let action = ink(theme, "text_action");
    let l = layout(p, w, h, font);
    let (dx, dy, dw, dh) = l.dialog;
    // the scrim, the dialog (opaque surface, radius xl, e4)
    buf.fill_rect_alpha(0, 0, w, h, surface, ((if theme.dark { 0.6f32 } else { 0.5 }) * 255.0) as u8);
    controls::clear();
    sankasi_toolkit::elevation::shadow(buf, theme, 4, dx, dy, dw, dh, RADIUS, 1.0);
    aa_round_rect_a(buf, dx as f32, dy as f32, dw as f32, dh as f32, RADIUS, surface, 1.0);
    // ---- tabs (the 1 px divider under the bar first: the active tab's 2 px accent sits over it)
    buf.fill_rect(dx + PAD, dy + PAD + TAB_H - 1, (dw - 2 * PAD) as u32, 1, divider);
    let mut head = FontCache::for_role(sankasi_toolkit::typography::Role::Headline);
    let selected = theme.token("selected").unwrap_or(theme.panel);
    let shown_tab = if p.active_tab == PropertiesTab::Permissions { PropertiesTab::General } else { p.active_tab };
    for (tab, (tx, ty, tw, th)) in &l.tabs {
        let active = *tab == shown_tab;
        if active {
            buf.fill_rect(*tx, *ty, *tw as u32, *th as u32, selected);
            buf.fill_rect(*tx, ty + th - 2, *tw as u32, 2, accent);
        }
        let label = tab_list().into_iter().find(|(_, t)| t == tab).map(|(s, _)| s).unwrap_or("");
        let lw = head.measure(label).ceil() as i32;
        text_at(buf, &mut head, label, tx + (tw - lw) / 2, *ty, *th - 2, if active { primary } else { secondary });
        controls::add(*tx, *ty, *tw as u32, *th as u32, Act::PropTab(*tab));
    }
    let bar_end = l.tabs.last().map(|(_, r)| r.0 + r.2).unwrap_or(dx + PAD);
    let _ = bar_end;
    match shown_tab {
        PropertiesTab::General => draw_general(buf, theme, font, p, &l, pointer),
        PropertiesTab::OpenWith => draw_open_with(buf, theme, font, p, w, h, pointer),
        PropertiesTab::Advanced => {
            let (x0, y0) = (l.columns.0, l.content_y);
            for (i, (k, v)) in crate::advanced::file_facts(&p.path).iter().enumerate() {
                let ry = y0 + i as i32 * 26;
                let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
                text_at(buf, &mut cap, k, x0, ry, ROW_H, muted);
                text_at(buf, font, &crate::view::fit_cell_text(font, v, 220), x0 + 120, ry, ROW_H, primary);
            }
            if let Some(dev) = crate::diskhealth::device_of_mount(&p.path) {
                if matches!(crate::diskhealth::status(&dev), crate::diskhealth::State::Done(crate::diskhealth::Reply::Denied | crate::diskhealth::Reply::Failed(_))) {
                    let by = y0 + 8 * 26 + 8;
                    text_at(buf, font, "Check again", x0, by, ROW_H, action);
                    controls::add(x0 - 6, by - 4, 110, 26, Act::DiskHealthRetry(dev));
                }
            }
        }
        PropertiesTab::Permissions => {}
    }
    // ---- footer: Close
    let (bx, by, bw, bh) = l.close;
    // BL5155: glass-style Close button on transparent properties panel
    let active = contains(l.close, pointer);
    sankasi_toolkit::controls::draw_glass_button_body(buf, theme, bx, by, bw, bh, active);
    let cw = head.measure("Close").ceil() as i32;
    text_at(buf, &mut head, "Close", bx + (bw - cw) / 2, by, bh, primary);
    controls::add(bx, by, bw as u32, bh as u32, Act::PropClose);
    let _ = border;
}

fn draw_general(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, p: &Properties, l: &Layout, pointer: (i32, i32)) {
    let border = theme.token("border").unwrap_or(theme.line);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let primary = ink(theme, "text_primary");
    let secondary = ink(theme, "text_secondary");
    let muted = ink(theme, "text_muted");
    let action = ink(theme, "text_action");
    let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    let mut mono = FontCache::for_role(sankasi_toolkit::typography::Role::Mono);
    let (lx, vx, vw) = l.columns;
    for (row, y) in rows(p).iter().zip(l.row_y.iter()) {
        let Some(y) = *y else { continue };
        let rh = if row.kind == RowKind::NameField { NAME_H } else { ROW_H };
        // the label: caption, muted, 100 px wide, right-aligned
        let lw = cap.measure(&row.label).ceil() as i32;
        text_at(buf, &mut cap, &row.label, lx + LABEL_W - lw, y, rh, muted);
        match row.kind {
            RowKind::NameField => {
                let (fx, fy, fw, fh) = l.name_field;
                let field_fill = theme.token("input").unwrap_or(theme.bg);
                aa_round_rect(buf, fx as f32, fy as f32, fw as f32, fh as f32, 10.0, if p.name_focus { accent } else { border });
                aa_round_rect(buf, fx as f32 + 1.0, fy as f32 + 1.0, fw as f32 - 2.0, fh as f32 - 2.0, 9.0, field_fill);
                if p.name_focus {
                    // the 2-colour focus ring
                    sankasi_toolkit::controls::draw_focus_ring_for(buf, theme, fx, fy, fw, fh, "field");
                }
                // the selected part, then the text
                let chars: Vec<char> = row.value.chars().collect();
                let (a, b) = p.name_selection();
                let caret = p.name_caret();
                let pre: String = chars[..a].iter().collect();
                let sel: String = chars[a..b].iter().collect();
                let px = fx + 10 + font.measure(&pre).ceil() as i32;
                if p.name_focus && b > a {
                    let sw = font.measure(&sel).ceil() as i32;
                    buf.fill_rect_alpha(px, fy + 5, sw as u32, (fh - 10) as u32, accent, 90);
                }
                let shown = crate::view::fit_cell_text(font, &row.value, fw - 20);
                text_at(buf, font, &shown, fx + 10, fy, fh, primary);
                if p.name_focus {
                    let before: String = chars[..caret].iter().collect();
                    let cx = fx + 10 + font.measure(&before).ceil() as i32;
                    buf.fill_rect(cx, fy + 6, 1, (fh - 12) as u32, primary);
                }
                if p.multi_count <= 1 {
                    controls::add(fx, fy, fw as u32, fh as u32, Act::PropName);
                }
                if let Some(e) = &p.name_error {
                    let ey = fy + fh + 1;
                    text_at(buf, &mut cap, e, fx, ey, 12, theme.token("danger").unwrap_or([220, 80, 80]));
                }
            }
            RowKind::Plain => {
                let shown = crate::view::fit_cell_text(font, &row.value, vw);
                text_top(buf, font, &shown, vx, y, secondary);
            }
            RowKind::Mono => {
                let shown = if row.label == "Location" {
                    crate::trash_view::start_ellipsis(&row.value, vw, &|s| mono.measure(s).ceil() as i32)
                } else {
                    row.value.clone()
                };
                text_top(buf, &mut mono, &shown, vx, y, primary);
            }
            RowKind::Link => {
                let shown = crate::trash_view::start_ellipsis(&row.value, vw, &|s| mono.measure(s).ceil() as i32);
                text_top(buf, &mut mono, &shown, vx, y, action);
                controls::add(vx - 2, y - 2, vw as u32, (rh + 4) as u32, Act::PropGoToLink);
            }
            RowKind::Target => {
                // BL10064: the stored target text in 13 pt (the Body role), selectable; 12 px of padding around it.
                // A broken or looping link says so in words and the glyph, next to the text it cannot resolve.
                let mut body = FontCache::for_role(sankasi_toolkit::typography::Role::Body);
                let tx = vx + LINK_PAD;
                let avail = vw.saturating_sub(2 * LINK_PAD);
                let chars: Vec<char> = row.value.chars().collect();
                let (a, b) = link_selection(p);
                let caret = link_caret(p);
                let pre: String = chars[..a].iter().collect();
                let sel: String = chars[a..b].iter().collect();
                let sel_px = tx + body.measure(&pre).ceil() as i32;
                if b > a {
                    let sw = body.measure(&sel).ceil() as i32;
                    buf.fill_rect_alpha(sel_px, y + 2, sw as u32, (rh - 4) as u32, accent, 90);
                }
                let shown = crate::trash_view::start_ellipsis(&row.value, avail, &|s| body.measure(s).ceil() as i32);
                text_top(buf, &mut body, &shown, tx, y, primary);
                let caret_pre: String = chars[..caret].iter().collect();
                let cx = tx + body.measure(&caret_pre).ceil() as i32;
                buf.fill_rect(cx, y + 3, 1, (rh - 6) as u32, primary);
                // the text is a selectable field: its hit selects and carries the caret
                controls::add(tx, y, avail as u32, rh as u32, Act::PropLinkTarget);
                // the status of the target, and Open Original when the target exists
                let (status, resolved) = match crate::links::link_info(&p.path) {
                    Some(li) if li.state == crate::links::LinkState::Ok => ("", li.resolved),
                    Some(_) => ("Unavailable", None),
                    None => ("", None),
                };
                let open = resolved.filter(|r| r.is_file() || r.is_dir());
                let mut rx = tx + avail;
                if !status.is_empty() {
                    let mut cap2 = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
                    let warn = format!("\u{26A0} {status}");
                    let sw = cap2.measure(&warn).ceil() as i32;
                    rx -= sw + 12;
                    text_at(buf, &mut cap2, &warn, rx, y, rh, theme.token("danger").unwrap_or(crate::links::BADGE_RGB));
                }
                if let Some(r) = open {
                    let mut cap2 = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
                    let ow = cap2.measure("Open Original").ceil() as i32;
                    rx -= ow + 12;
                    let hov = contains((rx - 4, y - 2, ow + 8, rh + 4), pointer);
                    if hov {
                        aa_round_rect(buf, (rx - 4) as f32, (y - 2) as f32, (ow + 8) as f32, (rh + 4) as f32, 6.0, theme.token("hover").unwrap_or(theme.hover));
                    }
                    text_at(buf, &mut cap2, "Open Original", rx, y, rh, action);
                    controls::add(rx - 4, y - 2, (ow + 8) as u32, (rh + 4) as u32, Act::PropOpenOriginal(r));
                }
            }
            RowKind::Size => {
                if p.is_dir && p.size_progress.is_some() {
                    // the spinner replaces the value while the folder is measured: 16 px, 2 px stroke, accent
                    sankasi_toolkit::controls::draw_arc_spinner(buf, (vx + 8) as f32, (y + rh / 2) as f32, 7.0, accent, spinner_angle());
                    text_at(buf, &mut cap, "Cancel", vx + 28, y, rh, action);
                    controls::add(vx + 22, y - 2, 56, (rh + 4) as u32, Act::PropCancelSize);
                } else {
                    let shown = crate::view::fit_cell_text(font, &row.value, vw - if p.is_dir && !p.size_known { 90 } else { 0 });
                    text_top(buf, font, &shown, vx, y, primary);
                    if p.is_dir && !p.size_known {
                        let bx = vx + font.measure(&shown).ceil() as i32 + 12;
                        if contains((bx - 4, y - 2, 80, rh + 4), pointer) {
                            aa_round_rect(buf, (bx - 4) as f32, (y - 2) as f32, 80.0, (rh + 4) as f32, 6.0, theme.token("hover").unwrap_or(theme.hover));
                        }
                        text_at(buf, &mut cap, "Calculate", bx, y, rh, action);
                        controls::add(bx - 4, y - 2, 80, (rh + 4) as u32, Act::PropCalcSize);
                    }
                }
            }
        }
        // the classification line keeps its Change action
        if row.label == "Classification" && p.multi_count <= 1 && crate::classification::may_change(&p.path) {
            let tw = cap.measure("Change").ceil() as i32;
            let tx = vx + vw - tw - 4;
            text_at(buf, &mut cap, "Change", tx, y, rh, action);
            controls::add(tx - 6, y - 4, tw as u32 + 12, 24, Act::ClassCycle(p.path.clone()));
        }
    }
    // ---- permissions: an overline, the Owner / Group / Others columns and the Read / Write / Execute rows
    let mut over = FontCache::for_role(sankasi_toolkit::typography::Role::Overline);
    text_at(buf, &mut over, "Permissions", lx, l.perm_head_y, 14, muted);
    let can = p.may_change_permissions() && p.multi_count <= 1;
    for (i, name) in ["Owner", "Group", "Others"].iter().enumerate() {
        let cw = cap.measure(name).ceil() as i32;
        text_at(buf, &mut cap, name, l.perm_cols[i] + BOX / 2 - cw / 2, l.perm_head_y + 14 + 4, 18, secondary);
    }
    let scopes = [PermScope::Owner, PermScope::Group, PermScope::Other];
    let bits = [(PermBit::Read, "Read"), (PermBit::Write, "Write"), (PermBit::Execute, "Execute")];
    for (bi, (bit, label)) in bits.iter().enumerate() {
        let ry = l.perm_row_y[bi];
        let lw = cap.measure(label).ceil() as i32;
        text_at(buf, &mut cap, label, lx + LABEL_W - lw, ry, BOX, secondary);
        for (si, scope) in scopes.iter().enumerate() {
            let cx = l.perm_cols[si];
            let checked = p.has_permission(*scope, *bit);
            sankasi_toolkit::controls::draw_checkbox(buf, theme, cx, ry, checked, false);
            if can {
                controls::add(cx - 4, ry - 4, (BOX + 8) as u32, (BOX + 8) as u32, Act::PropPerm(*scope, *bit));
            } else {
                // not the owner: the boxes stay, at 40 % opacity, and take no clicks
                let surface = theme.token("surface").unwrap_or(theme.panel);
                buf.fill_rect_alpha(cx - 1, ry - 1, (BOX + 2) as u32, (BOX + 2) as u32, surface, 153);
            }
        }
    }
    // BL3085: Advanced button opens the ACL editor with inherited/default entries.
    let adv_y = l.perm_row_y[2] + BOX + 12;
    let adv_label = "Advanced…";
    let mut btn_font = FontCache::for_role(sankasi_toolkit::typography::Role::Body);
    let adv_w = btn_font.measure(adv_label).ceil() as i32 + 24;
    let adv_x = lx + LABEL_W;
    let _accent = theme.token("accent").unwrap_or(theme.accent);
    let action = ink(theme, "text_action");
    aa_round_rect(buf, adv_x as f32, adv_y as f32, adv_w as f32, 28.0, 6.0, action);
    text_at(buf, &mut btn_font, adv_label, adv_x + 12, adv_y + 4, 20, [255, 255, 255]);
    if can {
        controls::add(adv_x, adv_y, adv_w as u32, 28, Act::PropAcl(p.path.clone()));
    }
    // BL3573: Change owner button — wired through polkit-authorised perms::chown.
    let co_y = adv_y + 36;
    let co_label = "Change owner\u{2026}";
    let co_w = btn_font.measure(co_label).ceil() as i32 + 24;
    let co_x = lx + LABEL_W;
    aa_round_rect(buf, co_x as f32, co_y as f32, co_w as f32, 28.0, 6.0, action);
    text_at(buf, &mut btn_font, co_label, co_x + 12, co_y + 4, 20, [255, 255, 255]);
    if can {
        controls::add(co_x, co_y, co_w as u32, 28, Act::PropChown(p.path.clone()));
    }
}

fn draw_open_with(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, p: &Properties, w: u32, h: u32, pointer: (i32, i32)) {
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let primary = ink(theme, "text_primary");
    let muted = ink(theme, "text_muted");
    let action = ink(theme, "text_action");
    let selected = theme.token("selected").unwrap_or(theme.panel);
    let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    let rows = app_rows(p, w, h);
    if p.apps.is_empty() {
        let (dx, dy) = origin(w, h);
        text_at(buf, font, if p.is_dir { "Folders open in Files." } else { "No applications are registered for this type." }, dx + PAD, dy + PAD + TAB_H + 12, ROW_H + 8, muted);
    }
    for (rect, i) in &rows {
        let app = &p.apps[*i];
        if *i == p.app_selected {
            aa_round_rect(buf, rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32, 8.0, selected);
        } else if contains(*rect, pointer) {
            aa_round_rect(buf, rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32, 8.0, theme.token("hover").unwrap_or(theme.hover));
        }
        let (ix, iy) = (rect.0 + 8, rect.1 + (APP_ROW_H - 24) / 2);
        let drew = ICONS.with(|c| {
            let mut c = c.borrow_mut();
            c.set_scale(buf.scale());
            c.get(&app.icon, 24, primary).map(|bmp| blit_icon(buf, &bmp, ix, iy)).is_some()
        });
        if !drew {
            aa_round_rect(buf, ix as f32, iy as f32, 24.0, 24.0, 6.0, theme.token("hover").unwrap_or(theme.hover));
        }
        text_at(buf, font, &crate::view::fit_cell_text(font, &app.name, rect.2 - 8 - 24 - 12 - 70), rect.0 + 8 + 24 + 12, rect.1, rect.3, primary);
        if p.default_app.as_deref() == Some(app.desktop_id.as_str()) {
            let tw = cap.measure("Default").ceil() as i32;
            text_at(buf, &mut cap, "Default", rect.0 + rect.2 - 8 - tw, rect.1, rect.3, accent);
        }
        controls::add(rect.0, rect.1, rect.2 as u32, rect.3 as u32, Act::PropApp(*i));
    }
    // Set Default: the primary button, disabled while the highlighted app already is the default
    let (bx, by, bw, bh) = set_default_rect(w, h);
    let disabled = p.apps.is_empty() || p.selected_is_default();
    // BL5155: glass-style Set Default button on transparent properties panel
    if disabled {
        sankasi_toolkit::controls::draw_button_disabled(buf, theme, bx, by, bw, bh);
    } else {
        // BL9045: Set Default is the primary button: the accent fill its white label is made for (BL5155's grey glass body left white on grey)
        sankasi_toolkit::controls::draw_button_primary(buf, theme, bx, by, bw, bh);
    }
    let mut head = FontCache::for_role(sankasi_toolkit::typography::Role::Headline);
    let lw = head.measure("Set Default").ceil() as i32;
    let fg = if disabled { muted } else { theme.token("accent_fg").unwrap_or([255, 255, 255]) };
    text_at(buf, &mut head, "Set Default", bx + (bw - lw) / 2, by, bh, fg);
    if !disabled {
        controls::add(bx, by, bw as u32, bh as u32, Act::PropSetDefault);
    }
    // Choose another app...
    let (cx, cy, cw, ch) = choose_link_rect(w, h);
    text_at(buf, font, "Choose another app\u{2026}", cx, cy, ch, action);
    controls::add(cx, cy, cw as u32, ch as u32, Act::PropChooseApp);
}
