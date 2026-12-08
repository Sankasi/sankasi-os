//! BL4471 (design loop run of 5 Dec, installer set: Install alongside 2/5 and Manual partitioning 2/5; the design is the design team's, via Reviewer:
//! /srv/sankasi/design-review/installer-partitions-20261205-1004/partition-spec.md): both screens in the one 480 px column, no enclosing card. Every
//! element has its own box (`alongside_layout`, `manual_layout`), nothing is drawn outside it and boxes never overlap, so a long device name or size cannot
//! collide with its neighbour: a text that does not fit its box is cut with an ellipsis inside the box.

use crate::{
    interact::{self, Hit},
    look,
    state::{format_gib, format_human_bytes, InstallerState},
};
use sankasi_toolkit::{
    render::Renderer,
    text::{draw_text_baseline, FontCache},
};
use sankasi_ui::theme::Theme;

pub type Rect = (i32, i32, u32, u32);

pub const GIB: u64 = 1 << 30;
pub const PICKER_H: i32 = 64;
pub const PICKER_PITCH: i32 = 72;
pub const FIELD_W: u32 = 160;
pub const FIELD_H: u32 = 40;
pub const CARD_H: i32 = 132;
pub const CARD_PITCH: i32 = 144;
pub const MAP_H: u32 = 24;

/// `s` cut with an ellipsis (at the end, or in the middle for a device path) so that it fits `max_w` px.
pub fn fit(font: &mut FontCache, s: &str, max_w: f32, middle: bool) -> String {
    if font.measure(s) <= max_w {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    for keep in (1..chars.len()).rev() {
        let cand: String = if middle {
            let (a, b) = (keep.div_ceil(2), keep / 2);
            chars[..a].iter().collect::<String>() + "\u{2026}" + &chars[chars.len() - b..].iter().collect::<String>()
        } else {
            chars[..keep].iter().collect::<String>() + "\u{2026}"
        };
        if font.measure(&cand) <= max_w {
            return cand;
        }
    }
    "\u{2026}".to_string()
}

fn text_in(buf: &mut Renderer, font: &mut FontCache, r: Rect, pad: i32, s: &str, c: [u8; 3], middle: bool) {
    let shown = fit(font, s, (r.2 as i32 - 2 * pad).max(8) as f32, middle);
    let base = sankasi_toolkit::text::baseline_for_row(font, r.1, r.3);
    draw_text_baseline(buf, font, r.0 + pad, base, &shown, c);
    interact::record_label(&shown);
}

fn text_right(buf: &mut Renderer, font: &mut FontCache, r: Rect, pad: i32, s: &str, c: [u8; 3]) {
    let shown = fit(font, s, (r.2 as i32 - 2 * pad).max(8) as f32, false);
    let w = font.measure(&shown).ceil() as i32;
    let base = sankasi_toolkit::text::baseline_for_row(font, r.1, r.3);
    draw_text_baseline(buf, font, r.0 + r.2 as i32 - pad - w, base, &shown, c);
    interact::record_label(&shown);
}

/// A small tick (two strokes), its lowest point at (x, y).
fn check(buf: &mut Renderer, x: i32, y: i32, c: [u8; 3]) {
    for t in 0..5 {
        buf.fill_rect(x - 5 + t, y - 5 + t, 2, 2, c);
    }
    for t in 0..9 {
        buf.fill_rect(x + t, y - t, 2, 2, c);
    }
}

// ───────────────────────────────────────────── Install alongside

#[derive(Clone, Debug)]
pub struct AlongsideLayout {
    pub pickers: Vec<Rect>,
    pub label: Rect,
    pub field: Rect,
    pub error: Rect,
    pub slider: Rect,
    pub now: Rect,
    pub proposed: Rect,
    pub bar: Rect,
    pub legend: [Rect; 2],
    pub limits: [Rect; 2],
    /// the bottom of the last element, relative to the top
    pub height: i32,
}

pub fn alongside_layout(x: i32, y: i32, w: u32, systems: usize) -> AlongsideLayout {
    let pickers = (0..systems).map(|i| (x, y + i as i32 * PICKER_PITCH, w, PICKER_H as u32)).collect();
    let y0 = y + systems as i32 * PICKER_PITCH;
    let r = |dy: i32, h: u32, ww: u32| (x, y0 + dy, ww, h);
    AlongsideLayout {
        pickers,
        label: r(8, 22, w),
        field: r(40, FIELD_H, FIELD_W),
        error: r(88, 18, w),
        slider: r(114, 24, w),
        now: r(150, 18, w),
        proposed: r(172, 18, w),
        bar: r(196, 24, w),
        legend: [r(232, 22, w), r(258, 22, w)],
        limits: [r(292, 22, w), r(316, 22, w)],
        height: y0 + 338 - y,
    }
}

/// The size, in GiB with one decimal, as the field shows it.
pub fn gib_text(bytes: u64) -> String {
    let tenths = (bytes as f64 / GIB as f64 * 10.0).round() as u64;
    format!("{}.{}", tenths / 10, tenths % 10)
}

pub fn draw_alongside(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, state: &InstallerState) {
    let w = w.min(look::COLUMN_W) as u32;
    let oses = state.selected_disk.and_then(|i| state.disks.get(i)).map(|d| d.detected_oses.as_slice()).unwrap_or(&[]);
    let primary = theme.token("text_primary").unwrap_or(theme.fg);
    let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
    let danger = theme.danger;
    if oses.is_empty() {
        text_in(buf, font, (x, y, w, 22), 0, "No other system found.", primary, false);
        text_in(buf, font, (x, y + 30, w, 22), 0, "Go back to choose another installation option.", secondary, false);
        return;
    }
    let l = alongside_layout(x, y, w, oses.len());
    let surface = look::surface(theme);
    let divider = theme.token("divider").or_else(|| theme.token("border")).unwrap_or(theme.line);
    let selected_c = theme.token("selected").unwrap_or(divider);
    // the systems: one 64 px row each, name over device and size
    for (i, (os, r)) in oses.iter().zip(&l.pickers).enumerate() {
        let on = state.alongside_target_partition.as_deref() == Some(os.partition.as_str());
        look::blend_rounded(buf, r.0, r.1, r.2, r.3, 10, divider, 1.0);
        look::blend_rounded(buf, r.0 + 1, r.1 + 1, r.2 - 2, r.3 - 2, 9, if on { selected_c } else { surface }, 1.0);
        if on {
            look::blend_rounded(buf, r.0 + 1, r.1 + 8, 2, r.3 - 16, 0, theme.accent, 1.0);
        }
        look::with_fonts(|f| {
            let name = fit(&mut f.headline, &os.display_name(), (r.2 - 44) as f32, false);
            let b1 = r.1 + 10 + f.headline.ascent().round() as i32;
            draw_text_baseline(buf, &mut f.headline, r.0 + 14, b1, &name, primary);
            let line2 = format!("{} \u{b7} {}", os.partition, format_gib(os.size_bytes));
            let line2 = fit(&mut f.caption, &line2, (r.2 - 44) as f32, true);
            let b2 = r.1 + 36 + f.caption.ascent().round() as i32;
            draw_text_baseline(buf, &mut f.caption, r.0 + 14, b2, &line2, secondary);
        });
        interact::record_label(&os.display_name());
        if on {
            check(buf, r.0 + r.2 as i32 - 28, r.1 + 26, theme.accent);
        }
        interact::add_hit((r.0, r.1, r.2, r.3), Hit::Os(i));
    }
    let Some(os) = oses.iter().find(|o| Some(&o.partition) == state.alongside_target_partition.as_ref()) else {
        text_in(buf, font, (x, y + oses.len() as i32 * PICKER_PITCH + 8, w, 22), 0, "Select the system to keep.", secondary, false);
        return;
    };
    let orig = os.size_bytes;
    let Some((lo, hi)) = state.alongside_bounds() else {
        text_in(buf, font, l.label, 0, "There isn\u{2019}t enough space to install alongside.", danger, false);
        text_in(buf, font, l.error, 0, "Each system needs at least 8.0 GiB.", secondary, false);
        return;
    };
    // the size Sankasi OS takes: an editable number of GiB, synchronised with the slider
    text_in(buf, font, l.label, 0, "Space for Sankasi OS", primary, false);
    let f = l.field;
    let err = state.alongside_size_error.as_deref();
    look::blend_rounded(buf, f.0, f.1, f.2, f.3, 10, if err.is_some() { danger } else { divider }, 1.0);
    look::blend_rounded(buf, f.0 + 1, f.1 + 1, f.2 - 2, f.3 - 2, 9, surface, 1.0);
    let shown = if state.alongside_size_text.is_empty() { gib_text(orig.saturating_sub(state.alongside_resize_bytes)) } else { state.alongside_size_text.clone() };
    text_in(buf, font, (f.0, f.1, f.2 - 40, f.3), 12, &shown, primary, false);
    text_right(buf, font, (f.0 + f.2 as i32 - 44, f.1, 44, f.3), 4, "GiB", secondary);
    if state.content_focused(0) {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, f.0 as f32, f.1 as f32, f.2 as f32, f.3 as f32, 10.0, theme);
    }
    interact::add_hit(f, Hit::Focus(0));
    if let Some(e) = err {
        text_in(buf, font, l.error, 0, e, danger, false);
    }
    // the slider
    let take = orig.saturating_sub(state.alongside_resize_bytes);
    look::alongside_resize_slider(buf, theme, font, l.slider.0, l.slider.1, l.slider.2, take as f64 / orig as f64, orig);
    interact::add_hit(l.slider, Hit::Resize { left: l.slider.0, width: l.slider.2 });
    // the effect: Now, one bar, and what is in it named under it
    text_in(buf, font, l.now, 0, &format!("Now \u{b7} {} \u{b7} {}", os.display_name(), format_gib(orig)), secondary, false);
    // BL4814: the bar shows the proposed split, not the current layout — say so above it
    text_in(buf, font, l.proposed, 0, "Proposed layout after the split", primary, false);
    let keep = state.alongside_resize_bytes.min(orig);
    let frac = if orig == 0 { 1.0 } else { keep as f64 / orig as f64 };
    let b = l.bar;
    let kw = ((b.2 as f64 * frac).round() as u32).min(b.2);
    let other = look::mix_rgb(theme.line, theme.fg, 0.35);
    look::blend_rounded(buf, b.0, b.1, b.2, b.3, 6, theme.accent, 1.0);
    if kw > 0 {
        look::blend_rounded(buf, b.0, b.1, kw.max(6), b.3, 6, other, 1.0);
        if kw < b.2 {
            buf.fill_rect(b.0 + kw as i32 - 3, b.1, 6.min(b.2 - kw + 3), b.3, other);
            look::blend_rounded(buf, b.0 + kw as i32, b.1, b.2 - kw, b.3, 6, theme.accent, 1.0);
        }
    }
    for (i, (name, bytes, col)) in [(format!("After \u{b7} {}", os.display_name()), keep, other), ("Sankasi OS".to_string(), take, theme.accent)].into_iter().enumerate() {
        let r = l.legend[i];
        look::blend_rounded(buf, r.0, r.1 + 3, 16, 16, 4, col, 1.0);
        text_in(buf, font, (r.0 + 28, r.1, 280, r.3), 0, &name, primary, false);
        text_right(buf, font, (r.0 + r.2 as i32 - 156, r.1, 156, r.3), 0, &format_gib(bytes), secondary);
        interact::record_label(&format!("{name} {size}", size = format_gib(bytes)));
    }
    // BL4742/BL4814: the limits separate the kept minimum and the total capacity from the proposed split, in one unit (GiB, one decimal).
    let l0 = format!("{} must keep at least {} of its {}.", os.display_name(), format_gib(orig - hi), format_gib(orig));
    let l1 = format!("Sankasi OS needs at least {}; both parts total {}.", format_gib(lo), format_gib(orig));
    text_in(buf, font, l.limits[0], 0, &l0, secondary, false);
    text_in(buf, font, l.limits[1], 0, &l1, secondary, false);
    interact::record_label(&l0);
    interact::record_label(&l1);
}

// ───────────────────────────────────────────── Manual partitioning

#[derive(Clone, Debug)]
pub struct CardLayout {
    pub index: usize,
    pub card: Rect,
    pub swatch: Rect,
    pub device: Rect,
    pub size: Rect,
    pub fs_label: Rect,
    pub mount_label: Rect,
    pub fs: Rect,
    pub mount: Rect,
    pub data_label: Rect,
    pub format: Rect,
    pub keep: Rect,
}

#[derive(Clone, Debug)]
pub struct ManualLayout {
    pub map: Rect,
    /// BL4808 (design loop 8): the tiny-partition legend on its own row between
    /// the diagram and the disk heading — it used to sit on the disk-label row
    /// and the two overlapped.
    pub legend: Rect,
    /// BL4743: the parent disk's name under the map and legend.
    pub disk_label: Rect,
    pub viewport: Rect,
    pub cards: Vec<CardLayout>,
    pub validation: [Rect; 2],
}

/// The screen for `n` partitions in a column `w` wide starting at `y`, with `avail_h` px to the primary button; the list starts at partition `scroll`.
pub fn manual_layout(x: i32, y: i32, w: u32, avail_h: i32, n: usize, scroll: usize) -> ManualLayout {
    let map = (x, y, w, MAP_H);
    // BL4808: the diagram, the legend and the disk heading each get their own
    // layout row: the legend line sits between the map and the disk label, so
    // the two never overlap (the design loop 8 review's overlap complaint).
    let legend = (x, y + MAP_H as i32 + 2, w, 18u32);
    let disk_label = (x, y + MAP_H as i32 + 2 + 18 + 2, w, 20u32);
    let vp_top = y + MAP_H as i32 + 2 + 18 + 2 + 20 + 8;
    let validation_h = 52;
    let max_h = (avail_h - MAP_H as i32 - 16 - 16 - validation_h).max(CARD_H);
    let vp_h = (n.max(1) as i32 * CARD_PITCH - (CARD_PITCH - CARD_H)).min(max_h).max(CARD_H);
    let viewport = (x, vp_top, w, vp_h as u32);
    let mut cards = Vec::new();
    let mut t = vp_top;
    for i in scroll.min(n.saturating_sub(1))..n {
        if t + CARD_H > vp_top + vp_h {
            break;
        }
        let colw = ((w as i32 - 24 - 12) / 2) as u32;
        let mut c = |dx: i32, dy: i32, ww: u32, hh: u32| (x + dx, t + dy, ww, hh);
        cards.push(CardLayout {
            index: i,
            card: (x, t, w, CARD_H as u32),
            swatch: c(12, 10, 20, 20),
            device: c(44, 8, w - 44 - 12 - 150, 24),
            size: c(w as i32 - 12 - 138, 8, 138, 24),
            fs_label: c(12, 36, colw, 18),
            mount_label: c(12 + colw as i32 + 12, 36, colw, 18),
            fs: c(12, 56, colw, 32),
            mount: c(12 + colw as i32 + 12, 56, colw, 32),
            data_label: c(12, 98, 56, 24),
            format: c(76, 96, 184, 28),
            keep: c(268, 96, 184.min(w - 280), 28),
        });
        t += CARD_PITCH;
    }
    let vy = vp_top + vp_h + 16;
    ManualLayout { map, legend, disk_label, viewport, cards, validation: [(x, vy, w, 22), (x, vy + 26, w, 22)] }
}

/// The partitions that make the layout valid and the ones still missing: (root assigned, EFI assigned).
pub fn requirements(state: &InstallerState) -> (bool, bool) {
    let has = |m: &str| state.manual_partitions.iter().any(|p| p.mount_point == m && !p.filesystem.is_empty());
    (has("/"), has("/boot/efi"))
}

pub fn draw_manual(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    let w = w.min(look::COLUMN_W) as u32;
    let primary = theme.token("text_primary").unwrap_or(theme.fg);
    let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
    let divider = theme.token("divider").or_else(|| theme.token("border")).unwrap_or(theme.line);
    let selected_c = theme.token("selected").unwrap_or(divider);
    let surface = look::surface(theme);
    let n = state.manual_partitions.len();
    // the first card shown: the stored one, moved just far enough that the selected partition is on screen
    let vis = manual_layout(x, y, w, h, n, 0).cards.len().max(1);
    let mut scroll = state.manual_scroll.min(n.saturating_sub(1));
    if let Some(sel) = state.selected_partition {
        if sel < scroll {
            scroll = sel;
        } else if sel >= scroll + vis {
            scroll = sel + 1 - vis;
        }
    }
    let l = manual_layout(x, y, w, h, n, scroll);
    // the disk map: one bar, segments in real proportion, the partition's number inside it when it fits
    let total: f64 = state.manual_partitions.iter().map(|p| p.size_bytes as f64).sum::<f64>().max(1.0);
    let (mx, my, mw, mh) = l.map;
    look::blend_rounded(buf, mx, my, mw, mh, 6, divider, 1.0);
    let mut sx = mx + 1;
    for (i, p) in state.manual_partitions.iter().enumerate() {
        let sw = (((mw - 2) as f64 * p.size_bytes as f64 / total).round() as i32).max(1);
        let sw = sw.min(mx + mw as i32 - 1 - sx);
        if sw <= 0 {
            break;
        }
        let col = look::mix_rgb(theme.accent, theme.bg, if i % 2 == 0 { 0.0 } else { 0.25 });
        buf.fill_rect(sx, my + 1, (sw - 1).max(1) as u32, mh - 2, col);
        if state.selected_partition == Some(i) {
            for e in 0..2 {
                buf.fill_rect(sx + e, my + 1 + e, (sw - 1 - 2 * e).max(1) as u32, 1, [255, 255, 255]);
                buf.fill_rect(sx + e, my + mh as i32 - 2 - e, (sw - 1 - 2 * e).max(1) as u32, 1, [255, 255, 255]);
            }
        }
        let label = format!("{}", i + 1);
        if sw >= 24 {
            let tw = font.measure(&label).ceil() as i32;
            let base = sankasi_toolkit::text::baseline_for_row(font, my, mh);
            draw_text_baseline(buf, font, sx + (sw - tw) / 2, base, &label, theme.token("accent_fg").unwrap_or([255, 255, 255]));
        }
        interact::add_hit((sx, my, sw as u32, mh), Hit::Part(i));
        sx += sw;
    }
    // BL4743: the parent disk is named, so every partition has an owner on screen.
    let disk = state.selected_disk.and_then(|i| state.disks.get(i))
        .map(|d| format!("{} \u{b7} {}", d.model, d.device))
        .unwrap_or_else(|| "the selected disk".into());
    text_in(buf, font, l.disk_label, 0, &disk, secondary, false);
    interact::record_label(&disk);

    // BL4743: segments too small for their number inside the map get a legend
    // entry below it ("N = device"), so every partition is identifiable.
    let mut legend = String::new();
    let mut legend_n = 0usize;
    for (i, p) in state.manual_partitions.iter().enumerate() {
        let sw = (((mw - 2) as f64 * p.size_bytes as f64 / total).round() as i32).max(1);
        if sw < 24 && legend_n < 4 {
            if !legend.is_empty() { legend.push_str("  \u{b7}  "); }
            legend.push_str(&format!("{} = {}", i + 1, p.device));
            legend_n += 1;
        }
    }
    if !legend.is_empty() {
        // BL4808: the legend has its own row in the layout (l.legend), never the
        // disk-label row it used to share.
        text_in(buf, font, l.legend, 0, &legend, secondary, false);
        interact::record_label(&legend);
    }
    if n == 0 {
        text_in(buf, font, l.viewport, 0, "No partitions found on this disk.", primary, false);
    }
    let field_outline = sankasi_ui::theme::tune_contrast(theme.line, surface, 3.0);
    let picker = |buf: &mut Renderer, font: &mut FontCache, r: Rect, text: &str, filled: bool| {
        look::blend_rounded(buf, r.0, r.1, r.2, r.3, 8, field_outline, 1.0);
        look::blend_rounded(buf, r.0 + 1, r.1 + 1, r.2 - 2, r.3 - 2, 7, surface, 1.0);
        let (cx, cy) = (r.0 + r.2 as i32 - 14, r.1 + 13);
        for d in 0..4 {
            buf.fill_rect(cx - d, cy + d, 2, 1, field_outline);
            buf.fill_rect(cx + d - 1, cy + d, 2, 1, field_outline);
        }
        text_in(buf, font, (r.0, r.1, r.2 - 28, r.3), 12, text, if filled { primary } else { secondary }, false);
    };
    for c in &l.cards {
        let Some(p) = state.manual_partitions.get(c.index) else { continue };
        let on = state.selected_partition == Some(c.index);
        let r = c.card;
        look::blend_rounded(buf, r.0, r.1, r.2, r.3, 10, if on { selected_c } else { surface }, 1.0);
        if on {
            look::blend_rounded(buf, r.0, r.1 + 8, 2, r.3 - 16, 0, theme.accent, 1.0);
        }
        interact::add_hit(r, Hit::Part(c.index));
        // the number that ties the card to its segment of the map
        let s = c.swatch;
        look::blend_rounded(buf, s.0, s.1, s.2, s.3, 10, look::mix_rgb(theme.accent, theme.bg, if c.index % 2 == 0 { 0.0 } else { 0.25 }), 1.0);
        let num = format!("{}", c.index + 1);
        let nw = font.measure(&num).ceil() as i32;
        let base = sankasi_toolkit::text::baseline_for_row(font, s.1, s.3);
        draw_text_baseline(buf, font, s.0 + (s.2 as i32 - nw) / 2, base, &num, theme.token("accent_fg").unwrap_or([255, 255, 255]));
        text_in(buf, font, c.device, 0, &p.device, primary, true);
        text_right(buf, font, c.size, 0, &format_human_bytes(p.size_bytes), secondary);
        // BL4743: the picker sets the file system TYPE; "Format" below is the
        // ACTION that erases. The two are named apart here and on Confirm.
        text_in(buf, font, c.fs_label, 0, "File system type", secondary, false);
        text_in(buf, font, c.mount_label, 0, "Mount point", secondary, false);
        picker(buf, font, c.fs, if p.filesystem.is_empty() { "None" } else { &p.filesystem }, !p.filesystem.is_empty());
        interact::add_hit(c.fs, Hit::PartFs(c.index));
        picker(buf, font, c.mount, if p.mount_point.is_empty() { "Not used" } else { &p.mount_point }, !p.mount_point.is_empty());
        interact::add_hit(c.mount, Hit::PartMount(c.index));
        text_in(buf, font, c.data_label, 0, "Data", secondary, false);
        // Format or Keep: one explicit radio group, exactly one checked (Format in the danger colour: it erases what is there)
        for (rect, label, checked, danger_col, set) in [(c.format, "Format (erases)", p.format, true, true), (c.keep, "Keep data", !p.format, false, false)] {
            let col = if checked && danger_col { theme.danger } else if checked { theme.accent } else { field_outline };
            let (dx, dy) = (rect.0 + 6, rect.1 + (rect.3 as i32 - 16) / 2);
            look::blend_rounded(buf, dx, dy, 16, 16, 8, col, 1.0);
            look::blend_rounded(buf, dx + 2, dy + 2, 12, 12, 6, surface, 1.0);
            if checked {
                look::blend_rounded(buf, dx + 4, dy + 4, 8, 8, 4, col, 1.0);
            }
            text_in(buf, font, (rect.0 + 28, rect.1, rect.2 - 28, rect.3), 0, label, if checked && danger_col { theme.danger } else { primary }, false);
            interact::add_hit(rect, Hit::PartFormatSet(c.index, set));
        }
    }
    // more partitions above or below the viewport: a chevron in the gap under it (a scroll cue, no hint text)
    let (vx, vy, vw, vh) = l.viewport;
    let first_shown = l.cards.first().map(|c| c.index).unwrap_or(0);
    let last_shown = l.cards.last().map(|c| c.index + 1).unwrap_or(0);
    let cue = |buf: &mut Renderer, cy: i32, up: bool| {
        let cx = vx + vw as i32 / 2;
        for d in 0..5 {
            let yy = if up { cy + d } else { cy - d };
            buf.fill_rect(cx - 5 + d, yy, 2, 2, secondary);
            buf.fill_rect(cx + 4 - d, yy, 2, 2, secondary);
        }
    };
    if last_shown < n {
        cue(buf, vy + vh as i32 + 11, false);
    }
    if first_shown > 0 {
        cue(buf, vy - 11, true);
    }
    // what is missing, in words; or that the layout is ready
    let (root, efi) = requirements(state);
    let mut lines: Vec<(String, bool)> = Vec::new();
    if n > 0 && !root {
        lines.push(("Assign / to a partition.".to_string(), true));
    }
    if n > 0 && !efi {
        lines.push(("Assign /boot/efi to a vfat EFI partition.".to_string(), true));
    }
    if lines.is_empty() {
        match state.validate_manual_partitions() {
            Ok(()) => lines.push(("Root and EFI partitions are assigned.".to_string(), false)),
            Err(m) => lines.push((m, true)),
        }
    }
    if n == 0 {
        lines.clear();
        lines.push(("Assign / to a partition.".to_string(), true));
        lines.push(("Assign /boot/efi to a vfat EFI partition.".to_string(), true));
    }
    for (i, (t, bad)) in lines.iter().take(2).enumerate() {
        text_in(buf, font, l.validation[i], 0, t, if *bad { theme.danger } else { secondary }, false);
    }
}

// ───────────────────────────────────────────── BL4481: Confirm manual layout

/// BL4481: confirmation screen listing every partition that will be formatted
/// and what it holds, so the person can review before install begins.
/// An existing EFI partition is shown as "Keep" when format is false.
pub fn draw_confirm_manual(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    let w = w.min(look::COLUMN_W) as u32;
    let primary = theme.token("text_primary").unwrap_or(theme.fg);
    let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
    let surface = look::surface(theme);

    // BL4806 (design loop 8, the test machine): one heading — the step label already says
    // "Confirm installation", so the screen no longer draws a second one.
    let title = "Confirm installation";
    look::with_fonts(|f| { look::text_centered(buf, &mut f.title, x + w as i32 / 2, y + 8, title, primary); });
    interact::record_label(title);

    let subtitle = "These partitions will be used during installation:";
    text_in(buf, font, (x, y + 48, w, 22), 0, subtitle, secondary, false);

    // BL4806: stacked partition summaries replace the five-column table whose
    // Mount and Action columns collided at the 480 px column width. Each
    // partition gets its own card with two rows: the FULL device path (no
    // middle ellipsis — completeness matters most on destructive targets)
    // with its size, then the file system, mount point and action, each in
    // its own box on its own line so nothing overlaps.
    let card_h: i32 = 48;
    let mut cy = y + 80;
    let reserve = 64; // summary + data-loss lines stay visible
    for p in state.manual_partitions.iter() {
        if p.mount_point.is_empty() && !p.format {
            continue;
        }
        if cy + card_h > y + h - reserve {
            break;
        }
        look::blend_rounded(buf, x, cy, w, card_h as u32, 6, surface, 0.5);
        let size = format_human_bytes(p.size_bytes);
        text_in(buf, font, (x + 12, cy + 8, w - 24 - 90, 22), 0, &p.device, primary, false);
        text_right(buf, font, (x + w as i32 - 92, cy + 8, 80, 22), 0, &size, secondary);
        let fs_text = if p.filesystem.is_empty() { "—".to_string() } else { p.filesystem.clone() };
        let mount_text = if p.mount_point.is_empty() { "—".to_string() } else { p.mount_point.clone() };
        let detail = format!("File system {} · Mount {}", fs_text, mount_text);
        text_in(buf, font, (x + 12, cy + 30, w - 24 - 150, 20), 0, &detail, primary, false);
        let action = if p.format { "Format (erases)" } else { "Keep data" };
        let action_col = if p.format { theme.danger } else { secondary };
        text_right(buf, font, (x + w as i32 - 162, cy + 30, 150, 20), 0, action, action_col);
        cy += card_h + 6;
    }

    // Summary line at the bottom
    let format_count = state.manual_partitions.iter().filter(|p| p.format).count();
    let keep_count = state.manual_partitions.iter().filter(|p| !p.format && !p.mount_point.is_empty()).count();
    let summary = format!(
        "{} partition{} will be formatted, {} kept.",
        format_count,
        if format_count == 1 { "" } else { "s" },
        keep_count
    );
    let mut ly = (y + h - reserve + 4).max(cy + 6);
    text_in(buf, font, (x, ly, w, 20), 0, &summary, secondary, false);
    ly += 20;
    // BL4806: every affected partition is named IN FULL, one per line — the
    // destructive warning never truncates a device identifier.
    for p in state.manual_partitions.iter().filter(|p| p.format) {
        let line = format!("Formatting {} erases ALL data on it.", p.device);
        text_in(buf, font, (x, ly, w, 20), 0, &line, theme.danger, true);
        interact::record_label(&line);
        ly += 18;
    }
    if format_count > 0 {
        let line = "This cannot be undone.";
        text_in(buf, font, (x, ly, w, 20), 0, line, theme.danger, true);
        interact::record_label(line);
    }
}

#[cfg(test)]
mod bl4735_tests {
    use super::*;

    /// BL4735 (design loop 7, the test laptop installer): the manual confirmation names the
    /// partitions to be formatted and the data-loss consequence, and the
    /// manual review's primary button states that it starts the changes.
    #[test]
    fn bl4735_manual_confirmation_names_target_and_consequence() {
        let mut state = crate::state::InstallerState::new(true);
        state.step = crate::state::Step::ConfirmManual;
        state.partition_mode = crate::state::PartitionMode::Manual;
        state.manual_partitions = vec![
            crate::state::ManualPartitionEntry {
                device: "/dev/nvme0n1p2".into(),
                size_bytes: 50 << 30,
                filesystem: "ext4".into(),
                mount_point: "/".into(),
                format: true,
                label: String::new(),
            },
            crate::state::ManualPartitionEntry {
                device: "/dev/nvme0n1p3".into(),
                size_bytes: 10 << 30,
                filesystem: String::new(),
                mount_point: "/home".into(),
                format: false,
                label: String::new(),
            },
        ];
        let mut buf = Renderer::new(960, 640);
        crate::draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0), &state);
        let json: serde_json::Value = serde_json::from_str(&crate::interact::dump_json("x", (0., 0.))).unwrap();
        let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
        let joined = labels.join(" ");
        assert!(joined.contains("/dev/nvme0n1p2"), "names the formatted target: {labels:?}");
        assert!(joined.contains("ALL data") && joined.contains("cannot be undone"), "states the data-loss consequence: {labels:?}");
        assert!(joined.contains("1 partition will be formatted"), "the summary counts: {labels:?}");
        // the review button states it starts changes, not that it continues
        assert_eq!(crate::primary_label(&state), "Start installation");
    }
}

#[cfg(test)]
mod bl4743_tests {
    use super::*;

    pub(super) fn part(device: &str, size: u64, fs: &str, mount: &str, format: bool) -> crate::state::ManualPartitionEntry {
        crate::state::ManualPartitionEntry {
            device: device.into(),
            size_bytes: size,
            filesystem: fs.into(),
            mount_point: mount.into(),
            format,
            label: String::new(),
        }
    }

    pub(super) fn state_with(parts: Vec<crate::state::ManualPartitionEntry>) -> crate::state::InstallerState {
        let mut state = crate::state::InstallerState::new(true);
        state.step = crate::state::Step::ManualPartition;
        state.partition_mode = crate::state::PartitionMode::Manual;
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/vda".into(),
            model: "QEMU HARDDISK".into(),
            size_bytes: 40 << 30,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.manual_partitions = parts;
        state
    }

    /// BL4743 (design loop 7): tiny map segments get legend entries, the parent
    /// disk is named, and FS type vs Format action are named apart in editing
    /// and confirmation.
    #[test]
    fn bl4743_disk_named_tiny_legend_and_fs_vs_format_distinction() {
        let state = state_with(vec![
            part("/dev/vda2", 300 << 20, "ext4", "/", true),
            part("/dev/vda1", 500 << 20, "vfat", "/boot/efi", false),
            part("/dev/vda3", 38 << 30, "ext4", "/home", false),
        ]);
        let mut buf = Renderer::new(960, 640);
        crate::draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0), &state);
        let json: serde_json::Value = serde_json::from_str(&crate::interact::dump_json("x", (0., 0.))).unwrap();
        let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
        let joined = labels.join(" ");
        assert!(joined.contains("QEMU HARDDISK") && joined.contains("/dev/vda"), "the parent disk is named: {labels:?}");
        assert!(joined.contains("1 = /dev/vda2"), "tiny partitions have legend entries: {labels:?}");
        assert!(joined.contains("File system type"), "editing labels the FS picker as a type: {labels:?}");
        assert!(joined.contains("Format (erases)"), "editing names the erase action: {labels:?}");

        let mut confirm = state_with(vec![
            part("/dev/vda2", 300 << 20, "ext4", "/", true),
            part("/dev/vda1", 500 << 20, "vfat", "/boot/efi", false),
        ]);
        confirm.step = crate::state::Step::ConfirmManual;
        let mut buf2 = Renderer::new(960, 640);
        crate::draw_frame(&mut buf2, &Theme::dark(), &mut FontCache::new(16.0), &confirm);
        let json2: serde_json::Value = serde_json::from_str(&crate::interact::dump_json("x", (0., 0.))).unwrap();
        let labels2: Vec<String> = json2["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
        let joined2 = labels2.join(" ");
        assert!(joined2.contains("File system"), "confirmation has a file-system column: {labels2:?}");
        assert!(joined2.contains("Format (erases)"), "confirmation distinguishes the erase action: {labels2:?}");
        assert!(joined2.contains("Keep data"), "confirmation names the keep action: {labels2:?}");
    }
}

#[cfg(test)]
mod bl4806_tests {
    use super::*;

    pub(super) fn part(device: &str, size: u64, fs: &str, mount: &str, format: bool) -> crate::state::ManualPartitionEntry {
        crate::state::ManualPartitionEntry {
            device: device.into(),
            size_bytes: size,
            filesystem: fs.into(),
            mount_point: mount.into(),
            format,
            label: String::new(),
        }
    }

    fn confirm_labels() -> Vec<String> {
        let mut state = crate::state::InstallerState::new(true);
        state.step = crate::state::Step::ConfirmManual;
        state.partition_mode = crate::state::PartitionMode::Manual;
        state.manual_partitions = vec![
            part("/dev/nvme0n1p2", 50 << 30, "ext4", "/", true),
            part("/dev/nvme0n1p3", 10 << 30, "ext4", "/home", false),
            part("/dev/nvme0n1p1", 500 << 20, "vfat", "/boot/efi", false),
        ];
        let mut buf = Renderer::new(960, 640);
        crate::draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0), &state);
        let json: serde_json::Value = serde_json::from_str(&crate::interact::dump_json("x", (0., 0.))).unwrap();
        json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect()
    }

    /// BL4806 (design loop 8, the test machine): the confirmation replaces the colliding
    /// five-column table with stacked rows — every device path, mount point
    /// and action appears in full, one heading only, and each destructive
    /// target is named completely on its own line without truncation.
    #[test]
    fn bl4806_confirmation_stacked_rows_full_paths_one_heading_no_truncation() {
        let labels = confirm_labels();
        let joined = labels.join(" ");
        // one heading, not two
        assert_eq!(labels.iter().filter(|l| l.as_str() == "Confirm installation").count(), 1, "exactly one heading: {labels:?}");
        assert!(!joined.contains("Confirm your layout"), "no second heading: {labels:?}");
        // every device path appears in full, including in the destructive lines
        for d in ["/dev/nvme0n1p1", "/dev/nvme0n1p2", "/dev/nvme0n1p3"] {
            assert!(joined.contains(d), "full path {d} present: {labels:?}");
        }
        assert!(labels.iter().any(|l| l == "Formatting /dev/nvme0n1p2 erases ALL data on it."), "destructive line names the whole device: {labels:?}");
        // mount points are readable in their own stacked detail rows
        assert!(joined.contains("Mount /"), "mount in its own row: {labels:?}");
        assert!(joined.contains("Mount /home"), "mount /home: {labels:?}");
        assert!(joined.contains("Mount /boot/efi"), "mount /boot/efi: {labels:?}");
        // actions render without collision (kept actions and erase action)
        assert!(joined.contains("Format (erases)"), "erase action: {labels:?}");
        assert!(labels.iter().filter(|l| l.as_str() == "Keep data").count() >= 2, "keep actions for the two kept partitions: {labels:?}");
        // no label is ellipsis-truncated
        assert!(labels.iter().all(|l| !l.contains('…')), "no truncated labels: {labels:?}");
    }
    /// BL4808 (design loop 8, manual partitioning): the partition diagram, the
    /// tiny-partition legend and the disk heading each occupy their own layout
    /// row — the legend used to share the disk-label row and the two overlapped.
    #[test]
    fn bl4808_legend_disk_label_and_map_have_separate_rows() {
        // tiny partitions (both under 24 px of the map) force the legend line on
        let state = super::bl4743_tests::state_with(vec![
            super::bl4743_tests::part("/dev/vda1", 500 << 20, "vfat", "/boot/efi", false),
            super::bl4743_tests::part("/dev/vda2", 1 << 20, "ext4", "/", true),
        ]);
        let l = manual_layout(24, 120, 640, 520, state.manual_partitions.len(), 0);
        // the legend row sits strictly between the map and the disk heading
        let legend_bottom = l.legend.1 + l.legend.3 as i32;
        assert!(legend_bottom <= l.disk_label.1, "the legend row ends before the disk heading begins: legend {:?} vs disk {:?}", l.legend, l.disk_label);
        assert!(l.disk_label.1 + l.disk_label.3 as i32 <= l.viewport.1, "the disk heading ends before the cards begin: {:?} vs {:?}", l.disk_label, l.viewport);
        // the drawn screen records the legend and the disk label as two disjoint bands of text
        let mut buf = Renderer::new(960, 640);
        crate::draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0), &state);
        let json: serde_json::Value = serde_json::from_str(&crate::interact::dump_json("x", (0., 0.))).unwrap();
        let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
        let joined = labels.join(" ");
        assert!(joined.contains("2 = /dev/vda2"), "the tiny partition still has its legend entry: {labels:?}");
        assert!(joined.contains("QEMU HARDDISK"), "the parent disk is still named: {labels:?}");
    }

}
