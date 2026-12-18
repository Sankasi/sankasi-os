//! BL10045: the sheets: a small solid panel over the dimmed card, with one question, Cancel and the one accent button.
use super::pages::{raised, Form};
use super::*;
use crate::interact::FocusZone;
use crate::partplan::{self, Use};
use sankasi_toolkit::controls::{self, aa_round_rect_a};
use sankasi_toolkit::controls_kit as kit;

/// A sheet is open: the page under it does not answer.
pub fn open(s: &InstallerState) -> bool {
    s.failure_modal_open() || (s.step == Step::UserSetup && s.avatar_sheet.is_some()) || s.step == Step::LuksPassphrase || (s.step == Step::Network && s.wifi_sheet) || (s.step == Step::ManualPartition && s.plan.as_ref().is_some_and(|p| p.sheet.is_some()))
}

pub fn draw(buf: &mut Renderer, t: &Theme, g: &Geometry, s: &InstallerState) {
    if !open(s) {
        return;
    }
    match s.step {
        Step::Progress => failure(buf, t, g, s),
        Step::UserSetup => avatar_sheet::draw(buf, t, g, s),
        Step::LuksPassphrase => passphrase_sheet(buf, t, g, s),
        Step::Network => wifi_password(buf, t, g, s),
        _ => partition(buf, t, g, s),
    }
}

/// The accent button of the sheet that is open.
pub fn primary(s: &InstallerState) -> Option<super::pages::Primary> {
    let of = |label, hit, ready| Some(super::pages::Primary { label, hit, ready });
    match s.step {
        Step::Progress => of("Try Again", Hit::Retry, true),
        Step::UserSetup => of("Save", Hit::SheetOk, true),
        Step::LuksPassphrase => of("Encrypt Disk", Hit::Next, !s.luks_passphrase_confirm.is_empty() && s.validate_luks_passphrase().is_ok()),
        Step::Network => of("Join", Hit::SheetOk, s.network.password.chars().count() >= 8),
        _ => {
            let p = s.plan.as_ref()?;
            of(if p.sheet.as_ref()?.part.is_some() { "Done" } else { "Add" }, Hit::SheetOk, p.sheet_error().is_none())
        }
    }
}

/// The installation stopped: what happened in plain words, Save Log and Try Again.
fn failure(buf: &mut Renderer, t: &Theme, g: &Geometry, s: &InstallerState) {
    let (title, words) = s.failure_info();
    let r = panel(buf, t, g, 460, 264, None);
    let x = r.0 + 32;
    let w = r.2 - 64;
    icon(buf, icon_svg!("status/warning"), r.0 + (r.2 - 40) / 2, r.1 + 24, 40, red(t));
    centred(buf, (x, r.1 + 74, w, 26), &title, 18.0, 600, t.fg);
    let h = paragraph(buf, (x, r.1 + 106, w, 0), &words, 14.0, 400, secondary(t), 20, 0);
    if let Some(n) = &s.log_note {
        centred(buf, (x, r.1 + 110 + h, w, 20), n, 13.0, 400, secondary(t));
    }
    buttons(buf, t, r, s, "Save Log", Hit::SaveLog);
}

/// The panel, centred on the card; everything drawn before it stops answering.
pub fn panel(buf: &mut Renderer, t: &Theme, g: &Geometry, w: i32, h: i32, top: Option<i32>) -> Rect {
    interact::clear_hit_rects();
    let c = g.card;
    aa_round_rect_a(buf, c.0 as f32, c.1 as f32, c.2 as f32, c.3 as f32, CARD_R, [0, 0, 0], if t.dark { 0.42 } else { 0.28 });
    let r = (c.0 + (c.2 - w) / 2, top.unwrap_or(c.1 + (c.3 - h) / 2), w, h);
    sankasi_toolkit::elevation::shadow(buf, t, 4, r.0, r.1, w, h, 14.0, 1.0);
    boxed(buf, r, 14.0, if t.dark { [0x28, 0x28, 0x2A] } else { t.panel }, (t.line, 1.0));
    r
}

/// Cancel and the accent button at the bottom right of a sheet.
pub fn buttons(buf: &mut Renderer, t: &Theme, r: Rect, s: &InstallerState, other: &str, cancel: Hit) {
    let Some(super::pages::Primary { label, hit: ok, ready }) = primary(s) else { return };
    let w = (measure(label, 14.0, 500) + 40).max(96);
    let y = r.1 + r.3 - 24 - BUTTON_H;
    let x = r.0 + r.2 - 24 - w;
    push(buf, t, (x - 12 - 96, y, 96, BUTTON_H), ButtonRole::Secondary, other, true, s.focus_visible && s.focus_zone == FocusZone::Link, cancel);
    push(buf, t, (x, y, w, BUTTON_H), ButtonRole::Primary, label, ready, s.focus_visible && s.focus_zone == FocusZone::Primary, ok);
}

fn wifi_password(buf: &mut Renderer, t: &Theme, g: &Geometry, s: &InstallerState) {
    let name = s.network.selected.as_ref().map(|n| n.label().to_string()).unwrap_or_default();
    // below the first rows of the list: the network it is about stays in sight
    let r = panel(buf, t, g, 440, 216, Some(g.body.1 + 2 * TOUCH + 12));
    let (x, w) = (r.0 + 28, r.2 - 56);
    centred(buf, (x, r.1 + 24, w, 26), &format!("Join \u{201c}{name}\u{201d}"), 18.0, 600, t.fg);
    centred(buf, (x, r.1 + 52, w, 20), "This network needs a password.", 13.0, 400, secondary(t));
    let field = (x, r.1 + 88, w - 44, FIELD_H);
    let n = &s.network;
    let shown = if n.show_password { n.password.clone() } else { "\u{2022}".repeat(n.password.chars().count()) };
    with_font(14.0, 400, |f| kit::draw_text_field(buf, &field_theme(t), f, field, &shown, "Password", s.content_focused(0)));
    touch(field, Hit::Focus(0));
    crate::screens::draw_eye(buf, n.show_password, x + w - 30, field.1 + (FIELD_H - 24) / 2, secondary(t));
    touch((x + w - 30, field.1 + 6, 24, 24), Hit::NetworkTogglePassword);
    buttons(buf, t, r, s, "Cancel", Hit::SheetCancel);
}

/// The passphrase sheet over the review page: two fields, what is wrong, Cancel and the accent button.
pub fn passphrase_sheet(buf: &mut Renderer, t: &Theme, g: &Geometry, s: &InstallerState) {
    let w = 480;
    let r = panel(buf, t, g, w, 332, None);
    centred(buf, (r.0 + 24, r.1 + 22, w - 48, 26), "Choose a passphrase", 18.0, 600, t.fg);
    paragraph(buf, (r.0 + 32, r.1 + 52, w - 64, 0), "You type it each time the computer starts. Without it, nobody can open your files, and it cannot be recovered.", 13.0, 400, secondary(t), 19, 0);
    let f = Form { t, label_x: r.0 + 24, label_w: 90, x: r.0 + 126, w: w - 126 - 64 };
    let y = r.1 + 108;
    for (i, (label, value, shown, hit)) in [
        ("Passphrase", &s.luks_passphrase, s.luks_show_passphrase, Hit::LuksShowPassphrase),
        ("Verify", &s.luks_passphrase_confirm, s.luks_show_confirm, Hit::LuksShowConfirm),
    ]
    .into_iter()
    .enumerate()
    {
        let y = y + i as i32 * 48;
        f.field(buf, y, label, value, "", !shown, s.content_focused(i), i);
        crate::screens::draw_eye(buf, shown, f.x + f.w + 12, y + 6, secondary(t));
        touch((f.x + f.w + 12, y + 6, 24, 24), hit);
    }
    let typed = !s.luks_passphrase.is_empty() && !s.luks_passphrase_confirm.is_empty();
    let wrong = s.error_message.clone().or_else(|| if typed { s.validate_luks_passphrase().err() } else { None });
    if let Some(e) = wrong {
        f.note(buf, y + 2 * 48 - 6, &e, red(t));
    }
    buttons(buf, t, r, s, "Cancel", Hit::Back);
}

/// A pop-up button: its value and the two chevrons, with the menu's rows drawn by [`menu`].
fn popup(buf: &mut Renderer, t: &Theme, r: Rect, value: &str, which: u8, enabled: bool) {
    let l = if enabled { sankasi_toolkit::hover::level(buf, r, t.reduce_motion) } else { 0.0 };
    let face = sankasi_toolkit::anim::mix(t.token("input").unwrap_or(raised(t)), t.fg, 0.05 * l);
    boxed(buf, r, 8.0, face, (field_theme(t).token("border").unwrap_or(t.line), 1.0));
    left(buf, (r.0 + 12, r.1, r.2 - 44, r.3), value, 14.0, 400, if enabled { t.fg } else { tertiary(t) });
    if enabled {
        let (cx, cy) = (r.0 + r.2 - 26, r.1 + r.3 / 2);
        icon(buf, icon_svg!("actions/chevron-up"), cx, cy - 13, 14, secondary(t));
        icon(buf, icon_svg!("actions/chevron-down"), cx, cy - 1, 14, secondary(t));
        touch(r, Hit::PartPopup(which));
    }
}

/// The open menu of a pop-up, over the sheet, with the chosen row ticked.
fn menu(buf: &mut Renderer, t: &Theme, under: Rect, rows: &[(String, bool, Hit)]) {
    let h = 36;
    let r = (under.0, under.1 + under.3 + 4, under.2, rows.len() as i32 * h + 10);
    sankasi_toolkit::elevation::shadow(buf, t, 3, r.0, r.1, r.2, r.3, 10.0, 1.0);
    boxed(buf, r, 10.0, if t.dark { [0x34, 0x34, 0x37] } else { t.panel }, (t.line, 1.0));
    interact::clear_hit_rects();
    // a click beside the menu closes it
    let (w, wh) = buf.size();
    interact::add_hit((0, 0, w, wh), rows[0].2.clone().closes());
    for (i, (label, chosen, hit)) in rows.iter().enumerate() {
        let row = (r.0 + 5, r.1 + 5 + i as i32 * h, r.2 - 10, h);
        if sankasi_toolkit::hover::level(buf, row, t.reduce_motion) > 0.5 {
            aa_round_rect_a(buf, row.0 as f32, row.1 as f32, row.2 as f32, row.3 as f32, 6.0, t.fg, 0.08);
        }
        if *chosen {
            icon(buf, icon_svg!("actions/check"), row.0 + 6, row.1 + 10, 16, t.fg);
        }
        left(buf, (row.0 + 28, row.1, row.2 - 34, h), label, 14.0, 400, t.fg);
        interact::add_hit((row.0, row.1, row.2 as u32, row.3 as u32), hit.clone());
    }
}

impl Hit {
    /// The hit that closes the menu this one is a row of.
    fn closes(self) -> Hit {
        Hit::PartPopup(if matches!(self, Hit::PartUse(_)) { 0 } else { 1 })
    }
}

fn partition(buf: &mut Renderer, t: &Theme, g: &Geometry, s: &InstallerState) {
    let Some(plan) = &s.plan else { return };
    let Some(sh) = &plan.sheet else { return };
    let kept = sh.part.map(|i| &plan.parts[i]).filter(|p| p.dev.is_some());
    let r = panel(buf, t, g, 520, if kept.is_some() { 400 } else { 360 }, None);
    let title = match (sh.part, kept) {
        (None, _) => "Add a partition".to_string(),
        (_, Some(p)) => format!("Use \u{201c}{}\u{201d}", p.name),
        _ => "Edit the partition".into(),
    };
    centred(buf, (r.0 + 24, r.1 + 22, r.2 - 48, 26), &title, 18.0, 600, t.fg);
    let (lx, lw, x, w) = (r.0 + 24, 88, r.0 + 124, r.2 - 124 - 28);
    let label = |buf: &mut Renderer, y: i32, l: &str| line_in(buf, (lx, y, lw, FIELD_H), l, 14.0, 400, t.fg, 1);
    // the size: a slider and a field that say the same
    let mut y = r.1 + 66;
    label(buf, y, "Size");
    if sh.resizable(&plan.parts) {
        let sw = w - 96 - 34 - 16;
        slider(buf, t, (x, y + (FIELD_H - 6) / 2, sw), sh.size.min(sh.room) as f32 / sh.room.max(1) as f32);
        interact::add_hit((x, y - 2, sw as u32, FIELD_H as u32 + 4), Hit::PartSlider { left: x, width: sw });
        let field = (x + sw + 16, y, 96, FIELD_H);
        with_font(14.0, 400, |f| kit::draw_text_field(buf, &field_theme(t), f, field, &sh.size_text, "", s.content_focused(0)));
        touch(field, Hit::Focus(0));
        left(buf, (field.0 + field.2 + 8, y, 30, FIELD_H), "GB", 14.0, 400, secondary(t));
        left(buf, (x, y + FIELD_H + 2, w, 18), &format!("{} is free here.", size_words(sh.room)), 13.0, 400, secondary(t));
    } else {
        left(buf, (x, y, w, FIELD_H), &size_words(sh.size), 14.0, 400, t.fg);
        left(buf, (x, y + FIELD_H + 2, w, 18), "To change the size, delete it and add new ones.", 13.0, 400, secondary(t));
    }
    y += FIELD_H + 32;
    label(buf, y, "Use for");
    let uses = (x, y, w, FIELD_H);
    popup(buf, t, uses, sh.usage.label(), 0, true);
    y += FIELD_H + 12;
    label(buf, y, "Format");
    let formats = (x, y, w, FIELD_H);
    let choices = sh.usage.formats();
    popup(buf, t, formats, &partplan::format_label(&sh.fs), 1, sh.usage != Use::None && choices.len() > 1);
    y += FIELD_H + 12;
    if let Some(p) = kept {
        // the root is always made new; the others can keep what is on them when it fits
        let can_keep = sh.usage != Use::Root && (sh.usage == Use::None || p.fs == sh.fs);
        label(buf, y, "Erase");
        let sw = (x, y + (FIELD_H - controls::SWITCH_H) / 2);
        if can_keep && sh.usage != Use::None {
            controls::draw_switch(buf, t, sw.0, sw.1, if sh.erase { 1.0 } else { 0.0 }, false);
            touch((sw.0, sw.1, controls::SWITCH_W, controls::SWITCH_H), Hit::PartErase);
        } else {
            controls::draw_switch_disabled(buf, t, sw.0, sw.1, sh.erase);
        }
        y += FIELD_H + 4;
    }
    let erases = kept.filter(|_| sh.erase);
    let guide = match sh.usage {
        Use::Root => "Sankasi and its apps go here. 50 GB or more is comfortable.",
        Use::Efi => "Your computer starts from here. 512 MB, shared with other systems.",
        Use::Home => "Your documents and settings, kept apart from the system.",
        Use::Swap => "Extra memory on the disk. 8 GB is enough for most computers.",
        Use::None => "Sankasi leaves this partition alone.",
    };
    let (words, ink) = match (plan.sheet_error(), erases) {
        (Some(e), _) => (e, red(t)),
        (None, Some(p)) => (format!("Everything on {} ({}) is erased when you install.", p.name, size_words(p.size)), red(t)),
        _ => (guide.to_string(), secondary(t)),
    };
    paragraph(buf, (x, y + 4, w, 0), &words, 13.0, 400, ink, 19, -1);
    buttons(buf, t, r, s, "Cancel", Hit::SheetCancel);
    match sh.popup {
        Some(0) => menu(buf, t, uses, &Use::ALL.iter().enumerate().map(|(i, u)| (u.label().to_string(), *u == sh.usage, Hit::PartUse(i as u8))).collect::<Vec<_>>()),
        Some(_) => menu(buf, t, formats, &choices.iter().map(|f| (partplan::format_label(f), *f == sh.fs, Hit::PartFormatAs(f))).collect::<Vec<_>>()),
        None => {}
    }
}
