//! BL10045: what each page shows in the middle of the card, and the bar under it.
use super::*;
use crate::interact::FocusZone;
use crate::state::{PartitionMode, PasswordStrength};
use sankasi_toolkit::controls::{self, aa_round_rect_a};
use sankasi_toolkit::controls_kit as kit;

pub fn decode_rgb(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().ok()?;
    let mut px = vec![0u8; r.output_buffer_size()];
    let info = r.next_frame(&mut px).ok()?;
    let rgb = match info.color_type {
        png::ColorType::Rgb => px[..info.buffer_size()].to_vec(),
        png::ColorType::Rgba => px[..info.buffer_size()].chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect(),
        _ => return None,
    };
    Some((info.width, info.height, rgb))
}

/// The big check of the last page.
pub fn check(buf: &mut Renderer, t: &Theme, r: Rect) {
    aa_circle(buf, r.0 as f32 + r.2 as f32 / 2.0, r.1 as f32 + r.3 as f32 / 2.0, r.2 as f32 / 2.0, if t.dark { [0x30, 0xA1, 0x4E] } else { [0x2A, 0x9D, 0x4A] });
    let m = r.2 * 5 / 28;
    icon(buf, icon_svg!("actions/check"), r.0 + m, r.1 + m, r.2 - 2 * m, [255, 255, 255]);
}

pub fn copy(page: Page, s: &InstallerState) -> (String, String) {
    if s.step == Step::ManualPartition {
        return ("Set up partitions".into(), "Choose where Sankasi goes. Nothing changes until you install.".into());
    }
    // BL10054: a computer with no Wi-Fi at all (the VM: one wired connection) is not asked to connect to Wi-Fi
    if page == Page::Network && !s.network.snapshot.devices.iter().any(|d| d.wifi) {
        return ("Network".into(), "Sankasi uses this connection now and keeps it after it is installed.".into());
    }
    let (a, b) = page.copy();
    (a.into(), b.into())
}

pub fn body(buf: &mut Renderer, t: &Theme, page: Page, r: Rect, s: &InstallerState) {
    match page {
        Page::Welcome => welcome(buf, t, r, s),
        Page::Disk if s.step == Step::ManualPartition => manual::draw(buf, t, r, s),
        Page::Disk => disk(buf, t, r, s),
        Page::Account => account(buf, t, r, s),
        Page::Look => look::draw(buf, t, r, s),
        Page::Region => region(buf, t, r, s),
        Page::Network => network(buf, t, r, s),
        Page::Review => review(buf, t, r, s),
        Page::Installing => installing(buf, t, r, s),
        Page::Done => done(buf, t, r, s),
    }
}

/// The accent button of a page: its words, what it does, and whether the page is complete.
pub struct Primary {
    pub label: &'static str,
    pub hit: Hit,
    pub ready: bool,
}

pub fn primary(page: Page, s: &InstallerState) -> Option<Primary> {
    if sheets::open(s) {
        return sheets::primary(s);
    }
    let of = |label, hit, ready| Some(Primary { label, hit, ready });
    match page {
        Page::Installing => None,
        Page::Done if s.dry_run => of("Close", Hit::Reboot, true),
        Page::Done => of("Restart Now", Hit::Reboot, true),
        Page::Review => of("Install", Hit::Next, true),
        Page::Account => of("Continue", Hit::Next, s.account_valid()),
        Page::Network if s.network.snapshot.connected() => of("Continue", Hit::Next, true),
        Page::Network => of(if s.network.connecting { "Joining\u{2026}" } else { "Join" }, Hit::Next, s.network.selected.is_some() && !s.network.connecting),
        Page::Disk if s.step == Step::ManualPartition => of("Continue", Hit::Next, s.plan.as_ref().is_some_and(|p| p.missing().is_none())),
        Page::Disk => of("Continue", Hit::Next, s.selected_disk.is_some() && disk_error(s).is_none()),
        _ => of("Continue", Hit::Next, true),
    }
}

pub fn has_back(page: Page, s: &InstallerState) -> bool {
    !matches!(page, Page::Welcome | Page::Installing | Page::Done) && !s.installing
}

/// The bar under the task: Back at the left and the one accent button at the right. Under a sheet both are drawn off: the accent button is the sheet's.
pub fn bar(buf: &mut Renderer, t: &Theme, g: &Geometry, page: Page, s: &InstallerState) {
    let under = sheets::open(s);
    let ring = |z| !under && s.focus_visible && s.focus_zone == z;
    if has_back(page, s) {
        push(buf, t, g.back, ButtonRole::Secondary, "Back", !under && !s.network.connecting, ring(FocusZone::Link), Hit::Back);
    }
    if under {
        if page != Page::Installing {
            push(buf, t, g.primary, ButtonRole::Secondary, if page == Page::Review { "Install" } else { "Continue" }, false, false, Hit::Next);
        }
    } else if let Some(p) = primary(page, s) {
        push(buf, t, g.primary, ButtonRole::Primary, p.label, p.ready, ring(FocusZone::Primary), p.hit);
    }
}

thread_local! {
    /// The lists that scroll, as last drawn: which, where, the first row, how many show, how many there are, and a row's height.
    static LISTS: RefCell<Vec<(usize, Rect, usize, usize, usize, i32)>> = const { RefCell::new(Vec::new()) };
}

pub fn forget_lists() {
    LISTS.with(|l| l.borrow_mut().clear());
}

/// A list that scrolls was drawn: the wheel finds it, and a bar at its right shows where it is.
fn scrolls(buf: &mut Renderer, t: &Theme, which: usize, r: Rect, first: usize, rows: usize, len: usize, row_h: i32) {
    LISTS.with(|l| l.borrow_mut().push((which, r, first, rows, len, row_h)));
    if len > rows {
        let track = r.3 - 8;
        let thumb = (track * rows as i32 / len as i32).max(24);
        let at = (track - thumb) * first as i32 / (len - rows) as i32;
        aa_round_rect_a(buf, (r.0 + r.2 - 8) as f32, (r.1 + 4 + at) as f32, 4.0, thumb as f32, 2.0, t.fg, 0.28);
    }
}

/// The list under a point: which, its first row, how many show, how many there are, and a row's height.
pub fn list_at(x: i32, y: i32) -> Option<(usize, usize, usize, usize, i32)> {
    LISTS.with(|l| l.borrow().iter().find(|(_, r, ..)| x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3).map(|(w, _, f, n, len, h)| (*w, *f, *n, *len, *h)))
}

/// A list in a solid group box: rows of 44 pt with hairlines between them.
struct List {
    r: Rect,
    rows: usize,
    row_h: i32,
}

impl List {
    fn new(buf: &mut Renderer, t: &Theme, r: Rect, rows: usize) -> Self {
        Self::of(buf, t, r, rows, TOUCH)
    }

    fn of(buf: &mut Renderer, t: &Theme, r: Rect, rows: usize, row_h: i32) -> Self {
        boxed(buf, r, 10.0, raised(t), (t.line, 1.0));
        Self { r, rows, row_h }
    }

    fn row(&self, buf: &mut Renderer, t: &Theme, i: usize, selected: bool) -> Rect {
        let r = (self.r.0 + 1, self.r.1 + 1 + i as i32 * self.row_h, self.r.2 - 2, self.row_h);
        if selected {
            aa_round_rect(buf, (r.0 + 4) as f32, (r.1 + 4) as f32, (r.2 - 8) as f32, (r.3 - 8) as f32, 7.0, t.token("selected").unwrap_or(t.hover));
        } else {
            let l = sankasi_toolkit::hover::level(buf, r, t.reduce_motion);
            if l > 0.0 {
                aa_round_rect_a(buf, (r.0 + 4) as f32, (r.1 + 4) as f32, (r.2 - 8) as f32, (r.3 - 8) as f32, 7.0, t.fg, 0.06 * l);
            }
        }
        if i + 1 < self.rows {
            buf.fill_rect(r.0 + 15, r.1 + r.3 - 1, (r.2 - 30) as u32, 1, t.line);
        }
        r
    }
}

pub fn raised(t: &Theme) -> Rgb {
    t.token("raised").unwrap_or(t.panel)
}

/// How many languages fit, and the first one shown.
pub const LANGUAGE_ROWS: usize = 6;

fn welcome(buf: &mut Renderer, t: &Theme, r: Rect, s: &InstallerState) {
    let w = 440;
    let x = r.0 + (r.2 - w) / 2;
    let search = (x, r.1, w, FIELD_H);
    with_font(14.0, 400, |f| kit::draw_search_field(buf, &field_theme(t), f, search, &s.language_search, "Search languages", s.content_focused(0)));
    touch(search, Hit::Focus(0));
    let found = s.filtered_languages();
    // the list fills the page: its rows share the height there is
    let top = search.1 + FIELD_H + 12;
    let room = r.1 + r.3 - top - 2;
    let rows = (room / TOUCH).clamp(1, LANGUAGE_ROWS as i32) as usize;
    let list = List::of(buf, t, (x, top, w, room + 2), rows.min(found.len()), room / rows as i32);
    if found.is_empty() {
        centred(buf, list.r, "No languages found", 13.0, 400, secondary(t));
        return;
    }
    let first = s.language_scroll.min(found.len().saturating_sub(rows));
    for (i, (index, locale, name, _, _)) in found.iter().enumerate().skip(first).take(rows) {
        let chosen = *locale == s.locale;
        let row = list.row(buf, t, i - first, chosen);
        let english = crate::welcome_lang::english_name(locale);
        // the two Englishes say their country in full
        let both = english.starts_with("English");
        let (name, room) = if both { (english, 300) } else { (*name, 190) };
        left(buf, (row.0 + 16, row.1, room, row.3), name, 14.0, if chosen { 600 } else { 400 }, t.fg);
        if !both {
            line_in(buf, (row.0 + 200, row.1, row.2 - 200 - 48, row.3), english, 13.0, 400, secondary(t), 1);
        }
        if chosen {
            icon(buf, icon_svg!("actions/check"), row.0 + row.2 - 36, row.1 + (row.3 - 20) / 2, 20, t.token("link").unwrap_or(t.accent));
        }
        interact::add_hit((row.0, row.1, row.2 as u32, row.3 as u32), Hit::Language(*index));
    }
    scrolls(buf, t, 2, list.r, first, rows, found.len(), list.row_h);
}

/// A badge: small words in their own colour on a quiet wash of it.
fn badge(buf: &mut Renderer, right: i32, cy: i32, text: &str, ink: Rgb) -> i32 {
    let w = measure(text, 12.0, 500) + 16;
    aa_round_rect_a(buf, (right - w) as f32, (cy - 10) as f32, w as f32, 20.0, 10.0, ink, 0.14);
    centred(buf, (right - w, cy - 10, w, 20), text, 12.0, 500, ink);
    w
}

/// Sizes as the box a disk came in says them: 512 GB, 1 TB.
pub fn size_words(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb < 0.95 {
        return format!("{} MB", (bytes as f64 / 1e6).round());
    }
    if gb >= 1000.0 {
        let tb = gb / 1000.0;
        if (tb - tb.round()).abs() < 0.05 { format!("{} TB", tb.round()) } else { format!("{tb:.1} TB") }
    } else {
        format!("{} GB", gb.round())
    }
}

/// The disks a person can install to, as indices; the installer's own USB drive is not one.
pub fn targets(s: &InstallerState) -> Vec<usize> {
    (0..s.disks.len()).filter(|i| !s.disks[*i].is_live_system).collect()
}

const DISK_H: i32 = 96;

fn disk(buf: &mut Renderer, t: &Theme, r: Rect, s: &InstallerState) {
    let list = targets(s);
    if list.is_empty() {
        centred(buf, (r.0, r.1 + 80, r.2, 24), "No disk to install to was found", 15.0, 600, t.fg);
        centred(buf, (r.0, r.1 + 106, r.2, 20), "Shut down, connect a disk, and start the installer again.", 13.0, 400, secondary(t));
        return;
    }
    // the disks, side by side: at most three at a time, the chosen one always among them
    let shown = list.len().min(3);
    let pos = list.iter().position(|i| s.selected_disk == Some(*i)).unwrap_or(0);
    let first = pos.saturating_sub(shown - 1).min(list.len() - shown);
    let gap = 12;
    let w = if shown == 1 { 420 } else { (r.2 - gap * (shown as i32 - 1)) / shown as i32 };
    let x0 = r.0 + (r.2 - w * shown as i32 - gap * (shown as i32 - 1)) / 2;
    for (slot, i) in list.iter().skip(first).take(shown).enumerate() {
        let d = &s.disks[*i];
        let c = (x0 + slot as i32 * (w + gap), r.1, w, DISK_H);
        let chosen = s.selected_disk == Some(*i);
        choice_box(buf, t, c, chosen);
        icon(buf, icon_svg!("devices/drive-harddisk"), c.0 + 14, c.1 + (c.3 - 40) / 2, 40, if chosen { t.fg } else { secondary(t) });
        let tx = c.0 + 66;
        let mut right = c.0 + c.2 - 14;
        let os = d.detected_oses.first().map(|o| o.display_name());
        let badge_ink = t.token("link").unwrap_or(t.accent);
        match &os {
            Some(name) => right -= badge(buf, right, c.1 + 26, name, badge_ink) + 8,
            None if d.partitions.is_empty() => right -= badge(buf, right, c.1 + 26, "No partitions", secondary(t)) + 8,
            None => {}
        }
        left(buf, (tx, c.1 + 15, right - tx, 22), d.model.trim(), 15.0, 600, t.fg);
        let kind = if d.is_removable { "External" } else { "Internal" };
        left(buf, (tx, c.1 + 39, c.0 + c.2 - 40 - tx, 20), &format!("{} \u{b7} {kind}", size_words(d.size_bytes)), 13.0, 400, secondary(t));
        left(buf, (tx, c.1 + 60, c.0 + c.2 - 40 - tx, 18), &d.device, 12.0, 400, tertiary(t));
        if chosen {
            let (cx, cy) = (c.0 + c.2 - 24, c.1 + c.3 - 24);
            aa_circle(buf, cx as f32, cy as f32, 10.0, t.accent);
            icon(buf, icon_svg!("actions/check"), cx - 7, cy - 7, 14, t.token("on_accent").unwrap_or([255, 255, 255]));
        }
        interact::add_hit((c.0, c.1, c.2 as u32, c.3 as u32), Hit::Disk(*i));
    }
    // what to do with it
    let mut y = r.1 + DISK_H + 12;
    let disk = s.selected_disk.and_then(|i| s.disks.get(i));
    let other = disk.and_then(|d| d.detected_oses.first()).map(|o| o.display_name());
    let erase = match &other {
        Some(o) => format!("Deletes {o} and all files on {}.", disk.map_or("the disk", |d| d.model.trim())),
        None => format!("Deletes everything on {}.", disk.map_or("the disk", |d| d.model.trim())),
    };
    let option = |buf: &mut Renderer, y: i32, h: i32, on: bool, title: &str, sub: &str, hit: Hit| {
        let c = (r.0, y, r.2, h);
        choice_box(buf, t, c, on);
        controls::draw_radio(buf, t, c.0 + 18, c.1 + 21, on, false);
        if !on {
            sankasi_toolkit::focus::draw_rounded_ring_rect(buf, (c.0 + 18) as f32, (c.1 + 21) as f32, 14.0, 14.0, 7.0, 1.0, tertiary(t));
        }
        left(buf, (c.0 + 46, c.1 + 10, c.2 - 62, 20), title, 15.0, 600, t.fg);
        left(buf, (c.0 + 46, c.1 + 30, c.2 - 62, 18), sub, 13.0, 400, secondary(t));
        interact::add_hit((c.0, c.1, c.2 as u32, 56), hit);
    };
    option(buf, y, 56, s.partition_mode == PartitionMode::Automatic, "Erase disk and install Sankasi", &erase, Hit::Mode(0));
    y += 56 + 8;
    if s.offers_alongside() {
        let on = s.partition_mode == PartitionMode::Alongside;
        let o = other.clone().unwrap_or_default();
        let h = if on { 56 + 70 } else { 56 };
        option(buf, y, h, on, &format!("Install alongside {o}"), &format!("{o} and its files stay. You choose which one starts each time."), Hit::Mode(2));
        if on {
            resize(buf, t, (r.0 + 46, y + 54, r.2 - 62, 64), &o, s);
        }
        y += h + 4;
    }
    link(buf, t, (r.0, y, r.2, 24), "Advanced partitioning\u{2026}", Hit::Mode(1));
    if s.partition_mode != PartitionMode::Alongside {
        if let Some(e) = disk_error(s) {
            centred(buf, (r.0, y + 34, r.2, 20), &e, 13.0, 500, red(t));
        }
    }
}

/// A large choice: the chosen one has the accent edge.
pub fn choice_box(buf: &mut Renderer, t: &Theme, c: Rect, on: bool) {
    let l = if on { 0.0 } else { sankasi_toolkit::hover::level(buf, c, t.reduce_motion) };
    let fill = sankasi_toolkit::anim::mix(raised(t), t.fg, 0.04 * l);
    let edge = if on { (t.token("focus").filter(|_| t.dark).unwrap_or(t.accent), 2.0) } else { (t.line, 1.0) };
    boxed(buf, c, 10.0, fill, edge);
}

/// The least and the most Sankasi can take of the chosen system's partition, and whether that system's files have been measured yet.
pub fn space_limits(s: &InstallerState) -> Option<(u64, u64, bool)> {
    let whole = s.alongside_original_size();
    let used = s.alongside_target_partition.as_ref().and_then(|p| s.os_used.get(p)).copied();
    // the shrunk system keeps 1 GiB over what its files need, as the engine asks
    let keep = used.map_or(8 << 30, |u| (u + (1 << 30)).max(8 << 30));
    let least = crate::partplan::ROOT_LEAST;
    let most = whole.checked_sub(keep)?;
    (most >= least).then_some((least, most, used.is_some()))
}

/// Why the disk page cannot go on.
pub fn disk_error(s: &InstallerState) -> Option<String> {
    let i = s.selected_disk?;
    if s.disks.get(i)?.is_live_system {
        return Some("This is the installer's own drive.".into());
    }
    if s.disks[i].size_bytes < crate::partplan::ROOT_LEAST {
        return Some(format!("This disk is too small. Sankasi needs {}.", size_words(crate::partplan::ROOT_LEAST)));
    }
    if s.partition_mode != PartitionMode::Alongside {
        return None;
    }
    let Some((least, most, _)) = space_limits(s) else { return Some("There is not enough free space next to the other system.".into()) };
    let take = s.alongside_original_size().saturating_sub(s.alongside_resize_bytes);
    if s.space_text.trim().parse::<f64>().is_err() {
        return Some("Enter a number of GB.".into());
    }
    // a tenth of a GB of rounding in the field is not an error
    if take + 100_000_000 < least {
        return Some(format!("Sankasi needs at least {}.", size_words(least)));
    }
    (take > most + 100_000_000).then(|| format!("At most {} can be given to Sankasi.", size_words(most)))
}

/// How much of the other system's space Sankasi takes: the slider, the field that says the same, and what is true of that disk.
fn resize(buf: &mut Renderer, t: &Theme, r: Rect, other: &str, s: &InstallerState) {
    let whole = s.alongside_original_size().max(1);
    let keep = s.alongside_resize_bytes.min(whole);
    let field = (r.0 + r.2 - 96 - 30, r.1 + 2, 96, 32);
    let sw = field.0 - 16 - r.0 - 132;
    slider(buf, t, (r.0, r.1 + 15, sw), keep as f32 / whole as f32);
    interact::add_hit((r.0, r.1 - 4, sw as u32, 44), Hit::SpaceSlider { left: r.0, width: sw });
    line_in(buf, (r.0 + sw + 8, r.1 + 2, 132, 32), "Sankasi space", 14.0, 400, t.fg, 1);
    with_font(14.0, 400, |f| kit::draw_text_field(buf, &field_theme(t), f, field, &s.space_text, "", s.content_focused(2)));
    touch(field, Hit::Focus(2));
    left(buf, (field.0 + field.2 + 8, field.1, 24, 32), "GB", 14.0, 400, secondary(t));
    let line = (r.0, r.1 + 42, r.2, 18);
    if let Some(e) = disk_error(s) {
        return left(buf, line, &e, 13.0, 500, red(t));
    }
    let used = s.alongside_target_partition.as_ref().and_then(|p| s.os_used.get(p));
    let words = match (used, space_limits(s)) {
        (Some(u), Some((least, most, _))) => format!("{other} keeps {}; its files use {}. Sankasi can have {} to {}.", size_words(keep), size_words(*u), size_words(least), size_words(most)),
        (None, Some((least, most, _))) if s.alongside_target_partition.as_ref().is_some_and(|p| s.os_unknown.contains(p)) => {
            format!("{other} keeps {}. Sankasi can have {} to {}.", size_words(keep), size_words(least), size_words(most))
        }
        _ => format!("{other} keeps {}. Checking how much its files use\u{2026}", size_words(keep)),
    };
    left(buf, line, &words, 13.0, 400, secondary(t));
}

/// A form row's field, with its label at the left and what is wrong or right under it.
pub struct Form<'a> {
    pub t: &'a Theme,
    pub label_x: i32,
    pub label_w: i32,
    pub x: i32,
    pub w: i32,
}

impl Form<'_> {
    pub fn field(&self, buf: &mut Renderer, y: i32, label: &str, value: &str, hint: &str, mask: bool, focused: bool, i: usize) -> Rect {
        let r = (self.x, y, self.w, FIELD_H);
        line_in(buf, (self.label_x, y, self.label_w, FIELD_H), label, 14.0, 400, self.t.fg, 1);
        let shown = if mask { "\u{2022}".repeat(value.chars().count()) } else { value.to_string() };
        with_font(14.0, 400, |f| kit::draw_text_field(buf, &field_theme(self.t), f, r, &shown, hint, focused));
        touch(r, Hit::Focus(i));
        r
    }

    pub fn note(&self, buf: &mut Renderer, y: i32, text: &str, ink: Rgb) {
        left(buf, (self.x, y, self.w, 18), text, 13.0, 400, ink);
    }
}

fn account(buf: &mut Renderer, t: &Theme, r: Rect, s: &InstallerState) {
    // the picture at the left, the form at the right
    let d = 96;
    let (px, py) = (r.0 + 36, r.1 + 20);
    avatar::disc(buf, (px, py, d, d), &s.avatar, &s.user.full_name);
    touch((px, py, d, d), Hit::AvatarToggle);
    link(buf, t, (px, py + d + 2, d, 28), "Edit", Hit::AvatarToggle);
    let f = Form { t, label_x: r.0 + 150, label_w: 170, x: r.0 + 332, w: 360 };
    let u = &s.user;
    let pitch = FIELD_H + 12;
    let mut y = r.1;
    f.field(buf, y, "Full name", &u.full_name, "Your name", false, s.content_focused(0), 0);
    y += pitch;
    f.field(buf, y, "Account name", &u.username, "Made from your name", false, s.content_focused(1), 1);
    y += FIELD_H;
    match crate::state::username_error(&u.username) {
        Some(e) if !u.username.is_empty() => f.note(buf, y + 1, e, red(t)),
        _ => f.note(buf, y + 1, "The name of your home folder. It stays the same.", secondary(t)),
    }
    y += 22;
    f.field(buf, y, "Password", &u.password_plain, "Required", !s.account_reveal, s.content_focused(2), 2);
    crate::screens::draw_eye(buf, s.account_reveal, f.x + f.w + 12, y + (FIELD_H - 24) / 2, secondary(t));
    touch((f.x + f.w + 8, y + 2, 32, 32), Hit::AccountReveal);
    interact::record_label(if s.account_reveal { "Hide password" } else { "Show password" });
    y += FIELD_H + 4;
    // the strength, right under the password it is about
    let (lit, word, ink) = match PasswordStrength::from_password(&u.password_plain) {
        _ if u.password_plain.is_empty() => (0, "", t.line),
        PasswordStrength::Weak => (1, "Weak", red(t)),
        PasswordStrength::Fair => (2, "Fair", amber(t)),
        PasswordStrength::Strong => (3, "Strong", green(t)),
    };
    let seg = (f.w - 64 - 8) / 3;
    for i in 0..3 {
        aa_round_rect(buf, (f.x + i * (seg + 4)) as f32, y as f32 + 7.0, seg as f32, 4.0, 2.0, if i < lit { ink } else { t.line });
    }
    if lit > 0 {
        line_in(buf, (f.x + f.w - 64, y, 64, 18), word, 13.0, 500, ink, 1);
    }
    y += 24;
    f.field(buf, y, "Confirm password", &u.password_confirm, "Type it again", !s.account_reveal, s.content_focused(3), 3);
    let differ = !u.password_confirm.is_empty() && u.password_confirm != u.password_plain;
    y += pitch;
    if differ {
        // in place of the hint's label line: the hint moves down by what the words need
        f.note(buf, y - 11, "The passwords are not the same.", red(t));
        y += 10;
    }
    f.field(buf, y, "Password hint (optional)", &s.password_hint, "", false, s.content_focused(4), 4);
    y += pitch;
    line_in(buf, (f.label_x, y, f.label_w, controls::SWITCH_H), "Log in automatically", 14.0, 400, t.fg, 1);
    controls::draw_switch(buf, t, f.x, y, if u.autologin { 1.0 } else { 0.0 }, s.focus_visible && s.content_focused(5));
    touch((f.x, y, controls::SWITCH_W, controls::SWITCH_H), Hit::ToggleAutologin);
    if u.autologin {
        left(buf, (f.x + controls::SWITCH_W + 12, y, 320, controls::SWITCH_H), "Anyone with this computer can log in.", 13.0, 400, secondary(t));
    }
}

/// One column of the region page: its name, a search field and a list that scrolls.
struct Column<'a> {
    r: Rect,
    name: &'a str,
    search: &'a str,
    hint: &'a str,
    focus: usize,
}

/// How many 44 pt rows the region lists show under their search fields.
fn region_rows(r: Rect) -> usize {
    ((r.3 - 24 - FIELD_H - 12 - 2) / 42).clamp(1, 8) as usize
}

impl Column<'_> {
    /// The rows are (words, quieter words, chosen, what a click does); the chosen one is kept in view.
    fn draw(&self, buf: &mut Renderer, t: &Theme, s: &InstallerState, rows: &[(String, String, bool, Hit)]) {
        left(buf, (self.r.0 + 2, self.r.1, self.r.2 - 4, 20), self.name, 15.0, 600, t.fg);
        let field = (self.r.0, self.r.1 + 24, self.r.2, FIELD_H);
        with_font(14.0, 400, |f| kit::draw_search_field(buf, &field_theme(t), f, field, self.search, self.hint, s.content_focused(self.focus)));
        touch(field, Hit::Focus(self.focus));
        let n = region_rows(self.r);
        let top = field.1 + FIELD_H + 12;
        let room = self.r.1 + self.r.3 - top - 2;
        let list = List::of(buf, t, (self.r.0, top, self.r.2, room + 2), n.min(rows.len()), room / n as i32);
        if rows.is_empty() {
            centred(buf, list.r, "Nothing found", 13.0, 400, secondary(t));
            return;
        }
        let at = rows.iter().position(|x| x.2).unwrap_or(0);
        let first = s.list_top[self.focus].unwrap_or(at.saturating_sub(n / 2)).min(rows.len().saturating_sub(n));
        for (slot, (words, quiet, chosen, hit)) in rows.iter().skip(first).take(n).enumerate() {
            let row = list.row(buf, t, slot, *chosen);
            let qw = if quiet.is_empty() { 0 } else { measure(quiet, 13.0, 400) + 8 };
            let end = row.0 + row.2 - 16 - if *chosen { 24 } else { 0 };
            left(buf, (row.0 + 16, row.1, end - row.0 - 16 - qw, row.3), words, 14.0, if *chosen { 600 } else { 400 }, t.fg);
            if qw > 0 {
                line_in(buf, (end - qw, row.1, qw, row.3), quiet, 13.0, 400, secondary(t), 1);
            }
            if *chosen {
                icon(buf, icon_svg!("actions/check"), row.0 + row.2 - 34, row.1 + (row.3 - 20) / 2, 20, t.token("link").unwrap_or(t.accent));
            }
            interact::add_hit((row.0, row.1, row.2 as u32, row.3 as u32), hit.clone());
        }
        scrolls(buf, t, self.focus, list.r, first, n, rows.len(), list.row_h);
    }
}

/// The keyboard layouts the search leaves.
pub fn layouts(s: &InstallerState) -> Vec<crate::state::KeyboardLayoutEntry> {
    let q = s.keyboard_search.to_lowercase();
    crate::state::KeyboardLayoutEntry::all().into_iter().filter(|l| q.is_empty() || l.name.to_lowercase().contains(&q) || l.code.contains(&q)).collect()
}

fn region(buf: &mut Renderer, t: &Theme, r: Rect, s: &InstallerState) {
    let gap = 24;
    let w = (r.2 - gap) / 2;
    let keyboards: Vec<_> = layouts(s)
        .into_iter()
        .map(|l| (l.name.clone(), String::new(), l.code == s.user.keyboard_layout, Hit::Keyboard(l.code)))
        .collect();
    Column { r: (r.0, r.1, w, r.3), name: "Keyboard layout", search: &s.keyboard_search, hint: "Search layouts", focus: 0 }.draw(buf, t, s, &keyboards);
    let zones: Vec<_> = crate::zone_list::visible(&s.timezone_search, &s.locale)
        .into_iter()
        .map(|z| (z.city, crate::zone_list::offset_label(&z.id), z.id == s.user.timezone, Hit::Timezone(z.id)))
        .collect();
    Column { r: (r.0 + w + gap, r.1, w, r.3), name: "Time zone", search: &s.timezone_search, hint: "Search cities", focus: 1 }.draw(buf, t, s, &zones);
}

/// Three arcs and a dot: as many lit as the signal is strong.
fn signal(buf: &mut Renderer, t: &Theme, x: i32, y: i32, strength: u8, ink: Rgb) {
    let quiet = sankasi_toolkit::anim::mix(raised(t), t.fg, 0.25);
    icon(buf, icon_svg!("status/wifi"), x, y, 20, if strength < 34 { quiet } else { ink });
}

fn network(buf: &mut Renderer, t: &Theme, r: Rect, s: &InstallerState) {
    use crate::network_setup::Target;
    let n = &s.network;
    let (w, rows) = (440, 6usize);
    let x = r.0 + (r.2 - w) / 2;
    let targets = n.snapshot.targets();
    let list = List::new(buf, t, (x, r.1, w, rows as i32 * TOUCH + 2), targets.len().min(rows));
    if targets.is_empty() {
        let words = if n.busy { "Looking for networks\u{2026}" } else { "No networks found" };
        centred(buf, list.r, words, 14.0, 400, secondary(t));
    }
    let at = n.selected.as_ref().and_then(|k| targets.iter().position(|x| x == k)).unwrap_or(0);
    let first = (at + 1).saturating_sub(rows);
    for (slot, (i, target)) in targets.iter().enumerate().skip(first).take(rows).enumerate() {
        let chosen = n.selected.as_ref() == Some(target);
        let row = list.row(buf, t, slot, chosen);
        let joined = n.snapshot.target_connected(target);
        let mut end = row.0 + row.2 - 16;
        let name = match target {
            Target::Wired(_) => "Wired network".to_string(),
            Target::Wifi { ssid, .. } => {
                let strength = n.snapshot.access_points.iter().find(|a| &a.ssid == ssid).map_or(0, |a| a.signal);
                signal(buf, t, end - 20, row.1 + 12, strength, t.fg);
                end -= 28;
                if target.needs_password() {
                    icon(buf, icon_svg!("actions/lock"), end - 16, row.1 + 14, 16, secondary(t));
                }
                end -= 24;
                ssid.clone()
            }
        };
        let state = if joined { "Connected" } else if chosen && n.connecting { "Joining\u{2026}" } else { "" };
        let sw = measure(state, 13.0, 400);
        line_in(buf, (end - sw, row.1, sw, row.3), state, 13.0, 400, if joined { green(t) } else { secondary(t) }, 1);
        left(buf, (row.0 + 16, row.1, end - sw - 8 - row.0 - 16, row.3), &name, 14.0, if chosen { 600 } else { 400 }, t.fg);
        interact::add_hit((row.0, row.1, row.2 as u32, row.3 as u32), Hit::NetworkSelect(i));
    }
    let mut y = list.r.1 + list.r.3 + 12;
    if let Some(m) = n.message.as_deref().or(n.snapshot.notice.as_deref()) {
        centred(buf, (x, y, w, 20), m, 13.0, 400, if n.busy { secondary(t) } else { red(t) });
    }
    y += 22;
    if !n.snapshot.connected() && !n.connecting {
        link(buf, t, (r.0, y, r.2, 24), "Set up later", Hit::NetworkOffline);
        if !n.snapshot.wifi_enabled && n.snapshot.devices.iter().any(|d| d.wifi) && !n.busy {
            link(buf, t, (r.0, list.r.1 + list.r.3 / 2 + 18, r.2, 24), "Turn on Wi-Fi", Hit::NetworkRefresh(true));
        }
    }
}

fn language_name(s: &InstallerState) -> &'static str {
    crate::welcome_lang::english_name(&s.locale)
}

/// What the install does to the disk, in plain words, and whether it destroys something.
pub fn consequence(s: &InstallerState) -> (String, bool) {
    let disk = s.selected_disk.and_then(|i| s.disks.get(i));
    let other = disk.and_then(|d| d.detected_oses.first()).map(|o| o.display_name());
    match s.partition_mode {
        PartitionMode::Alongside => {
            let o = other.unwrap_or_else(|| "The other system".into());
            let keep = s.alongside_resize_bytes;
            (format!("{o} keeps {} and your files stay. Sankasi gets {}.", size_words(keep), size_words(s.alongside_original_size().saturating_sub(keep))), false)
        }
        PartitionMode::Manual => {
            let lost = s.plan.as_ref().map(|p| p.losses()).unwrap_or_default();
            if lost.is_empty() { ("Uses free space; everything on the disk stays.".into(), false) } else { (format!("Erases {}. This cannot be undone.", lost.join(", ")), true) }
        }
        PartitionMode::Automatic => match other {
            Some(o) => (format!("{o} and everything else on this disk is erased. This cannot be undone."), true),
            None => ("Everything on this disk is erased. This cannot be undone.".into(), true),
        },
    }
}

/// Where the rows of the review go back to.
pub const REVIEW_ROWS: [Step; 4] = [Step::Welcome, Step::KeyboardLayout, Step::Network, Step::UserSetup];

fn review(buf: &mut Renderer, t: &Theme, r: Rect, s: &InstallerState) {
    let disk = s.selected_disk.and_then(|i| s.disks.get(i));
    // the disk and what happens to it
    let top = (r.0, r.1, r.2, 76);
    boxed(buf, top, 10.0, raised(t), (t.line, 1.0));
    icon(buf, icon_svg!("devices/drive-harddisk"), top.0 + 18, top.1 + 18, 40, t.fg);
    let name = disk.map(|d| format!("{}, {}", d.model.trim(), size_words(d.size_bytes))).unwrap_or_default();
    let (words, destroys) = consequence(s);
    left(buf, (top.0 + 76, top.1 + 16, top.2 - 92, 22), &name, 15.0, 600, t.fg);
    left(buf, (top.0 + 76, top.1 + 40, top.2 - 92, 20), &words, 13.0, if destroys { 500 } else { 400 }, if destroys { red(t) } else { secondary(t) });
    // the choices, each with its way back
    let net = match &s.network.selected {
        _ if s.offline || !s.network.snapshot.connected() => "Set up later".to_string(),
        Some(crate::network_setup::Target::Wifi { ssid, .. }) => ssid.clone(),
        _ => "Wired network".into(),
    };
    let keyboard = crate::state::KeyboardLayoutEntry::all().into_iter().find(|l| l.code == s.user.keyboard_layout).map_or(s.user.keyboard_layout.clone(), |l| l.name);
    let rows = [
        ("Language", language_name(s).to_string()),
        ("Keyboard and time zone", format!("{keyboard}, {}", crate::zone_list::city_of(&s.user.timezone))),
        ("Network", net),
        ("Account", format!("{}, {} look", s.user.full_name, s.look.label())),
    ];
    let list = List::of(buf, t, (r.0, top.1 + top.3 + 12, r.2, rows.len() as i32 * 42 + 2), rows.len(), 42);
    for (i, ((label, value), step)) in rows.into_iter().zip(REVIEW_ROWS).enumerate() {
        let row = list.row(buf, t, i, false);
        left(buf, (row.0 + 16, row.1, 220, row.3), label, 14.0, 400, t.fg);
        line_in(buf, (row.0 + 240, row.1, row.2 - 240 - 40, row.3), &value, 14.0, 400, secondary(t), 1);
        icon(buf, icon_svg!("actions/chevron-right"), row.0 + row.2 - 32, row.1 + 13, 16, tertiary(t));
        interact::add_hit((row.0, row.1, row.2 as u32, row.3 as u32), Hit::GoTo(step));
    }
    // the lock on it all
    let e = (r.0, list.r.1 + list.r.3 + 12, r.2, 60);
    boxed(buf, e, 10.0, raised(t), (t.line, 1.0));
    icon(buf, icon_svg!("actions/lock"), e.0 + 18, e.1 + 18, 24, if s.encrypt { t.fg } else { secondary(t) });
    let can = s.partition_mode == PartitionMode::Automatic;
    let note = if can { "Your files can only be read with a passphrase, asked each time the computer starts." } else { "Available when Sankasi has the whole disk." };
    left(buf, (e.0 + 60, e.1 + 11, e.2 - 140, 20), "Encrypt disk", 15.0, 600, t.fg);
    match &s.error_message {
        Some(m) => left(buf, (e.0 + 60, e.1 + 31, e.2 - 140, 18), m, 13.0, 500, red(t)),
        None => left(buf, (e.0 + 60, e.1 + 31, e.2 - 140, 18), note, 13.0, 400, secondary(t)),
    }
    let sw = (e.0 + e.2 - 16 - controls::SWITCH_W, e.1 + (e.3 - controls::SWITCH_H) / 2);
    if can {
        controls::draw_switch(buf, t, sw.0, sw.1, if s.encrypt { 1.0 } else { 0.0 }, s.focus_visible && s.step == Step::Summary && s.content_focused(REVIEW_ROWS.len()));
        touch((sw.0, sw.1, controls::SWITCH_W, controls::SWITCH_H), Hit::ToggleEncrypt);
    } else {
        controls::draw_switch_disabled(buf, t, sw.0, sw.1, false);
    }
}

/// Time as a person says it: "About 6 minutes remaining".
pub fn remaining(secs: Option<u64>) -> String {
    match secs {
        None => "Working out how long this takes\u{2026}".into(),
        Some(s) if s < 60 => "Less than a minute remaining".into(),
        Some(s) if s < 90 => "About a minute remaining".into(),
        Some(s) => format!("About {} minutes remaining", (s + 30) / 60),
    }
}

/// A picture: its width, height and RGB bytes.
pub type Picture = (u32, u32, Vec<u8>);

/// A PNG of the assets filling `r`, with round corners.
fn picture(buf: &mut Renderer, r: Rect, bytes: &'static [u8], radius: f32) {
    thread_local! {
        static SEEN: RefCell<HashMap<usize, Option<Picture>>> = RefCell::new(HashMap::new());
    }
    SEEN.with(|seen| {
        if let Some(p) = seen.borrow_mut().entry(bytes.as_ptr() as usize).or_insert_with(|| decode_rgb(bytes)) {
            picture_rgb(buf, r, p, radius);
        }
    });
}

/// A picture filling `r`, averaged down to it, with round corners.
pub fn picture_rgb(buf: &mut Renderer, r: Rect, (sw, sh, src): &Picture, radius: f32) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (x0, y0) = ((r.0 as f32 * k).round() as i32, (r.1 as f32 * k).round() as i32);
    let (w, h) = ((r.2 as f32 * k).round() as i32, (r.3 as f32 * k).round() as i32);
    let rad = radius * k;
    let (sw, sh) = (*sw as usize, *sh as usize);
    for py in 0..h {
        // the source rows and columns under this pixel, averaged
        let (a, b) = (py as usize * sh / h as usize, ((py as usize + 1) * sh).div_ceil(h as usize).min(sh));
        for px in 0..w {
            let (gx, gy) = (x0 + px, y0 + py);
            if gx < 0 || gy < 0 || gx >= bw as i32 || gy >= bh as i32 {
                continue;
            }
            let dx = (rad - (px as f32 + 0.5)).max(px as f32 + 0.5 - (w as f32 - rad)).max(0.0);
            let dy = (rad - (py as f32 + 0.5)).max(py as f32 + 0.5 - (h as f32 - rad)).max(0.0);
            let cover = (rad - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let (c, d) = (px as usize * sw / w as usize, ((px as usize + 1) * sw).div_ceil(w as usize).min(sw));
            let n = ((b - a) * (d - c)) as u32;
            let mut sum = [0u32; 3];
            for row in a..b {
                for col in c..d {
                    for (ch, v) in sum.iter_mut().enumerate() {
                        *v += src[(row * sw + col) * 3 + ch] as u32;
                    }
                }
            }
            let p = &mut buf.pixels_mut()[gy as usize * bw as usize + gx as usize];
            let mix = |ch: usize, s: u32| (((*p >> s) & 0xFF) as f32 * (1.0 - cover) + (sum[ch] / n) as f32 * cover).round() as u32;
            *p = mix(0, 16) << 16 | mix(1, 8) << 8 | mix(2, 0);
        }
    }
}

/// How long each feature card stays.
pub const FEATURE_MS: u64 = 8000;
const FEATURES: [(&str, &str); 2] = [
    ("Your files, in order", "Files keeps your documents, pictures and downloads one click apart, and finds what you are looking for as you type."),
    ("Set it up your way", "Settings brings your screen, sound, network and colours together in one place, with a search that knows where everything is."),
];

pub fn feature_at(ms: u64) -> usize {
    (ms / FEATURE_MS) as usize % FEATURES.len()
}

fn installing(buf: &mut Renderer, t: &Theme, r: Rect, s: &InstallerState) {
    // the bar, with the percent at its end and what is happening under it
    let pct = s.progress_percent.min(100);
    kit::draw_progress_bar(buf, t, r.0, r.1 + 8, r.2 - 56, pct as f32 / 100.0);
    line_in(buf, (r.0 + r.2 - 48, r.1, 48, 22), &format!("{pct}%"), 14.0, 600, t.fg, 1);
    left(buf, (r.0, r.1 + 24, r.2 / 2, 20), &s.progress_status, 13.0, 400, secondary(t));
    line_in(buf, (r.0 + r.2 / 2, r.1 + 24, r.2 / 2, 20), &remaining(s.progress_eta_secs), 13.0, 400, secondary(t), 1);
    let show = (r.0, r.1 + 54, r.2, 240);
    if s.show_log {
        boxed(buf, show, 10.0, raised(t), (t.line, 1.0));
        let line = 22;
        let fits = ((show.3 - 20) / line) as usize;
        let now = s.install_steps.iter().position(|x| !matches!(x.status, crate::state::StepLogStatus::Done)).unwrap_or(s.install_steps.len());
        let first = now.saturating_sub(fits / 2).min(s.install_steps.len().saturating_sub(fits));
        for (i, step) in s.install_steps.iter().skip(first).take(fits).enumerate() {
            let y = show.1 + 10 + i as i32 * line;
            let (word, ink) = match &step.status {
                crate::state::StepLogStatus::Done => ("Done", green(t)),
                crate::state::StepLogStatus::Running => ("Now", t.fg),
                crate::state::StepLogStatus::Pending => ("", tertiary(t)),
                crate::state::StepLogStatus::Failed(_) => ("Failed", red(t)),
            };
            let quiet = matches!(step.status, crate::state::StepLogStatus::Pending);
            left(buf, (show.0 + 16, y, show.2 - 120, line), &step.name, 13.0, 400, if quiet { secondary(t) } else { t.fg });
            line_in(buf, (show.0 + show.2 - 96, y, 80, line), word, 13.0, 500, ink, 1);
        }
    } else {
        boxed(buf, show, 12.0, raised(t), (t.line, 1.0));
        let i = feature_at(s.now_ms());
        let pics: [&'static [u8]; 2] = if t.dark {
            [include_bytes!("../../assets/setup/app-files-dark.png"), include_bytes!("../../assets/setup/app-settings-dark.png")]
        } else {
            [include_bytes!("../../assets/setup/app-files-light.png"), include_bytes!("../../assets/setup/app-settings-light.png")]
        };
        let p = (show.0 + 20, show.1 + 20, 320, 200);
        boxed(buf, (p.0 - 1, p.1 - 1, p.2 + 2, p.3 + 2), 9.0, t.line, (t.line, 1.0));
        picture(buf, p, pics[i], 8.0);
        let (title, words) = FEATURES[i];
        let tx = p.0 + p.2 + 28;
        let tw = show.0 + show.2 - 24 - tx;
        left(buf, (tx, show.1 + 60, tw, 28), title, 20.0, 600, t.fg);
        paragraph(buf, (tx, show.1 + 96, tw, 0), words, 14.0, 400, secondary(t), 21, -1);
    }
    let label = if s.show_log { "Hide details" } else { "Show details" };
    let lw = measure(label, 14.0, 400) + 22;
    let d = (r.0, show.1 + show.3 + 12, lw, 24);
    let ink = secondary(t);
    let chevron = if s.show_log { icon_svg!("actions/chevron-down") } else { icon_svg!("actions/chevron-right") };
    icon(buf, chevron, d.0, d.1 + 4, 16, ink);
    left(buf, (d.0 + 20, d.1, lw, 24), label, 14.0, 400, ink);
    touch(d, Hit::ToggleProgressLog);
}

fn done(buf: &mut Renderer, t: &Theme, r: Rect, s: &InstallerState) {
    let disk = s.selected_disk.and_then(|i| s.disks.get(i)).map(|d| format!("{}, {}", d.model.trim(), size_words(d.size_bytes))).unwrap_or_default();
    let start = match s.partition_mode {
        PartitionMode::Alongside => "Asks which system to start",
        _ if s.encrypt => "Asks for your passphrase, then your password",
        _ if s.user.autologin => "Logs in automatically",
        _ => "Asks for your password",
    };
    let rows = [("Account", format!("{} ({})", s.user.full_name, s.user.username)), ("Installed on", disk), ("When it starts", start.to_string())];
    let w = 520;
    let list = List::new(buf, t, (r.0 + (r.2 - w) / 2, r.1 + 8, w, rows.len() as i32 * TOUCH + 2), rows.len());
    for (i, (label, value)) in rows.iter().enumerate() {
        let row = list.row(buf, t, i, false);
        left(buf, (row.0 + 16, row.1, 140, row.3), label, 14.0, 400, secondary(t));
        line_in(buf, (row.0 + 150, row.1, row.2 - 166, row.3), value, 14.0, 500, t.fg, 1);
    }
}
