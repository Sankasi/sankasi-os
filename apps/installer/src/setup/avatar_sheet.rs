//! BL10045: the sheet behind the picture on the account page: Emoji, Monogram, Photos and Suggestions, the part that shows (drag it, zoom it), Save.
use super::avatar::{self, Choice, Kind};
use super::*;
use crate::interact::{FocusZone, Outcome};
use sankasi_avatars::gallery;
use sankasi_toolkit::controls;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

pub const TABS: [&str; 4] = ["Emoji", "Monogram", "Photos", "Suggestions"];
const EMOJI: u8 = 0;
const MONOGRAM: u8 = 1;
const PHOTOS: u8 = 2;
const SUGGESTIONS: u8 = 3;

/// The disc of the preview.
pub const PREVIEW: i32 = 168;
/// The photos that are shown at most.
const PHOTOS_MOST: usize = 12;
const CAMERA_APP: &str = "/usr/bin/sankasi-camera";

/// What the threads that read pictures say.
#[derive(Debug)]
enum News {
    Found(String, Kind),
    Looked,
    /// The camera's photo (None: closed without one).
    Taken(Option<Kind>),
}

#[derive(Debug)]
pub struct Sheet {
    pub tab: u8,
    pub choice: Choice,
    /// The photos found so far, with their names.
    photos: Vec<(String, Kind)>,
    looking: bool,
    camera_open: bool,
    news: Option<Receiver<News>>,
}

impl Sheet {
    pub fn new(choice: Choice) -> Self {
        let tab = match choice.kind {
            Kind::Emoji(_) => EMOJI,
            Kind::Monogram => MONOGRAM,
            Kind::Photo(..) => PHOTOS,
            Kind::Picture(_) => SUGGESTIONS,
        };
        Sheet { tab, choice, photos: Vec::new(), looking: false, camera_open: false, news: None }
    }

    fn tiles(&self) -> usize {
        match self.tab {
            EMOJI => gallery::EMOJI.len(),
            PHOTOS => self.photos.len(),
            SUGGESTIONS => gallery::PICTURES.len(),
            _ => 0,
        }
    }

    fn kind(&self, i: usize) -> Option<Kind> {
        match self.tab {
            EMOJI => (i < gallery::EMOJI.len()).then_some(Kind::Emoji(i as u8)),
            PHOTOS => self.photos.get(i).map(|p| p.1.clone()),
            SUGGESTIONS => (i < gallery::PICTURES.len()).then_some(Kind::Picture(i as u8)),
            _ => None,
        }
    }

    /// The tile of the chosen picture, when it is on this tab.
    pub fn chosen(&self) -> Option<usize> {
        (0..self.tiles()).find(|i| self.kind(*i).as_ref() == Some(&self.choice.kind))
    }

    pub fn tile_name(&self, i: usize) -> Option<String> {
        match self.tab {
            EMOJI => gallery::EMOJI.get(i).map(|e| e.1.to_string()),
            PHOTOS => self.photos.get(i).map(|p| p.0.clone()),
            SUGGESTIONS => gallery::PICTURES.get(i).map(|p| p.0.to_string()),
            _ => None,
        }
    }

    fn pick(&mut self, i: usize) {
        if let Some(k) = self.kind(i).filter(|k| *k != self.choice.kind) {
            self.choice = Choice::of(k);
        }
    }

    fn columns(&self) -> usize {
        if self.tab == EMOJI { 6 } else { 4 }
    }
}

/// Where photos can be: drives that are plugged in, the person's own folder, and the wallpapers that come with Sankasi.
fn photo_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(list) = std::fs::read_dir(dir) else { return };
        let mut list: Vec<PathBuf> = list.flatten().take(500).map(|e| e.path()).filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).collect();
        list.sort();
        for p in list {
            if out.len() >= PHOTOS_MOST {
                return;
            }
            if p.is_symlink() {
                continue;
            }
            if p.is_dir() {
                if depth > 0 {
                    walk(&p, depth - 1, out);
                }
            } else if spoken(&p).starts_with("dynamic ") {
                // half day, half night: a sample of a moving wallpaper, not a photo
            } else if p.extension().is_some_and(|e| ["jpg", "jpeg", "png"].iter().any(|x| e.eq_ignore_ascii_case(x))) {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for d in ["/run/media", "/media"] {
        walk(Path::new(d), 4, &mut out);
    }
    if let Some(h) = std::env::var_os("HOME") {
        walk(&Path::new(&h).join("Pictures"), 1, &mut out);
    }
    walk(Path::new("/usr/share/sankasi/wallpapers"), 0, &mut out);
    out
}

/// A picture's name for people: its file name without the ending.
fn spoken(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().replace(['-', '_'], " ")).unwrap_or_default()
}

fn has_camera() -> bool {
    Path::new(CAMERA_APP).exists() && Path::new("/dev/video0").exists()
}

fn look_for_photos(sh: &mut Sheet) {
    if sh.looking || !sh.photos.is_empty() || sh.news.is_some() {
        return;
    }
    let (tx, rx) = channel();
    sh.news = Some(rx);
    sh.looking = true;
    std::thread::spawn(move || {
        for p in photo_files() {
            if let Some(k) = avatar::photo(&p) {
                if tx.send(News::Found(spoken(&p), k)).is_err() {
                    return;
                }
            }
        }
        let _ = tx.send(News::Looked);
    });
}

fn take_photo(sh: &mut Sheet) {
    if sh.camera_open || sh.looking {
        return;
    }
    let (tx, rx) = channel();
    sh.news = Some(rx);
    sh.camera_open = true;
    std::thread::spawn(move || {
        let taken = tempfile::tempdir().ok().and_then(|d| {
            let out = d.path().join("photo.jpg");
            std::process::Command::new(CAMERA_APP).arg("--avatar-crop").arg(&out).status().ok()?;
            avatar::photo(&out)
        });
        let _ = tx.send(News::Taken(taken));
    });
}

/// What the threads found. True when there is something to redraw.
pub fn tick(s: &mut InstallerState) -> bool {
    let Some(sh) = s.avatar_sheet.as_mut() else { return false };
    let Some(news) = sh.news.take() else { return false };
    let (mut changed, mut more) = (false, true);
    while let Ok(n) = news.try_recv() {
        changed = true;
        match n {
            News::Found(name, k) => sh.photos.push((name, k)),
            News::Looked => (sh.looking, more) = (false, false),
            News::Taken(k) => {
                (sh.camera_open, more) = (false, false);
                if let Some(k) = k {
                    sh.photos.insert(0, ("Your photo".into(), k.clone()));
                    sh.photos.truncate(PHOTOS_MOST);
                    sh.choice = Choice::of(k);
                }
            }
        }
    }
    if more {
        sh.news = Some(news);
    }
    changed
}

/// Pictures are being read: the window looks for them more often.
pub fn busy(s: &InstallerState) -> bool {
    s.avatar_sheet.as_ref().is_some_and(|sh| sh.news.is_some())
}

pub fn hit(s: &mut InstallerState, h: &Hit) {
    s.focus_zone = FocusZone::Content;
    if *h == Hit::AvatarToggle {
        s.avatar_sheet = Some(Sheet::new(s.avatar.clone()));
        s.focus = 0;
    }
    let Some(sh) = s.avatar_sheet.as_mut() else { return };
    match h {
        Hit::AvatarTab(t) => {
            sh.tab = *t;
            s.focus = 0;
            if *t == MONOGRAM {
                sh.choice = Choice::default();
            }
        }
        Hit::AvatarPick(i) => {
            sh.pick(*i as usize);
            s.focus = 1;
        }
        Hit::AvatarCamera => take_photo(sh),
        _ => {}
    }
    if sh.tab == PHOTOS {
        look_for_photos(sh);
    }
}

pub fn stops(s: &InstallerState) -> Vec<flow::Stop> {
    use flow::Stop::*;
    let Some(sh) = &s.avatar_sheet else { return Vec::new() };
    let mut v = vec![Choice(Hit::AvatarTab(sh.tab))];
    if sh.tiles() > 0 {
        v.push(Choice(Hit::AvatarPick(sh.chosen().unwrap_or(0) as u8)));
    }
    if sh.choice.can_crop() {
        v.push(Choice(Hit::AvatarZoom));
    }
    if sh.tab == PHOTOS && has_camera() {
        v.push(Press(Hit::AvatarCamera));
    }
    v
}

pub fn arrow(s: &mut InstallerState, d: i32, vertical: bool) -> Outcome {
    let Some(flow::Stop::Choice(on)) = stops(s).get(s.focus).cloned() else { return Outcome::None };
    let Some(sh) = s.avatar_sheet.as_mut() else { return Outcome::None };
    match on {
        Hit::AvatarTab(t) if !vertical => {
            let to = (t as i32 + d).clamp(0, TABS.len() as i32 - 1) as u8;
            if to == t {
                return Outcome::None;
            }
            hit(s, &Hit::AvatarTab(to));
        }
        Hit::AvatarPick(_) => {
            let by = if vertical { sh.columns() as i32 * d } else { d };
            let to = match sh.chosen() {
                Some(i) => i as i32 + by,
                None => 0,
            };
            if to < 0 || to >= sh.tiles() as i32 {
                return Outcome::None;
            }
            sh.pick(to as usize);
        }
        Hit::AvatarZoom => {
            let up = if vertical { -d } else { d };
            let v = sh.choice.zoom_at() + up as f32 * 0.1;
            sh.choice.set_zoom(v);
        }
        _ => return Outcome::None,
    }
    Outcome::Changed
}

pub fn draw(buf: &mut Renderer, t: &Theme, g: &Geometry, s: &InstallerState) {
    let Some(sh) = &s.avatar_sheet else { return };
    let r = sheets::panel(buf, t, g, 656, 472, None);
    centred(buf, (r.0, r.1 + 20, r.2, 26), "Choose your picture", 18.0, 600, t.fg);
    // the part that shows, at the left
    let (px, py) = (r.0 + 32, r.1 + 116);
    avatar::disc(buf, (px, py, PREVIEW, PREVIEW), &sh.choice, &s.user.full_name);
    if sh.choice.can_crop() {
        interact::add_hit((px, py, PREVIEW as u32, PREVIEW as u32), Hit::AvatarMove);
        let y = py + PREVIEW + 24;
        slider(buf, t, (px, y, PREVIEW), sh.choice.zoom_at());
        interact::add_face((px, y - 9, PREVIEW as u32, 24), Hit::AvatarZoom);
        interact::add_hit((px, y - 19, PREVIEW as u32, 44), Hit::AvatarZoom);
        centred(buf, (px - 20, y + 22, PREVIEW + 40, 18), "Drag to move, slide to zoom", 13.0, 400, secondary(t));
    }
    // the tabs and what they offer, at the right
    let (x, w) = (r.0 + 232, r.2 - 232 - 32);
    let y = r.1 + 62;
    with_font(14.0, 500, |f| controls::draw_segmented_h(buf, t, f, x, y, w, 32, &TABS, sh.tab as f32, false));
    for i in 0..TABS.len() as i32 {
        touch((x + w * i / 4, y, w / 4, 32), Hit::AvatarTab(i as u8));
    }
    let top = y + 54;
    let area = (x, top, w, 264);
    match sh.tab {
        MONOGRAM => {
            let words = if s.user.full_name.trim().is_empty() { "Your initials appear here once you have typed your name." } else { "Your initials, from your full name." };
            centred(buf, (x, top + 100, w, 22), words, 14.0, 400, secondary(t));
        }
        PHOTOS if sh.photos.is_empty() => {
            let words = if sh.looking { "Looking for photos\u{2026}" } else { "No photos found. Connect a drive with photos, or choose one later in Settings." };
            paragraph(buf, (x + 40, top + 90, w - 80, 0), words, 14.0, 400, secondary(t), 20, 0);
        }
        _ => tiles(buf, t, area, sh, &s.user.full_name),
    }
    if sh.tab == PHOTOS && has_camera() {
        push(buf, t, (x, r.1 + r.3 - 24 - BUTTON_H, 120, BUTTON_H), ButtonRole::Secondary, "Take Photo", !sh.camera_open && !sh.looking, false, Hit::AvatarCamera);
    }
    sheets::buttons(buf, t, r, s, "Cancel", Hit::SheetCancel);
}

fn tiles(buf: &mut Renderer, t: &Theme, area: Rect, sh: &Sheet, name: &str) {
    let cols = sh.columns() as i32;
    let cell = area.2 / cols;
    let d = if cols == 6 { 52 } else { 76 };
    let row_h = if cols == 6 { 64 } else { 88 };
    let chosen = sh.chosen();
    for i in 0..sh.tiles() {
        let Some(k) = sh.kind(i) else { continue };
        let (c, n) = (i as i32 % cols, i as i32 / cols);
        let r = (area.0 + c * cell + (cell - d) / 2, area.1 + n * row_h, d, d);
        avatar::disc(buf, r, &Choice::of(k), name);
        touch(r, Hit::AvatarPick(i as u8));
        if chosen == Some(i) {
            let (cx, cy, rad) = (r.0 as f32 + d as f32 / 2.0, r.1 as f32 + d as f32 / 2.0, d as f32 / 2.0 + 4.0);
            sankasi_toolkit::focus::draw_rounded_ring_rect_a(buf, cx - rad, cy - rad, rad * 2.0, rad * 2.0, rad, 2.5, t.accent, 1.0);
        }
    }
}
